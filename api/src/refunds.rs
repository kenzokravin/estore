//! Refund requests (FINANCE.md): request → (auto-)approve → Stripe refund → ledger, commission
//! reversal, optional restock, order status + timeline. Approval policy from `settings.finance`.

use serde_json::json;
use uuid::Uuid;

use crate::{
    audit::{self, AuditCtx},
    error::{AppError, AppResult},
    ledger, orders, settings,
    state::AppState,
    stock::{self, Move},
    stripe::{self, kv, Form},
};

pub struct Requested {
    pub id: Uuid,
    pub needs_approval: bool,
}

pub fn needs_approval(amount_aud: i64, repeat_flag: bool, fin: &settings::Finance) -> bool {
    repeat_flag || amount_aud > fin.refund_auto_approve_max_aud
}

/// Create a pending refund request. `amount` in order currency; None = everything still refundable.
#[allow(clippy::too_many_arguments)]
pub async fn request(
    st: &AppState,
    order_id: Uuid,
    amount: Option<i64>,
    reason: Option<&str>,
    restock: bool,
    return_id: Option<Uuid>,
    ctx: &AuditCtx,
) -> AppResult<Requested> {
    let fin = settings::finance(&st.db).await?;
    let mut tx = st.db.begin().await?;
    let (status, total, total_aud, customer_id): (String, i64, i64, Option<Uuid>) =
        sqlx::query_as("SELECT status, total, total_aud, customer_id FROM orders WHERE id = $1 FOR UPDATE")
            .bind(order_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    if !["paid", "shipped", "delivered", "partially_refunded"].contains(&status.as_str()) {
        return Err(AppError::unprocessable("not_refundable", format!("A {status} order can not be refunded")));
    }
    let (claimed,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(amount), 0)::bigint FROM refund_requests WHERE order_id = $1 AND status IN ('pending','approved','processed')",
    )
    .bind(order_id)
    .fetch_one(&mut *tx)
    .await?;
    let outstanding = total - claimed;
    if outstanding <= 0 {
        return Err(AppError::unprocessable("already_refunded", "Nothing left to refund on this order"));
    }
    let amount = amount.unwrap_or(outstanding).clamp(1, outstanding);
    let amount_aud = if total > 0 { ((amount as f64) * total_aud as f64 / total as f64).round() as i64 } else { 0 };
    let (prior,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM refund_requests r JOIN orders o ON o.id = r.order_id
         WHERE o.customer_id = $1 AND r.status = 'processed'",
    )
    .bind(customer_id)
    .fetch_one(&mut *tx)
    .await?;
    let repeat = customer_id.is_some() && prior >= fin.refund_repeat_threshold;
    let who = ctx.actor_email.clone().unwrap_or_else(|| ctx.actor_type.to_string());
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO refund_requests (order_id, return_id, amount, amount_aud, reason, restock, repeat_flag, requested_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING id",
    )
    .bind(order_id)
    .bind(return_id)
    .bind(amount)
    .bind(amount_aud)
    .bind(reason.map(|r| r.chars().take(1000).collect::<String>()))
    .bind(restock)
    .bind(repeat)
    .bind(&who)
    .fetch_one(&mut *tx)
    .await?;
    orders::event(&mut tx, order_id, "refund_requested", json!({"amount": amount, "amount_aud": amount_aud, "repeat_flag": repeat}), ctx).await?;
    audit::record(&mut tx, ctx, "refund.request", "refund", Some(id.to_string()), None,
        Some(json!({"order_id": order_id, "amount": amount, "amount_aud": amount_aud, "repeat_flag": repeat}))).await?;
    tx.commit().await?;
    Ok(Requested { id, needs_approval: needs_approval(amount_aud, repeat, &fin) })
}

