//! Customers (FINANCE.md): list with LTV + RFM segment, profile, CSV. RFM = ntile(5) quintiles in SQL.

use axum::{
    extract::{Path, Query, State},
    response::Response,
    routing::get,
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::{csv_cell, csv_response};
use crate::{
    attribution,
    auth::AdminUser,
    error::{AppError, AppResult},
    state::AppState,
};

const READ: &[&str] = &["finance"];

pub const SEGMENTS: [&str; 7] = ["Champions", "Loyal", "Potential", "New", "At Risk", "Can't Lose", "Lost"];

/// `rfm(customer_id, r, f, m, segment, orders, ltv_aud, last_order_at, first_channel, last_channel)` CTE.
pub const RFM_CTE: &str = "
    c AS (SELECT customer_id, count(*) AS orders, sum(total_aud) AS spent, max(created_at) AS last_at,
                 (array_agg(channel ORDER BY created_at))[1] AS first_channel,
                 (array_agg(channel ORDER BY created_at DESC))[1] AS last_channel
          FROM orders WHERE status IN ('paid','invoiced','shipped','delivered','refunded','partially_refunded') AND customer_id IS NOT NULL
          GROUP BY customer_id),
    refunded AS (SELECT o.customer_id, sum(r.amount_aud) AS amt FROM refund_requests r JOIN orders o ON o.id = r.order_id
                 WHERE r.status = 'processed' GROUP BY 1),
    q AS (SELECT c.*, ntile(5) OVER (ORDER BY last_at) AS r, ntile(5) OVER (ORDER BY orders, last_at) AS f,
                 ntile(5) OVER (ORDER BY spent) AS m FROM c),
    rfm AS (SELECT q.customer_id, q.r, q.f, q.m, q.orders, (q.spent - COALESCE(refunded.amt, 0))::bigint AS ltv_aud,
                   q.last_at AS last_order_at, q.first_channel, q.last_channel,
                   CASE WHEN q.r >= 4 AND q.f >= 4 THEN 'Champions'
                        WHEN q.r <= 2 AND q.f >= 4 THEN 'Can''t Lose'
                        WHEN q.r >= 3 AND q.f >= 3 THEN 'Loyal'
                        WHEN q.r >= 4 THEN 'New'
                        WHEN q.r = 3 THEN 'Potential'
                        WHEN q.r = 2 THEN 'At Risk'
                        ELSE 'Lost' END AS segment
            FROM q LEFT JOIN refunded ON refunded.customer_id = q.customer_id)";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/customers", get(list))
        .route("/customers.csv", get(csv))
        .route("/customers/{id}", get(detail))
}

#[derive(Deserialize)]
struct ListQ {
    q: Option<String>,
    segment: Option<String>,
    channel: Option<String>,
    newsletter: Option<bool>,
    page: Option<i64>,
}

/// `segment=Champions,At Risk` → known segment names only; `None` = no filter.
fn segments(raw: Option<&str>) -> Option<Vec<String>> {
    let v: Vec<String> = raw?.split(',').map(str::trim).filter(|s| SEGMENTS.contains(s)).map(String::from).collect();
    (!v.is_empty()).then_some(v)
}

type ListRow =(Uuid, String, Option<String>, i64, i64, Option<DateTime<Utc>>, Option<String>, Option<String>, bool, i64);

async fn rows(conn: &mut sqlx::PgConnection, q: &ListQ, limit: i64, offset: i64) -> AppResult<Vec<ListRow>> {
    let like = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("%{}%", s.replace('%', "")));
    Ok(sqlx::query_as(&format!(
        "WITH {RFM_CTE}
         SELECT cu.id, cu.email, cu.name, COALESCE(rfm.orders, 0)::bigint, COALESCE(rfm.ltv_aud, 0)::bigint, rfm.last_order_at,
                rfm.first_channel, rfm.segment, (s.status = 'confirmed') IS TRUE, count(*) OVER ()
         FROM customers cu LEFT JOIN rfm ON rfm.customer_id = cu.id LEFT JOIN subscribers s ON s.email = cu.email
         WHERE ($1::text IS NULL OR cu.email ILIKE $1 OR cu.name ILIKE $1)
           AND ($2::text[] IS NULL OR rfm.segment = ANY($2))
           AND ($3::text IS NULL OR rfm.first_channel = $3)
           AND ($4::bool IS NULL OR ((s.status = 'confirmed') IS TRUE) = $4)
         ORDER BY rfm.ltv_aud DESC NULLS LAST, cu.created_at DESC LIMIT $5 OFFSET $6"
    ))
    .bind(like)
    .bind(segments(q.segment.as_deref()))
    .bind(q.channel.as_deref().filter(|s| !s.is_empty()))
    .bind(q.newsletter)
    .bind(limit)
    .bind(offset)
    .fetch_all(conn)
    .await?)
}

