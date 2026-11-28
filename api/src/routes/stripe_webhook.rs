//! Stripe webhooks. Signature (S4) → `webhook_events` log (payload, processed_at, error) → handler.
//! Duplicate deliveries of a processed event are acknowledged without re-running.

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
    Router,
};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    audit::{self, AuditCtx},
    error::{AppError, AppResult},
    ledger, orders, refunds,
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
    let eid = evt["id"].as_str().unwrap_or_default().to_string();
    // Idempotency (S4): processed events are acknowledged; failed ones re-run on Stripe's retry.
    let (row_id, processed): (Uuid, Option<DateTime<Utc>>) = sqlx::query_as(
        "INSERT INTO webhook_events (event_id, type, provider, payload) VALUES ($1,$2,'stripe',$3)
         ON CONFLICT (event_id) DO UPDATE SET payload = EXCLUDED.payload RETURNING id, processed_at",
    )
    .bind(&eid)
    .bind(evt["type"].as_str().unwrap_or_default())
    .bind(&evt)
    .fetch_one(&st.db)
    .await?;
    if processed.is_some() {
        return Ok(StatusCode::OK);
    }
    let result = handle(&st, &evt).await;
    sqlx::query("UPDATE webhook_events SET processed_at = CASE WHEN $2::text IS NULL THEN now() END, error = $2 WHERE id = $1")
        .bind(row_id)
        .bind(result.as_ref().err().map(|e| format!("{e}")))
        .execute(&st.db)
        .await?;
    result.map(|_| StatusCode::OK)
}

fn ts(v: &Value) -> Option<DateTime<Utc>> {
    v.as_i64().and_then(|t| Utc.timestamp_opt(t, 0).single())
}

pub async fn handle(st: &AppState, evt: &Value) -> AppResult<()> {
    let obj = &evt["data"]["object"];
    match evt["type"].as_str().unwrap_or_default() {
        // PLAN 51–53: saved methods + reorder PaymentIntents (metadata[reorder_order]).
        t if crate::payment_methods::handles(t) => crate::payment_methods::webhook(st, t, obj).await?,
        t if crate::reorder::handles(t, obj) => crate::reorder::webhook(st, obj).await?,
        "checkout.session.completed" | "checkout.session.async_payment_succeeded" => {
            if obj["payment_status"] == "paid" {
                complete_session(st, obj).await?;
            }
        }
        "checkout.session.expired" => {
            if let Some(id) = obj["id"].as_str() {
                sqlx::query("DELETE FROM checkouts WHERE stripe_session = $1").bind(id).execute(&st.db).await?;
            }
        }
        "charge.succeeded" => charge_succeeded(st, obj).await?,
        "charge.refunded" => charge_refunded(st, obj).await?,
        t if t.starts_with("charge.dispute.") => dispute(st, t, obj).await?,
        "payout.paid" | "payout.updated" | "payout.failed" | "payout.canceled" => payout(st, obj).await?,
        "invoice.paid" => invoice_paid(st, obj).await?,
        "invoice.payment_failed" => tracing::warn!(invoice = %obj["id"], "invoice payment failed"),
        other => tracing::debug!(other, "ignored stripe event"),
    }
    Ok(())
}

/// Order for a charge: by stored charge id or payment intent.
async fn order_for(st: &AppState, charge: Option<&str>, pi: Option<&str>) -> AppResult<Option<(Uuid, i64)>> {
    Ok(sqlx::query_as(
        "SELECT id, number FROM orders WHERE ($1::text IS NOT NULL AND stripe_charge = $1) OR ($2::text IS NOT NULL AND stripe_payment_intent = $2) LIMIT 1",
    )
    .bind(charge)
    .bind(pi)
    .fetch_optional(&st.db)
    .await?)
}

