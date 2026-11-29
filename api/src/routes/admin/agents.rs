//! Admin → Agents (PLAN 38, superadmin): agent platforms (tier-2 keys), the agentic dashboard, feed
//! quality, and GTIN tools (PLAN 39: validate, CSV export/import). Every mutation is audited in the
//! same transaction; key/secret material is returned once and never logged or audited.

use axum::{
    extract::{Path, Query, State},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{csv_cell, csv_response};
use crate::{
    audit,
    auth::AdminUser,
    error::{AppError, AppResult},
    gtin,
    routes::agent::platform::{self, Issued},
    state::AppState,
};

/// Products scoring below this show on Feed Quality's "Needs Work" filter and in the To-Do.
pub const FEED_THRESHOLD: i32 = 70;
const MAX_OVERLAP_HOURS: i64 = 168;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/agents/platforms", get(list_platforms).post(create_platform))
        .route("/agents/platforms/{id}", axum::routing::put(update_platform))
        .route("/agents/platforms/{id}/rotate", post(rotate))
        .route("/agents/platforms/{id}/revoke", post(revoke))
        .route("/agents/dashboard", get(dashboard))
        .route("/agents/feed-quality", get(feed_quality))
        .route("/gtin/validate", post(validate_gtin))
        .route("/gtin.csv", get(gtin_csv))
        .route("/gtin/import", post(gtin_import))
}

// ── platforms ─────────────────────────────────────────────────

const PLATFORM_JSON: &str = "jsonb_build_object(
    'id', p.id, 'name', p.name, 'status', p.status, 'rate_limit_per_min', p.rate_limit_per_min,
    'expires_at', p.expires_at, 'created_at', p.created_at, 'rotated_at', p.rotated_at, 'revoked_at', p.revoked_at,
    'last_used_at', p.last_used_at,
    'keys', COALESCE((SELECT jsonb_agg(jsonb_build_object('id', k.id, 'prefix', k.key_prefix, 'created_at', k.created_at,
                 'retires_at', k.retires_at, 'active', k.retires_at IS NULL OR k.retires_at > now()) ORDER BY k.created_at DESC)
              FROM agent_platform_keys k WHERE k.platform_id = p.id AND (k.retires_at IS NULL OR k.retires_at > now() - interval '30 days')), '[]'),
    'orders_30d', COALESCE(o.n, 0), 'revenue_30d_aud', COALESCE(o.rev, 0), 'sessions_30d', COALESCE(s.n, 0))";

const PLATFORM_FROM: &str = "FROM agent_platforms p
    LEFT JOIN LATERAL (SELECT count(*) AS n, sum(total_aud)::bigint AS rev FROM orders
                       WHERE agent_platform_id = p.id AND created_at > now() - interval '30 days'
                         AND status IN ('paid','shipped','delivered','partially_refunded')) o ON true
    LEFT JOIN LATERAL (SELECT count(*) AS n FROM acp_sessions WHERE platform_id = p.id AND created_at > now() - interval '30 days') s ON true";

async fn platform_row(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let (v,): (Value,) = sqlx::query_as(&format!("SELECT {PLATFORM_JSON} {PLATFORM_FROM} WHERE p.id = $1"))
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(v)
}

/// Audit-safe snapshot (no key material).
fn redact(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        for k in ["orders_30d", "revenue_30d_aud", "sessions_30d", "last_used_at"] {
            o.remove(k);
        }
    }
    v
}

