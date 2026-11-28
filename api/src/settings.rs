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
    ]
}