/// Radar score, charge id on the order, and the charge's balance transaction (fees).
async fn charge_succeeded(st: &AppState, ch: &Value) -> AppResult<()> {
    let charge = ch["id"].as_str();
    let pi = ch["payment_intent"].as_str();
    let Some((oid, _)) = order_for(st, charge, pi).await? else {
        // Checkout webhook may not have created the order yet: fail so Stripe retries (for an hour).
        if ts(&ch["created"]).is_some_and(|c| Utc::now() - c < chrono::Duration::hours(1)) {
            return Err(AppError::Other(anyhow::anyhow!("order not created yet for charge {charge:?}")));
        }
        if let Some(bt) = ch["balance_transaction"].as_str() {
            sync_txn(st, bt, None).await?;
        }
        return Ok(());
    };
    sqlx::query("UPDATE orders SET stripe_charge = $2, radar_risk_level = $3, radar_risk_score = $4 WHERE id = $1")
        .bind(oid)
        .bind(charge)
        .bind(ch["outcome"]["risk_level"].as_str())
        .bind(ch["outcome"]["risk_score"].as_i64().map(|s| s as i32))
        .execute(&st.db)
        .await?;
    if ch["outcome"]["risk_level"].as_str().is_some_and(|l| l == "elevated" || l == "highest") {
        let mut tx = st.db.begin().await?;
        orders::event(&mut tx, oid, "risk_flag", json!({"risk_level": ch["outcome"]["risk_level"], "risk_score": ch["outcome"]["risk_score"]}), &AuditCtx::system()).await?;
        tx.commit().await?;
    }
    if let Some(bt) = ch["balance_transaction"].as_str() {
        sync_txn(st, bt, Some(oid)).await?;
    }
    Ok(())
}

/// Fetch one balance transaction and store it; posts the Stripe fee to the ledger on first insert.
pub async fn sync_txn(st: &AppState, id: &str, order_id: Option<Uuid>) -> AppResult<()> {
    let t = stripe::get(st, &format!("/balance_transactions/{id}")).await?;
    store_txn(st, &t, order_id).await
}