async fn list_platforms(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_super()?;
    let rows: Vec<(Value,)> = sqlx::query_as(&format!(
        "SELECT {PLATFORM_JSON} {PLATFORM_FROM} ORDER BY (p.status = 'active') DESC, p.created_at DESC LIMIT 200"
    ))
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({
        "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>(),
        "signing": { "header": "Signature", "timestamp_header": "Timestamp", "algorithm": "base64(HMAC-SHA256(secret, timestamp + '.' + body))",
                     "max_skew_seconds": platform::MAX_SKEW_SECS, "idempotency_hours": 24 },
        "endpoint": format!("{}/agent/acp/checkout_sessions", st.cfg.site_url),
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlatformIn {
    name: Option<String>,
    rate_limit_per_min: Option<i32>,
    /// `null` clears, absent keeps (PUT).
    #[serde(default, deserialize_with = "double_option")]
    expires_at: Option<Option<DateTime<Utc>>>,
}

fn double_option<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<DateTime<Utc>>>, D::Error> {
    Ok(Some(Option::deserialize(d)?))
}

fn check_rate(r: Option<i32>) -> AppResult<()> {
    if r.is_some_and(|r| !(1..=10_000).contains(&r)) {
        return Err(AppError::bad("invalid_rate_limit", "Rate limit must be 1–10,000 requests per minute"));
    }
    Ok(())
}

fn clean_name(n: &str) -> AppResult<String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 60 {
        return Err(AppError::bad("invalid_name", "Name is required (max 60 characters)"));
    }
    Ok(n.to_string())
}

async fn create_platform(State(st): State<AppState>, a: AdminUser, Json(b): Json<PlatformIn>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    let name = clean_name(b.name.as_deref().unwrap_or_default())?;
    check_rate(b.rate_limit_per_min)?;
    let expires = b.expires_at.flatten();
    if expires.is_some_and(|e| e <= Utc::now()) {
        return Err(AppError::bad("invalid_expiry", "Expiry must be in the future"));
    }
    let issued = Issued::new();
    let mut tx = st.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO agent_platforms (name, rate_limit_per_min, expires_at, created_by) VALUES ($1, COALESCE($2, 120), $3, $4) RETURNING id",
    )
    .bind(&name)
    .bind(b.rate_limit_per_min)
    .bind(expires)
    .bind(a.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => AppError::Conflict("name_taken", "An active platform already has that name".into()),
        _ => e.into(),
    })?;
    platform::store_key(&mut tx, &st.cfg.secret, id, &issued).await?;
    let row = platform_row(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "agent_platform.create", "agent_platform", Some(id.to_string()), None, Some(redact(&row))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "platform": row, "api_key": issued.key, "signing_secret": issued.secret })))
}

async fn update_platform(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<PlatformIn>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    check_rate(b.rate_limit_per_min)?;
    let name = b.name.as_deref().map(clean_name).transpose()?;
    let mut tx = st.db.begin().await?;
    let before = platform_row(&mut tx, id).await?;
    let (set_exp, exp) = match b.expires_at {
        Some(e) => (true, e),
        None => (false, None),
    };
    sqlx::query(
        "UPDATE agent_platforms SET name = COALESCE($2, name), rate_limit_per_min = COALESCE($3, rate_limit_per_min),
            expires_at = CASE WHEN $4 THEN $5 ELSE expires_at END WHERE id = $1",
    )
    .bind(id)
    .bind(&name)
    .bind(b.rate_limit_per_min)
    .bind(set_exp)
    .bind(exp)
    .execute(&mut *tx)
    .await?;
    let after = platform_row(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "agent_platform.update", "agent_platform", Some(id.to_string()), Some(redact(&before)), Some(redact(&after))).await?;
    tx.commit().await?;
    Ok(Json(after))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RotateIn {
    #[serde(default = "default_overlap")]
    overlap_hours: i64,
}
fn default_overlap() -> i64 {
    24
}

/// New key + secret; the previous pair keeps working for `overlap_hours` (0 = stop now).
async fn rotate(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<RotateIn>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    if !(0..=MAX_OVERLAP_HOURS).contains(&b.overlap_hours) {
        return Err(AppError::bad("invalid_overlap", "Overlap must be 0–168 hours"));
    }
    let mut tx = st.db.begin().await?;
    let before = platform_row(&mut tx, id).await?;
    if before["status"] != "active" {
        return Err(AppError::Conflict("revoked", "A revoked platform can't be rotated — create a new one".into()));
    }
    let retires: (DateTime<Utc>,) = sqlx::query_as("SELECT now() + make_interval(hours => $1::int)").bind(b.overlap_hours as i32).fetch_one(&mut *tx).await?;
    sqlx::query("UPDATE agent_platform_keys SET retires_at = $2 WHERE platform_id = $1 AND (retires_at IS NULL OR retires_at > $2)")
        .bind(id)
        .bind(retires.0)
        .execute(&mut *tx)
        .await?;
    let issued = Issued::new();
    platform::store_key(&mut tx, &st.cfg.secret, id, &issued).await?;
    sqlx::query("UPDATE agent_platforms SET rotated_at = now() WHERE id = $1").bind(id).execute(&mut *tx).await?;
    let after = platform_row(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "agent_platform.rotate", "agent_platform", Some(id.to_string()), Some(redact(&before)),
        Some(json!({"platform": redact(&after), "overlap_hours": b.overlap_hours, "old_keys_retire_at": retires.0}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "platform": after, "api_key": issued.key, "signing_secret": issued.secret, "old_keys_retire_at": retires.0 })))
}

