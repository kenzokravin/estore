//! Order creation (Stripe webhook + ACP) — stock, redemptions, commission, audit in one tx.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::{
    audit::{self, AuditCtx},
    auth::normalize_email,
    email::{self, Email},
    error::AppResult,
    money,
    state::AppState,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewItem {
    pub variant_id: Uuid,
    pub sku: String,
    pub title: String,
    pub options: Value,
    pub qty: i32,
    pub unit: i64,
    pub line: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NewOrder {
    pub customer_id: Option<Uuid>,
    pub org_id: Option<Uuid>,
    pub email: String,
    pub status: String,
    pub currency: String,
    pub subtotal: i64,
    pub discount: i64,
    pub shipping: i64,
    pub tax: i64,
    pub total: i64,
    pub total_aud: i64,
    pub net_aud: i64,
    pub discount_id: Option<Uuid>,
    pub discount_code: Option<String>,
    pub affiliate_id: Option<Uuid>,
    pub shipping_address: Option<Value>,
    pub shipping_method: Option<String>,
    pub stripe_session: Option<String>,
    pub stripe_payment_intent: Option<String>,
    pub channel: String,
    pub source: Option<String>,
    pub first_visit_id: Option<Uuid>,
    pub last_visit_id: Option<Uuid>,
    pub items: Vec<NewItem>,
    /// Review flags raised before insert (e.g. amount mismatch).
    #[serde(default)]
    pub flags: Vec<String>,
}

/// Insert order + side effects. Returns (id, number).
pub async fn create(
    tx: &mut Transaction<'_, Postgres>,
    o: &NewOrder,
    ctx: &AuditCtx,
) -> AppResult<(Uuid, i64)> {
    let mut flags = o.flags.clone();
    // Lock affected variants in id order (consistent order → no deadlocks between concurrent orders).
    let mut vids: Vec<Uuid> = o.items.iter().map(|i| i.variant_id).collect();
    vids.sort();
    vids.dedup();
    let stock: Vec<(Uuid, i32)> = sqlx::query_as("SELECT id, stock FROM variants WHERE id = ANY($1) ORDER BY id FOR UPDATE")
        .bind(&vids)
        .fetch_all(&mut **tx)
        .await?;
    for it in &o.items {
        if stock.iter().find(|s| s.0 == it.variant_id).is_none_or(|s| s.1 < it.qty) {
            flags.push(format!("oversold:{}", it.sku));
        }
    }
    let (id, number): (Uuid, i64) = sqlx::query_as(
        "INSERT INTO orders (customer_id, org_id, email, status, currency, subtotal, discount, shipping, tax, total, total_aud,
            discount_code, discount_id, affiliate_id, shipping_address, shipping_method, stripe_session, stripe_payment_intent,
            channel, source, first_visit_id, last_visit_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22)
         RETURNING id, number",
    )
    .bind(o.customer_id)
    .bind(o.org_id)
    .bind(&o.email)
    .bind(&o.status)
    .bind(&o.currency)
    .bind(o.subtotal)
    .bind(o.discount)
    .bind(o.shipping)
    .bind(o.tax)
    .bind(o.total)
    .bind(o.total_aud)
    .bind(&o.discount_code)
    .bind(o.discount_id)
    .bind(o.affiliate_id)
    .bind(&o.shipping_address)
    .bind(&o.shipping_method)
    .bind(&o.stripe_session)
    .bind(&o.stripe_payment_intent)
    .bind(&o.channel)
    .bind(&o.source)
    .bind(o.first_visit_id)
    .bind(o.last_visit_id)
    .fetch_one(&mut **tx)
    .await?;

    for it in &o.items {
        sqlx::query(
            "INSERT INTO order_items (order_id, variant_id, sku, title, options, qty, unit, line) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(it.variant_id)
        .bind(&it.sku)
        .bind(&it.title)
        .bind(&it.options)
        .bind(it.qty)
        .bind(it.unit)
        .bind(it.line)
        .execute(&mut **tx)
        .await?;
        sqlx::query("UPDATE variants SET stock = GREATEST(stock - $2, 0) WHERE id = $1")
            .bind(it.variant_id)
            .bind(it.qty)
            .execute(&mut **tx)
            .await?;
    }

    if let Some(did) = o.discount_id {
        sqlx::query(
            "INSERT INTO discount_redemptions (discount_id, order_id, customer_id, email) VALUES ($1,$2,$3,$4)
             ON CONFLICT DO NOTHING",
        )
        .bind(did)
        .bind(id)
        .bind(o.customer_id)
        .bind(normalize_email(&o.email))
        .execute(&mut **tx)
        .await?;
        // Atomic usage-limit enforcement (S2): two racing checkouts can't both take the last use.
        let ok: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE discount_codes SET times_used = times_used + 1
             WHERE id = $1 AND (usage_limit IS NULL OR times_used < usage_limit) RETURNING id",
        )
        .bind(did)
        .fetch_optional(&mut **tx)
        .await?;
        if ok.is_none() {
            flags.push("discount_over_limit".into());
        }
    }

    if let Some(aff) = o.affiliate_id {
        let row: Option<(i32, Option<Uuid>, String)> =
            sqlx::query_as("SELECT commission_pct, customer_id, email FROM affiliates WHERE id = $1 AND status = 'approved'")
                .bind(aff)
                .fetch_optional(&mut **tx)
                .await?;
        // No commission on self-referral (S3).
        let own = row.as_ref().is_some_and(|(_, cid, email)| {
            (cid.is_some() && *cid == o.customer_id) || normalize_email(email) == normalize_email(&o.email)
        });
        if own {
            flags.push("self_referral".into());
        }
        if let Some((pct, _, _)) = row.filter(|_| !own) {
            let hold: i64 = sqlx::query_as::<_, (Value,)>("SELECT value FROM settings WHERE key = 'affiliate_defaults'")
                .fetch_optional(&mut **tx)
                .await?
                .and_then(|v| v.0["hold_days"].as_i64())
                .unwrap_or(30);
            let amount = o.net_aud.max(0) * pct as i64 / 100;
            sqlx::query(
                "INSERT INTO affiliate_commissions (affiliate_id, order_id, amount, payable_at)
                 VALUES ($1, $2, $3, now() + make_interval(days => $4::int)) ON CONFLICT (order_id) DO NOTHING",
            )
            .bind(aff)
            .bind(id)
            .bind(amount)
            .bind(hold as i32)
            .execute(&mut **tx)
            .await?;
        }
    }

    if !flags.is_empty() {
        sqlx::query("UPDATE orders SET flag = $2 WHERE id = $1").bind(id).bind(flags.join(",")).execute(&mut **tx).await?;
        tracing::warn!(order = number, flags = %flags.join(","), "order flagged for review");
    }
    audit::record(
        tx,
        ctx,
        "order.create",
        "order",
        Some(id.to_string()),
        None,
        audit::snap(&json!({"number": number, "order": o})),
    )
    .await?;
    Ok((id, number))
}

