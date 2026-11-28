//! Finance (FINANCE.md reports): P&L from the ledger, unit economics, SKU profitability, GST/BAS,
//! Stripe reconciliation, payouts, disputes, CSV exports, expenses. All aggregates in SQL.

use std::collections::HashMap;

use axum::{
    extract::{Path, Query, State},
    response::Response,
    routing::get,
    Json, Router,
};
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use serde::{de::IgnoredAny, Deserialize};
use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{csv_cell, csv_response, ok};
use crate::{
    attribution, audit,
    auth::AdminUser,
    error::{AppError, AppResult},
    ledger,
    state::AppState,
};


pub fn router() -> Router<AppState> {
    Router::new()
        .route("/finance/pnl", get(pnl))
        .route("/finance/unit-economics", get(unit_economics))
        .route("/finance/sku", get(sku))
        .route("/finance/gst", get(gst))
        .route("/finance/gst.csv", get(gst_csv))
        .route("/finance/reconciliation", get(reconciliation))
        .route("/finance/payouts/{id}", get(payout))
        .route("/finance/disputes", get(disputes))
        .route("/finance/export/{kind}", get(export))
        .route("/expenses", get(list_expenses).post(create_expense))
        .route("/expenses/{id}", get(get_expense).put(update_expense).delete(delete_expense))
        .route("/expense-categories", get(categories))
}

pub const PAID: &str = "status IN ('paid','invoiced','shipped','delivered','refunded','partially_refunded')";

// ── ranges ─────────────────────────────────────────────────────

#[derive(Deserialize)]
struct RangeQ {
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    category: Option<String>,
}

/// Inclusive dates → [from 00:00, to+1 00:00) UTC. Default: current month to date.
fn bounds(from: Option<NaiveDate>, to: Option<NaiveDate>) -> (NaiveDate, NaiveDate, DateTime<Utc>, DateTime<Utc>) {
    let today = Utc::now().date_naive();
    let to = to.unwrap_or(today);
    let from = from.unwrap_or_else(|| to.with_day(1).unwrap_or(to));
    let start = from.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc();
    let end = to.succ_opt().unwrap_or(to).and_hms_opt(0, 0, 0).unwrap_or_default().and_utc();
    (from, to, start, end)
}

async fn report_tx(st: &AppState) -> AppResult<sqlx::Transaction<'static, sqlx::Postgres>> {
    let mut tx = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '30s'").execute(&mut *tx).await?;
    Ok(tx)
}

// ── P&L ────────────────────────────────────────────────────────

async fn pnl_for(conn: &mut PgConnection, start: DateTime<Utc>, end: DateTime<Utc>) -> AppResult<Value> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT account, (sum(debit) - sum(credit))::bigint FROM ledger_entries WHERE at >= $1 AND at < $2 GROUP BY account",
    )
    .bind(start)
    .bind(end)
    .fetch_all(conn)
    .await?;
    let bal: HashMap<String, i64> = rows.into_iter().collect();
    let g = |k: &str| bal.get(k).copied().unwrap_or(0);
    let revenue = -g(ledger::SALES);
    let refunds = g(ledger::REFUNDS);
    let discounts = g(ledger::DISCOUNTS);
    let net = revenue - refunds - discounts;
    let cogs = g(ledger::COGS);
    let gross = net - cogs;
    let fees = g(ledger::STRIPE_FEES);
    let ship = g(ledger::SHIPPING_COST);
    let commission = g(ledger::COMMISSION);
    let contribution = gross - fees - ship - commission;
    let mut expenses: Vec<(String, i64)> = bal
        .iter()
        .filter_map(|(k, v)| k.strip_prefix("expense:").map(|c| (c.to_string(), *v)))
        .filter(|(_, v)| *v != 0)
        .collect();
    expenses.sort_by_key(|e| std::cmp::Reverse(e.1));
    let exp_total: i64 = expenses.iter().map(|e| e.1).sum();
    Ok(json!({
        "revenue_ex_gst_aud": revenue, "refunds_aud": refunds, "discounts_aud": discounts, "net_revenue_aud": net,
        "cogs_aud": cogs, "gross_profit_aud": gross, "stripe_fees_aud": fees, "shipping_cost_aud": ship,
        "commission_aud": commission, "contribution_aud": contribution,
        "expenses": expenses.iter().map(|e| json!({"category": e.0, "amount_aud": e.1})).collect::<Vec<_>>(),
        "expenses_total_aud": exp_total, "net_profit_aud": contribution - exp_total,
    }))
}

