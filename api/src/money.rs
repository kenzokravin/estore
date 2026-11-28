//! Money: integer minor units + ISO currency. AUD is the base.
//! Resolution order for a non-AUD price: `variant_prices` override > FX convert + nice rounding.

use std::collections::HashMap;

use serde::Serialize;
use sqlx::PgPool;

pub const BASE: &str = "AUD";
pub const SUPPORTED: [&str; 15] =
    ["AUD", "NZD", "JPY", "SGD", "HKD", "KRW", "EUR", "USD", "CAD", "GBP", "THB", "MYR", "IDR", "PHP", "TWD"];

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
        "THB" => "฿",
        "MYR" => "RM ",
        "IDR" => "Rp ",
        "PHP" => "₱",
        "TWD" => "NT$",
        _ => "",
    }
}

/// Stripe charges IDR and TWD in whole units even though its API treats them as two-decimal: the
/// amount (minor units) must be a multiple of 100. We store them with 2 decimals like Stripe does.
pub fn whole_units_only(currency: &str) -> bool {
    matches!(currency, "IDR" | "TWD")
}

/// Stripe minimum charge per currency, in minor units (stripe.com/docs/currencies#minimum-and-maximum-charge-amounts;
/// currencies Stripe doesn't list use ≈ US$0.50, rounded up to a whole unit).
pub fn stripe_minimum(currency: &str) -> i64 {
    match currency {
        "GBP" => 30,
        "HKD" => 400,
        "JPY" => 50,
        "KRW" => 700,
        "THB" => 1000,
        "MYR" => 200,
        "IDR" => 800_000,
        "PHP" => 3000,
        "TWD" => 2000,
        _ => 50, // AUD NZD SGD EUR USD CAD
    }
}

