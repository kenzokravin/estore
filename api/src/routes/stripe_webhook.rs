use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
    Router,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    audit::{self, AuditCtx},
    error::AppResult,
    routes::checkout::complete_session,
    state::AppState,
    stripe,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/stripe/webhook", post(webhook))
}

async fn webhook(State(st): State<AppState>, headers: HeaderMap, body: Bytes) -> AppResult<StatusCode> {
    let Some(secret) = st.cfg.stripe_webhook_secret.as_deref() else {
        return Ok(StatusCode::SERVICE_UNAVAILABLE);
    };
    let sig = headers.get("stripe-signature").and_then(|v| v.to_str().ok()).unwrap_or_default();
    if !stripe::verify_webhook(secret, sig, &body) {
        return Ok(StatusCode::BAD_REQUEST);
    }
    let evt: Value = serde_json::from_slice(&body).map_err(anyhow::Error::from)?;
    // Idempotency (S4): each event id is processed once.
    let eid = evt["id"].as_str().unwrap_or_default().to_string();
    let fresh: Option<(String,)> = sqlx::query_as(
        "INSERT INTO webhook_events (event_id, type) VALUES ($1,$2) ON CONFLICT DO NOTHING RETURNING event_id",
    )
    .bind(&eid)
    .bind(evt["type"].as_str().unwrap_or_default())
    .fetch_optional(&st.db)
    .await?;
    if fresh.is_none() {
        return Ok(StatusCode::OK);
    }
    if let Err(e) = handle(&st, &evt).await {
        // Let Stripe retry: forget we saw it.
        sqlx::query("DELETE FROM webhook_events WHERE event_id = $1").bind(&eid).execute(&st.db).await?;
        return Err(e);
    }
    Ok(StatusCode::OK)
}

async fn handle(st: &AppState, evt: &Value) -> AppResult<()> {
    let st = st.clone();
    let obj = &evt["data"]["object"];
    match evt["type"].as_str().unwrap_or_default() {
        "checkout.session.completed" | "checkout.session.async_payment_succeeded" => {
            if obj["payment_status"] == "paid" {
                complete_session(&st, obj).await?;
            }
        }
        "checkout.session.expired" => {
            if let Some(id) = obj["id"].as_str() {
                sqlx::query("DELETE FROM checkouts WHERE stripe_session = $1").bind(id).execute(&st.db).await?;
            }
        }
        "charge.refunded" => refunded(&st, obj).await?,
        "invoice.paid" => {
            if let Some(id) = obj["id"].as_str() {
                set_status(&st, id, "invoiced", "paid", "order.invoice_paid").await?;
            }
        }
        "invoice.payment_failed" => tracing::warn!(invoice = %obj["id"], "invoice payment failed"),
        other => tracing::debug!(other, "ignored stripe event"),
    }
    Ok(())
}

async fn set_status(st: &AppState, session: &str, from: &str, to: &str, action: &str) -> AppResult<()> {
    let mut tx = st.db.begin().await?;
    let row: Option<(Uuid,)> = sqlx::query_as(
        "UPDATE orders SET status = $3 WHERE stripe_session = $1 AND status = $2 RETURNING id",
    )
    .bind(session)
    .bind(from)
    .bind(to)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id,)) = row {
        audit::record(&mut tx, &AuditCtx::system(), action, "order", Some(id.to_string()),
            Some(json!({"status": from})), Some(json!({"status": to}))).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Full/partial refund → order status + reverse affiliate commission on full refund.
async fn refunded(st: &AppState, charge: &Value) -> AppResult<()> {
    let Some(pi) = charge["payment_intent"].as_str() else { return Ok(()) };
    let full = charge["refunded"].as_bool().unwrap_or(false);
    let status = if full { "refunded" } else { "partially_refunded" };
    let mut tx = st.db.begin().await?;
    let row: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, status FROM orders WHERE stripe_payment_intent = $1 FOR UPDATE",
    )
    .bind(pi)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id, prev)) = row {
        sqlx::query("UPDATE orders SET status = $2 WHERE id = $1").bind(id).bind(status).execute(&mut *tx).await?;
        if full {
            sqlx::query("UPDATE affiliate_commissions SET status = 'reversed' WHERE order_id = $1 AND status IN ('held','payable')")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        audit::record(&mut tx, &AuditCtx::system(), "order.refunded", "order", Some(id.to_string()),
            Some(json!({"status": prev})),
            Some(json!({"status": status, "amount_refunded": charge["amount_refunded"]}))).await?;
    }
    tx.commit().await?;
    Ok(())
}