async fn pnl(State(st): State<AppState>, a: AdminUser, Query(q): Query<RangeQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let (from, to, start, end) = bounds(q.from, q.to);
    let len = end - start;
    let (pstart, pend) = (start - len, start);
    let mut tx = report_tx(&st).await?;
    let current = pnl_for(&mut tx, start, end).await?;
    let previous = pnl_for(&mut tx, pstart, pend).await?;
    // Trailing 12 months ending with `to`'s month, one grouped query.
    let first = to.with_day(1).unwrap_or(to).checked_sub_months(Months::new(11)).unwrap_or(to);
    let series: Vec<(String, i64, i64, i64)> = sqlx::query_as(
        "WITH m AS (SELECT to_char(at, 'YYYY-MM') AS month, account, sum(debit - credit) AS bal
                    FROM ledger_entries WHERE at >= $1 AND at < $2 GROUP BY 1, 2),
              months AS (SELECT to_char(d, 'YYYY-MM') AS month FROM generate_series($1::date, $2::date - 1, '1 month') d)
         SELECT months.month,
           COALESCE(sum(CASE WHEN account = 'sales' THEN -bal WHEN account IN ('refunds','discounts') THEN -bal END), 0)::bigint AS net,
           COALESCE(sum(CASE WHEN account = 'sales' THEN -bal WHEN account IN ('refunds','discounts','cogs') THEN -bal END), 0)::bigint AS gross,
           COALESCE(sum(CASE WHEN account = 'sales' THEN -bal WHEN account IN ('refunds','discounts','cogs','stripe_fees','shipping_cost','commission')
                         OR account LIKE 'expense:%' THEN -bal END), 0)::bigint AS net_profit
         FROM months LEFT JOIN m ON m.month = months.month GROUP BY months.month ORDER BY months.month",
    )
    .bind(first.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc())
    .bind(end)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let pfrom = pstart.date_naive();
    let pto = (pend - chrono::Duration::days(1)).date_naive();
    Ok(Json(json!({
        "period": { "from": from, "to": to }, "prior": { "from": pfrom, "to": pto },
        "current": current, "previous": previous,
        "series": series.iter().map(|s| json!({"month": s.0, "net_revenue_aud": s.1, "gross_profit_aud": s.2, "net_profit_aud": s.3})).collect::<Vec<_>>(),
    })))
}

// ── unit economics ─────────────────────────────────────────────

async fn unit_economics(State(st): State<AppState>, a: AdminUser, Query(q): Query<RangeQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let (_, _, start, end) = bounds(q.from, q.to);
    let mut tx = report_tx(&st).await?;
    let p = pnl_for(&mut tx, start, end).await?;
    let (orders, revenue, units, cogs, customers): (i64, i64, i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT count(*), COALESCE(sum(o.total_aud),0)::bigint,
                COALESCE(sum(x.units),0)::bigint, COALESCE(sum(x.cogs),0)::bigint, count(DISTINCT o.customer_id)
         FROM orders o LEFT JOIN LATERAL (SELECT sum(qty) AS units, sum(COALESCE(unit_cost_aud,0) * qty) AS cogs
                                          FROM order_items WHERE order_id = o.id) x ON true
         WHERE o.{PAID} AND o.created_at >= $1 AND o.created_at < $2"
    ))
    .bind(start)
    .bind(end)
    .fetch_one(&mut *tx)
    .await?;
    // Lifetime: contribution per customer, repeat rate.
    let life = pnl_for(&mut tx, DateTime::<Utc>::UNIX_EPOCH, Utc::now() + chrono::Duration::days(1)).await?;
    let (all_customers, repeaters): (i64, i64) = sqlx::query_as(&format!(
        "SELECT count(*), count(*) FILTER (WHERE n >= 2) FROM (SELECT customer_id, count(*) AS n FROM orders WHERE {PAID} GROUP BY 1) c"
    ))
    .fetch_one(&mut *tx)
    .await?;
    let ltv = if all_customers > 0 { life["contribution_aud"].as_i64().unwrap_or(0) / all_customers } else { 0 };
    // CAC by channel: channel-tagged spend (ex claimable GST) ÷ customers whose first order landed in range via that channel.
    let cac: Vec<(String, i64, i64)> = sqlx::query_as(&format!(
        "WITH firsts AS (SELECT DISTINCT ON (customer_id) customer_id, channel, created_at FROM orders WHERE {PAID}
                         ORDER BY customer_id, created_at),
              newc AS (SELECT channel, count(*) AS n FROM firsts WHERE created_at >= $1 AND created_at < $2 GROUP BY 1),
              spend AS (SELECT channel, sum(amount_aud - CASE WHEN gst_claimable THEN gst_aud ELSE 0 END) AS s
                        FROM expenses WHERE channel IS NOT NULL AND date >= $1::date AND date < $2::date GROUP BY 1)
         SELECT COALESCE(spend.channel, newc.channel), COALESCE(spend.s, 0)::bigint, COALESCE(newc.n, 0)::bigint
         FROM spend FULL OUTER JOIN newc ON newc.channel = spend.channel ORDER BY 2 DESC"
    ))
    .bind(start)
    .bind(end)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let n = orders.max(1);
    let net_rev = p["net_revenue_aud"].as_i64().unwrap_or(0);
    let gross = p["gross_profit_aud"].as_i64().unwrap_or(0);
    let contribution = p["contribution_aud"].as_i64().unwrap_or(0);
    let spend: i64 = cac.iter().map(|c| c.1).sum();
    let new_total: i64 = cac.iter().map(|c| c.2).sum();
    let months = ((end - start).num_days() as f64 / 30.44).max(1.0);
    let monthly_per_customer = if customers > 0 { contribution as f64 / customers as f64 / months } else { 0.0 };
    let payback = (spend > 0 && new_total > 0 && monthly_per_customer > 0.0)
        .then(|| ((spend as f64 / new_total as f64) / monthly_per_customer * 10.0).round() / 10.0);
    let pct = |a: i64, b: i64| if b != 0 { (a as f64 / b as f64 * 1000.0).round() / 10.0 } else { 0.0 };
    Ok(Json(json!({
        "aov_aud": revenue / n,
        "units_per_order": ((units as f64 / n as f64) * 100.0).round() / 100.0,
        "cogs_per_order_aud": cogs / n,
        "gross_margin_pct": pct(gross, net_rev),
        "contribution_per_order_aud": contribution / n,
        "ltv_aud": ltv,
        "repeat_rate_pct": pct(repeaters, all_customers),
        "payback_months": payback,
        "cac_by_channel": cac.iter().map(|c| {
            let cac_aud = if c.2 > 0 { Some(c.1 / c.2) } else { None };
            json!({
                "channel": attribution::label(&c.0), "spend_aud": c.1, "new_customers": c.2, "cac_aud": cac_aud.unwrap_or(0),
                "ltv_cac": cac_aud.filter(|c| *c > 0).map(|c| ((ltv as f64 / c as f64) * 10.0).round() / 10.0),
            })
        }).collect::<Vec<_>>(),
    })))
}