async fn list(State(st): State<AppState>, a: AdminUser, Query(q): Query<ListQ>) -> AppResult<Json<Value>> {
    a.require(READ)?;
    let per = 50;
    let page = q.page.unwrap_or(1).max(1);
    let items = rows(&mut *st.db.acquire().await?, &q, per, (page - 1) * per).await?;
    let segs: Vec<(String, i64)> = sqlx::query_as(&format!("WITH {RFM_CTE} SELECT segment, count(*) FROM rfm GROUP BY 1"))
        .fetch_all(&st.db)
        .await?;
    Ok(Json(json!({
        "total": items.first().map(|r| r.9).unwrap_or(0),
        "items": items.iter().map(|r| json!({
            "id": r.0, "email": r.1, "name": r.2, "orders": r.3, "ltv_aud": r.4, "last_order_at": r.5,
            "first_channel": r.6.as_deref().map(attribution::label), "segment": r.7, "newsletter": r.8,
        })).collect::<Vec<_>>(),
        "segments": SEGMENTS.iter().map(|s| json!({"segment": s, "count": segs.iter().find(|x| x.0 == *s).map(|x| x.1).unwrap_or(0)})).collect::<Vec<_>>(),
    })))
}

async fn csv(State(st): State<AppState>, a: AdminUser, Query(q): Query<ListQ>) -> AppResult<Response> {
    a.require(READ)?;
    // Reports run under the 30 s statement timeout (DB rule 7), not the 5 s public one.
    let mut tx = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '30s'").execute(&mut *tx).await?;
    let items = rows(&mut tx, &q, 100_000, 0).await?;
    tx.commit().await?;
    let mut out = String::from("email,name,orders,ltv_aud,last_order_at,first_channel,segment,newsletter\n");
    for r in items {
        let cells = [
            r.1, r.2.unwrap_or_default(), r.3.to_string(), format!("{:.2}", r.4 as f64 / 100.0),
            r.5.map(|d| d.to_rfc3339()).unwrap_or_default(), r.6.as_deref().map(attribution::label).unwrap_or_default().to_string(),
            r.7.unwrap_or_default(), r.8.to_string(),
        ];
        out.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    Ok(csv_response("customers.csv", out))
}

async fn detail(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(READ)?;
    let (email, name, created, org_id): (String, Option<String>, DateTime<Utc>, Option<Uuid>) =
        sqlx::query_as("SELECT email, name, created_at, org_id FROM customers WHERE id = $1")
            .bind(id)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
    let orders: Vec<(i64, DateTime<Utc>, String, i64)> = sqlx::query_as(
        "SELECT number, created_at, status, total_aud FROM orders WHERE customer_id = $1 ORDER BY created_at DESC LIMIT 200",
    )
    .bind(id)
    .fetch_all(&st.db)
    .await?;
    let rfm: Option<(i32, i32, i32, String, i64, i64, Option<String>, Option<String>)> = sqlx::query_as(&format!(
        "WITH {RFM_CTE} SELECT r, f, m, segment, ltv_aud, orders, first_channel, last_channel FROM rfm WHERE customer_id = $1"
    ))
    .bind(id)
    .fetch_optional(&st.db)
    .await?;
    let news: Option<(String, DateTime<Utc>)> = sqlx::query_as("SELECT status, COALESCE(confirmed_at, created_at) FROM subscribers WHERE email = $1")
        .bind(&email)
        .fetch_optional(&st.db)
        .await?;
    let logins: Vec<(DateTime<Utc>, Option<String>, Option<String>, bool)> = sqlx::query_as(
        "SELECT at, host(ip), ua, success FROM login_events WHERE subject_type = 'customer' AND (subject_id = $1 OR email = $2)
         ORDER BY at DESC LIMIT 50",
    )
    .bind(id)
    .bind(&email)
    .fetch_all(&st.db)
    .await?;
    let refunds: Vec<(i64, i64, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT o.number, r.amount_aud, r.status, r.created_at FROM refund_requests r JOIN orders o ON o.id = r.order_id
         WHERE o.customer_id = $1 ORDER BY r.created_at DESC",
    )
    .bind(id)
    .fetch_all(&st.db)
    .await?;
    let org: Option<(Uuid, String)> = match org_id {
        Some(o) => sqlx::query_as("SELECT id, name FROM orgs WHERE id = $1").bind(o).fetch_optional(&st.db).await?,
        None => None,
    };
    let (ltv, n) = rfm.as_ref().map(|r| (r.4, r.5)).unwrap_or((0, 0));
    Ok(Json(json!({
        "id": id, "email": email, "name": name, "created_at": created,
        "orders": orders.iter().map(|o| json!({"number": o.0, "placed_at": o.1, "status": o.2, "total_aud": o.3})).collect::<Vec<_>>(),
        "ltv_aud": ltv, "aov_aud": if n > 0 { ltv / n } else { 0 },
        "first_channel": rfm.as_ref().and_then(|r| r.6.as_deref()).map(attribution::label),
        "last_channel": rfm.as_ref().and_then(|r| r.7.as_deref()).map(attribution::label),
        "rfm": rfm.as_ref().map(|r| json!({"r": r.0, "f": r.1, "m": r.2, "segment": r.3})),
        "newsletter": news.map(|n| json!({"status": n.0, "since": n.1})),
        "logins": logins.iter().map(|l| json!({"at": l.0, "ip": l.1, "ua": l.2, "success": l.3})).collect::<Vec<_>>(),
        "refunds": refunds.iter().map(|r| json!({"order_number": r.0, "amount_aud": r.1, "status": r.2, "at": r.3})).collect::<Vec<_>>(),
        "org": org.map(|o| json!({"id": o.0, "name": o.1})),
    })))
}
