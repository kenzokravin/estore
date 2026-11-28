//! Key/value settings (jsonb). Defaults live here so a fresh DB works.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::error::AppResult;

pub async fn get(db: &PgPool, key: &str) -> AppResult<Option<Value>> {
    let row: Option<(Value,)> = sqlx::query_as("SELECT value FROM settings WHERE key = $1")
        .bind(key)
        .fetch_optional(db)
        .await?;
    Ok(row.map(|r| r.0))
}

pub async fn all(db: &PgPool) -> AppResult<Value> {
    let rows: Vec<(String, Value)> = sqlx::query_as("SELECT key, value FROM settings ORDER BY key").fetch_all(db).await?;
    Ok(Value::Object(rows.into_iter().collect()))
}

/// AUD minor amounts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shipping {
    pub standard: i64,
    pub express: i64,
    pub free_threshold: i64,
    pub operator_flat: i64,
}

impl Default for Shipping {
    fn default() -> Self {
        Self { standard: 995, express: 1495, free_threshold: 15000, operator_flat: 0 }
    }
}

pub async fn shipping(db: &PgPool) -> AppResult<Shipping> {
    Ok(get(db, "shipping").await?.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default())
}

/// Finance / sales / refund policy settings (phase 2). Stored under key `finance`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Finance {
    pub refund_auto_approve_max_aud: i64,
    pub refund_repeat_threshold: i64,
    pub stripe_fee_pct: f64,
    pub stripe_fee_fixed_aud: i64,
    pub est_shipping_cost_aud: i64,
    pub target_margin_pct: f64,
    pub low_stock_email: Option<String>,
}

impl Default for Finance {
    fn default() -> Self {
        Self {
            refund_auto_approve_max_aud: 15000,
            refund_repeat_threshold: 3,
            stripe_fee_pct: 1.75,
            stripe_fee_fixed_aud: 30,
            est_shipping_cost_aud: 900,
            target_margin_pct: 15.0,
            low_stock_email: None,
        }
    }
}

pub const FINANCE_KEYS: [&str; 7] = [
    "refund_auto_approve_max_aud",
    "refund_repeat_threshold",
    "stripe_fee_pct",
    "stripe_fee_fixed_aud",
    "est_shipping_cost_aud",
    "target_margin_pct",
    "low_stock_email",
];

pub async fn finance(db: &PgPool) -> AppResult<Finance> {
    Ok(get(db, "finance").await?.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default())
}

pub fn defaults() -> Vec<(&'static str, Value)> {
    vec![
        (
            "socials",
            json!({"instagram": "#", "youtube": "#", "facebook": "#", "tiktok": "#"}),
        ),
        ("abn", json!("00 000 000 000")),
        ("shipping", serde_json::to_value(Shipping::default()).unwrap_or_default()),
        ("store", json!({"name": "Southstar", "domain": "southstar.com.au", "email": "hello@southstar.com.au", "returns_days": 30})),
        ("affiliate_defaults", json!({"buyer_discount_pct": 10, "commission_pct": 10, "cookie_days": 30, "hold_days": 30})),
        ("welcome_code", json!("WELCOME10")),
        ("finance", serde_json::to_value(Finance::default()).unwrap_or_default()),
    ]
}