// ── SKU profitability ──────────────────────────────────────────

async fn sku(State(st): State<AppState>, a: AdminUser, Query(q): Query<RangeQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let (_, _, start, end) = bounds(q.from, q.to);
    let mut tx = report_tx(&st).await?;
    let rows: Vec<(Uuid, String, String, Value, i64, i64, i64, i64, i64)> = sqlx::query_as(&format!(
        "WITH fees AS (SELECT order_id, sum(fee) AS fee FROM stripe_balance_txns WHERE order_id IS NOT NULL GROUP BY 1),
              l AS (
                SELECT oi.variant_id, oi.qty, COALESCE(oi.unit_cost_aud, 0) * oi.qty AS cogs,
                       oi.line::numeric * o.total_aud / NULLIF(o.total, 0) AS line_aud,
                       o.discount::numeric * o.total_aud / NULLIF(o.total, 0) * oi.line / NULLIF(o.subtotal, 0) AS disc_aud,
                       COALESCE(fees.fee, 0)::numeric * oi.line / NULLIF(o.subtotal, 0) AS fee_aud
                FROM order_items oi JOIN orders o ON o.id = oi.order_id LEFT JOIN fees ON fees.order_id = o.id
                WHERE o.{PAID} AND o.created_at >= $1 AND o.created_at < $2)
         SELECT v.id, v.sku, p.title, v.options, sum(l.qty)::bigint,
                round(sum((l.line_aud - COALESCE(l.disc_aud, 0)) / 1.1))::bigint,
                sum(l.cogs)::bigint, round(sum(COALESCE(l.fee_aud, 0)))::bigint, round(sum(COALESCE(l.disc_aud, 0) / 1.1))::bigint
         FROM l JOIN variants v ON v.id = l.variant_id JOIN products p ON p.id = v.product_id
         GROUP BY v.id, v.sku, p.title, v.options"
    ))
    .bind(start)
    .bind(end)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let pct = |a: i64, b: i64| if b != 0 { (a as f64 / b as f64 * 1000.0).round() / 10.0 } else { 0.0 };
    let mut items: Vec<Value> = rows
        .iter()
        .map(|r| {
            let gross = r.5 - r.6;
            let contribution = gross - r.7;
            json!({
                "variant_id": r.0, "sku": r.1, "product_title": r.2,
                "variant_label": r.3.as_object().map(|o| o.values().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" / ")).unwrap_or_default(),
                "units": r.4, "net_revenue_aud": r.5, "cogs_aud": r.6, "fees_aud": r.7, "discounts_aud": r.8,
                "gross_margin_aud": gross, "gross_margin_pct": pct(gross, r.5),
                "contribution_aud": contribution, "contribution_pct": pct(contribution, r.5),
            })
        })
        .collect();
    items.sort_by_key(|v| std::cmp::Reverse(v["contribution_aud"].as_i64().unwrap_or(0)));
    Ok(Json(json!({ "items": items })))
}