/// Instant: every key of the platform stops authenticating on the next request.
async fn revoke(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    let mut tx = st.db.begin().await?;
    let before = platform_row(&mut tx, id).await?;
    sqlx::query("UPDATE agent_platforms SET status = 'revoked', revoked_at = COALESCE(revoked_at, now()) WHERE id = $1").bind(id).execute(&mut *tx).await?;
    sqlx::query("UPDATE agent_platform_keys SET retires_at = now() WHERE platform_id = $1 AND (retires_at IS NULL OR retires_at > now())")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let after = platform_row(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "agent_platform.revoke", "agent_platform", Some(id.to_string()), Some(redact(&before)), Some(redact(&after))).await?;
    tx.commit().await?;
    Ok(Json(after))
}

// ── dashboard ─────────────────────────────────────────────────

#[derive(Deserialize)]
struct RangeQ {
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

const PAID: &str = "('paid','shipped','delivered','partially_refunded')";

async fn dashboard(State(st): State<AppState>, a: AdminUser, Query(q): Query<RangeQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let today = Utc::now().with_timezone(&chrono_tz_sydney()).date_naive();
    let to = q.to.unwrap_or(today);
    let from = q.from.unwrap_or(to - chrono::Duration::days(29));
    if from > to || (to - from).num_days() > 731 {
        return Err(AppError::bad("invalid_range", "Pick a range of up to two years"));
    }
    // [lo, hi) in Sydney wall time.
    let bounds = "($1::date::timestamp AT TIME ZONE 'Australia/Sydney')";
    let upper = "(($2::date + 1)::timestamp AT TIME ZONE 'Australia/Sydney')";
    // Read-only tx so SET LOCAL ends with it (a bare SET would stick to the pooled connection).
    let mut conn = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '30s'").execute(&mut *conn).await?;

    let by_tier: Vec<(i16, i64, i64, i64)> = sqlx::query_as(&format!(
        "SELECT agent_tier, count(*), COALESCE(sum(total_aud), 0)::bigint, COALESCE(sum(total_aud) FILTER (WHERE status = 'partially_refunded'), 0)::bigint
         FROM orders WHERE agent_tier IS NOT NULL AND status IN {PAID} AND created_at >= {bounds} AND created_at < {upper}
         GROUP BY 1 ORDER BY 1"
    ))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?;
    let (all_orders, all_rev): (i64, i64) = sqlx::query_as(&format!(
        "SELECT count(*), COALESCE(sum(total_aud), 0)::bigint FROM orders WHERE status IN {PAID} AND created_at >= {bounds} AND created_at < {upper}"
    ))
    .bind(from)
    .bind(to)
    .fetch_one(&mut *conn)
    .await?;
    // Tier 1: links → paid (orders carry the Stripe session id).
    let tier1: (i64, i64, i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT count(*) FILTER (WHERE a.status = 'open'), count(o.id), count(*) FILTER (WHERE a.status = 'failed'),
                count(*) FILTER (WHERE a.status = 'open' AND o.id IS NULL AND a.expires_at < now()),
                COALESCE(sum(o.total_aud), 0)::bigint
         FROM agent_checkouts a LEFT JOIN orders o ON o.stripe_session = a.stripe_session AND o.status IN {PAID}
         WHERE a.created_at >= {bounds} AND a.created_at < {upper}"
    ))
    .bind(from)
    .bind(to)
    .fetch_one(&mut *conn)
    .await?;
    let tier2: (i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT count(*), count(*) FILTER (WHERE status = 'completed'), count(*) FILTER (WHERE status = 'canceled')
         FROM acp_sessions WHERE platform_id IS NOT NULL AND created_at >= {bounds} AND created_at < {upper}"
    ))
    .bind(from)
    .bind(to)
    .fetch_one(&mut *conn)
    .await?;
    let by_platform: Vec<(Uuid, String, String, i64, i64, i64, i64)> = sqlx::query_as(&format!(
        "SELECT p.id, p.name, p.status, COALESCE(s.n, 0), COALESCE(s.done, 0), COALESCE(o.n, 0), COALESCE(o.rev, 0)::bigint
         FROM agent_platforms p
         LEFT JOIN LATERAL (SELECT count(*) AS n, count(*) FILTER (WHERE status = 'completed') AS done FROM acp_sessions
                            WHERE platform_id = p.id AND created_at >= {bounds} AND created_at < {upper}) s ON true
         LEFT JOIN LATERAL (SELECT count(*) AS n, sum(total_aud) AS rev FROM orders
                            WHERE agent_platform_id = p.id AND status IN {PAID} AND created_at >= {bounds} AND created_at < {upper}) o ON true
         ORDER BY 7 DESC, p.name LIMIT 50"
    ))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?;
    let by_agent: Vec<(String, i64, i64, i64, i64)> = sqlx::query_as(&format!(
        "SELECT a.agent_name, count(*) FILTER (WHERE a.status = 'open'), count(o.id), COALESCE(sum(o.total_aud), 0)::bigint,
                count(*) FILTER (WHERE a.status = 'failed')
         FROM agent_checkouts a LEFT JOIN orders o ON o.stripe_session = a.stripe_session AND o.status IN {PAID}
         WHERE a.created_at >= {bounds} AND a.created_at < {upper} GROUP BY 1 ORDER BY 2 DESC LIMIT 20"
    ))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?;
    let top: Vec<(Option<String>, String, i64, i64)> = sqlx::query_as(&format!(
        "SELECT pr.slug, COALESCE(pr.title, oi.title), sum(oi.qty)::bigint,
                COALESCE(sum((oi.line::numeric * o.total_aud / NULLIF(o.total, 0))), 0)::bigint
         FROM order_items oi JOIN orders o ON o.id = oi.order_id
         LEFT JOIN variants v ON v.id = oi.variant_id LEFT JOIN products pr ON pr.id = v.product_id
         WHERE o.agent_tier IS NOT NULL AND o.status IN {PAID} AND o.created_at >= {bounds} AND o.created_at < {upper}
         GROUP BY 1, 2 ORDER BY 3 DESC, 4 DESC LIMIT 10"
    ))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?;
    let problems: Vec<(String, DateTime<Utc>, i16, Option<String>, String, Option<String>, Option<i64>)> = sqlx::query_as(&format!(
        "(SELECT 'failed', f.at, f.tier, COALESCE(p.name, f.agent_name), f.code, f.ref, NULL::bigint
            FROM agent_failures f LEFT JOIN agent_platforms p ON p.id = f.platform_id
           WHERE f.at >= {bounds} AND f.at < {upper})
         UNION ALL
         (SELECT 'abandoned', a.created_at, 1::smallint, a.agent_name, 'link_expired_unpaid', a.id::text, a.total_aud
            FROM agent_checkouts a LEFT JOIN orders o ON o.stripe_session = a.stripe_session
           WHERE a.status = 'open' AND a.expires_at < now() AND o.id IS NULL AND a.created_at >= {bounds} AND a.created_at < {upper})
         UNION ALL
         (SELECT 'abandoned', s.created_at, 2::smallint, COALESCE(p.name, s.agent_name), 'session_' || s.status, s.id, NULL::bigint
            FROM acp_sessions s LEFT JOIN agent_platforms p ON p.id = s.platform_id
           WHERE s.platform_id IS NOT NULL AND s.status NOT IN ('completed', 'canceled') AND s.updated_at < now() - interval '24 hours'
             AND s.created_at >= {bounds} AND s.created_at < {upper})
         ORDER BY 2 DESC LIMIT 100"
    ))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?;
    let traffic: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT agent_name, endpoint, sum(hits)::bigint FROM agent_traffic_daily WHERE day BETWEEN $1 AND $2 GROUP BY 1, 2 ORDER BY 3 DESC LIMIT 500",
    )
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?;
    let series: Vec<(NaiveDate, i64, i64, i64, i64, i64)> = sqlx::query_as(&format!(
        "WITH days AS (SELECT generate_series($1::date, $2::date, interval '1 day')::date AS d)
         SELECT d.d, COALESCE(o.t1, 0), COALESCE(o.t2, 0), COALESCE(o.rev, 0)::bigint, COALESCE(l.n, 0), COALESCE(h.n, 0)::bigint
         FROM days d
         LEFT JOIN (SELECT (created_at AT TIME ZONE 'Australia/Sydney')::date AS d, count(*) FILTER (WHERE agent_tier = 1) AS t1,
                           count(*) FILTER (WHERE agent_tier = 2) AS t2, sum(total_aud) AS rev
                    FROM orders WHERE agent_tier IS NOT NULL AND status IN {PAID} AND created_at >= {bounds} AND created_at < {upper} GROUP BY 1) o ON o.d = d.d
         LEFT JOIN (SELECT (created_at AT TIME ZONE 'Australia/Sydney')::date AS d, count(*) AS n FROM agent_checkouts
                    WHERE created_at >= {bounds} AND created_at < {upper} GROUP BY 1) l ON l.d = d.d
         LEFT JOIN (SELECT day AS d, sum(hits) AS n FROM agent_traffic_daily WHERE day BETWEEN $1 AND $2 GROUP BY 1) h ON h.d = d.d
         ORDER BY 1"
    ))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?;

    let tier = |t: i16| by_tier.iter().find(|r| r.0 == t).map(|r| (r.1, r.2)).unwrap_or((0, 0));
    let (t1o, t1r) = tier(1);
    let (t2o, t2r) = tier(2);
    let rate = |n: i64, d: i64| if d > 0 { Some((n as f64 / d as f64 * 1000.0).round() / 10.0) } else { None };
    let mut agents: Vec<(String, i64, serde_json::Map<String, Value>)> = vec![];
    for (name, ep, hits) in traffic {
        match agents.iter_mut().find(|a| a.0 == name) {
            Some(a) => {
                a.1 += hits;
                a.2.insert(ep, json!(hits));
            }
            None => {
                let mut m = serde_json::Map::new();
                m.insert(ep, json!(hits));
                agents.push((name, hits, m));
            }
        }
    }
    agents.sort_by_key(|a| std::cmp::Reverse(a.1));
    Ok(Json(json!({
        "from": from, "to": to,
        "totals": {
            "orders": t1o + t2o, "revenue_aud": t1r + t2r,
            "share_of_orders_pct": rate(t1o + t2o, all_orders), "share_of_revenue_pct": rate(t1r + t2r, all_rev),
            "aov_aud": if t1o + t2o > 0 { Some((t1r + t2r) / (t1o + t2o)) } else { None },
            "failures": problems.iter().filter(|p| p.0 == "failed").count(),
        },
        "tiers": [
            {"tier": 1, "label": "Open Checkout", "orders": t1o, "revenue_aud": t1r,
             "links": tier1.0, "paid": tier1.1, "failed": tier1.2, "abandoned": tier1.3, "conversion_pct": rate(tier1.1, tier1.0)},
            {"tier": 2, "label": "Delegated Payment", "orders": t2o, "revenue_aud": t2r,
             "sessions": tier2.0, "completed": tier2.1, "canceled": tier2.2, "conversion_pct": rate(tier2.1, tier2.0)},
        ],
        "platforms": by_platform.iter().map(|r| json!({"id": r.0, "name": r.1, "status": r.2, "sessions": r.3, "completed": r.4,
            "orders": r.5, "revenue_aud": r.6, "conversion_pct": rate(r.4, r.3)})).collect::<Vec<_>>(),
        "agents": by_agent.iter().map(|r| json!({"agent": r.0, "links": r.1, "paid": r.2, "revenue_aud": r.3, "failed": r.4, "conversion_pct": rate(r.2, r.1)})).collect::<Vec<_>>(),
        "top_products": top.iter().map(|r| json!({"slug": r.0, "title": r.1, "units": r.2, "revenue_aud": r.3})).collect::<Vec<_>>(),
        "problems": problems.iter().map(|r| json!({"kind": r.0, "at": r.1, "tier": r.2, "who": r.3, "code": r.4, "ref": r.5, "total_aud": r.6})).collect::<Vec<_>>(),
        "traffic": agents.iter().map(|a| json!({"agent": a.0, "hits": a.1, "endpoints": a.2})).collect::<Vec<_>>(),
        "series": {
            "grain": "day",
            "labels": series.iter().map(|r| format!("{}T00:00:00", r.0)).collect::<Vec<_>>(),
            "tier1_orders": series.iter().map(|r| r.1).collect::<Vec<_>>(),
            "tier2_orders": series.iter().map(|r| r.2).collect::<Vec<_>>(),
            "revenue_aud": series.iter().map(|r| r.3).collect::<Vec<_>>(),
            "links": series.iter().map(|r| r.4).collect::<Vec<_>>(),
            "hits": series.iter().map(|r| r.5).collect::<Vec<_>>(),
        },
    })))
}