pub async fn send_confirmation(state: &AppState, o: &NewOrder, number: i64) {
    let rows: String = o
        .items
        .iter()
        .map(|i| {
            format!(
                "<tr><td style=\"padding:6px 0\">{} × {}</td><td align=\"right\" style=\"font-family:monospace\">{}</td></tr>",
                i.qty,
                html_escape(&i.title),
                money::format(i.line, &o.currency)
            )
        })
        .collect();
    let inner = format!(
        "<h1 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;letter-spacing:-.01em;font-size:24px\">Order #{number} Confirmed</h1>
         <p>Thanks — we're packing your order now. You'll get tracking as soon as it ships.</p>
         <table width=\"100%\" style=\"border-collapse:collapse\">{rows}
         <tr><td style=\"padding-top:12px;border-top:1px solid #eee\">Total</td><td align=\"right\" style=\"padding-top:12px;border-top:1px solid #eee;font-family:monospace\"><b>{}</b></td></tr></table>",
        money::format(o.total, &o.currency)
    );
    let html = email::layout("Order confirmed", &inner, "");
    let text = format!("Order #{number} confirmed. Total {}.", money::format(o.total, &o.currency));
    if let Err(e) = state
        .mailer
        .send(Email { to: &o.email, subject: &format!("Order #{number} confirmed"), html: &html, text: &text, unsubscribe: None })
        .await
    {
        tracing::warn!(error = %e, "order confirmation email failed");
    }
}

pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
