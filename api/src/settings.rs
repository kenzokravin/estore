//! Key/value settings (jsonb). Defaults live here so a fresh DB works.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::error::{AppError, AppResult};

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
        ("sessions", serde_json::to_value(Sessions::default()).unwrap_or_default()),
        ("pause", serde_json::to_value(Pause::default()).unwrap_or_default()),
    ]
}

/// Store pause (PLAN 66): the storefront shows a holding page (statement + newsletter signup) and
/// every purchase path refuses with 503 `store_paused`. Admins still see the real site.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Pause {
    pub enabled: bool,
    pub headline: String,
    pub message: String,
    pub newsletter: bool,
}

impl Default for Pause {
    fn default() -> Self {
        Self {
            enabled: false,
            headline: "Back Soon".into(),
            message: "We're getting the next drop ready. Join the list to hear first when we reopen.".into(),
            newsletter: true,
        }
    }
}

impl Pause {
    pub fn valid(&self) -> bool {
        let ok = |s: &str, max: usize| s.chars().count() <= max && !s.chars().any(|c| c.is_control() && c != '\n');
        !self.headline.trim().is_empty() && ok(&self.headline, 80) && ok(&self.message, 600)
    }
}

pub async fn pause(db: &PgPool) -> AppResult<Pause> {
    Ok(get(db, "pause").await?.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default())
}

/// Purchase paths call this first.
pub async fn ensure_open(db: &PgPool) -> AppResult<()> {
    if pause(db).await?.enabled {
        return Err(AppError::Unavailable("store_paused", "The store is paused right now — orders are closed. Please check back soon.".into()));
    }
    Ok(())
}

/// Session policy (SECURITY.md S21). Stored under key `sessions`; read on every admin request, so
/// cached in-process for 30 s (cleared when Settings are saved).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Sessions {
    /// Rolling admin session length, days (1–90).
    pub admin_session_days: i32,
    /// Optional idle timeout, minutes (5–1440); `None` = off.
    pub admin_idle_minutes: Option<i32>,
}

impl Default for Sessions {
    fn default() -> Self {
        Self { admin_session_days: 30, admin_idle_minutes: None }
    }
}

impl Sessions {
    pub fn valid(&self) -> bool {
        (1..=90).contains(&self.admin_session_days) && self.admin_idle_minutes.is_none_or(|m| (5..=1440).contains(&m))
    }
}

static SESSIONS: std::sync::Mutex<Option<(std::time::Instant, Sessions)>> = std::sync::Mutex::new(None);

pub async fn sessions(db: &PgPool) -> AppResult<Sessions> {
    if let Some((at, s)) = *SESSIONS.lock().expect("sessions cache") {
        if at.elapsed() < std::time::Duration::from_secs(30) {
            return Ok(s);
        }
    }
    let s: Sessions = get(db, "sessions").await?.and_then(|v| serde_json::from_value(v).ok()).filter(Sessions::valid).unwrap_or_default();
    *SESSIONS.lock().expect("sessions cache") = Some((std::time::Instant::now(), s));
    Ok(s)
}

pub fn clear_sessions_cache() {
    *SESSIONS.lock().expect("sessions cache") = None;
}