/// Approve + execute. Caller enforces who may approve.
pub async fn process(st: &AppState, id: Uuid, ctx: &AuditCtx) -> AppResult<()> {
    let (order_id, amount, amount_aud, restock, status): (Uuid, i64, i64, bool, String) =
        sqlx::query_as("SELECT order_id, amount, amount_aud, restock, status FROM refund_requests WHERE id = $1")
            .bind(id)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
    if status != "pending" && status != "approved" {
        return Err(AppError::Conflict("already_decided", format!("This refund is already {status}")));
    }
    let (pi, number): (Option<String>, i64) = sqlx::query_as("SELECT stripe_payment_intent, number FROM orders WHERE id = $1")
        .bind(order_id)
        .fetch_one(&st.db)
        .await?;
    let pi = pi.ok_or_else(|| AppError::unprocessable("no_payment", "This order has no card payment to refund"))?;
    let mut f: Form = vec![];
    kv(&mut f, "payment_intent", &pi);
    kv(&mut f, "amount", amount);
    kv(&mut f, "metadata[refund_request]", id);
    let refund = stripe::post(st, "/refunds", &f, Some(&format!("refund-{id}"))).await?;

    let mut tx = st.db.begin().await?;
    let r = sqlx::query(
        "UPDATE refund_requests SET status = 'processed', stripe_refund = $2, approved_by = $3, decided_at = now()
         WHERE id = $1 AND status IN ('pending','approved')",
    )
    .bind(id)
    .bind(refund["id"].as_str())
    .bind(ctx.actor_email.as_deref().unwrap_or(ctx.actor_type))
    .execute(&mut *tx)
    .await?;
    if r.rows_affected() == 0 {
        return Err(AppError::Conflict("already_decided", "This refund was decided concurrently".into()));
    }
    apply_effects(&mut tx, order_id, number, amount, amount_aud, restock, &id.to_string(), ctx).await?;
    audit::record(&mut tx, ctx, "refund.process", "refund", Some(id.to_string()), Some(json!({"status": status})),
        Some(json!({"status": "processed", "amount": amount, "stripe_refund": refund["id"]}))).await?;
    tx.commit().await?;
    st.invalidate();
    Ok(())
}

/// Ledger + status + commission + restock for a processed refund (also used for dashboard refunds seen via webhook).
#[allow(clippy::too_many_arguments)]
pub async fn apply_effects(
    tx: &mut sqlx::PgConnection,
    order_id: Uuid,
    number: i64,
    amount: i64,
    amount_aud: i64,
    restock: bool,
    source_id: &str,
    ctx: &AuditCtx,
) -> AppResult<()> {
    ledger::post(tx, "refund", source_id, None, &format!("Refund #{number}"), &ledger::refund_lines(amount_aud)).await?;
    let (total, refunded): (i64, i64) = sqlx::query_as(
        "SELECT o.total, COALESCE((SELECT sum(amount) FROM refund_requests WHERE order_id = o.id AND status = 'processed'), 0)::bigint
         FROM orders o WHERE o.id = $1",
    )
    .bind(order_id)
    .fetch_one(&mut *tx)
    .await?;
    let full = refunded >= total;
    let new_status = if full { "refunded" } else { "partially_refunded" };
    sqlx::query("UPDATE orders SET status = $2 WHERE id = $1").bind(order_id).bind(new_status).execute(&mut *tx).await?;
    // Commission reverses on any refund (PLAN #15); book it out of the payable liability.
    let comm: Option<(i64,)> = sqlx::query_as(
        "UPDATE affiliate_commissions SET status = 'reversed' WHERE order_id = $1 AND status IN ('held','payable') RETURNING amount",
    )
    .bind(order_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((c,)) = comm {
        ledger::post(tx, "commission_reversal", &order_id.to_string(), None, &format!("Commission reversed #{number}"),
            &[(ledger::COMMISSION_PAYABLE, c), (ledger::COMMISSION, -c)]).await?;
    }
    if restock {
        let items: Vec<(Uuid, i32, i64)> = sqlx::query_as(
            "SELECT variant_id, qty, COALESCE(unit_cost_aud, 0) FROM order_items WHERE order_id = $1 AND variant_id IS NOT NULL",
        )
        .bind(order_id)
        .fetch_all(&mut *tx)
        .await?;
        let mut value = 0i64;
        for (vid, qty, cost) in items {
            stock::apply(tx, Move {
                variant_id: vid, qty, reason: "return", ref_type: Some("order"), ref_id: Some(number.to_string()),
                unit_cost_aud: Some(cost), note: None, actor: ctx.actor_email.as_deref().unwrap_or(ctx.actor_type),
            }).await?;
            value += cost * qty as i64;
        }
        ledger::post(tx, "restock", source_id, None, &format!("Restock #{number}"), &[(ledger::INVENTORY, value), (ledger::COGS, -value)]).await?;
    }
    orders::event(tx, order_id, "refunded", json!({"amount": amount, "amount_aud": amount_aud, "status": new_status, "restock": restock}), ctx).await?;
    Ok(())
}