// ── GST / BAS ──────────────────────────────────────────────────

#[derive(Deserialize)]
struct QuarterQ {
    quarter: Option<String>,
}

fn quarter_bounds(q: Option<&str>) -> AppResult<(String, NaiveDate, NaiveDate)> {
    let today = Utc::now().date_naive();
    let label = q.map(str::to_string).unwrap_or_else(|| format!("{}-Q{}", today.year(), (today.month() - 1) / 3 + 1));
    let (y, n) = label
        .split_once("-Q")
        .and_then(|(y, n)| Some((y.parse::<i32>().ok()?, n.parse::<u32>().ok()?)))
        .filter(|(_, n)| (1..=4).contains(n))
        .ok_or_else(|| AppError::bad("invalid_quarter", "Use YYYY-Qn"))?;
    let from = NaiveDate::from_ymd_opt(y, (n - 1) * 3 + 1, 1).ok_or_else(|| AppError::bad("invalid_quarter", "Use YYYY-Qn"))?;
    let to = from.checked_add_months(Months::new(3)).unwrap_or(from).pred_opt().unwrap_or(from);
    Ok((label, from, to))
}

async fn gst_data(st: &AppState, quarter: Option<&str>) -> AppResult<Value> {
    let (label, from, to) = quarter_bounds(quarter)?;
    let (_, _, start, end) = bounds(Some(from), Some(to));
    let mut tx = report_tx(st).await?;
    let (gst_payable, gst_receivable): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(sum(credit - debit) FILTER (WHERE account = 'gst_payable'), 0)::bigint,
                COALESCE(sum(debit - credit) FILTER (WHERE account = 'gst_receivable'), 0)::bigint
         FROM ledger_entries WHERE at >= $1 AND at < $2",
    )
    .bind(start)
    .bind(end)
    .fetch_one(&mut *tx)
    .await?;
    let lines: Vec<(NaiveDate, String, String, i64, i64)> = sqlx::query_as(&format!(
        "SELECT created_at::date, 'sale', '#' || number, total_aud, round(total_aud / 11.0)::bigint
           FROM orders WHERE {PAID} AND created_at >= $1 AND created_at < $2
         UNION ALL
         SELECT r.decided_at::date, 'refund', '#' || o.number, -r.amount_aud, -round(r.amount_aud / 11.0)::bigint
           FROM refund_requests r JOIN orders o ON o.id = r.order_id
           WHERE r.status = 'processed' AND r.decided_at >= $1 AND r.decided_at < $2
         UNION ALL
         SELECT date, 'expense', supplier || ' — ' || description, amount_aud, CASE WHEN gst_claimable THEN gst_aud ELSE 0 END
           FROM expenses WHERE date >= $1::date AND date < $2::date
         ORDER BY 1"
    ))
    .bind(start)
    .bind(end)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let g1: i64 = lines.iter().filter(|l| l.1 != "expense").map(|l| l.3).sum();
    Ok(json!({
        "quarter": label, "from": from, "to": to,
        "g1_aud": g1, "a1_aud": gst_payable, "b1_aud": gst_receivable, "net_payable_aud": gst_payable - gst_receivable,
        "lines": lines.iter().map(|l| json!({"date": l.0, "type": l.1, "ref": l.2, "amount_aud": l.3, "gst_aud": l.4})).collect::<Vec<_>>(),
    }))
}

async fn gst(State(st): State<AppState>, a: AdminUser, Query(q): Query<QuarterQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    Ok(Json(gst_data(&st, q.quarter.as_deref()).await?))
}

fn dollars(c: i64) -> String {
    format!("{}{}.{:02}", if c < 0 { "-" } else { "" }, c.abs() / 100, c.abs() % 100)
}