/// Our minor units → the amount Stripe expects (S1: same number we priced, never re-derived).
/// Zero-decimal currencies (JPY, KRW) are already whole; IDR/TWD are rounded to whole units
/// (nice prices already are). `Err` if the total is below Stripe's minimum charge.
pub fn stripe_amount(minor: i64, currency: &str) -> Result<i64, String> {
    let amt = if whole_units_only(currency) { (minor + 50).div_euclid(100) * 100 } else { minor };
    let min = stripe_minimum(currency);
    if amt < min {
        return Err(format!("The minimum card payment in {currency} is {}", format(min, currency)));
    }
    Ok(amt)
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
    match (decimals(currency), currency) {
        (0, _) => format!("{neg}{sym}{}", group(abs)),
        // Rupiah groups with dots ("Rp 1.290.000"); IDR/TWD are whole units only.
        (_, "IDR") => format!("{neg}{sym}{}", group((abs + 50) / 100).replace(',', ".")),
        (_, "TWD") => format!("{neg}{sym}{}", group((abs + 50) / 100)),
        // Baht, ringgit, peso: show cents only when there are some (฿1,290 · ฿1,290.50).
        (_, "THB" | "MYR" | "PHP") if abs.is_multiple_of(100) => format!("{neg}{sym}{}", group(abs / 100)),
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
/// HKD → whole dollar up, THB/PHP/TWD → …90 (฿1,290, ₱3,490, NT$2,690), MYR → …9 (RM 189),
/// IDR → …90.000 (Rp 1.290.000), others → whole unit up minus 5 (x.95).
pub fn nice(minor: i64, currency: &str) -> i64 {
    if minor <= 0 {
        return minor;
    }
    // Whole major units, rounded up.
    let major = (minor + 99) / 100;
    let up = |n: i64, step: i64| (n + step - 1) / step * step;
    match currency {
        "JPY" => ((minor + 50) / 100).max(1) * 100,
        "KRW" => ((minor + 500) / 1000).max(1) * 1000,
        "HKD" => (minor + 99) / 100 * 100,
        "THB" | "PHP" | "TWD" => (if major >= 100 { up(major, 100) - 10 } else { (up(major, 10) - 1).max(1) }) * 100,
        "MYR" => (if major >= 10 { up(major, 10) - 1 } else { major }) * 100,
        "IDR" => (if major >= 100_000 { up(major, 100_000) - 10_000 } else { up(major, 1_000) }) * 100,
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
    fn apac_rounding_and_format() {
        // Examples from PLAN 50.
        assert_eq!(nice(125_340, "THB"), 129_000);
        assert_eq!(format(129_000, "THB"), "฿1,290");
        assert_eq!(format(129_050, "THB"), "฿1,290.50");
        assert_eq!(nice(18_320, "MYR"), 18_900);
        assert_eq!(format(18_900, "MYR"), "RM 189");
        assert_eq!(nice(125_100_000, "IDR"), 129_000_000);
        assert_eq!(format(129_000_000, "IDR"), "Rp 1.290.000");
        assert_eq!(nice(341_200, "PHP"), 349_000);
        assert_eq!(format(349_000, "PHP"), "₱3,490");
        assert_eq!(nice(261_100, "TWD"), 269_000);
        assert_eq!(format(269_000, "TWD"), "NT$2,690");
        // Small amounts stay sensible.
        assert_eq!(nice(4_310, "THB"), 4_900);
        assert_eq!(nice(820, "MYR"), 900);
        assert_eq!(nice(4_200_000, "IDR"), 4_200_000);
        // Every APAC nice price is a whole unit (Stripe IDR/TWD rule).
        for c in ["THB", "MYR", "IDR", "PHP", "TWD"] {
            for raw in [1, 99, 12_345, 987_654, 123_456_789] {
                assert_eq!(nice(raw, c) % 100, 0, "{c} {raw}");
                assert!(nice(raw, c) > 0);
            }
        }
        let fx = Fx([("THB".to_string(), 23.0), ("IDR".to_string(), 10_500.0)].into_iter().collect());
        assert_eq!(fx.convert(8995, "THB"), 209_000); // 8995 → ฿2,068.85 → ฿2,090
        assert_eq!(fx.convert(8995, "IDR"), 99_000_000); // → Rp 944.475 → Rp 990.000
    }

    #[test]
    fn stripe_amounts() {
        // Zero-decimal and two-decimal currencies pass through.
        assert_eq!(stripe_amount(8800, "JPY"), Ok(8800));
        assert_eq!(stripe_amount(120_000, "KRW"), Ok(120_000));
        assert_eq!(stripe_amount(8995, "AUD"), Ok(8995));
        assert_eq!(stripe_amount(129_050, "THB"), Ok(129_050));
        // IDR / TWD: whole units only (multiple of 100 minor units).
        assert_eq!(stripe_amount(129_000_049, "IDR"), Ok(129_000_000));
        assert_eq!(stripe_amount(269_050, "TWD"), Ok(269_100));
        assert_eq!(stripe_amount(269_000, "TWD"), Ok(269_000));
        // Minimum charge per currency.
        assert!(stripe_amount(49, "AUD").is_err());
        assert!(stripe_amount(50, "AUD").is_ok());
        assert!(stripe_amount(29, "GBP").is_err());
        assert!(stripe_amount(399, "HKD").is_err());
        assert!(stripe_amount(49, "JPY").is_err());
        assert!(stripe_amount(999, "THB").is_err());
        assert!(stripe_amount(199, "MYR").is_err());
        assert!(stripe_amount(700_000, "IDR").is_err());
        assert!(stripe_amount(2_999, "PHP").is_err());
        assert!(stripe_amount(1_900, "TWD").is_err());
        assert!(stripe_amount(2_000, "TWD").is_ok());
        assert_eq!(stripe_amount(10, "AUD").unwrap_err(), "The minimum card payment in AUD is $0.50");
    }

    #[test]
    fn converts() {
        let fx = Fx([("JPY".to_string(), 98.0)].into_iter().collect());
        assert_eq!(fx.convert(8995, "JPY"), 8800);
        assert_eq!(fx.convert(8995, "AUD"), 8995);
    }
}
