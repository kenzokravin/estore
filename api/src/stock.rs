//! Stock movements + landed cost. Stock = Σ movements, cached on `variants.stock` in the same tx.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::AppResult;

pub struct Move<'a> {
    pub variant_id: Uuid,
    pub qty: i32,
    pub reason: &'a str,
    pub ref_type: Option<&'a str>,
    pub ref_id: Option<String>,
    pub unit_cost_aud: Option<i64>,
    pub note: Option<&'a str>,
    pub actor: &'a str,
}

/// Record a movement and apply it to the cached stock level.
pub async fn apply(conn: &mut PgConnection, m: Move<'_>) -> AppResult<i32> {
    record(conn, &m).await?;
    let (stock,): (i32,) = sqlx::query_as("UPDATE variants SET stock = stock + $2 WHERE id = $1 RETURNING stock")
        .bind(m.variant_id)
        .bind(m.qty)
        .fetch_one(&mut *conn)
        .await?;
    Ok(stock)
}

/// Record only (caller already set `variants.stock`, e.g. product editor stock field).
pub async fn record(conn: &mut PgConnection, m: &Move<'_>) -> AppResult<()> {
    if m.qty == 0 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO stock_movements (variant_id, qty, reason, ref_type, ref_id, unit_cost_aud, note, actor)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(m.variant_id)
    .bind(m.qty)
    .bind(m.reason)
    .bind(m.ref_type)
    .bind(&m.ref_id)
    .bind(m.unit_cost_aud)
    .bind(m.note)
    .bind(m.actor)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Effective unit cost (AUD cents): manual override, else weighted average, else 0.
pub async fn unit_costs(conn: &mut PgConnection, ids: &[Uuid]) -> AppResult<std::collections::HashMap<Uuid, i64>> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT variant_id, COALESCE(manual_cost_aud, avg_cost_aud) FROM variant_costs WHERE variant_id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Landed unit cost in AUD cents (API_CONTRACT phase 2):
/// `(unit_cost + extras × (unit_cost × qty / Σ unit_cost × qty) / qty) × fx_to_aud`, ×100 for zero-decimal currencies.
pub fn landed_unit_aud(unit_cost: i64, qty_ordered: i64, goods_total: i64, extras: i64, fx_to_aud: f64, currency: &str) -> i64 {
    let share = if goods_total > 0 { (unit_cost * qty_ordered) as f64 / goods_total as f64 } else { 0.0 };
    let per_unit_extra = if qty_ordered > 0 { extras as f64 * share / qty_ordered as f64 } else { 0.0 };
    let scale = if crate::money::decimals(currency) == 0 { 100.0 } else { 1.0 };
    ((unit_cost as f64 + per_unit_extra) * fx_to_aud * scale).round() as i64
}

/// Weighted average on receive (FINANCE.md #19).
pub fn weighted_avg(old_qty: i64, old_avg: i64, recv_qty: i64, landed: i64) -> i64 {
    let old_qty = old_qty.max(0);
    if old_qty + recv_qty <= 0 {
        return landed;
    }
    ((old_qty * old_avg + recv_qty * landed) as f64 / (old_qty + recv_qty) as f64).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landed_cost() {
        // 2 lines: 10×$20 and 10×$30 (goods $500), $100 extras → line A gets 40% = $40 over 10 = $4/unit.
        assert_eq!(landed_unit_aud(2000, 10, 50000, 10000, 1.0, "AUD"), 2400);
        // USD at 1.5 AUD.
        assert_eq!(landed_unit_aud(1000, 5, 5000, 0, 1.5, "USD"), 1500);
        // JPY ¥1000 at 0.0102 → A$10.20.
        assert_eq!(landed_unit_aud(1000, 1, 1000, 0, 0.0102, "JPY"), 1020);
        assert_eq!(weighted_avg(10, 2000, 10, 3000), 2500);
        assert_eq!(weighted_avg(-3, 2000, 10, 3000), 3000);
    }
}