fn csv_rows(header: &str, rows: impl IntoIterator<Item = Vec<String>>) -> String {
    let mut out = format!("{header}\n");
    for r in rows {
        out.push_str(&r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

async fn gst_csv(State(st): State<AppState>, a: AdminUser, Query(q): Query<QuarterQ>) -> AppResult<Response> {
    a.require_super()?;
    let d = gst_data(&st, q.quarter.as_deref()).await?;
    let mut rows: Vec<Vec<String>> = d["lines"]
        .as_array()
        .map(|ls| {
            ls.iter()
                .map(|l| vec![
                    l["date"].as_str().unwrap_or_default().into(),
                    l["type"].as_str().unwrap_or_default().into(),
                    l["ref"].as_str().unwrap_or_default().into(),
                    dollars(l["amount_aud"].as_i64().unwrap_or(0)),
                    dollars(l["gst_aud"].as_i64().unwrap_or(0)),
                ])
                .collect()
        })
        .unwrap_or_default();
    for (k, label) in [("g1_aud", "G1 Total sales"), ("a1_aud", "1A GST on sales"), ("b1_aud", "1B GST on purchases"), ("net_payable_aud", "Net GST payable")] {
        rows.push(vec![String::new(), label.into(), String::new(), dollars(d[k].as_i64().unwrap_or(0)), String::new()]);
    }
    Ok(csv_response(&format!("gst-{}.csv", d["quarter"].as_str().unwrap_or("quarter")), csv_rows("date,type,ref,amount_aud,gst_aud", rows)))
}

// ── reconciliation ─────────────────────────────────────────────

async fn reconciliation(State(st): State<AppState>, a: AdminUser, Query(q): Query<RangeQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let (_, _, start, end) = bounds(q.from, q.to);
    let mut tx = report_tx(&st).await?;
    // Card orders vs Stripe charge balance txns. AUD orders must match exactly; FX orders within 3 %.
    let issues: Vec<(String, Option<i64>, Option<String>, Option<i64>, Option<i64>, DateTime<Utc>)> = sqlx::query_as(&format!(
        "WITH o AS (SELECT id, number, total, total_aud, currency, created_at FROM orders
                    WHERE {PAID} AND stripe_payment_intent IS NOT NULL AND created_at >= $1 AND created_at < $2),
              c AS (SELECT id, source_id, amount, order_id, created FROM stripe_balance_txns
                    WHERE type IN ('charge','payment') AND created >= $1 AND created < $2)
         SELECT 'missing_charge', o.number, NULL::text, o.total_aud, NULL::bigint, o.created_at FROM o
           WHERE NOT EXISTS (SELECT 1 FROM stripe_balance_txns t WHERE t.order_id = o.id AND t.type IN ('charge','payment'))
             AND o.created_at < now() - interval '2 days'
         UNION ALL
         SELECT 'missing_order', NULL, c.source_id, NULL, c.amount, c.created FROM c WHERE c.order_id IS NULL
         UNION ALL
         SELECT 'amount_mismatch', o.number, c.source_id, o.total_aud, c.amount, o.created_at FROM o JOIN c ON c.order_id = o.id
           WHERE (o.currency = 'AUD' AND c.amount <> o.total) OR (o.currency <> 'AUD' AND abs(c.amount - o.total_aud) > o.total_aud * 0.03)
         UNION ALL
         SELECT 'refund_unlinked', NULL, t.source_id, NULL, t.amount, t.created FROM stripe_balance_txns t
           WHERE t.type = 'refund' AND t.order_id IS NULL AND t.created >= $1 AND t.created < $2
         UNION ALL
         -- Invoice orders the process never finished (died between Stripe and our commit), or that
         -- failed after Stripe already created an invoice (charge_id = Stripe invoice id).
         SELECT 'invoice_stuck', number, stripe_session, total_aud, NULL::bigint, created_at FROM orders
           WHERE created_at >= $1 AND created_at < $2
             AND ((status = 'pending_invoice' AND created_at < now() - interval '15 minutes')
               OR (status = 'failed' AND stripe_session IS NOT NULL))
         ORDER BY 6 DESC"
    ))
    .bind(start)
    .bind(end)
    .fetch_all(&mut *tx)
    .await?;
    let (orders, charges, matched): (i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT (SELECT count(*) FROM orders WHERE {PAID} AND stripe_payment_intent IS NOT NULL AND created_at >= $1 AND created_at < $2),
                (SELECT count(*) FROM stripe_balance_txns WHERE type IN ('charge','payment') AND created >= $1 AND created < $2),
                (SELECT count(*) FROM orders o JOIN stripe_balance_txns t ON t.order_id = o.id AND t.type IN ('charge','payment')
                  WHERE o.created_at >= $1 AND o.created_at < $2)"
    ))
    .bind(start)
    .bind(end)
    .fetch_one(&mut *tx)
    .await?;
    let payouts: Vec<(String, i64, Option<NaiveDate>, String, i64)> = sqlx::query_as(
        "SELECT p.id, p.amount, p.arrival_date, p.status, (SELECT count(*) FROM stripe_balance_txns t WHERE t.payout_id = p.id)
         FROM payouts p WHERE p.created >= $1 AND p.created < $2 ORDER BY p.arrival_date DESC NULLS LAST",
    )
    .bind(start)
    .bind(end)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let count = |k: &str| issues.iter().filter(|i| i.0 == k).count();
    Ok(Json(json!({
        "summary": {
            "orders": orders, "charges": charges, "matched": matched - count("amount_mismatch") as i64,
            "missing_charge": count("missing_charge"), "missing_order": count("missing_order"),
            "amount_mismatch": count("amount_mismatch"), "refunds_unlinked": count("refund_unlinked"),
            "invoice_stuck": count("invoice_stuck"),
        },
        "issues": issues.iter().map(|i| json!({
            "kind": i.0, "order_number": i.1, "charge_id": i.2, "order_aud": i.3, "charge_aud": i.4, "at": i.5
        })).collect::<Vec<_>>(),
        "payouts": payouts.iter().map(|p| json!({"id": p.0, "amount_aud": p.1, "arrival_date": p.2, "status": p.3, "txn_count": p.4})).collect::<Vec<_>>(),
    })))
}

async fn payout(State(st): State<AppState>, a: AdminUser, Path(id): Path<String>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let (amount, arrival, status): (i64, Option<NaiveDate>, String) =
        sqlx::query_as("SELECT amount, arrival_date, status FROM payouts WHERE id = $1").bind(&id).fetch_optional(&st.db).await?.ok_or(AppError::NotFound)?;
    let txns: Vec<(String, String, i64, i64, i64, Option<i64>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT t.id, t.type, t.amount, t.fee, t.net, o.number, t.created FROM stripe_balance_txns t
         LEFT JOIN orders o ON o.id = t.order_id WHERE t.payout_id = $1 ORDER BY t.created",
    )
    .bind(&id)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({
        "id": id, "amount_aud": amount, "arrival_date": arrival, "status": status,
        "txns": txns.iter().map(|t| json!({"id": t.0, "type": t.1, "amount_aud": t.2, "fee_aud": t.3, "net_aud": t.4, "order_number": t.5, "created": t.6})).collect::<Vec<_>>(),
    })))
}

