//! Refund requests (FINANCE.md): request → (auto-)approve → Stripe refund → ledger, commission
//! reversal, optional restock, order status + timeline. Approval policy from `settings.finance`.

use serde::{Deserialize, Serialize};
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

/// One explicit restock line: `qty` units of `variant_id` go back on the shelf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestockLine {
    pub variant_id: Uuid,
    pub qty: i32,
}

/// What a processed refund puts back into stock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restock {
    No,
    /// Everything on the order not already restocked (full refunds only).
    All,
    Lines(Vec<RestockLine>),
}

/// `amount_aud` is the cumulative refunded value on the order including this request (S16: splitting a
/// big refund into several under-limit ones must not dodge superadmin approval).
pub fn needs_approval(amount_aud: i64, repeat_flag: bool, fin: &settings::Finance) -> bool {
    repeat_flag || amount_aud > fin.refund_auto_approve_max_aud
}

/// Cumulative AUD (this request + other approved/processed refunds on the same order) and repeat flag.
pub async fn approval_basis(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<(i64, bool)> {
    let row: Option<(i64, bool)> = sqlx::query_as(
        "SELECT (r.amount_aud + COALESCE((SELECT sum(p.amount_aud) FROM refund_requests p
                 WHERE p.order_id = r.order_id AND p.id <> r.id AND p.status IN ('approved','processed')), 0))::bigint,
                r.repeat_flag
         FROM refund_requests r WHERE r.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    row.ok_or(AppError::NotFound)
}

/// Does approving/processing refund `id` need a superadmin?
pub async fn requires_superadmin(st: &AppState, id: Uuid) -> AppResult<bool> {
    let fin = settings::finance(&st.db).await?;
    let mut conn = st.db.acquire().await?;
    let (cumulative, repeat) = approval_basis(&mut conn, id).await?;
    Ok(needs_approval(cumulative, repeat, &fin))
}

/// Units to put back per variant: requested (`All` = everything sold), capped by sold minus already restocked.
pub fn plan_restock(sold: &[(Uuid, i64)], done: &[(Uuid, i64)], want: &Restock) -> Vec<(Uuid, i64)> {
    let mut out = vec![];
    for (vid, sold_qty) in sold {
        let wanted = match want {
            Restock::No => 0,
            Restock::All => *sold_qty,
            Restock::Lines(lines) => lines.iter().filter(|l| l.variant_id == *vid).map(|l| l.qty.max(0) as i64).sum(),
        };
        let already: i64 = done.iter().filter(|d| d.0 == *vid).map(|d| d.1).sum();
        let qty = wanted.min(sold_qty - already);
        if qty > 0 {
            out.push((*vid, qty));
        }
    }
    out.sort_by_key(|l| l.0); // stable lock order on variants
    out
}

/// Merge + validate requested restock lines against what the order actually sold.
async fn validate_restock(conn: &mut sqlx::PgConnection, order_id: Uuid, lines: Vec<RestockLine>) -> AppResult<Vec<RestockLine>> {
    let sold: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT variant_id, sum(qty)::bigint FROM order_items WHERE order_id = $1 AND variant_id IS NOT NULL GROUP BY variant_id",
    )
    .bind(order_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut merged: Vec<RestockLine> = vec![];
    for l in lines.into_iter().filter(|l| l.qty != 0) {
        if l.qty < 0 {
            return Err(AppError::bad("invalid_restock", "Restock quantities must be positive"));
        }
        match merged.iter_mut().find(|m| m.variant_id == l.variant_id) {
            Some(m) => m.qty += l.qty,
            None => merged.push(l),
        }
    }
    // Units already back on the shelf from earlier refunds on this order.
    let done: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT m.variant_id, sum(m.qty)::bigint FROM stock_movements m JOIN orders o ON m.ref_id = o.number::text
         WHERE o.id = $1 AND m.reason = 'return' AND m.ref_type = 'order' GROUP BY m.variant_id",
    )
    .bind(order_id)
    .fetch_all(&mut *conn)
    .await?;
    for m in &merged {
        let Some(sold_qty) = sold.iter().find(|s| s.0 == m.variant_id).map(|s| s.1) else {
            return Err(AppError::unprocessable("invalid_restock", "Restock lines must match items on the order"));
        };
        let left = sold_qty - done.iter().find(|d| d.0 == m.variant_id).map(|d| d.1).unwrap_or(0);
        if m.qty as i64 > left {
            return Err(AppError::unprocessable("invalid_restock", format!("Only {} unit(s) of that item can still be restocked", left.max(0))));
        }
    }
    Ok(merged)
}

