//! Discount code rules. One code per order; operators can't use codes.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    money::Fx,
};

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DiscountRow {
    pub id: Uuid,
    pub code: String,
    pub kind: String,
    pub value: i64,
    pub min_spend: Option<i64>,
    pub starts_at: Option<DateTime<Utc>>,
    pub ends_at: Option<DateTime<Utc>>,
    pub usage_limit: Option<i32>,
    pub per_customer_limit: Option<i32>,
    pub scope: String,
    pub scope_ids: Vec<Uuid>,
    pub first_order_only: bool,
    pub exclude_sale: bool,
    pub source: String,
    pub affiliate_id: Option<Uuid>,
    pub active: bool,
    pub times_used: i32,
    pub created_at: DateTime<Utc>,
}

pub const DISCOUNT_COLS: &str = "id, code, kind, value, min_spend, starts_at, ends_at, usage_limit, per_customer_limit, scope, scope_ids, first_order_only, exclude_sale, source, affiliate_id, active, times_used, created_at";

/// A priced cart line as seen by the discount engine.
#[derive(Debug, Clone)]
pub struct Line {
    pub product_id: Uuid,
    pub aud_unit: i64,
    pub unit: i64, // in cart currency
    pub qty: i32,
    pub on_sale: bool,
    /// On a live sale with "block all codes" — never eligible for a code.
    pub code_blocked: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Applied {
    pub amount: i64, // cart currency minor
    pub free_shipping: bool,
}

pub struct Buyer<'a> {
    pub customer_id: Option<Uuid>,
    pub email: Option<&'a str>,
    pub is_operator: bool,
}

pub async fn find(db: &PgPool, code: &str) -> AppResult<Option<DiscountRow>> {
    Ok(sqlx::query_as(&format!("SELECT {DISCOUNT_COLS} FROM discount_codes WHERE code = upper($1)"))
        .bind(code.trim())
        .fetch_optional(db)
        .await?)
}

fn invalid(msg: &str) -> AppError {
    AppError::unprocessable("code_invalid", msg)
}

/// Validate `d` against the cart and compute the discount.
pub async fn evaluate(
    db: &PgPool,
    d: &DiscountRow,
    lines: &[Line],
    buyer: &Buyer<'_>,
    fx: &Fx,
    currency: &str,
) -> AppResult<Applied> {
    if buyer.is_operator {
        return Err(AppError::unprocessable(
            "code_not_combinable",
            "Operator accounts use contract pricing and can't apply codes",
        ));
    }
    if !d.active {
        return Err(invalid("This code isn't active"));
    }
    let now = Utc::now();
    if d.starts_at.is_some_and(|s| now < s) || d.ends_at.is_some_and(|e| now > e) {
        return Err(invalid("This code has expired or isn't live yet"));
    }
    if d.usage_limit.is_some_and(|l| d.times_used >= l) {
        return Err(invalid("This code has reached its usage limit"));
    }
    if d.source == "affiliate" {
        let ok: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM affiliates WHERE id = $1 AND status = 'approved'")
                .bind(d.affiliate_id)
                .fetch_optional(db)
                .await?;
        if ok.is_none() {
            return Err(invalid("This code isn't active"));
        }
    }
    if let Some(limit) = d.per_customer_limit {
        let (used,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM discount_redemptions
             WHERE discount_id = $1 AND (($2::uuid IS NOT NULL AND customer_id = $2) OR ($3::text IS NOT NULL AND email = $3))",
        )
        .bind(d.id)
        .bind(buyer.customer_id)
        .bind(buyer.email.map(crate::auth::normalize_email))
        .fetch_one(db)
        .await?;
        if used >= limit as i64 {
            return Err(invalid("You've already used this code"));
        }
    }
    if d.first_order_only && (buyer.customer_id.is_some() || buyer.email.is_some()) {
        let (prior,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM orders WHERE status NOT IN ('cancelled','pending')
             AND (($1::uuid IS NOT NULL AND customer_id = $1) OR ($2::text IS NOT NULL AND lower(email) = lower($2)))",
        )
        .bind(buyer.customer_id)
        .bind(buyer.email)
        .fetch_one(db)
        .await?;
        if prior > 0 {
            return Err(invalid("This code is for first orders only"));
        }
    }

    let aud_total: i64 = lines.iter().map(|l| l.aud_unit * l.qty as i64).sum();
    if let Some(min) = d.min_spend {
        if aud_total < min {
            return Err(invalid(&format!(
                "Spend {} or more to use this code",
                crate::money::format(fx.convert(min, currency), currency)
            )));
        }
    }

    let in_collections: Vec<Uuid> = if d.scope == "collections" {
        sqlx::query_as::<_, (Uuid,)>(
            "SELECT DISTINCT product_id FROM collection_products WHERE collection_id = ANY($1)",
        )
        .bind(&d.scope_ids)
        .fetch_all(db)
        .await?
        .into_iter()
        .map(|r| r.0)
        .collect()
    } else {
        vec![]
    };
    let eligible: i64 = lines
        .iter()
        .filter(|l| match d.scope.as_str() {
            "products" => d.scope_ids.contains(&l.product_id),
            "collections" => in_collections.contains(&l.product_id),
            _ => true,
        })
        .filter(|l| !(d.exclude_sale && l.on_sale) && !l.code_blocked)
        .map(|l| l.unit * l.qty as i64)
        .sum();
    if eligible == 0 && d.kind != "free_shipping" {
        if lines.iter().all(|l| l.code_blocked) {
            return Err(AppError::unprocessable("code_not_combinable", "Codes can't be used on sale items"));
        }
        return Err(invalid("No items in your bag qualify for this code"));
    }

    Ok(match d.kind.as_str() {
        "percent" => Applied { amount: eligible * d.value.clamp(0, 100) / 100, free_shipping: false },
        "fixed" => Applied { amount: fx.convert_raw(d.value, currency).min(eligible), free_shipping: false },
        _ => Applied { amount: 0, free_shipping: true },
    })
}