pub async fn store_txn(st: &AppState, t: &Value, order_id: Option<Uuid>) -> AppResult<()> {
    let id = t["id"].as_str().unwrap_or_default();
    let source = t["source"].as_str().or_else(|| t["source"]["id"].as_str());
    let order_id = match order_id {
        Some(o) => Some(o),
        None => sqlx::query_as::<_, (Uuid,)>("SELECT id FROM orders WHERE stripe_charge = $1").bind(source).fetch_optional(&st.db).await?.map(|r| r.0),
    };
    let mut tx = st.db.begin().await?;
    let inserted: Option<(String,)> = sqlx::query_as(
        "INSERT INTO stripe_balance_txns (id, type, amount, fee, net, currency, created, available_on, payout_id, source_id, order_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
         ON CONFLICT (id) DO UPDATE SET order_id = COALESCE(stripe_balance_txns.order_id, EXCLUDED.order_id),
           payout_id = COALESCE(EXCLUDED.payout_id, stripe_balance_txns.payout_id)
         RETURNING (xmax = 0)::text",
    )
    .bind(id)
    .bind(t["type"].as_str().unwrap_or("unknown"))
    .bind(t["amount"].as_i64().unwrap_or(0))
    .bind(t["fee"].as_i64().unwrap_or(0))
    .bind(t["net"].as_i64().unwrap_or(0))
    .bind(t["currency"].as_str().unwrap_or("aud"))
    .bind(ts(&t["created"]).unwrap_or_else(Utc::now))
    .bind(ts(&t["available_on"]))
    .bind(t["payout"].as_str())
    .bind(source)
    .bind(order_id)
    .fetch_optional(&mut *tx)
    .await?;
    let fresh = inserted.is_some_and(|r| r.0 == "true");
    let fee = t["fee"].as_i64().unwrap_or(0);
    if fresh && fee != 0 {
        ledger::post(&mut tx, "stripe_fee", id, ts(&t["created"]), "Stripe fee", &[(ledger::STRIPE_FEES, fee), (ledger::STRIPE_BALANCE, -fee)]).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Refunds issued outside our approval flow (Stripe dashboard): book the difference.
async fn charge_refunded(st: &AppState, ch: &Value) -> AppResult<()> {
    let Some((oid, number)) = order_for(st, ch["id"].as_str(), ch["payment_intent"].as_str()).await? else { return Ok(()) };
    // Only refunds we did NOT create count as external. Ours carry metadata[refund_request] and are
    // booked by refunds::process — comparing against `amount_refunded` raced with that and double-booked.
    let Some(charge_id) = ch["id"].as_str() else { return Ok(()) };
    let mut external = 0i64;
    let mut after: Option<String> = None;
    for _ in 0..20 {
        let mut path = format!("/refunds?charge={charge_id}&limit=100");
        if let Some(a) = &after {
            path.push_str(&format!("&starting_after={a}"));
        }
        let page = stripe::get(st, &path).await?;
        let data = page["data"].as_array().cloned().unwrap_or_default();
        external += data
            .iter()
            .filter(|r| r["metadata"]["refund_request"].is_null() && matches!(r["status"].as_str(), Some("succeeded" | "pending")))
            .filter_map(|r| r["amount"].as_i64())
            .sum::<i64>();
        if page["has_more"] != true || data.is_empty() {
            break;
        }
        after = data.last().and_then(|r| r["id"].as_str()).map(str::to_string);
    }
    let ctx = AuditCtx::system();
    let mut tx = st.db.begin().await?;
    // Lock the order so concurrent deliveries of this event can't both book the difference.
    let (booked, total, total_aud): (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE((SELECT sum(amount) FROM refund_requests WHERE order_id = o.id AND status = 'processed' AND requested_by = 'stripe'), 0)::bigint,
                o.total, o.total_aud
         FROM orders o WHERE o.id = $1 FOR UPDATE",
    )
    .bind(oid)
    .fetch_one(&mut *tx)
    .await?;
    let diff = external - booked;
    if diff <= 0 {
        return Ok(());
    }
    let amount_aud = if total > 0 { (diff as f64 * total_aud as f64 / total as f64).round() as i64 } else { diff };
    let (rid,): (Uuid,) = sqlx::query_as(
        "INSERT INTO refund_requests (order_id, amount, amount_aud, reason, status, requested_by, approved_by, decided_at)
         VALUES ($1,$2,$3,'Refunded in Stripe dashboard','processed','stripe','stripe', now()) RETURNING id",
    )
    .bind(oid)
    .bind(diff)
    .bind(amount_aud)
    .fetch_one(&mut *tx)
    .await?;
    refunds::apply_effects(&mut tx, oid, number, diff, amount_aud, &refunds::Restock::No, &rid.to_string(), &ctx).await?;
    audit::record(&mut tx, &ctx, "refund.external", "refund", Some(rid.to_string()), None, Some(json!({"order_id": oid, "amount": diff}))).await?;
    tx.commit().await?;
    Ok(())
}

/// Disputed amount in AUD cents. The ledger is AUD-only, so never book `d.amount` in another currency:
/// 1. Stripe's dispute balance transactions are in the settlement currency (AUD for this account) —
///    the withdrawal is the negative sum (fees are separate).
/// 2. An AUD dispute's own amount.
/// 3. The order's AUD/charge ratio (what we actually booked at sale time) for a same-currency charge.
/// 4. Daily FX table as a last resort.
pub fn dispute_aud(d: &Value, order: Option<(i64, i64, &str)>, fx: &crate::money::Fx) -> i64 {
    let amount = d["amount"].as_i64().unwrap_or(0);
    let currency = d["currency"].as_str().unwrap_or("aud").to_ascii_uppercase();
    let bts: Vec<&Value> = d["balance_transactions"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let aud: Vec<i64> = bts
        .iter()
        .filter(|t| t["currency"].as_str().is_some_and(|c| c.eq_ignore_ascii_case("aud")))
        .filter_map(|t| t["amount"].as_i64())
        .collect();
    if !aud.is_empty() && aud.len() == bts.len() {
        let net: i64 = aud.iter().sum();
        if net < 0 {
            return -net;
        }
    }
    if currency == crate::money::BASE {
        return amount;
    }
    if let Some((total, total_aud, ocur)) = order {
        if total > 0 && ocur.eq_ignore_ascii_case(&currency) {
            return (amount as i128 * total_aud as i128 / total as i128) as i64;
        }
    }
    fx.to_aud(amount, &currency)
}

async fn dispute(st: &AppState, kind: &str, d: &Value) -> AppResult<()> {
    let order = order_for(st, d["charge"].as_str(), d["payment_intent"].as_str()).await?;
    let status = d["status"].as_str().unwrap_or("unknown");
    let totals: Option<(i64, i64, String)> = match order {
        Some((oid, _)) => sqlx::query_as("SELECT total, total_aud, currency FROM orders WHERE id = $1").bind(oid).fetch_optional(&st.db).await?,
        None => None,
    };
    let fx = crate::money::Fx::load(&st.db).await?;
    let amount_aud = dispute_aud(d, totals.as_ref().map(|t| (t.0, t.1, t.2.as_str())), &fx);
    let mut tx = st.db.begin().await?;
    let prev: Option<(String,)> = sqlx::query_as("SELECT status FROM disputes WHERE id = $1 FOR UPDATE").bind(d["id"].as_str()).fetch_optional(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO disputes (id, charge_id, order_id, amount, currency, reason, status, evidence_due_by, created, amount_aud)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8, COALESCE($9, now()), $10)
         ON CONFLICT (id) DO UPDATE SET status = EXCLUDED.status, reason = EXCLUDED.reason,
           evidence_due_by = EXCLUDED.evidence_due_by, amount_aud = EXCLUDED.amount_aud, updated_at = now()",
    )
    .bind(d["id"].as_str())
    .bind(d["charge"].as_str())
    .bind(order.map(|o| o.0))
    .bind(d["amount"].as_i64().unwrap_or(0))
    .bind(d["currency"].as_str().unwrap_or("aud"))
    .bind(d["reason"].as_str())
    .bind(status)
    .bind(ts(&d["evidence_details"]["due_by"]))
    .bind(ts(&d["created"]))
    .bind(amount_aud)
    .execute(&mut *tx)
    .await?;
    if let Some((oid, number)) = order {
        orders::event(&mut tx, oid, kind.trim_start_matches("charge."), json!({"status": status, "amount": d["amount"], "currency": d["currency"], "amount_aud": amount_aud, "reason": d["reason"]}), &AuditCtx::system()).await?;
        if kind == "charge.dispute.created" {
            sqlx::query("UPDATE orders SET flag = concat_ws(',', NULLIF(flag, ''), 'disputed') WHERE id = $1").bind(oid).execute(&mut *tx).await?;
        }
        // Lost dispute: funds are gone for good → book like a refund, in AUD (fees arrive via balance txn).
        if status == "lost" && prev.map(|p| p.0) != Some("lost".into()) {
            ledger::post(&mut tx, "dispute", d["id"].as_str().unwrap_or_default(), None, &format!("Dispute lost #{number}"), &ledger::refund_lines(amount_aud)).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

async fn payout(st: &AppState, p: &Value) -> AppResult<()> {
    let id = p["id"].as_str().unwrap_or_default();
    let status = p["status"].as_str().unwrap_or("unknown");
    let amount = p["amount"].as_i64().unwrap_or(0);
    let mut tx = st.db.begin().await?;
    sqlx::query(
        "INSERT INTO payouts (id, amount, currency, arrival_date, status, created) VALUES ($1,$2,$3,$4,$5, COALESCE($6, now()))
         ON CONFLICT (id) DO UPDATE SET status = EXCLUDED.status, arrival_date = EXCLUDED.arrival_date, amount = EXCLUDED.amount",
    )
    .bind(id)
    .bind(amount)
    .bind(p["currency"].as_str().unwrap_or("aud"))
    .bind(ts(&p["arrival_date"]).map(|d| d.date_naive()))
    .bind(status)
    .bind(ts(&p["created"]))
    .execute(&mut *tx)
    .await?;
    if status == "paid" {
        let (posted,): (i64,) = sqlx::query_as("SELECT count(*) FROM ledger_entries WHERE source_type = 'payout' AND source_id = $1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if posted == 0 {
            ledger::post(&mut tx, "payout", id, ts(&p["arrival_date"]), "Stripe payout", &[(ledger::BANK, amount), (ledger::STRIPE_BALANCE, -amount)]).await?;
        }
    }
    tx.commit().await?;
    if status == "paid" {
        sync_payout_txns(st, id).await?;
    }
    Ok(())
}

/// Attach balance transactions to a payout (paginated list from Stripe).
pub async fn sync_payout_txns(st: &AppState, payout_id: &str) -> AppResult<()> {
    let mut after: Option<String> = None;
    for _ in 0..50 {
        let mut path = format!("/balance_transactions?payout={payout_id}&limit=100");
        if let Some(a) = &after {
            path.push_str(&format!("&starting_after={a}"));
        }
        let page = stripe::get(st, &path).await?;
        let data = page["data"].as_array().cloned().unwrap_or_default();
        for t in &data {
            let mut t = t.clone();
            t["payout"] = json!(payout_id);
            store_txn(st, &t, None).await?;
        }
        if page["has_more"] != true || data.is_empty() {
            break;
        }
        after = data.last().and_then(|t| t["id"].as_str()).map(str::to_string);
    }
    Ok(())
}

/// Nightly: pull the last 2 days of balance transactions and re-link any that predate their order.
pub async fn nightly_sync(st: &AppState) -> AppResult<()> {
    if st.cfg.stripe_secret.is_none() {
        return Ok(());
    }
    let since = (Utc::now() - chrono::Duration::days(2)).timestamp();
    let mut after: Option<String> = None;
    for _ in 0..50 {
        let mut path = format!("/balance_transactions?created[gte]={since}&limit=100");
        if let Some(a) = &after {
            path.push_str(&format!("&starting_after={a}"));
        }
        let page = stripe::get(st, &path).await?;
        let data = page["data"].as_array().cloned().unwrap_or_default();
        for t in &data {
            store_txn(st, t, None).await?;
        }
        if page["has_more"] != true || data.is_empty() {
            break;
        }
        after = data.last().and_then(|t| t["id"].as_str()).map(str::to_string);
    }
    sqlx::query(
        "UPDATE stripe_balance_txns t SET order_id = o.id FROM orders o WHERE t.order_id IS NULL AND o.stripe_charge = t.source_id",
    )
    .execute(&st.db)
    .await?;
    Ok(())
}

async fn invoice_paid(st: &AppState, inv: &Value) -> AppResult<()> {
    let Some(id) = inv["id"].as_str() else { return Ok(()) };
    let mut tx = st.db.begin().await?;
    let row: Option<(Uuid, i64, i64)> = sqlx::query_as(
        "UPDATE orders SET status = 'paid' WHERE stripe_session = $1 AND status = 'invoiced' RETURNING id, number, total_aud",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((oid, number, total_aud)) = row {
        ledger::post(&mut tx, "invoice_paid", id, None, &format!("Invoice paid #{number}"),
            &[(ledger::STRIPE_BALANCE, total_aud), (ledger::ACCOUNTS_RECEIVABLE, -total_aud)]).await?;
        orders::event(&mut tx, oid, "invoice_paid", json!({"invoice": id}), &AuditCtx::system()).await?;
        audit::record(&mut tx, &AuditCtx::system(), "order.invoice_paid", "order", Some(oid.to_string()),
            Some(json!({"status": "invoiced"})), Some(json!({"status": "paid"}))).await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::dispute_aud;
    use serde_json::json;

    #[test]
    fn disputes_book_in_aud() {
        let fx = crate::money::Fx::default();
        // USD dispute settled in AUD: use the balance transaction, not the USD amount.
        let d = json!({"amount": 5000, "currency": "usd", "balance_transactions": [{"amount": -7612, "currency": "aud", "fee": 2500}]});
        assert_eq!(dispute_aud(&d, Some((5000, 7700, "USD")), &fx), 7612);
        // No balance txn yet: the order's own AUD ratio.
        let d = json!({"amount": 2500, "currency": "usd", "balance_transactions": []});
        assert_eq!(dispute_aud(&d, Some((5000, 7700, "USD")), &fx), 3850);
        // AUD is AUD.
        let d = json!({"amount": 1234, "currency": "aud"});
        assert_eq!(dispute_aud(&d, None, &fx), 1234);
    }
}