/// Create a pending refund request. `amount` in order currency; None = everything still refundable.
#[allow(clippy::too_many_arguments)]
pub async fn request(
    st: &AppState,
    order_id: Uuid,
    amount: Option<i64>,
    reason: Option<&str>,
    restock: bool,
    restock_items: Option<Vec<RestockLine>>,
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
    // Restock follows explicit lines; "everything" only when this refund settles the order.
    let restock_items = if restock {
        match restock_items.filter(|l| !l.is_empty()) {
            Some(lines) => Some(validate_restock(&mut tx, order_id, lines).await?),
            None if amount < outstanding => {
                return Err(AppError::unprocessable(
                    "restock_items_required",
                    "Choose which items go back into stock for a partial refund",
                ));
            }
            None => None,
        }
    } else {
        None
    };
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
        "INSERT INTO refund_requests (order_id, return_id, amount, amount_aud, reason, restock, repeat_flag, requested_by, restock_items)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING id",
    )
    .bind(order_id)
    .bind(return_id)
    .bind(amount)
    .bind(amount_aud)
    .bind(reason.map(|r| r.chars().take(1000).collect::<String>()))
    .bind(restock)
    .bind(repeat)
    .bind(&who)
    .bind(restock_items.as_ref().map(|l| json!(l)))
    .fetch_one(&mut *tx)
    .await?;
    let (cumulative, _) = approval_basis(&mut tx, id).await?;
    orders::event(&mut tx, order_id, "refund_requested", json!({"amount": amount, "amount_aud": amount_aud, "repeat_flag": repeat}), ctx).await?;
    audit::record(&mut tx, ctx, "refund.request", "refund", Some(id.to_string()), None,
        Some(json!({"order_id": order_id, "amount": amount, "amount_aud": amount_aud, "repeat_flag": repeat}))).await?;
    tx.commit().await?;
    Ok(Requested { id, needs_approval: needs_approval(cumulative, repeat, &fin) })
}

/// Approve + execute. Caller enforces who may approve.
pub async fn process(st: &AppState, id: Uuid, ctx: &AuditCtx) -> AppResult<()> {
    let (order_id, amount, amount_aud, restock, restock_items, status): (Uuid, i64, i64, bool, Option<serde_json::Value>, String) =
        sqlx::query_as("SELECT order_id, amount, amount_aud, restock, restock_items, status FROM refund_requests WHERE id = $1")
            .bind(id)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
    if status != "pending" && status != "approved" {
        return Err(AppError::Conflict("already_decided", format!("This refund is already {status}")));
    }
    let restock = match (restock, restock_items) {
        (false, _) => Restock::No,
        (true, None) => Restock::All,
        (true, Some(v)) => Restock::Lines(serde_json::from_value(v).map_err(anyhow::Error::from)?),
    };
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
    apply_effects(&mut tx, order_id, number, amount, amount_aud, &restock, &id.to_string(), ctx).await?;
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
    restock: &Restock,
    source_id: &str,
    ctx: &AuditCtx,
) -> AppResult<()> {
    // Serialise refunds on one order (status, commission and restock caps are read-then-write).
    sqlx::query("SELECT id FROM orders WHERE id = $1 FOR UPDATE").bind(order_id).execute(&mut *tx).await?;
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
    let mut restocked = vec![];
    if *restock != Restock::No {
        let sold: Vec<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT variant_id, sum(qty)::bigint, max(COALESCE(unit_cost_aud, 0))::bigint FROM order_items
             WHERE order_id = $1 AND variant_id IS NOT NULL GROUP BY variant_id",
        )
        .bind(order_id)
        .fetch_all(&mut *tx)
        .await?;
        let done: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT variant_id, sum(qty)::bigint FROM stock_movements
             WHERE variant_id = ANY($1) AND reason = 'return' AND ref_type = 'order' AND ref_id = $2 GROUP BY variant_id",
        )
        .bind(sold.iter().map(|s| s.0).collect::<Vec<_>>())
        .bind(number.to_string())
        .fetch_all(&mut *tx)
        .await?;
        let plan = plan_restock(&sold.iter().map(|s| (s.0, s.1)).collect::<Vec<_>>(), &done, restock);
        let mut value = 0i64;
        for (vid, qty) in plan {
            let cost = sold.iter().find(|s| s.0 == vid).map(|s| s.2).unwrap_or(0);
            stock::apply(tx, Move {
                variant_id: vid, qty: qty as i32, reason: "return", ref_type: Some("order"), ref_id: Some(number.to_string()),
                unit_cost_aud: Some(cost), note: None, actor: ctx.actor_email.as_deref().unwrap_or(ctx.actor_type),
            }).await?;
            value += cost * qty;
            restocked.push(json!({"variant_id": vid, "qty": qty}));
        }
        ledger::post(tx, "restock", source_id, None, &format!("Restock #{number}"), &[(ledger::INVENTORY, value), (ledger::COGS, -value)]).await?;
    }
    orders::event(tx, order_id, "refunded", json!({"amount": amount, "amount_aud": amount_aud, "status": new_status, "restocked": restocked}), ctx).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_refund_restocks_only_listed_lines() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let sold = [(a, 3), (b, 2)];
        let want = Restock::Lines(vec![RestockLine { variant_id: a, qty: 1 }]);
        assert_eq!(plan_restock(&sold, &[], &want), vec![(a, 1)]);
        // Never more than sold minus already restocked.
        let want = Restock::Lines(vec![RestockLine { variant_id: a, qty: 5 }]);
        assert_eq!(plan_restock(&sold, &[(a, 2)], &want), vec![(a, 1)]);
        // All = remainder only, after an earlier partial restock.
        assert_eq!(plan_restock(&sold, &[(a, 1)], &Restock::All), vec![(a, 2), (b, 2)]);
        assert!(plan_restock(&sold, &[], &Restock::No).is_empty());
        assert!(plan_restock(&sold, &[(a, 3), (b, 2)], &Restock::All).is_empty());
    }

    #[test]
    fn approval_is_cumulative() {
        let fin = settings::Finance { refund_auto_approve_max_aud: 10_000, ..Default::default() };
        assert!(!needs_approval(9_000, false, &fin));
        assert!(needs_approval(9_000 + 9_000, false, &fin));
        assert!(needs_approval(1, true, &fin));
    }
}