fn chrono_tz_sydney() -> chrono::FixedOffset {
    // Day boundaries for the default range only (SQL does the exact Sydney bucketing); AEDT/AEST ±1 h
    // can't move "today" by more than the hour around midnight.
    chrono::FixedOffset::east_opt(10 * 3600).expect("offset")
}

// ── feed quality ──────────────────────────────────────────────

#[derive(Deserialize)]
struct FeedQ {
    /// all | needs_work | missing_gtin | images | size_chart | specs | description | category
    filter: Option<String>,
}

async fn feed_quality(State(st): State<AppState>, a: AdminUser, Query(q): Query<FeedQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let rows: Vec<(Uuid, String, String, String, i32, i32, i32, bool, bool, bool, i32, i32, Option<i32>, i32)> = sqlx::query_as(
        "SELECT product_id, slug, title, status, images, description_len, specs, has_material, has_size_chart, needs_size_chart,
                variants, missing_gtin, google_category, score
         FROM agent_feed_quality ORDER BY score, sort, title",
    )
    .fetch_all(&st.db)
    .await?;
    let filter = q.filter.as_deref().unwrap_or("all");
    let mut items = vec![];
    let (mut gtin_missing, mut gtin_total, mut below, mut sum) = (0i64, 0i64, 0i64, 0i64);
    for r in &rows {
        let (pid, slug, title, status, images, desc, specs, material, chart, needs_chart, variants, missing, cat, score) = r.clone();
        let mut issues: Vec<Value> = vec![];
        let mut add = |key: &str, label: String, level: &str| issues.push(json!({"key": key, "label": label, "level": level}));
        if images < 3 {
            add("images", format!("{images} image{} (3+ recommended)", if images == 1 { "" } else { "s" }), "warn");
        }
        if needs_chart && !chart {
            add("size_chart", "No size chart".into(), "warn");
        }
        if specs < 3 {
            add("specs", format!("{specs} spec{} (3+ recommended)", if specs == 1 { "" } else { "s" }), "warn");
        }
        if !material {
            add("material", "No Material / Fabric spec".into(), "warn");
        }
        if desc < 150 {
            add("description", format!("Description {desc} characters (150+ recommended)"), "warn");
        }
        if cat.is_none() {
            add("category", "No Google category (set on a collection)".into(), "warn");
        }
        if missing > 0 {
            add("gtin", format!("{missing} of {variants} variants without GTIN"), "nudge");
        }
        if status == "active" {
            gtin_missing += missing as i64;
            gtin_total += variants as i64;
            sum += score as i64;
            if score < FEED_THRESHOLD {
                below += 1;
            }
        }
        let keep = match filter {
            "needs_work" => score < FEED_THRESHOLD,
            "all" => true,
            key => issues.iter().any(|i| i["key"] == key),
        };
        if keep {
            items.push(json!({"product_id": pid, "slug": slug, "title": title, "status": status, "score": score, "images": images,
                "description_len": desc, "specs": specs, "has_material": material, "has_size_chart": chart, "needs_size_chart": needs_chart,
                "variants": variants, "missing_gtin": missing, "google_category": cat, "issues": issues}));
        }
    }
    let active = rows.iter().filter(|r| r.3 == "active").count() as i64;
    Ok(Json(json!({
        "threshold": FEED_THRESHOLD,
        "summary": {
            "products": active,
            "avg_score": if active > 0 { Some(sum / active) } else { None },
            "below_threshold": below,
            "variants": gtin_total,
            "missing_gtin": gtin_missing,
            "gtin_coverage_pct": if gtin_total > 0 { Some(((gtin_total - gtin_missing) as f64 / gtin_total as f64 * 1000.0).round() / 10.0) } else { None },
        },
        "items": items,
    })))
}