async fn disputes(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_super()?;
    let rows: Vec<(String, Option<i64>, i64, Option<String>, String, Option<DateTime<Utc>>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT d.id, o.number, COALESCE(d.amount_aud, CASE WHEN upper(d.currency) = 'AUD' THEN d.amount END, 0)::bigint, d.reason, d.status, d.evidence_due_by, d.created FROM disputes d
         LEFT JOIN orders o ON o.id = d.order_id
         ORDER BY (d.status IN ('needs_response','warning_needs_response')) DESC, d.evidence_due_by NULLS LAST, d.created DESC",
    )
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.iter().map(|r| json!({
        "id": r.0, "order_number": r.1, "amount_aud": r.2, "reason": r.3, "status": r.4, "evidence_due_by": r.5, "created": r.6
    })).collect::<Vec<_>>() })))
}

// ── exports ────────────────────────────────────────────────────

async fn export(State(st): State<AppState>, a: AdminUser, Path(kind): Path<String>, Query(q): Query<RangeQ>) -> AppResult<Response> {
    a.require_super()?;
    let (from, to, start, end) = bounds(q.from, q.to);
    let mut tx = report_tx(&st).await?;
    let out = match kind.as_str() {
        "pnl.csv" => {
            let p = pnl_for(&mut tx, start, end).await?;
            let mut rows = vec![];
            for (k, l) in [
                ("revenue_ex_gst_aud", "Revenue (ex GST)"), ("refunds_aud", "Refunds"), ("discounts_aud", "Discounts"),
                ("net_revenue_aud", "Net revenue"), ("cogs_aud", "COGS"), ("gross_profit_aud", "Gross profit"),
                ("stripe_fees_aud", "Stripe fees"), ("shipping_cost_aud", "Shipping cost"), ("commission_aud", "Commission"),
                ("contribution_aud", "Contribution margin"),
            ] {
                rows.push(vec![l.to_string(), dollars(p[k].as_i64().unwrap_or(0))]);
            }
            for e in p["expenses"].as_array().cloned().unwrap_or_default() {
                rows.push(vec![format!("Expense: {}", e["category"].as_str().unwrap_or_default()), dollars(e["amount_aud"].as_i64().unwrap_or(0))]);
            }
            rows.push(vec!["Net profit".into(), dollars(p["net_profit_aud"].as_i64().unwrap_or(0))]);
            csv_rows(&format!("line,amount_aud ({from} to {to})"), rows)
        }
        "ledger.csv" => {
            let rows: Vec<(i64, DateTime<Utc>, String, i64, i64, String, String, Option<String>)> = sqlx::query_as(
                "SELECT id, at, account, debit, credit, source_type, source_id, memo FROM ledger_entries
                 WHERE at >= $1 AND at < $2 ORDER BY at, id",
            )
            .bind(start)
            .bind(end)
            .fetch_all(&mut *tx)
            .await?;
            csv_rows(
                "id,date,account,debit,credit,source_type,source_id,memo",
                rows.into_iter().map(|r| vec![r.0.to_string(), r.1.to_rfc3339(), r.2, dollars(r.3), dollars(r.4), r.5, r.6, r.7.unwrap_or_default()]),
            )
        }
        "expenses.csv" => {
            // Xero "Import bills" columns.
            let rows: Vec<(Uuid, NaiveDate, String, String, String, i64, i64, bool)> = sqlx::query_as(
                "SELECT id, date, supplier, category, description, amount_aud, gst_aud, gst_claimable FROM expenses
                 WHERE date >= $1::date AND date < $2::date ORDER BY date",
            )
            .bind(start)
            .bind(end)
            .fetch_all(&mut *tx)
            .await?;
            csv_rows(
                "*ContactName,*InvoiceNumber,*InvoiceDate,*DueDate,Description,*Quantity,*UnitAmount,*AccountCode,*TaxType,TaxAmount,Currency",
                rows.into_iter().map(|r| vec![
                    if r.2.is_empty() { "Unknown".into() } else { r.2 },
                    format!("EXP-{}", &r.0.to_string()[..8]),
                    r.1.format("%d/%m/%Y").to_string(),
                    r.1.format("%d/%m/%Y").to_string(),
                    r.4,
                    "1".into(),
                    dollars(r.5),
                    r.3,
                    if r.7 && r.6 > 0 { "GST on Expenses".into() } else { "GST Free Expenses".into() },
                    dollars(if r.7 { r.6 } else { 0 }),
                    "AUD".into(),
                ]),
            )
        }
        _ => return Err(AppError::NotFound),
    };
    tx.commit().await?;
    Ok(csv_response(&kind, out))
}

