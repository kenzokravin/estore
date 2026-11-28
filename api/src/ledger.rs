//! Double-entry ledger (FINANCE.md #20). All amounts AUD cents. Lines are signed: + debit, − credit.
//! Every posting must balance; zero lines are dropped. `ledger_entries` is append-only — corrections
//! are reversing postings.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

use crate::error::{AppError, AppResult};

pub const SALES: &str = "sales";
pub const GST_PAYABLE: &str = "gst_payable";
pub const GST_RECEIVABLE: &str = "gst_receivable";
pub const DISCOUNTS: &str = "discounts";
pub const REFUNDS: &str = "refunds";
pub const COGS: &str = "cogs";
pub const INVENTORY: &str = "inventory";
pub const STRIPE_FEES: &str = "stripe_fees";
pub const SHIPPING_COST: &str = "shipping_cost";
pub const COMMISSION: &str = "commission";
pub const COMMISSION_PAYABLE: &str = "commission_payable";
pub const STRIPE_BALANCE: &str = "stripe_balance";
pub const ACCOUNTS_RECEIVABLE: &str = "accounts_receivable";
pub const BANK: &str = "bank";

pub fn expense_account(category: &str) -> String {
    format!("expense:{category}")
}

/// GST component of a GST-inclusive amount (1/11), rounded half away from zero.
pub fn gst_of(inc: i64) -> i64 {
    (inc as f64 / 11.0).round() as i64
}

pub async fn post(
    conn: &mut PgConnection,
    source_type: &str,
    source_id: &str,
    at: Option<DateTime<Utc>>,
    memo: &str,
    lines: &[(&str, i64)],
) -> AppResult<()> {
    let lines: Vec<(&str, i64)> = lines.iter().copied().filter(|(_, a)| *a != 0).collect();
    if lines.is_empty() {
        return Ok(());
    }
    let sum: i64 = lines.iter().map(|(_, a)| a).sum();
    if sum != 0 {
        return Err(AppError::Other(anyhow::anyhow!("unbalanced ledger posting {source_type}/{source_id}: {sum} ({lines:?})")));
    }
    let at = at.unwrap_or_else(Utc::now);
    for (account, amount) in lines {
        sqlx::query(
            "INSERT INTO ledger_entries (at, account, debit, credit, source_type, source_id, memo) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(at)
        .bind(account)
        .bind(amount.max(0))
        .bind((-amount).max(0))
        .bind(source_type)
        .bind(source_id)
        .bind(memo)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Order paid. `gross_aud` = items + shipping before discount (inc GST), `discount_aud` inc GST,
/// `cash_account` = stripe_balance (card) or accounts_receivable (invoice).
pub fn order_lines(gross_aud: i64, discount_aud: i64, cash_account: &'static str) -> Vec<(&'static str, i64)> {
    let total = gross_aud - discount_aud;
    let gst = gst_of(total);
    let disc_ex = discount_aud - gst_of(discount_aud);
    let sales = total + disc_ex - gst;
    vec![(cash_account, total), (DISCOUNTS, disc_ex), (SALES, -sales), (GST_PAYABLE, -gst)]
}

/// Refund of `amount_aud` (inc GST) back to the card.
pub fn refund_lines(amount_aud: i64) -> Vec<(&'static str, i64)> {
    let gst = gst_of(amount_aud);
    vec![(REFUNDS, amount_aud - gst), (GST_PAYABLE, gst), (STRIPE_BALANCE, -amount_aud)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_posting_balances() {
        for (g, d) in [(15990, 0), (19990, 1999), (995, 995), (12345, 678)] {
            let l = order_lines(g, d, STRIPE_BALANCE);
            assert_eq!(l.iter().map(|x| x.1).sum::<i64>(), 0, "{g}/{d}");
        }
        let r = refund_lines(5995);
        assert_eq!(r.iter().map(|x| x.1).sum::<i64>(), 0);
        assert_eq!(gst_of(11000), 1000);
    }
}