// ── GTIN tools ────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GtinIn {
    gtin: String,
}

async fn validate_gtin(a: AdminUser, Json(b): Json<GtinIn>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    Ok(Json(match gtin::normalize(&b.gtin) {
        Ok(Some(g)) => json!({"valid": true, "gtin": g, "kind": gtin::kind(&g)}),
        Ok(None) => json!({"valid": true, "gtin": null, "kind": null}),
        Err(m) => json!({"valid": false, "message": m}),
    }))
}

async fn gtin_csv(State(st): State<AppState>, a: AdminUser) -> AppResult<Response> {
    a.require_admin()?;
    let rows: Vec<(String, Option<String>, String, Value, String)> = sqlx::query_as(
        "SELECT v.sku, v.gtin, p.title, v.options, p.status FROM variants v JOIN products p ON p.id = v.product_id
         ORDER BY p.sort, p.title, v.position, v.sku",
    )
    .fetch_all(&st.db)
    .await?;
    let mut out = String::from("sku,gtin,product,options,status\n");
    for (sku, g, title, opts, status) in rows {
        let label = opts.as_object().map(|o| o.values().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" / ")).unwrap_or_default();
        out.push_str(&format!("{},{},{},{},{}\n", csv_cell(&sku), csv_cell(g.as_deref().unwrap_or("")), csv_cell(&title), csv_cell(&label), csv_cell(&status)));
    }
    Ok(csv_response("southstar-gtin.csv", out))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportIn {
    csv: String,
    #[serde(default)]
    dry_run: bool,
}