// ── expenses ───────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpenseIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    date: NaiveDate,
    #[serde(default)]
    supplier: String,
    category: String,
    #[serde(default)]
    description: String,
    amount_aud: i64,
    #[serde(default)]
    gst_aud: i64,
    #[serde(default = "yes")]
    gst_claimable: bool,
    channel: Option<String>,
    receipt_url: Option<String>,
    recurring: Option<String>,
}

fn yes() -> bool {
    true
}

const EXPENSE_JSON: &str = "jsonb_build_object('id', id, 'date', date, 'supplier', supplier, 'category', category,
    'description', description, 'amount_aud', amount_aud, 'gst_aud', gst_aud, 'gst_claimable', gst_claimable,
    'channel', channel, 'receipt_url', receipt_url, 'recurring', recurring)";

async fn expense_json(conn: &mut PgConnection, id: Uuid) -> AppResult<Value> {
    let (v,): (Value,) = sqlx::query_as(&format!("SELECT {EXPENSE_JSON} FROM expenses WHERE id = $1"))
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(v)
}

fn check_expense(e: &ExpenseIn) -> AppResult<()> {
    if e.amount_aud <= 0 || e.gst_aud < 0 || e.gst_aud > e.amount_aud {
        return Err(AppError::bad("invalid_amount", "Amount must be positive and GST ≤ amount"));
    }
    if e.recurring.as_deref().is_some_and(|r| r != "monthly") {
        return Err(AppError::bad("invalid_recurring", "Recurring must be monthly or empty"));
    }
    if e.receipt_url.as_deref().is_some_and(|u| !(u.starts_with("https://") || u.starts_with("/api/uploads/"))) {
        return Err(AppError::bad("invalid_url", "Receipt must be an uploaded file or https link"));
    }
    Ok(())
}

/// Lines for an expense: Dr expense:<cat> (ex claimable GST), Dr gst_receivable, Cr bank. `sign` −1 reverses.
fn expense_lines(cat: &str, amount: i64, gst: i64, claimable: bool, sign: i64) -> (String, i64, i64, i64) {
    let g = if claimable { gst } else { 0 };
    (ledger::expense_account(cat), (amount - g) * sign, g * sign, -amount * sign)
}

pub async fn post_expense(conn: &mut PgConnection, id: Uuid, v: &Value, sign: i64, memo: &str) -> AppResult<()> {
    let (acct, exp, gst, bank) = expense_lines(
        v["category"].as_str().unwrap_or("Other"),
        v["amount_aud"].as_i64().unwrap_or(0),
        v["gst_aud"].as_i64().unwrap_or(0),
        v["gst_claimable"].as_bool().unwrap_or(true),
        sign,
    );
    let at = v["date"].as_str().and_then(|d| d.parse::<NaiveDate>().ok()).and_then(|d| d.and_hms_opt(12, 0, 0)).map(|d| d.and_utc());
    ledger::post(conn, "expense", &id.to_string(), at, memo, &[(&acct, exp), (ledger::GST_RECEIVABLE, gst), (ledger::BANK, bank)]).await
}

