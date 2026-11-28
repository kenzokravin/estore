//! Money: integer minor units + ISO currency. AUD is the base.
//! Resolution order for a non-AUD price: `variant_prices` override > FX convert + nice rounding.

use std::collections::HashMap;

use serde::Serialize;
use sqlx::PgPool;

pub const BASE: &str = "AUD";
pub const SUPPORTED: [&str; 10] = ["AUD", "NZD", "JPY", "SGD", "HKD", "KRW", "EUR", "USD", "CAD", "GBP"];

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Money {
    pub amount: i64,
    pub currency: String,
    pub formatted: String,
}

impl Money {
    pub fn new(amount: i64, currency: &str) -> Self {
        Self { amount, currency: currency.to_string(), formatted: format(amount, currency) }
    }
}

pub fn normalize(currency: Option<&str>) -> String {
    let c = currency.unwrap_or(BASE).trim().to_ascii_uppercase();
    if SUPPORTED.contains(&c.as_str()) { c } else { BASE.to_string() }
}

/// Number of minor-unit decimals.
pub fn decimals(currency: &str) -> u32 {
    match currency {
        "JPY" | "KRW" => 0,
        _ => 2,
    }
}

fn symbol(currency: &str) -> &'static str {
    match currency {
        "AUD" => "$",
        "NZD" => "NZ$",
        "USD" => "US$",
        "CAD" => "CA$",
        "SGD" => "S$",
        "HKD" => "HK$",
        "EUR" => "€",
        "GBP" => "£",
        "JPY" => "¥",
        "KRW" => "₩",
        _ => "",
    }
}

fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn format(amount: i64, currency: &str) -> String {
    let neg = if amount < 0 { "-" } else { "" };
    let abs = amount.unsigned_abs();
    let sym = symbol(currency);
    match decimals(currency) {
        0 => format!("{neg}{sym}{}", group(abs)),
        _ => format!("{neg}{sym}{}.{:02}", group(abs / 100), abs % 100),
    }
}

/// FX table: 1 AUD = rate × currency.
#[derive(Debug, Clone, Default)]
pub struct Fx(pub HashMap<String, f64>);

impl Fx {
    pub async fn load(db: &PgPool) -> sqlx::Result<Self> {
        let rows: Vec<(String, f64)> = sqlx::query_as("SELECT currency, rate FROM fx_rates").fetch_all(db).await?;
        Ok(Self(rows.into_iter().collect()))
    }

    pub async fn load_conn(conn: &mut sqlx::PgConnection) -> sqlx::Result<Self> {
        let rows: Vec<(String, f64)> = sqlx::query_as("SELECT currency, rate FROM fx_rates").fetch_all(conn).await?;
        Ok(Self(rows.into_iter().collect()))
    }

    pub fn rate(&self, currency: &str) -> f64 {
        if currency == BASE {
            return 1.0;
        }
        *self.0.get(currency).unwrap_or(&1.0)
    }

    /// Raw conversion AUD minor → target minor (no rounding to "nice").
    pub fn convert_raw(&self, aud_minor: i64, currency: &str) -> i64 {
        if currency == BASE {
            return aud_minor;
        }
        let major = aud_minor as f64 / 100.0 * self.rate(currency);
        (major * 10f64.powi(decimals(currency) as i32)).round() as i64
    }

    /// Convert and round to a "nice" retail price.
    pub fn convert(&self, aud_minor: i64, currency: &str) -> i64 {
        if currency == BASE {
            return aud_minor;
        }
        nice(self.convert_raw(aud_minor, currency), currency)
    }

    /// Target minor → AUD minor (for reporting).
    pub fn to_aud(&self, minor: i64, currency: &str) -> i64 {
        if currency == BASE {
            return minor;
        }
        let major = minor as f64 / 10f64.powi(decimals(currency) as i32);
        (major / self.rate(currency) * 100.0).round() as i64
    }
}

/// Nice retail rounding: JPY → nearest ¥100, KRW → nearest ₩1,000,
/// HKD → whole dollar up, others → whole unit up minus 5 (x.95).
pub fn nice(minor: i64, currency: &str) -> i64 {
    if minor <= 0 {
        return minor;
    }
    match currency {
        "JPY" => ((minor + 50) / 100).max(1) * 100,
        "KRW" => ((minor + 500) / 1000).max(1) * 1000,
        "HKD" => (minor + 99) / 100 * 100,
        _ => {
            let whole = (minor + 99) / 100 * 100;
            whole - 5
        }
    }
}

