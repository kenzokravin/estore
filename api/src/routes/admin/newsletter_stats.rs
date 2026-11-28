//! Subscriber / newsletter stats (FINANCE 60): `GET /subscribers/stats?from&to` (both roles).
//! Period = inclusive Sydney dates (default last 30 days). All aggregation in SQL.

use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use chrono::{NaiveDate, NaiveDateTime};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{auth::AdminUser, error::AppError, error::AppResult, state::AppState};

pub fn router() -> Router<AppState> {
    Router::new().route("/subscribers/stats", get(stats))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Q {
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

fn pct(n: i64, d: i64) -> Value {
    if d > 0 { json!(((n as f64 / d as f64) * 1000.0).round() / 10.0) } else { Value::Null }
}

async fn stats(State(st): State<AppState>, a: AdminUser, Query(q): Query<Q>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '30s'").execute(&mut *tx).await?;
    let (today,): (NaiveDate,) = sqlx::query_as("SELECT (now() AT TIME ZONE 'Australia/Sydney')::date").fetch_one(&mut *tx).await?;
    let to = q.to.unwrap_or(today);
    let from = q.from.unwrap_or(to - chrono::Duration::days(29));
    let days = (to - from).num_days() + 1;
    if !(1..=3660).contains(&days) {
        return Err(AppError::unprocessable("invalid_range", "Pick a range of 1 day to 10 years"));
    }
    // $1/$2 = inclusive Sydney dates.
    let between = |col: &str| {
        format!("{col} >= ($1::date::timestamp AT TIME ZONE 'Australia/Sydney') AND {col} < (($2::date + 1)::timestamp AT TIME ZONE 'Australia/Sydney')")
    };

    let (confirmed, pending, unsub_total, bounced_total): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE status = 'confirmed'), count(*) FILTER (WHERE status = 'pending'),
                count(*) FILTER (WHERE status = 'unsubscribed'), count(*) FILTER (WHERE status = 'bounced') FROM subscribers",
    )
    .fetch_one(&mut *tx)
    .await?;

    let (new_confirmed, unsubscribed, signups): (i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT (SELECT count(*) FROM subscribers WHERE confirmed_at IS NOT NULL AND {}),
                (SELECT count(*) FROM subscribers WHERE status IN ('unsubscribed', 'bounced') AND unsubscribed_at IS NOT NULL AND {}),
                (SELECT count(*) FROM subscribers WHERE {})",
        between("confirmed_at"),
        between("unsubscribed_at"),
        between("created_at")
    ))
    .bind(from)
    .bind(to)
    .fetch_one(&mut *tx)
    .await?;

    let (sent, delivered, opened, opened_human, clicked, unsubs, bounced, complained): (i64, i64, i64, i64, i64, i64, i64, i64) =
        sqlx::query_as(&format!(
            "SELECT count(*), count(*) FILTER (WHERE bounced_at IS NULL), count(opened_at),
                    count(opened_at) FILTER (WHERE open_proxy IS NOT TRUE), count(clicked_at), count(unsubscribed_at),
                    count(bounced_at), count(complained_at)
             FROM campaign_sends WHERE {}",
            between("sent_at")
        ))
        .bind(from)
        .bind(to)
        .fetch_one(&mut *tx)
        .await?;

    let (nl_orders, nl_revenue): (i64, i64) = sqlx::query_as(&format!(
        "SELECT count(*), COALESCE(sum(total_aud), 0)::bigint FROM orders
         WHERE channel = 'newsletter' AND status IN ('paid','invoiced','shipped','delivered','partially_refunded') AND {}",
        between("created_at")
    ))
    .bind(from)
    .bind(to)
    .fetch_one(&mut *tx)
    .await?;

    // Welcome code: of people who confirmed in the period (and got a code), how many have used it.
    let (welcome_n, welcome_used): (i64, i64) = sqlx::query_as(&format!(
        "SELECT count(*), count(*) FILTER (WHERE EXISTS (
                    SELECT 1 FROM discount_redemptions dr JOIN discount_codes dc ON dc.id = dr.discount_id
                    WHERE dc.source = 'welcome' AND lower(dr.email) = lower(sb.email)))
         FROM subscribers sb WHERE sb.confirmed_at IS NOT NULL AND {}",
        between("sb.confirmed_at")
    ))
    .bind(from)
    .bind(to)
    .fetch_one(&mut *tx)
    .await?;

    let grain = if days <= 92 { "day" } else { "week" };
    let growth: Vec<(NaiveDateTime, i64, i64)> = sqlx::query_as(&format!(
        "WITH b AS (SELECT generate_series(date_trunc('{grain}', $1::date::timestamp), date_trunc('{grain}', $2::date::timestamp), interval '1 {grain}') AS t),
              n AS (SELECT date_trunc('{grain}', confirmed_at AT TIME ZONE 'Australia/Sydney') AS t, count(*) AS c FROM subscribers
                    WHERE confirmed_at IS NOT NULL AND {c} GROUP BY 1),
              u AS (SELECT date_trunc('{grain}', unsubscribed_at AT TIME ZONE 'Australia/Sydney') AS t, count(*) AS c FROM subscribers
                    WHERE status IN ('unsubscribed', 'bounced') AND unsubscribed_at IS NOT NULL AND {u} GROUP BY 1)
         SELECT b.t, COALESCE(n.c, 0)::bigint, COALESCE(u.c, 0)::bigint FROM b LEFT JOIN n ON n.t = b.t LEFT JOIN u ON u.t = b.t ORDER BY b.t",
        c = between("confirmed_at"),
        u = between("unsubscribed_at"),
    ))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;

    let sources: Vec<(String, i64, i64)> = sqlx::query_as(&format!(
        "SELECT COALESCE(NULLIF(lower(source), ''), 'unknown'), count(*), count(*) FILTER (WHERE status = 'confirmed')
         FROM subscribers WHERE {} GROUP BY 1 ORDER BY 2 DESC LIMIT 12",
        between("created_at")
    ))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "from": from, "to": to, "grain": grain,
        "subscribers": { "confirmed": confirmed, "pending": pending, "unsubscribed": unsub_total, "bounced": bounced_total },
        "period": { "new": new_confirmed, "unsubscribed": unsubscribed, "net_growth": new_confirmed - unsubscribed, "signups": signups },
        "sends": { "sent": sent, "delivered": delivered, "opened": opened, "opened_human": opened_human, "unique_clicks": clicked,
                   "unsubscribes": unsubs, "bounces": bounced, "complaints": complained },
        "rates": {
            "unsubscribe_pct": pct(unsubs, delivered), "ctr_pct": pct(clicked, delivered), "ctor_pct": pct(clicked, opened),
            "open_pct": pct(opened, delivered), "open_human_pct": pct(opened_human, delivered),
            "bounce_pct": pct(bounced, sent), "complaint_pct": pct(complained, delivered),
        },
        "revenue": { "newsletter_aud": nl_revenue, "orders": nl_orders },
        "welcome": { "signups": welcome_n, "redeemed": welcome_used, "rate_pct": pct(welcome_used, welcome_n) },
        "growth": growth.iter().map(|g| json!({"t": g.0.format("%Y-%m-%dT%H:%M:%S").to_string(), "new": g.1, "unsubscribed": g.2})).collect::<Vec<_>>(),
        "sources": sources.iter().map(|s| json!({"source": s.0, "signups": s.1, "confirmed": s.2})).collect::<Vec<_>>(),
    })))
}
