//! Admin: subscribers, campaigns (compose/test/send), analytics, settings, contact inbox.

use axum::{
    extract::{Path, Query, State},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Duration, Utc};
use serde::{de::IgnoredAny, Deserialize};
use serde_json::{json, Map, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{csv_cell, csv_response, ok, PageQ};
use crate::{
    attribution,
    audit::{self, AuditCtx},
    auth::AdminUser,
    email::{self, Email},
    error::{AppError, AppResult},
    money::{self, Money},
    orders::html_escape,
    settings,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/subscribers", get(list_subscribers))
        .route("/subscribers.csv", get(subscribers_csv))
        .route("/subscribers/{id}", axum::routing::delete(unsubscribe))
        .route("/campaigns", get(list_campaigns).post(create_campaign))
        .route("/campaigns/{id}", get(get_campaign).put(update_campaign).delete(delete_campaign))
        .route("/campaigns/{id}/preview", get(preview_campaign))
        .route("/campaigns/{id}/test", post(test_campaign))
        .route("/campaigns/{id}/send", post(send_campaign))
        .route("/analytics", get(analytics))
        .route("/analytics.csv", get(analytics_csv))
        .route("/settings", get(get_settings).put(put_settings))
        .route("/messages", get(list_messages))
        .route("/messages/{id}/handled", post(message_handled))
}

// ── subscribers ────────────────────────────────────────────────

async fn list_subscribers(State(st): State<AppState>, a: AdminUser, Query(q): Query<PageQ>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let rows: Vec<(Value, i64)> = sqlx::query_as(
        "SELECT jsonb_build_object('id', id, 'email', email, 'status', status, 'source', source, 'confirmed_at', confirmed_at, 'created_at', created_at),
                count(*) OVER ()
         FROM subscribers WHERE ($1::text IS NULL OR email ILIKE $1) AND ($2::text IS NULL OR status = $2)
         ORDER BY created_at DESC LIMIT $3 OFFSET $4",
    )
    .bind(q.like())
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .bind(q.limit())
    .bind(q.offset())
    .fetch_all(&st.db)
    .await?;
    let counts: Vec<(String, i64)> = sqlx::query_as("SELECT status, count(*) FROM subscribers GROUP BY status").fetch_all(&st.db).await?;
    Ok(Json(json!({
        "total": rows.first().map(|r| r.1).unwrap_or(0),
        "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>(),
        "counts": counts.into_iter().map(|(k, v)| (k, json!(v))).collect::<Map<_, _>>(),
    })))
}

async fn subscribers_csv(State(st): State<AppState>, a: AdminUser) -> AppResult<Response> {
    a.require_admin()?;
    let rows: Vec<(String, String, Option<String>, DateTime<Utc>)> =
        sqlx::query_as("SELECT email, status, source, created_at FROM subscribers ORDER BY created_at").fetch_all(&st.db).await?;
    let mut out = String::from("email,status,source,created_at\n");
    for r in rows {
        let cells = [r.0, r.1, r.2.unwrap_or_default(), r.3.to_rfc3339()];
        out.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    Ok(csv_response("subscribers.csv", out))
}

async fn unsubscribe(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    let row: Option<(String, String)> = sqlx::query_as(
        "UPDATE subscribers s SET status = 'unsubscribed', unsubscribed_at = now()
         FROM (SELECT id, status FROM subscribers WHERE id = $1) old WHERE s.id = old.id RETURNING s.email, old.status",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let (email, prev) = row.ok_or(AppError::NotFound)?;
    audit::record(&mut tx, &a.ctx(), "subscriber.unsubscribe", "subscriber", Some(id.to_string()),
        Some(json!({"email": email, "status": prev})), Some(json!({"status": "unsubscribed"}))).await?;
    tx.commit().await?;
    Ok(ok())
}

// ── campaigns ──────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CampaignIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "status")]
    _status: Option<IgnoredAny>,
    #[serde(default, rename = "sent_at")]
    _sent_at: Option<IgnoredAny>,
    #[serde(default, rename = "created_at")]
    _created_at: Option<IgnoredAny>,

    subject: String,
    preheader: Option<String>,
    #[serde(default)]
    blocks: Value,
    #[serde(default = "seg_all")]
    segment: String,
    #[serde(alias = "send_at")]
    scheduled_at: Option<DateTime<Utc>>,
}

fn seg_all() -> String {
    "all".into()
}

fn utm(url: &str, campaign: &str, site: &str) -> String {
    if !(url.starts_with('/') || url.starts_with(site)) {
        return url.to_string();
    }
    let full = if url.starts_with('/') { format!("{site}{url}") } else { url.to_string() };
    let sep = if full.contains('?') { '&' } else { '?' };
    format!("{full}{sep}utm_source=southstar&utm_medium=email&utm_campaign={campaign}")
}

fn or(a: &str, b: &str) -> String {
    if a.is_empty() { b.to_string() } else { a.to_string() }
}

/// Render composer blocks → email-safe HTML (tables, inline styles).
async fn render_blocks(st: &AppState, blocks: &Value, campaign: &str) -> AppResult<String> {
    let site = st.cfg.site_url.as_str();
    let mut out = String::new();
    for b in blocks.as_array().map(Vec::as_slice).unwrap_or_default() {
        let s = |k: &str| b[k].as_str().unwrap_or_default().to_string();
        match b["type"].as_str().unwrap_or_default() {
            "heading" => out.push_str(&format!(
                "<h2 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;letter-spacing:-.01em;font-size:26px;margin:24px 0 8px\">{}</h2>",
                html_escape(&s("text"))
            )),
            "text" => out.push_str(&format!("<p style=\"margin:0 0 16px\">{}</p>", html_escape(&s("text")).replace('\n', "<br>"))),
            "image" => {
                let img = format!(
                    "<img src=\"{}\" alt=\"{}\" width=\"560\" style=\"display:block;width:100%;height:auto;margin:16px 0\">",
                    html_escape(&s("url")), html_escape(&s("alt"))
                );
                if b["href"].as_str().is_some_and(|h| !h.is_empty()) {
                    out.push_str(&format!("<a href=\"{}\">{img}</a>", html_escape(&utm(&s("href"), campaign, site))));
                } else {
                    out.push_str(&img);
                }
            }
            "button" => out.push_str(&format!(
                "<p style=\"margin:24px 0\"><a href=\"{}\" style=\"display:inline-block;background:#0a0a0a;color:#fff;padding:14px 22px;text-decoration:none;font-family:'Inter Tight',Arial;text-transform:uppercase;letter-spacing:.08em;font-size:13px\">{}</a></p>",
                html_escape(&utm(&or(&s("href"), &s("url")), campaign, site)), html_escape(&or(&s("label"), &s("text")))
            )),
            "divider" => out.push_str("<hr style=\"border:0;border-top:1px solid #F4F4F2;margin:24px 0\">"),
            "product" => {
                let row: Option<(String, String, Option<String>, Option<i64>)> = sqlx::query_as(
                    "SELECT p.slug, p.title, (SELECT url FROM product_images WHERE product_id = p.id ORDER BY position LIMIT 1),
                            (SELECT min(price) FROM variants WHERE product_id = p.id)
                     FROM products p WHERE p.slug = $1",
                )
                .bind(s("slug"))
                .fetch_optional(&st.db)
                .await?;
                if let Some((slug, title, img, price)) = row {
                    let href = html_escape(&utm(&format!("/products/{slug}"), campaign, site));
                    let img = img.map(|u| {
                        let u = if u.starts_with('/') { format!("{site}{u}") } else { u };
                        format!("<img src=\"{}\" alt=\"{}\" width=\"560\" style=\"display:block;width:100%;height:auto\">", html_escape(&u), html_escape(&title))
                    }).unwrap_or_default();
                    out.push_str(&format!(
                        "<a href=\"{href}\" style=\"color:#0a0a0a;text-decoration:none;display:block;margin:16px 0\">{img}
                         <p style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;margin:8px 0 0\">{}</p>
                         <p style=\"font-family:'JetBrains Mono',monospace;color:#8a8a86;margin:0\">{}</p></a>",
                        html_escape(&title),
                        price.map(|p| money::format(p, "AUD")).unwrap_or_default()
                    ));
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

async fn snap(conn: &mut PgConnection, id: Uuid) -> AppResult<Value> {
    let (v,): (Value,) = sqlx::query_as("SELECT to_jsonb(c) - 'body_html' - 'scheduled_at' || jsonb_build_object('send_at', c.scheduled_at) FROM campaigns c WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(v)
}

async fn list_campaigns(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(c) - 'body_html' - 'blocks' - 'links' || jsonb_build_object(
            'sends', COALESCE(x.sent, 0), 'delivered', COALESCE(x.delivered, 0),
            'opened', COALESCE(x.opened, 0), 'opened_human', COALESCE(x.opened_human, 0), 'unique_clicks', COALESCE(x.clicked, 0),
            'unsubscribes', COALESCE(x.unsubs, 0), 'bounces', COALESCE(x.bounced, 0), 'revenue_aud', COALESCE(r.revenue, 0), 'orders', COALESCE(r.orders, 0),
            'opens', CASE WHEN COALESCE(x.delivered, 0) = 0 THEN NULL ELSE x.opened::float / x.delivered END,
            'clicks', CASE WHEN COALESCE(x.delivered, 0) = 0 THEN NULL ELSE x.clicked::float / x.delivered END,
            'send_at', c.scheduled_at)
         FROM campaigns c
         LEFT JOIN LATERAL (SELECT count(*) AS sent, count(*) FILTER (WHERE bounced_at IS NULL) AS delivered,
                                   count(opened_at) AS opened, count(opened_at) FILTER (WHERE open_proxy IS NOT TRUE) AS opened_human,
                                   count(clicked_at) AS clicked, count(unsubscribed_at) AS unsubs, count(bounced_at) AS bounced
                            FROM campaign_sends s WHERE s.campaign_id = c.id) x ON true
         -- Revenue: orders by a recipient within 7 days of their first human click on this campaign.
         LEFT JOIN LATERAL (SELECT count(DISTINCT o.id) AS orders, COALESCE(sum(o.total_aud), 0)::bigint AS revenue
                            FROM campaign_sends s JOIN subscribers sb ON sb.id = s.subscriber_id
                            JOIN orders o ON lower(o.email) = lower(sb.email) AND o.created_at >= s.clicked_at
                             AND o.created_at < s.clicked_at + interval '7 days'
                             AND o.status IN ('paid','invoiced','shipped','delivered','partially_refunded')
                            WHERE s.campaign_id = c.id AND s.clicked_at IS NOT NULL) r ON true
         ORDER BY c.created_at DESC",
    )
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn get_campaign(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut c = st.db.acquire().await?;
    Ok(Json(snap(&mut c, id).await?))
}

fn campaign_slug(subject: &str) -> String {
    super::catalog::slugify(subject).chars().take(40).collect()
}

async fn upsert_campaign(st: &AppState, a: &AdminUser, id: Option<Uuid>, c: CampaignIn) -> AppResult<Value> {
    a.require_admin()?;
    let seg_ok = ["all", "customers", "operators", "affiliates"].contains(&c.segment.as_str())
        || c.segment.strip_prefix("rfm:").is_some_and(|s| super::SEGMENTS.contains(&s));
    if c.subject.trim().is_empty() || !seg_ok {
        return Err(AppError::bad("invalid_campaign", "Subject and a valid segment are required"));
    }
    let blocks = if c.blocks.is_array() { c.blocks } else { json!([]) };
    let body_html = render_blocks(st, &blocks, &campaign_slug(&c.subject)).await?;
    let status = if c.scheduled_at.is_some() { "scheduled" } else { "draft" };
    let mut tx = st.db.begin().await?;
    let before = match id {
        Some(id) => {
            let b = snap(&mut tx, id).await?;
            if b["status"] == "sending" || b["status"] == "sent" {
                return Err(AppError::unprocessable("already_sent", "Sent campaigns can't be edited"));
            }
            Some(b)
        }
        None => None,
    };
    let (cid,): (Uuid,) = sqlx::query_as(
        "INSERT INTO campaigns (id, subject, preheader, blocks, body_html, segment, status, scheduled_at)
         VALUES (COALESCE($1, gen_random_uuid()), $2,$3,$4,$5,$6,$7,$8)
         ON CONFLICT (id) DO UPDATE SET subject = EXCLUDED.subject, preheader = EXCLUDED.preheader, blocks = EXCLUDED.blocks,
           body_html = EXCLUDED.body_html, segment = EXCLUDED.segment, status = EXCLUDED.status, scheduled_at = EXCLUDED.scheduled_at
         RETURNING id",
    )
    .bind(id)
    .bind(c.subject.trim())
    .bind(&c.preheader)
    .bind(&blocks)
    .bind(&body_html)
    .bind(&c.segment)
    .bind(status)
    .bind(c.scheduled_at)
    .fetch_one(&mut *tx)
    .await?;
    let after = snap(&mut tx, cid).await?;
    let action = if before.is_some() { "campaign.update" } else { "campaign.create" };
    audit::record(&mut tx, &a.ctx(), action, "campaign", Some(cid.to_string()), before, Some(after.clone())).await?;
    tx.commit().await?;
    Ok(after)
}

async fn create_campaign(State(st): State<AppState>, a: AdminUser, Json(c): Json<CampaignIn>) -> AppResult<Json<Value>> {
    Ok(Json(upsert_campaign(&st, &a, None, c).await?))
}

async fn update_campaign(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(c): Json<CampaignIn>) -> AppResult<Json<Value>> {
    Ok(Json(upsert_campaign(&st, &a, Some(id), c).await?))
}

async fn delete_campaign(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    let before = snap(&mut tx, id).await?;
    if before["status"] == "sending" || before["status"] == "sent" {
        return Err(AppError::unprocessable("already_sent", "Sent campaigns are kept for the record"));
    }
    sqlx::query("DELETE FROM campaigns WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "campaign.delete", "campaign", Some(id.to_string()), Some(before), None).await?;
    tx.commit().await?;
    Ok(ok())
}

async fn campaign_html(st: &AppState, id: Uuid) -> AppResult<(String, Option<String>, String, String)> {
    let row: (String, Option<String>, String, String) =
        sqlx::query_as("SELECT subject, preheader, body_html, segment FROM campaigns WHERE id = $1")
            .bind(id)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
    Ok(row)
}

fn wrap(st: &AppState, subject: &str, pre: Option<&str>, body: &str, unsub: &str) -> String {
    let pre = pre.map(|p| format!("<div style=\"display:none;max-height:0;overflow:hidden\">{}</div>", html_escape(p))).unwrap_or_default();
    email::layout(
        subject,
        &format!("{pre}{body}"),
        &format!(" · <a href=\"{unsub}\" style=\"color:#8a8a86\">Unsubscribe</a> · <a href=\"{}\" style=\"color:#8a8a86\">southstar.com.au</a>", st.cfg.site_url),
    )
}

async fn preview_campaign(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<axum::response::Html<String>> {
    a.require_admin()?;
    let (subject, pre, body, _) = campaign_html(&st, id).await?;
    Ok(axum::response::Html(wrap(&st, &subject, pre.as_deref(), &body, "#")))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TestBody {
    #[serde(alias = "email")]
    to: Option<String>,
}

async fn test_campaign(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<TestBody>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let (subject, pre, body, _) = campaign_html(&st, id).await?;
    let to = b.to.unwrap_or_else(|| a.email.clone());
    let html = wrap(&st, &subject, pre.as_deref(), &body, "#");
    st.mailer
        .send(Email { to: &to, subject: &format!("[TEST] {subject}"), html: &html, text: &subject, unsubscribe: None })
        .await
        .map_err(AppError::Other)?;
    let mut tx = st.db.begin().await?;
    audit::record(&mut tx, &a.ctx(), "campaign.test", "campaign", Some(id.to_string()), None, Some(json!({"to": to}))).await?;
    tx.commit().await?;
    Ok(ok())
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SendBody {
    send_at: Option<DateTime<Utc>>,
}

async fn send_campaign(
    State(st): State<AppState>,
    a: AdminUser,
    Path(id): Path<Uuid>,
    body: Option<Json<SendBody>>,
) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let send_at = body.and_then(|b| b.0.send_at).filter(|t| *t > Utc::now());
    let mut tx = st.db.begin().await?;
    if let Some(at) = send_at {
        let r = sqlx::query("UPDATE campaigns SET status = 'scheduled', scheduled_at = $2 WHERE id = $1 AND status IN ('draft','scheduled')")
            .bind(id)
            .bind(at)
            .execute(&mut *tx)
            .await?;
        if r.rows_affected() == 0 {
            return Err(AppError::unprocessable("already_sent", "This campaign has already been sent"));
        }
        audit::record(&mut tx, &a.ctx(), "campaign.schedule", "campaign", Some(id.to_string()), None, Some(json!({"send_at": at}))).await?;
        tx.commit().await?;
        return Ok(Json(json!({ "ok": true, "status": "scheduled" })));
    }
    let r = sqlx::query("UPDATE campaigns SET status = 'sending' WHERE id = $1 AND status IN ('draft','scheduled')")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if r.rows_affected() == 0 {
        return Err(AppError::unprocessable("already_sent", "This campaign has already been sent"));
    }
    audit::record(&mut tx, &a.ctx(), "campaign.send", "campaign", Some(id.to_string()), None, None).await?;
    tx.commit().await?;
    let st2 = st.clone();
    tokio::spawn(async move {
        if let Err(e) = deliver(&st2, id).await {
            tracing::error!(error = %e, %id, "campaign delivery failed");
        }
    });
    Ok(Json(json!({ "ok": true, "status": "sending" })))
}

/// Background delivery; also used by the scheduler for `scheduled` campaigns.
pub async fn deliver(st: &AppState, id: Uuid) -> AppResult<()> {
    let (subject, pre, body, segment) = campaign_html(st, id).await?;
    let rfm_seg = segment.strip_prefix("rfm:").map(str::to_string);
    let filter = match segment.as_str() {
        "customers" => "AND email IN (SELECT lower(email) FROM orders)".to_string(),
        "operators" => "AND email IN (SELECT lower(email) FROM customers WHERE org_id IS NOT NULL)".to_string(),
        "affiliates" => "AND email IN (SELECT lower(email) FROM affiliates WHERE status = 'approved')".to_string(),
        _ if rfm_seg.is_some() => format!(
            "AND email IN (WITH {} SELECT cu.email FROM rfm JOIN customers cu ON cu.id = rfm.customer_id WHERE rfm.segment = $2)",
            super::RFM_CTE
        ),
        _ => String::new(),
    };
    let subs: Vec<(Uuid, String, String)> = sqlx::query_as(&format!(
        "SELECT id, email, token FROM subscribers WHERE status = 'confirmed' {filter}
         AND id NOT IN (SELECT subscriber_id FROM campaign_sends WHERE campaign_id = $1)
         AND ($2::text IS NULL OR $2::text IS NOT NULL)"
    ))
    .bind(id)
    .bind(rfm_seg)
    .fetch_all(&st.db)
    .await?;
    let n = subs.len();
    // FINANCE 60: freeze the campaign's links (clicks may only redirect to these), then send each
    // recipient a body with signed per-send click/open URLs and an attributed unsubscribe link.
    let links = crate::routes::email_track::extract_links(&body);
    sqlx::query("UPDATE campaigns SET links = $2 WHERE id = $1").bind(id).bind(&links).execute(&st.db).await?;
    for (sid, to, token) in subs {
        let send: Option<(Uuid,)> = sqlx::query_as(
            "INSERT INTO campaign_sends (campaign_id, subscriber_id) VALUES ($1,$2) ON CONFLICT DO NOTHING RETURNING id",
        )
        .bind(id)
        .bind(sid)
        .fetch_optional(&st.db)
        .await?;
        let Some((send_id,)) = send else { continue };
        let tk = crate::routes::email_track::sign(&st.cfg.secret, send_id);
        let unsub = format!("{}/api/unsubscribe?token={token}&s={tk}", st.cfg.site_url);
        let tracked = crate::routes::email_track::rewrite(&body, &links, &st.cfg.site_url, &tk);
        let html = wrap(st, &subject, pre.as_deref(), &tracked, &unsub);
        if let Err(e) = st.mailer.send(Email { to: &to, subject: &subject, html: &html, text: &subject, unsubscribe: Some(&unsub) }).await {
            tracing::warn!(error = %e, to, "campaign send failed");
            sqlx::query("DELETE FROM campaign_sends WHERE id = $1").bind(send_id).execute(&st.db).await?;
        }
        // SES default send rate is 14/s; stay under it.
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    }
    let mut tx = st.db.begin().await?;
    sqlx::query("UPDATE campaigns SET status = 'sent', sent_at = now() WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &AuditCtx::system(), "campaign.sent", "campaign", Some(id.to_string()), None, Some(json!({"recipients": n}))).await?;
    tx.commit().await?;
    Ok(())
}

// ── analytics ──────────────────────────────────────────────────

#[derive(Deserialize)]
struct RangeQ {
    from: Option<String>,
    to: Option<String>,
}

/// `2026-11-01` or RFC 3339. Date-only `to` is inclusive (end of that day).
fn parse_when(s: &str, end: bool) -> Option<DateTime<Utc>> {
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d.with_timezone(&Utc));
    }
    let d = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
    let d = if end { d.succ_opt()? } else { d };
    Some(d.and_hms_opt(0, 0, 0)?.and_utc())
}

impl RangeQ {
    fn bounds(&self) -> (DateTime<Utc>, DateTime<Utc>) {
        let to = self.to.as_deref().and_then(|s| parse_when(s, true)).unwrap_or_else(Utc::now);
        let from = self.from.as_deref().and_then(|s| parse_when(s, false)).unwrap_or(to - Duration::days(30));
        (from, to)
    }
}

const PAID: &str = "status NOT IN ('pending','cancelled','refunded')";

async fn channel_rows(
    conn: &mut sqlx::PgConnection,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> AppResult<Vec<(String, Option<String>, i64, i64, i64)>> {
    Ok(sqlx::query_as(&format!(
        "WITH v AS (SELECT channel, source, count(*) AS visits FROM visits WHERE created_at >= $1 AND created_at < $2 GROUP BY 1,2),
              o AS (SELECT channel, source, count(*) AS orders, COALESCE(sum(total_aud),0)::bigint AS revenue
                    FROM orders WHERE created_at >= $1 AND created_at < $2 AND {PAID} GROUP BY 1,2)
         SELECT COALESCE(v.channel, o.channel), COALESCE(v.source, o.source), COALESCE(v.visits,0), COALESCE(o.orders,0), COALESCE(o.revenue,0)
         FROM v FULL OUTER JOIN o ON o.channel = v.channel AND o.source IS NOT DISTINCT FROM v.source
         ORDER BY 5 DESC, 3 DESC"
    ))
    .bind(from)
    .bind(to)
    .fetch_all(conn)
    .await?)
}

/// Reporting transaction with a longer statement timeout (DB rule 7).
async fn report_tx(st: &AppState) -> AppResult<sqlx::Transaction<'static, sqlx::Postgres>> {
    let mut tx = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '30s'").execute(&mut *tx).await?;
    Ok(tx)
}

async fn analytics(State(st): State<AppState>, a: AdminUser, Query(q): Query<RangeQ>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let (from, to) = q.bounds();
    let mut tx = report_tx(&st).await?;
    let rows = channel_rows(&mut tx, from, to).await?;
    let aff: Vec<(String, String, i64, i64, i64, i64)> = sqlx::query_as(&format!(
        "SELECT f.code, f.name, f.clicks,
                count(o.id), COALESCE(sum(o.total_aud),0)::bigint, COALESCE(sum(c.amount),0)::bigint
         FROM affiliates f
         LEFT JOIN orders o ON o.affiliate_id = f.id AND o.created_at >= $1 AND o.created_at < $2 AND o.{PAID}
         LEFT JOIN affiliate_commissions c ON c.order_id = o.id AND c.status <> 'reversed'
         WHERE f.status = 'approved' GROUP BY f.id ORDER BY 5 DESC"
    ))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    let daily: Vec<(chrono::NaiveDate, i64, i64)> = sqlx::query_as(&format!(
        "SELECT d::date, COALESCE(count(o.id),0), COALESCE(sum(o.total_aud),0)::bigint
         FROM generate_series($1::date, $2::date, '1 day') d
         LEFT JOIN orders o ON o.created_at::date = d::date AND o.{PAID}
         GROUP BY 1 ORDER BY 1"
    ))
    .bind(from)
    .bind(to)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let visits: i64 = rows.iter().map(|r| r.2).sum();
    let orders: i64 = rows.iter().map(|r| r.3).sum();
    let revenue: i64 = rows.iter().map(|r| r.4).sum();
    let aud = |v: i64| Money::new(v, money::BASE);
    Ok(Json(json!({
        "from": from, "to": to,
        "totals": { "visits": visits, "orders": orders, "revenue": aud(revenue),
                    "conversion": if visits > 0 { orders as f64 / visits as f64 } else { 0.0 },
                    "aov": aud(if orders > 0 { revenue / orders } else { 0 }) },
        "by_channel": rows.iter().map(|r| json!({
            "channel": attribution::label(&r.0), "channel_key": r.0, "source": r.1.clone().unwrap_or_else(|| "(direct)".into()), "visits": r.2, "orders": r.3, "revenue": aud(r.4),
            "conversion": if r.2 > 0 { r.3 as f64 / r.2 as f64 } else { 0.0 }
        })).collect::<Vec<_>>(),
        "affiliates": aff.iter().map(|r| json!({
            "code": r.0, "name": r.1, "clicks": r.2, "orders": r.3, "revenue": aud(r.4), "commission": aud(r.5)
        })).collect::<Vec<_>>(),
        "daily": daily.iter().map(|d| json!({"date": d.0, "orders": d.1, "revenue": aud(d.2)})).collect::<Vec<_>>(),
    })))
}

async fn analytics_csv(State(st): State<AppState>, a: AdminUser, Query(q): Query<RangeQ>) -> AppResult<Response> {
    a.require_admin()?;
    let (from, to) = q.bounds();
    let mut tx = report_tx(&st).await?;
    let rows = channel_rows(&mut tx, from, to).await?;
    tx.commit().await?;
    let mut out = String::from("channel,source,visits,orders,revenue_aud\n");
    for r in rows {
        let cells = [attribution::label(&r.0).to_string(), r.1.unwrap_or_default(), r.2.to_string(), r.3.to_string(), format!("{:.2}", r.4 as f64 / 100.0)];
        out.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    Ok(csv_response("channels.csv", out))
}

// ── settings ───────────────────────────────────────────────────

/// Stored settings plus the admin UI's flattened fields.
async fn settings_out(st: &AppState) -> AppResult<Value> {
    let mut v = settings::all(&st.db).await?;
    let ship = settings::shipping(&st.db).await?;
    v["shipping"] = json!({
        "standard": ship.standard, "express": ship.express, "free_threshold": ship.free_threshold, "operator_flat": ship.operator_flat,
        "standard_aud": ship.standard, "express_aud": ship.express, "free_threshold_aud": ship.free_threshold, "operator_aud": ship.operator_flat,
    });
    let code = v["welcome_code"].as_str().unwrap_or("WELCOME10").to_string();
    let pct: Option<(i64,)> = sqlx::query_as("SELECT value FROM discount_codes WHERE code = $1").bind(&code).fetch_optional(&st.db).await?;
    v["welcome_discount_percent"] = json!(pct.map(|p| p.0).unwrap_or(10));
    let fin = serde_json::to_value(settings::finance(&st.db).await?).unwrap_or_default();
    for k in settings::FINANCE_KEYS {
        v[k] = fin[k].clone();
    }
    let ses = settings::sessions(&st.db).await?;
    v["pause"] = json!(settings::pause(&st.db).await?);
    v["admin_session_days"] = json!(ses.admin_session_days);
    v["admin_idle_minutes"] = json!(ses.admin_idle_minutes);
    v["affiliate_default_discount"] = v["affiliate_defaults"]["buyer_discount_pct"].clone();
    v["affiliate_default_commission"] = v["affiliate_defaults"]["commission_pct"].clone();
    Ok(v)
}

async fn get_settings(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_super()?;
    Ok(Json(settings_out(&st).await?))
}

async fn put_settings(State(st): State<AppState>, a: AdminUser, Json(mut body): Json<Map<String, Value>>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    let allowed = ["socials", "abn", "shipping", "store", "affiliate_defaults", "welcome_code", "finance", "sessions", "pause"];
    // S21 session policy: flattened UI fields or the stored object.
    let sd = body.remove("admin_session_days");
    let si = body.remove("admin_idle_minutes");
    if sd.is_some() || si.is_some() || body.contains_key("sessions") {
        let mut cur = serde_json::to_value(settings::sessions(&st.db).await?).unwrap_or_default();
        if let Some(Value::Object(o)) = body.get("sessions") {
            for (k, v) in o {
                cur[k] = v.clone();
            }
        }
        if let Some(v) = sd {
            cur["admin_session_days"] = v;
        }
        if let Some(v) = si {
            cur["admin_idle_minutes"] = if v.as_i64() == Some(0) { Value::Null } else { v };
        }
        let parsed: settings::Sessions = serde_json::from_value(cur)
            .ok()
            .filter(settings::Sessions::valid)
            .ok_or_else(|| AppError::bad("invalid_sessions", "Session length is 1–90 days; idle timeout 5–1440 minutes or off"))?;
        body.insert("sessions".into(), json!(parsed));
    }
    if let Some(p) = body.get("pause").cloned() {
        let parsed: settings::Pause = serde_json::from_value(p)
            .ok()
            .filter(settings::Pause::valid)
            .ok_or_else(|| AppError::bad("invalid_pause", "Pause needs a headline (up to 80 characters) and a message up to 600"))?;
        body.insert("pause".into(), json!(parsed));
    }
    // Footer links: https on the platform's own host only (no javascript:/data: hrefs). The "#"
    // placeholder (default until real accounts exist) and blanks are kept as "#".
    if let Some(Value::Object(s)) = body.get("socials").cloned() {
        let (placeholders, real): (Map<String, Value>, Map<String, Value>) =
            s.into_iter().partition(|(_, v)| v.as_str().is_some_and(|t| t.trim().is_empty() || t.trim() == "#") || v.is_null());
        let mut out = crate::socials::normalize(&Value::Object(real))?;
        for (k, _) in placeholders {
            out[k] = json!("#");
        }
        body.insert("socials".into(), out);
    }
    // Admin UI's flattened fields → stored shapes.
    if let Some(sh) = body.get("shipping").cloned() {
        let pick = |a: &str, b: &str| sh.get(a).or_else(|| sh.get(b)).and_then(Value::as_i64);
        let cur = settings::shipping(&st.db).await?;
        body.insert("shipping".into(), json!({
            "standard": pick("standard_aud", "standard").unwrap_or(cur.standard),
            "express": pick("express_aud", "express").unwrap_or(cur.express),
            "free_threshold": pick("free_threshold_aud", "free_threshold").unwrap_or(cur.free_threshold),
            "operator_flat": pick("operator_aud", "operator_flat").unwrap_or(cur.operator_flat),
        }));
    }
    let aff_d = body.remove("affiliate_default_discount").and_then(|v| v.as_i64());
    let aff_c = body.remove("affiliate_default_commission").and_then(|v| v.as_i64());
    if aff_d.is_some() || aff_c.is_some() {
        let mut cur = settings::get(&st.db, "affiliate_defaults").await?.unwrap_or_else(|| json!({}));
        if let Some(d) = aff_d {
            cur["buyer_discount_pct"] = json!(d.clamp(0, 100));
        }
        if let Some(c) = aff_c {
            cur["commission_pct"] = json!(c.clamp(0, 100));
        }
        body.insert("affiliate_defaults".into(), cur);
    }
    let welcome_pct = body.remove("welcome_discount_percent").and_then(|v| v.as_i64());
    let mut fin = serde_json::to_value(settings::finance(&st.db).await?).unwrap_or_default();
    let mut fin_changed = false;
    for k in settings::FINANCE_KEYS {
        if let Some(v) = body.remove(k) {
            fin[k] = v;
            fin_changed = true;
        }
    }
    if fin_changed {
        let parsed: settings::Finance = serde_json::from_value(fin)
            .map_err(|_| AppError::bad("invalid_finance", "Check the finance settings values"))?;
        body.insert("finance".into(), json!(parsed));
    }
    body.retain(|k, _| allowed.contains(&k.as_str()));
    let mut tx = st.db.begin().await?;
    if let Some(pct) = welcome_pct {
        let code = settings::get(&st.db, "welcome_code").await?.and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "WELCOME10".into());
        let before: Option<(i64,)> = sqlx::query_as("SELECT value FROM discount_codes WHERE code = $1").bind(&code).fetch_optional(&mut *tx).await?;
        if before.map(|b| b.0) != Some(pct) {
            sqlx::query(
                "INSERT INTO discount_codes (code, kind, value, first_order_only, per_customer_limit, source, active)
                 VALUES ($1, 'percent', $2, true, 1, 'welcome', $2 > 0)
                 ON CONFLICT (code) DO UPDATE SET value = EXCLUDED.value, active = EXCLUDED.active",
            )
            .bind(&code)
            .bind(pct.clamp(0, 100))
            .execute(&mut *tx)
            .await?;
            audit::record(&mut tx, &a.ctx(), "discount.update", "discount", Some(code.clone()),
                before.map(|b| json!({"value": b.0})), Some(json!({"value": pct}))).await?;
        }
    }
    for (k, v) in &body {
        if k == "shipping" && serde_json::from_value::<settings::Shipping>(v.clone()).is_err() {
            return Err(AppError::bad("invalid_shipping", "Shipping needs standard, express, free_threshold, operator_flat (cents)"));
        }
        let before: Option<(Value,)> = sqlx::query_as("SELECT value FROM settings WHERE key = $1").bind(k).fetch_optional(&mut *tx).await?;
        sqlx::query(
            "INSERT INTO settings (key, value, updated_at) VALUES ($1,$2, now())
             ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now()",
        )
        .bind(k)
        .bind(v)
        .execute(&mut *tx)
        .await?;
        audit::record(&mut tx, &a.ctx(), "settings.update", "setting", Some(k.clone()), before.map(|b| b.0), Some(v.clone())).await?;
    }
    tx.commit().await?;
    settings::clear_sessions_cache();
    Ok(Json(settings_out(&st).await?))
}

// ── contact inbox ──────────────────────────────────────────────

async fn list_messages(State(st): State<AppState>, a: AdminUser, Query(q): Query<PageQ>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(m) FROM contact_messages m ORDER BY handled, created_at DESC LIMIT $1 OFFSET $2",
    )
    .bind(q.limit())
    .bind(q.offset())
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn message_handled(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    sqlx::query("UPDATE contact_messages SET handled = true WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "message.handled", "contact_message", Some(id.to_string()), None, Some(json!({"handled": true}))).await?;
    tx.commit().await?;
    Ok(ok())
}