/// Resolve a variant price in `currency`. `override_` = (price, compare_at) from `variant_prices`.
pub fn resolve(
    fx: &Fx,
    aud_price: i64,
    aud_compare: Option<i64>,
    override_: Option<(i64, Option<i64>)>,
    currency: &str,
) -> (Money, Option<Money>) {
    if let Some((p, c)) = override_ {
        return (Money::new(p, currency), c.map(|c| Money::new(c, currency)));
    }
    let p = fx.convert(aud_price, currency);
    let c = aud_compare.map(|c| Money::new(fx.convert(c, currency), currency));
    (Money::new(p, currency), c)
}

/// A live sale applying to a variant (from `sale_variant_snapshot` ⋈ live `sales`).
#[derive(Debug, Clone)]
pub struct SaleRule {
    pub sale_id: uuid::Uuid,
    pub kind: String, // percent | fixed | set_price
    pub value: i64,   // percent or AUD cents
    pub block_codes: bool,
}

/// Sale price in `currency`, derived from the list price in that currency, nice-rounded (FINANCE.md #23).
pub fn sale_amount(fx: &Fx, list: i64, kind: &str, value: i64, currency: &str) -> i64 {
    let raw = match kind {
        "percent" => list * (100 - value.clamp(0, 90)) / 100,
        "fixed" => list - fx.convert_raw(value, currency),
        _ => fx.convert_raw(value, currency),
    }
    .max(0);
    let rounded = if kind == "set_price" && currency == BASE { raw } else { nice(raw, currency) };
    rounded.min(list)
}

/// Effective price = min(list/override, operator contract, live sales). Never stacks.
#[derive(Debug, Clone)]
pub struct Effective {
    pub price: i64,
    pub compare_at: Option<i64>,
    pub sale: Option<SaleRule>,
}

pub fn effective(
    fx: &Fx,
    list: i64,
    list_compare: Option<i64>,
    contract: Option<i64>,
    sales: &[SaleRule],
    currency: &str,
) -> Effective {
    let base = contract.map_or(list, |c| c.min(list));
    let best_sale = sales
        .iter()
        .map(|s| (sale_amount(fx, list, &s.kind, s.value, currency), s))
        .min_by_key(|(p, _)| *p)
        .filter(|(p, _)| *p < base);
    match best_sale {
        Some((p, s)) => Effective { price: p, compare_at: Some(list), sale: Some(s.clone()) },
        None if base < list => Effective { price: base, compare_at: Some(list), sale: None },
        None => Effective { price: list, compare_at: list_compare.filter(|c| *c > list), sale: None },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(format(8995, "AUD"), "$89.95");
        assert_eq!(format(8800, "JPY"), "¥8,800");
        assert_eq!(format(123456789, "USD"), "US$1,234,567.89");
        assert_eq!(format(120000, "KRW"), "₩120,000");
    }

    #[test]
    fn nice_rounding() {
        assert_eq!(nice(5862, "USD"), 5895);
        assert_eq!(nice(5800, "USD"), 5795);
        assert_eq!(nice(8817, "JPY"), 8800);
        assert_eq!(nice(81234, "KRW"), 81000);
        assert_eq!(nice(45012, "HKD"), 45100);
    }

    #[test]
    fn effective_price() {
        let fx = Fx([("USD".to_string(), 0.65)].into_iter().collect());
        let s = |kind: &str, value| SaleRule { sale_id: uuid::Uuid::nil(), kind: kind.into(), value, block_codes: true };
        // 20% off $89.95 → $71.95, compare-at = list.
        let e = effective(&fx, 8995, None, None, &[s("percent", 20)], "AUD");
        assert_eq!((e.price, e.compare_at), (7195, Some(8995)));
        // Contract cheaper than sale → contract wins, no sale attached.
        let e = effective(&fx, 8995, None, Some(6000), &[s("percent", 20)], "AUD");
        assert_eq!((e.price, e.sale.is_none()), (6000, true));
        // Lowest of two sales wins.
        let e = effective(&fx, 10000, None, None, &[s("percent", 10), s("set_price", 5000)], "AUD");
        assert_eq!(e.price, 5000);
        // No sale: keep original compare-at.
        let e = effective(&fx, 10995, Some(12995), None, &[], "AUD");
        assert_eq!((e.price, e.compare_at), (10995, Some(12995)));
        // USD fixed $10 off US$58.95 → 58.95 − 6.50 = 52.45 → nice 52.95.
        assert_eq!(sale_amount(&fx, 5895, "fixed", 1000, "USD"), 5295);
    }

    #[test]
    fn converts() {
        let fx = Fx([("JPY".to_string(), 98.0)].into_iter().collect());
        assert_eq!(fx.convert(8995, "JPY"), 8800);
        assert_eq!(fx.convert(8995, "AUD"), 8995);
    }
}