/// One CSV line → fields (quotes, doubled quotes; a leading `'` added by our own export is stripped).
fn parse_line(line: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => out.push(std::mem::take(&mut cur)),
            (c, _) => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter().map(|f| f.trim().trim_start_matches('\'').to_string()).collect()
}

/// Bulk SKU → GTIN. Header row needs `sku` and `gtin` columns (any order). Empty gtin clears it.
/// All-or-nothing: any invalid row → nothing is written and every error is listed.
async fn gtin_import(State(st): State<AppState>, a: AdminUser, Json(b): Json<ImportIn>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    if b.csv.len() > 2 * 1024 * 1024 {
        return Err(AppError::bad("too_large", "CSV must be under 2 MB"));
    }
    let mut lines = b.csv.lines().enumerate().filter(|(_, l)| !l.trim().is_empty());
    let Some((_, header)) = lines.next() else {
        return Err(AppError::bad("empty_csv", "The CSV is empty"));
    };
    let head: Vec<String> = parse_line(header.trim_start_matches('\u{feff}')).iter().map(|h| h.to_ascii_lowercase()).collect();
    let (Some(si), Some(gi)) = (head.iter().position(|h| h == "sku"), head.iter().position(|h| h == "gtin")) else {
        return Err(AppError::bad("missing_columns", "The first row must include sku and gtin columns"));
    };
    let mut wanted: Vec<(usize, String, Option<String>)> = vec![];
    let mut errors: Vec<Value> = vec![];
    for (n, line) in lines {
        let f = parse_line(line);
        let sku = f.get(si).cloned().unwrap_or_default();
        if sku.is_empty() {
            errors.push(json!({"line": n + 1, "sku": null, "message": "Missing SKU"}));
            continue;
        }
        match gtin::normalize(f.get(gi).map(String::as_str).unwrap_or_default()) {
            Ok(g) => wanted.push((n + 1, sku, g)),
            Err(m) => errors.push(json!({"line": n + 1, "sku": sku, "message": m})),
        }
        if wanted.len() + errors.len() > 20_000 {
            return Err(AppError::bad("too_many_rows", "At most 20,000 rows per import"));
        }
    }
    // Duplicates inside the file.
    for (i, (line, sku, g)) in wanted.iter().enumerate() {
        if let Some(g) = g {
            if wanted[..i].iter().any(|w| w.2.as_ref() == Some(g)) {
                errors.push(json!({"line": line, "sku": sku, "message": format!("GTIN {g} appears more than once in the file")}));
            }
        }
        if wanted[..i].iter().any(|w| &w.1 == sku) {
            errors.push(json!({"line": line, "sku": sku, "message": "SKU appears more than once in the file"}));
        }
    }
    let skus: Vec<String> = wanted.iter().map(|w| w.1.clone()).collect();
    let mut tx = st.db.begin().await?;
    let current: Vec<(uuid::Uuid, String, Option<String>)> = sqlx::query_as("SELECT id, sku, gtin FROM variants WHERE sku = ANY($1) FOR UPDATE")
        .bind(&skus)
        .fetch_all(&mut *tx)
        .await?;
    let new_gtins: Vec<String> = wanted.iter().filter_map(|w| w.2.clone()).collect();
    // GTINs held by variants that aren't being re-assigned in this file.
    let held: Vec<(String, String)> = sqlx::query_as("SELECT gtin, sku FROM variants WHERE gtin = ANY($1) AND NOT (sku = ANY($2))")
        .bind(&new_gtins)
        .bind(&skus)
        .fetch_all(&mut *tx)
        .await?;
    let mut changes: Vec<(uuid::Uuid, String, Option<String>, Option<String>)> = vec![];
    let mut unchanged = 0;
    for (line, sku, g) in &wanted {
        let Some((vid, _, old)) = current.iter().find(|c| &c.1 == sku) else {
            errors.push(json!({"line": line, "sku": sku, "message": "Unknown SKU"}));
            continue;
        };
        if let Some((_, owner)) = g.as_ref().and_then(|g| held.iter().find(|h| &h.0 == g)) {
            errors.push(json!({"line": line, "sku": sku, "message": format!("GTIN is already assigned to {owner}")}));
            continue;
        }
        if old == g {
            unchanged += 1;
        } else {
            changes.push((*vid, sku.clone(), old.clone(), g.clone()));
        }
    }
    let preview: Vec<Value> = changes.iter().map(|c| json!({"sku": c.1, "from": c.2, "to": c.3})).collect();
    if !errors.is_empty() || b.dry_run {
        errors.sort_by_key(|e| e["line"].as_i64());
        return Ok(Json(json!({"ok": errors.is_empty(), "dry_run": b.dry_run, "updated": 0, "would_update": changes.len(),
            "unchanged": unchanged, "errors": errors, "changes": preview})));
    }
    // Clear first, then set, so swaps inside one file don't trip the unique index.
    let ids: Vec<uuid::Uuid> = changes.iter().map(|c| c.0).collect();
    sqlx::query("UPDATE variants SET gtin = NULL WHERE id = ANY($1)").bind(&ids).execute(&mut *tx).await?;
    let set_ids: Vec<uuid::Uuid> = changes.iter().filter(|c| c.3.is_some()).map(|c| c.0).collect();
    let set_vals: Vec<String> = changes.iter().filter_map(|c| c.3.clone()).collect();
    sqlx::query("UPDATE variants v SET gtin = x.g FROM unnest($1::uuid[], $2::text[]) AS x(id, g) WHERE v.id = x.id")
        .bind(&set_ids)
        .bind(&set_vals)
        .execute(&mut *tx)
        .await?;
    if !changes.is_empty() {
        audit::record(&mut tx, &a.ctx(), "gtin.import", "variant", None, None, Some(json!({"updated": changes.len(), "changes": preview}))).await?;
    }
    tx.commit().await?;
    st.invalidate();
    Ok(Json(json!({"ok": true, "dry_run": false, "updated": changes.len(), "unchanged": unchanged, "errors": [], "changes": preview})))
}

#[cfg(test)]
mod tests {
    #[test]
    fn csv_lines() {
        assert_eq!(super::parse_line("\"SS-TP-M-N\",\"'4006381333931\",x"), vec!["SS-TP-M-N", "4006381333931", "x"]);
        assert_eq!(super::parse_line("a,\"b, \"\"c\"\"\",d"), vec!["a", "b, \"c\"", "d"]);
        assert_eq!(super::parse_line("sku,gtin"), vec!["sku", "gtin"]);
    }
}