async fn list_expenses(State(st): State<AppState>, a: AdminUser, Query(q): Query<RangeQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let (_, _, start, end) = bounds(q.from, q.to);
    let rows: Vec<(Value, i64)> = sqlx::query_as(&format!(
        "SELECT {EXPENSE_JSON}, amount_aud FROM expenses WHERE date >= $1::date AND date < $2::date
           AND ($3::text IS NULL OR category = $3) ORDER BY date DESC LIMIT 1000"
    ))
    .bind(start)
    .bind(end)
    .bind(q.category.as_deref().filter(|c| !c.is_empty()))
    .fetch_all(&st.db)
    .await?;
    let sum: i64 = rows.iter().map(|r| r.1).sum();
    Ok(Json(json!({ "total": rows.len(), "sum_aud": sum, "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn get_expense(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let mut c = st.db.acquire().await?;
    Ok(Json(expense_json(&mut c, id).await?))
}

async fn create_expense(State(st): State<AppState>, a: AdminUser, Json(e): Json<ExpenseIn>) -> AppResult<Json<Value>> {
    a.require_super()?;
    check_expense(&e)?;
    let mut tx = st.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO expenses (date, supplier, category, description, amount_aud, gst_aud, gst_claimable, channel, receipt_url, recurring, created_by)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING id",
    )
    .bind(e.date)
    .bind(e.supplier.trim())
    .bind(&e.category)
    .bind(e.description.trim())
    .bind(e.amount_aud)
    .bind(e.gst_aud)
    .bind(e.gst_claimable)
    .bind(e.channel.as_deref().filter(|c| !c.is_empty()))
    .bind(&e.receipt_url)
    .bind(&e.recurring)
    .bind(&a.email)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => AppError::bad("invalid_category", "Unknown expense category"),
        _ => e.into(),
    })?;
    let after = expense_json(&mut tx, id).await?;
    post_expense(&mut tx, id, &after, 1, "Expense").await?;
    audit::record(&mut tx, &a.ctx(), "expense.create", "expense", Some(id.to_string()), None, Some(after)).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id })))
}

async fn update_expense(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(e): Json<ExpenseIn>) -> AppResult<Json<Value>> {
    a.require_super()?;
    check_expense(&e)?;
    let mut tx = st.db.begin().await?;
    let before = expense_json(&mut tx, id).await?;
    sqlx::query(
        "UPDATE expenses SET date=$2, supplier=$3, category=$4, description=$5, amount_aud=$6, gst_aud=$7, gst_claimable=$8,
           channel=$9, receipt_url=$10, recurring=$11 WHERE id=$1",
    )
    .bind(id)
    .bind(e.date)
    .bind(e.supplier.trim())
    .bind(&e.category)
    .bind(e.description.trim())
    .bind(e.amount_aud)
    .bind(e.gst_aud)
    .bind(e.gst_claimable)
    .bind(e.channel.as_deref().filter(|c| !c.is_empty()))
    .bind(&e.receipt_url)
    .bind(&e.recurring)
    .execute(&mut *tx)
    .await?;
    let after = expense_json(&mut tx, id).await?;
    // Ledger is append-only: reverse the old posting, post the new one.
    post_expense(&mut tx, id, &before, -1, "Expense edited (reversal)").await?;
    post_expense(&mut tx, id, &after, 1, "Expense edited").await?;
    audit::record(&mut tx, &a.ctx(), "expense.update", "expense", Some(id.to_string()), Some(before), Some(after)).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id })))
}

async fn delete_expense(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let mut tx = st.db.begin().await?;
    let before = expense_json(&mut tx, id).await?;
    post_expense(&mut tx, id, &before, -1, "Expense deleted (reversal)").await?;
    sqlx::query("DELETE FROM expenses WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "expense.delete", "expense", Some(id.to_string()), Some(before), None).await?;
    tx.commit().await?;
    Ok(ok())
}

async fn categories(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_super()?;
    let rows: Vec<(String,)> = sqlx::query_as("SELECT name FROM expense_categories ORDER BY sort, name").fetch_all(&st.db).await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

/// Daily: roll monthly recurring expenses forward (the newest copy carries the `monthly` flag).
pub async fn roll_recurring(st: &AppState) -> AppResult<()> {
    let due: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM expenses WHERE recurring = 'monthly' AND (date + interval '1 month')::date <= current_date",
    )
    .fetch_all(&st.db)
    .await?;
    for (id,) in due {
        let mut tx = st.db.begin().await?;
        let (nid,): (Uuid,) = sqlx::query_as(
            "INSERT INTO expenses (date, supplier, category, description, amount_aud, gst_aud, gst_claimable, channel, receipt_url, recurring, created_by)
             SELECT (date + interval '1 month')::date, supplier, category, description, amount_aud, gst_aud, gst_claimable, channel, NULL, 'monthly', 'system'
             FROM expenses WHERE id = $1 RETURNING id",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("UPDATE expenses SET recurring = NULL WHERE id = $1").bind(id).execute(&mut *tx).await?;
        let v = expense_json(&mut tx, nid).await?;
        post_expense(&mut tx, nid, &v, 1, "Recurring expense").await?;
        audit::record(&mut tx, &crate::audit::AuditCtx::system(), "expense.create", "expense", Some(nid.to_string()), None, Some(v)).await?;
        tx.commit().await?;
    }
    Ok(())
}
