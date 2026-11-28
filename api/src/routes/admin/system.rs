//! System (owner): webhook log + retry, login events.

use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::ok;
use crate::{
    audit,
    auth::AdminUser,
    error::{AppError, AppResult},
    routes::stripe_webhook,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/webhooks", get(webhooks))
        .route("/webhooks/{id}/retry", post(retry))
        .route("/logins", get(logins))
}

#[derive(Deserialize)]
struct WebhookQ {
    provider: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    errors: Option<bool>,
    page: Option<i64>,
}

async fn webhooks(State(st): State<AppState>, a: AdminUser, Query(q): Query<WebhookQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let per = 50;
    let page = q.page.unwrap_or(1).max(1);
    let rows: Vec<(Value, i64)> = sqlx::query_as(
        "SELECT jsonb_build_object('id', id, 'provider', provider, 'event_id', event_id, 'type', type, 'received_at', received_at,
                'processed_at', processed_at, 'error', error, 'payload', payload), count(*) OVER ()
         FROM webhook_events
         WHERE ($1::text IS NULL OR provider = $1) AND ($2::text IS NULL OR type LIKE $2 || '%') AND (NOT $3 OR error IS NOT NULL)
         ORDER BY received_at DESC LIMIT $4 OFFSET $5",
    )
    .bind(q.provider.as_deref().filter(|s| !s.is_empty()))
    .bind(q.kind.as_deref().filter(|s| !s.is_empty()))
    .bind(q.errors.unwrap_or(false))
    .bind(per)
    .bind((page - 1) * per)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "total": rows.first().map(|r| r.1).unwrap_or(0), "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn retry(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let (event_id, payload): (String, Option<Value>) = sqlx::query_as("SELECT event_id, payload FROM webhook_events WHERE id = $1")
        .bind(id)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NotFound)?;
    let payload = payload.ok_or_else(|| AppError::unprocessable("no_payload", "No stored payload for this event"))?;
    let result = stripe_webhook::handle(&st, &payload).await;
    sqlx::query("UPDATE webhook_events SET processed_at = CASE WHEN $2 IS NULL THEN now() ELSE processed_at END, error = $2 WHERE id = $1")
        .bind(id)
        .bind(result.as_ref().err().map(|e| e.to_string()))
        .execute(&st.db)
        .await?;
    let mut tx = st.db.begin().await?;
    audit::record(&mut tx, &a.ctx(), "webhook.retry", "webhook", Some(event_id), None, Some(json!({"ok": result.is_ok()}))).await?;
    tx.commit().await?;
    result?;
    Ok(ok())
}

#[derive(Deserialize)]
struct LoginQ {
    subject_type: Option<String>,
    success: Option<bool>,
    q: Option<String>,
    page: Option<i64>,
}

async fn logins(State(st): State<AppState>, a: AdminUser, Query(q): Query<LoginQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let per = 50;
    let page = q.page.unwrap_or(1).max(1);
    let like = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("%{}%", s.replace('%', "")));
    let rows: Vec<(Value, i64)> = sqlx::query_as(
        "SELECT jsonb_build_object('id', id, 'at', at, 'subject_type', subject_type, 'email', email, 'ip', host(ip), 'ua', ua, 'success', success),
                count(*) OVER ()
         FROM login_events
         WHERE ($1::text IS NULL OR subject_type = $1) AND ($2::bool IS NULL OR success = $2)
           AND ($3::text IS NULL OR email ILIKE $3 OR host(ip) LIKE $3)
         ORDER BY at DESC LIMIT $4 OFFSET $5",
    )
    .bind(q.subject_type.as_deref().filter(|s| !s.is_empty()))
    .bind(q.success)
    .bind(like)
    .bind(per)
    .bind((page - 1) * per)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "total": rows.first().map(|r| r.1).unwrap_or(0), "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}
