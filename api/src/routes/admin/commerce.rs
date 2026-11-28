//! Admin: discounts, orders (+ship), returns (+refund), operator orgs, affiliates (+payouts).

use axum::{
    extract::{Path, Query, State},
    response::Response,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{de::IgnoredAny, Deserialize};
use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{csv_cell, csv_response, ok, PageQ};
use crate::{
    attribution, audit,
    auth::AdminUser,
    discounts::{DiscountRow, DISCOUNT_COLS},
    email::{self, Email},
    error::{AppError, AppResult},
    money,
    orders::html_escape,
    state::AppState,
    stripe::{self, kv, Form},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/discounts", get(list_discounts).post(create_discount))
        .route("/discounts/{id}", get(get_discount).put(update_discount).delete(delete_discount))
        .route("/orders", get(list_orders))
        .route("/orders/{id}", get(get_order))
        .route("/orders/{id}/ship", post(ship_order))
        .route("/orders/{id}/cancel", post(cancel_order))
        .route("/orders/{id}/refund", post(refund_order))
        .route("/orders.csv", get(orders_csv))
        .route("/returns", get(list_returns))
        .route("/returns/{id}/approve", post(approve_return))
        .route("/returns/{id}/reject", post(reject_return))
        .route("/returns/{id}/refund", post(refund_return))
        .route("/orgs", get(list_orgs))
        .route("/orgs/{id}", get(get_org).put(update_org))
        .route("/orgs/{id}/prices", axum::routing::put(set_org_prices))
        .route("/affiliates", get(list_affiliates))
        .route("/affiliates/payouts.csv", get(payouts_csv))
        .route("/affiliates/{id}", get(get_affiliate).put(update_affiliate))
        .route("/affiliates/{id}/payout", post(record_payout))
}

async fn snap(conn: &mut PgConnection, table: &str, id: Uuid) -> AppResult<Value> {
    let (v,): (Value,) = sqlx::query_as(&format!("SELECT to_jsonb(t) FROM {table} t WHERE id = $1"))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(v)
}

// ── discounts ──────────────────────────────────────────────────

/// Add the admin UI's field names alongside the stored ones.
fn discount_out(mut v: Value) -> Value {
    let scope = v["scope"].as_str().unwrap_or("all").to_string();
    let ids = v["scope_ids"].clone();
    v["min_spend_aud"] = v["min_spend"].clone();
    if let Some(o) = v.as_object_mut() {
        o.remove("min_spend"); // UI edits min_spend_aud only
    }
    v["uses"] = v["times_used"].clone();
    v["product_ids"] = if scope == "products" { ids.clone() } else { json!([]) };
    v["collection_ids"] = if scope == "collections" { ids } else { json!([]) };
    v
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DiscountIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "source")]
    _source: Option<IgnoredAny>,
    #[serde(default, rename = "affiliate_id")]
    _affiliate_id: Option<IgnoredAny>,
    #[serde(default, rename = "times_used")]
    _times_used: Option<IgnoredAny>,
    #[serde(default, rename = "uses")]
    _uses: Option<IgnoredAny>,
    #[serde(default, rename = "created_at")]
    _created_at: Option<IgnoredAny>,

    code: String,
    kind: String,
    #[serde(default)]
    value: i64,
    #[serde(alias = "min_spend_aud")]
    min_spend: Option<i64>,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
    usage_limit: Option<i32>,
    per_customer_limit: Option<i32>,
    #[serde(default = "all")]
    scope: String,
    #[serde(default)]
    scope_ids: Vec<Uuid>,
    /// Admin UI sends these instead of `scope_ids`; the one matching `scope` wins.
    #[serde(default)]
    product_ids: Vec<Uuid>,
    #[serde(default)]
    collection_ids: Vec<Uuid>,
    #[serde(default)]
    first_order_only: bool,
    #[serde(default)]
    exclude_sale: bool,
    #[serde(default = "yes")]
    active: bool,
}

fn all() -> String {
    "all".into()
}
fn yes() -> bool {
    true
}

fn check_discount(d: &mut DiscountIn) -> AppResult<()> {
    d.code = d.code.trim().to_ascii_uppercase();
    if d.code.len() < 3 || !d.code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(AppError::bad("invalid_code", "Codes are 3+ letters, numbers, - or _"));
    }
    match d.kind.as_str() {
        "percent" if (1..=100).contains(&d.value) => {}
        "fixed" if d.value > 0 => {}
        "free_shipping" => d.value = 0,
        _ => return Err(AppError::bad("invalid_value", "Percent 1–100, fixed amount > 0, or free shipping")),
    }
    if !["all", "products", "collections"].contains(&d.scope.as_str()) {
        return Err(AppError::bad("invalid_scope", "Scope must be all, products or collections"));
    }
    match d.scope.as_str() {
        "products" if !d.product_ids.is_empty() => d.scope_ids = d.product_ids.clone(),
        "collections" if !d.collection_ids.is_empty() => d.scope_ids = d.collection_ids.clone(),
        "all" => d.scope_ids.clear(),
        _ => {}
    }
    if d.scope != "all" && d.scope_ids.is_empty() {
        return Err(AppError::bad("invalid_scope", "Pick at least one product or collection"));
    }
    if let (Some(s), Some(e)) = (d.starts_at, d.ends_at) {
        if e <= s {
            return Err(AppError::bad("invalid_dates", "End must be after start"));
        }
    }
    Ok(())
}

async fn list_discounts(State(st): State<AppState>, a: AdminUser, Query(q): Query<PageQ>) -> AppResult<Json<Value>> {
    a.require(&["editor"])?;
    let rows: Vec<DiscountRow> = sqlx::query_as(&format!(
        "SELECT {DISCOUNT_COLS} FROM discount_codes WHERE ($1::text IS NULL OR code ILIKE $1) ORDER BY created_at DESC LIMIT $2 OFFSET $3"
    ))
    .bind(q.like())
    .bind(q.limit())
    .bind(q.offset())
    .fetch_all(&st.db)
    .await?;
    let total = rows.len();
    let items: Vec<Value> = rows.iter().map(|r| discount_out(json!(r))).collect();
    Ok(Json(json!({ "items": items, "total": total })))
}

async fn get_discount(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(&["editor"])?;
    let mut c = st.db.acquire().await?;
    Ok(Json(discount_out(snap(&mut c, "discount_codes", id).await?)))
}

async fn upsert_discount(st: &AppState, a: &AdminUser, id: Option<Uuid>, mut d: DiscountIn) -> AppResult<Value> {
    a.require(&["editor"])?;
    check_discount(&mut d)?;
    let mut tx = st.db.begin().await?;
    let before = match id {
        Some(id) => Some(snap(&mut tx, "discount_codes", id).await?),
        None => None,
    };
    if before.as_ref().is_some_and(|b| b["source"] == "affiliate") {
        return Err(AppError::unprocessable("affiliate_code", "Edit affiliate codes from the affiliate"));
    }
    let (did,): (Uuid,) = sqlx::query_as(
        "INSERT INTO discount_codes (id, code, kind, value, min_spend, starts_at, ends_at, usage_limit, per_customer_limit,
             scope, scope_ids, first_order_only, exclude_sale, active)
         VALUES (COALESCE($1, gen_random_uuid()), $2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)
         ON CONFLICT (id) DO UPDATE SET code = EXCLUDED.code, kind = EXCLUDED.kind, value = EXCLUDED.value,
             min_spend = EXCLUDED.min_spend, starts_at = EXCLUDED.starts_at, ends_at = EXCLUDED.ends_at,
             usage_limit = EXCLUDED.usage_limit, per_customer_limit = EXCLUDED.per_customer_limit, scope = EXCLUDED.scope,
             scope_ids = EXCLUDED.scope_ids, first_order_only = EXCLUDED.first_order_only, exclude_sale = EXCLUDED.exclude_sale,
             active = EXCLUDED.active
         RETURNING id",
    )
    .bind(id)
    .bind(&d.code)
    .bind(&d.kind)
    .bind(d.value)
    .bind(d.min_spend)
    .bind(d.starts_at)
    .bind(d.ends_at)
    .bind(d.usage_limit)
    .bind(d.per_customer_limit)
    .bind(&d.scope)
    .bind(&d.scope_ids)
    .bind(d.first_order_only)
    .bind(d.exclude_sale)
    .bind(d.active)
    .fetch_one(&mut *tx)
    .await?;
    let after = snap(&mut tx, "discount_codes", did).await?;
    let action = if before.is_some() { "discount.update" } else { "discount.create" };
    audit::record(&mut tx, &a.ctx(), action, "discount", Some(did.to_string()), before, Some(after.clone())).await?;
    tx.commit().await?;
    Ok(discount_out(after))
}

async fn create_discount(State(st): State<AppState>, a: AdminUser, Json(d): Json<DiscountIn>) -> AppResult<Json<Value>> {
    Ok(Json(upsert_discount(&st, &a, None, d).await?))
}

async fn update_discount(
    State(st): State<AppState>,
    a: AdminUser,
    Path(id): Path<Uuid>,
    Json(d): Json<DiscountIn>,
) -> AppResult<Json<Value>> {
    Ok(Json(upsert_discount(&st, &a, Some(id), d).await?))
}

async fn delete_discount(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(&["editor"])?;
    let mut tx = st.db.begin().await?;
    let before = snap(&mut tx, "discount_codes", id).await?;
    // Used codes are deactivated, not deleted, so redemptions stay traceable.
    if before["times_used"].as_i64().unwrap_or(0) > 0 {
        sqlx::query("UPDATE discount_codes SET active = false WHERE id = $1").bind(id).execute(&mut *tx).await?;
        audit::record(&mut tx, &a.ctx(), "discount.deactivate", "discount", Some(id.to_string()), Some(before), Some(json!({"active": false}))).await?;
    } else {
        sqlx::query("DELETE FROM discount_codes WHERE id = $1").bind(id).execute(&mut *tx).await?;
        audit::record(&mut tx, &a.ctx(), "discount.delete", "discount", Some(id.to_string()), Some(before), None).await?;
    }
    tx.commit().await?;
    Ok(ok())
}

// ── orders ─────────────────────────────────────────────────────

#[derive(Deserialize)]
struct OrdersQ {
    status: Option<String>,
    q: Option<String>,
    channel: Option<String>,
    page: Option<i64>,
    per_page: Option<i64>,
    cursor: Option<String>,
}

async fn list_orders(State(st): State<AppState>, a: AdminUser, Query(q): Query<OrdersQ>) -> AppResult<Json<Value>> {
    a.require(&["fulfilment"])?;
    let per = q.per_page.unwrap_or(50).clamp(1, 100);
    let page = q.page.unwrap_or(1).max(1);
    let term = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let number: Option<i64> = term.and_then(|t| t.trim_start_matches('#').parse().ok());
    let like = term.map(|t| format!("%{t}%"));
    let cursor = super::parse_cursor(q.cursor.as_deref());
    let rows: Vec<(Value, i64)> = sqlx::query_as(
        "SELECT jsonb_build_object('id', o.id, 'number', o.number, 'flag', o.flag, 'email', o.email, 'status', o.status, 'currency', o.currency,
                 'placed_at', o.created_at, 'total_amount', o.total, 'total_aud', o.total_aud, 'channel', o.channel, 'source', o.source, 'created_at', o.created_at,
                 'items', (SELECT COALESCE(sum(qty),0) FROM order_items WHERE order_id = o.id), 'org', g.name, 'tracking', o.tracking),
                count(*) OVER ()
         FROM orders o LEFT JOIN orgs g ON g.id = o.org_id
         WHERE ($1::text IS NULL OR o.status = $1) AND ($2::text IS NULL OR o.channel = $2)
           AND ($3::text IS NULL OR o.email ILIKE $3 OR o.number = $4)
           AND ($7::timestamptz IS NULL OR (o.created_at, o.id) < ($7, $8))
         ORDER BY o.created_at DESC, o.id DESC LIMIT $5 OFFSET $6",
    )
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .bind(q.channel.as_deref().filter(|s| !s.is_empty()))
    .bind(&like)
    .bind(number)
    .bind(per)
    .bind(if cursor.is_some() { 0 } else { (page - 1) * per })
    .bind(cursor.map(|c| c.0))
    .bind(cursor.map(|c| c.1))
    .fetch_all(&st.db)
    .await?;
    let total = rows.first().map(|r| r.1).unwrap_or(0);
    let next = (rows.len() as i64 == per)
        .then(|| rows.last())
        .flatten()
        .and_then(|r| Some(super::make_cursor(r.0["placed_at"].as_str()?.parse().ok()?, r.0["id"].as_str()?.parse().ok()?)));
    let items: Vec<Value> = rows
        .into_iter()
        .map(|(mut v, _)| {
            let cur = v["currency"].as_str().unwrap_or("AUD").to_string();
            v["total"] = json!(money::Money::new(v["total_amount"].as_i64().unwrap_or(0), &cur));
            v["channel_key"] = v["channel"].clone();
            v["channel"] = json!(attribution::label(v["channel"].as_str().unwrap_or_default()));
            v
        })
        .collect();
    Ok(Json(json!({ "items": items, "total": total, "next_cursor": next })))
}

async fn get_order(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(&["fulfilment"])?;
    let mut c = st.db.acquire().await?;
    let mut o = snap(&mut c, "orders", id).await?;
    let items: Vec<(Value,)> = sqlx::query_as("SELECT to_jsonb(i) FROM order_items i WHERE order_id = $1")
        .bind(id)
        .fetch_all(&mut *c)
        .await?;
    let returns: Vec<(Value,)> = sqlx::query_as("SELECT to_jsonb(r) FROM returns r WHERE order_id = $1 ORDER BY created_at")
        .bind(id)
        .fetch_all(&mut *c)
        .await?;
    let history: Vec<(Value,)> = sqlx::query_as(
        "SELECT jsonb_build_object('at', at, 'actor', COALESCE(actor_email, actor_type), 'action', action)
         FROM audit_log WHERE entity_type = 'order' AND entity_id = $1 ORDER BY at",
    )
    .bind(id.to_string())
    .fetch_all(&mut *c)
    .await?;
    let visits: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(v) FROM visits v WHERE id IN (SELECT first_visit_id FROM orders WHERE id = $1 UNION SELECT last_visit_id FROM orders WHERE id = $1)",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await?;
    let cur = o["currency"].as_str().unwrap_or("AUD").to_string();
    let m = |k: &str, o: &Value| json!(money::Money::new(o[k].as_i64().unwrap_or(0), &cur));
    o["items"] = json!(items
        .into_iter()
        .map(|r| {
            let mut i = r.0;
            i["unit"] = m("unit", &i);
            i["line"] = m("line", &i);
            i
        })
        .collect::<Vec<_>>());
    for k in ["subtotal", "discount", "shipping", "tax", "total"] {
        o[format!("{k}_amount")] = o[k].clone();
        o[k] = m(k, &o);
    }
    o["total_aud"] = json!(money::Money::new(o["total_aud"].as_i64().unwrap_or(0), money::BASE));
    o["placed_at"] = o["created_at"].clone();
    o["code"] = o["discount_code"].clone();
    o["channel_key"] = o["channel"].clone();
    o["channel"] = json!(attribution::label(o["channel"].as_str().unwrap_or_default()));
    o["shipping_address"] = normalize_address(&o["shipping_address"]);
    o["returns"] = json!(returns.into_iter().map(|r| r.0).collect::<Vec<_>>());
    o["history"] = json!(history.into_iter().map(|r| r.0).collect::<Vec<_>>());
    o["visits"] = json!(visits.into_iter().map(|r| r.0).collect::<Vec<_>>());
    Ok(Json(o))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShipBody {
    carrier: Option<String>,
    tracking: String,
}

async fn ship_order(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<ShipBody>) -> AppResult<Json<Value>> {
    a.require(&["fulfilment"])?;
    let tracking = b.tracking.trim();
    if tracking.is_empty() {
        return Err(AppError::bad("tracking_required", "Enter a tracking number"));
    }
    let carrier = b.carrier.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Australia Post").to_string();
    let mut tx = st.db.begin().await?;
    let before = snap(&mut tx, "orders", id).await?;
    if !["paid", "invoiced", "shipped"].contains(&before["status"].as_str().unwrap_or_default()) {
        return Err(AppError::unprocessable("not_shippable", "Only paid or invoiced orders can be shipped"));
    }
    let (email, number): (String, i64) = sqlx::query_as(
        "UPDATE orders SET status = CASE WHEN status = 'invoiced' THEN status ELSE 'shipped' END,
            carrier = $2, tracking = $3, shipped_at = now() WHERE id = $1 RETURNING email, number",
    )
    .bind(id)
    .bind(&carrier)
    .bind(tracking)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(&mut tx, &a.ctx(), "order.ship", "order", Some(id.to_string()),
        Some(json!({"status": before["status"], "tracking": before["tracking"]})),
        Some(json!({"carrier": carrier, "tracking": tracking}))).await?;
    tx.commit().await?;

    let track_url = if carrier.to_lowercase().contains("post") {
        format!("https://auspost.com.au/mypost/track/details/{tracking}")
    } else {
        String::new()
    };
    let link = if track_url.is_empty() {
        String::new()
    } else {
        format!("<p><a href=\"{track_url}\" style=\"color:#0a0a0a\">Track your parcel →</a></p>")
    };
    let inner = format!(
        "<h1 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;font-size:24px\">Order #{number} Shipped</h1>
         <p>Your order is on its way with {}.</p>
         <p style=\"font-family:'JetBrains Mono',monospace\">Tracking: {}</p>{link}",
        html_escape(&carrier),
        html_escape(tracking)
    );
    let html = email::layout("Your order has shipped", &inner, "");
    if let Err(e) = st
        .mailer
        .send(Email {
            to: &email,
            subject: &format!("Order #{number} has shipped"),
            html: &html,
            text: &format!("Order #{number} shipped with {carrier}. Tracking: {tracking} {track_url}"),
            unsubscribe: None,
        })
        .await
    {
        tracing::warn!(error = %e, "shipping email failed");
    }
    Ok(ok())
}

async fn cancel_order(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(&["fulfilment"])?;
    let mut tx = st.db.begin().await?;
    let before = snap(&mut tx, "orders", id).await?;
    if before["status"] != "invoiced" && before["status"] != "pending" {
        return Err(AppError::unprocessable("not_cancellable", "Paid orders are refunded via a return, not cancelled"));
    }
    sqlx::query("UPDATE orders SET status = 'cancelled' WHERE id = $1").bind(id).execute(&mut *tx).await?;
    sqlx::query(
        "UPDATE variants v SET stock = v.stock + oi.qty FROM order_items oi WHERE oi.order_id = $1 AND oi.variant_id = v.id",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE affiliate_commissions SET status = 'reversed' WHERE order_id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "order.cancel", "order", Some(id.to_string()), Some(json!({"status": before["status"]})), Some(json!({"status": "cancelled"}))).await?;
    tx.commit().await?;
    Ok(ok())
}

// ── returns ────────────────────────────────────────────────────

async fn list_returns(State(st): State<AppState>, a: AdminUser, Query(q): Query<PageQ>) -> AppResult<Json<Value>> {
    a.require(&["fulfilment"])?;
    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(r) || jsonb_build_object('order_number', o.number, 'email', o.email, 'currency', o.currency, 'order_total', o.total)
         FROM returns r JOIN orders o ON o.id = r.order_id
         WHERE ($1::text IS NULL OR r.status = $1) ORDER BY r.created_at DESC LIMIT $2 OFFSET $3",
    )
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .bind(q.limit())
    .bind(q.offset())
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn set_return_status(st: &AppState, a: &AdminUser, id: Uuid, from: &[&str], to: &str) -> AppResult<()> {
    a.require(&["fulfilment"])?;
    let mut tx = st.db.begin().await?;
    let before = snap(&mut tx, "returns", id).await?;
    if !from.contains(&before["status"].as_str().unwrap_or_default()) {
        return Err(AppError::unprocessable("bad_transition", format!("Can't move a {} return to {to}", before["status"])));
    }
    sqlx::query("UPDATE returns SET status = $2 WHERE id = $1").bind(id).bind(to).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), &format!("return.{to}"), "return", Some(id.to_string()),
        Some(json!({"status": before["status"]})), Some(json!({"status": to}))).await?;
    tx.commit().await?;
    Ok(())
}

async fn approve_return(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    set_return_status(&st, &a, id, &["requested"], "approved").await?;
    Ok(ok())
}

async fn reject_return(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    set_return_status(&st, &a, id, &["requested", "approved"], "rejected").await?;
    Ok(ok())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RefundBody {
    /// Order-currency minor units; omit for full remaining amount.
    amount: Option<i64>,
    #[serde(default)]
    restock: bool,
}

async fn refund_return(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<RefundBody>) -> AppResult<Json<Value>> {
    a.require(&["fulfilment"])?;
    let (order_id, status, items): (Uuid, String, Value) = sqlx::query_as("SELECT order_id, status, items FROM returns WHERE id = $1")
        .bind(id)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NotFound)?;
    if status != "approved" && status != "received" {
        return Err(AppError::unprocessable("not_approved", "Approve the return before refunding"));
    }
    let (pi, total): (Option<String>, i64) = sqlx::query_as("SELECT stripe_payment_intent, total FROM orders WHERE id = $1")
        .bind(order_id)
        .fetch_one(&st.db)
        .await?;
    let pi = pi.ok_or_else(|| AppError::unprocessable("no_payment", "This order has no card payment to refund"))?;
    let amount = b.amount.unwrap_or(total).clamp(1, total);
    let mut f: Form = vec![];
    kv(&mut f, "payment_intent", &pi);
    kv(&mut f, "amount", amount);
    kv(&mut f, "metadata[return_id]", id);
    let refund = stripe::post(&st, "/refunds", &f, Some(&format!("return-{id}"))).await?;
    let mut tx = st.db.begin().await?;
    sqlx::query("UPDATE returns SET status = 'refunded', refund_amount = $2, stripe_refund = $3 WHERE id = $1")
        .bind(id)
        .bind(amount)
        .bind(refund["id"].as_str())
        .execute(&mut *tx)
        .await?;
    // Commission reverses on any return refund (PLAN row 15).
    sqlx::query("UPDATE affiliate_commissions SET status = 'reversed' WHERE order_id = $1 AND status IN ('held','payable')")
        .bind(order_id)
        .execute(&mut *tx)
        .await?;
    if b.restock {
        if let Some(arr) = items.as_array() {
            for it in arr {
                if let (Some(oi), Some(qty)) = (it["order_item_id"].as_str().and_then(|s| s.parse::<Uuid>().ok()), it["qty"].as_i64()) {
                    sqlx::query("UPDATE variants SET stock = stock + $2 WHERE id = (SELECT variant_id FROM order_items WHERE id = $1)")
                        .bind(oi)
                        .bind(qty as i32)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
    }
    audit::record(&mut tx, &a.ctx(), "return.refund", "return", Some(id.to_string()), Some(json!({"status": status})),
        Some(json!({"status": "refunded", "amount": amount, "stripe_refund": refund["id"], "restock": b.restock}))).await?;
    tx.commit().await?;
    Ok(ok())
}

// ── orgs ───────────────────────────────────────────────────────

async fn list_orgs(State(st): State<AppState>, a: AdminUser, Query(q): Query<PageQ>) -> AppResult<Json<Value>> {
    a.require(&["editor"])?;
    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(o) || jsonb_build_object('members', (SELECT count(*) FROM org_members m WHERE m.org_id = o.id),
                 'orders', (SELECT count(*) FROM orders x WHERE x.org_id = o.id))
         FROM orgs o WHERE ($1::text IS NULL OR o.status = $1) AND ($2::text IS NULL OR o.name ILIKE $2)
         ORDER BY (o.status = 'pending') DESC, o.created_at DESC LIMIT $3 OFFSET $4",
    )
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .bind(q.like())
    .bind(q.limit())
    .bind(q.offset())
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn get_org(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(&["editor"])?;
    let mut c = st.db.acquire().await?;
    let mut o = snap(&mut c, "orgs", id).await?;
    let members: Vec<(Value,)> = sqlx::query_as(
        "SELECT jsonb_build_object('id', c.id, 'email', c.email, 'name', c.name, 'role', m.role)
         FROM org_members m JOIN customers c ON c.id = m.customer_id WHERE m.org_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await?;
    let prices: Vec<(Value,)> = sqlx::query_as(
        "SELECT jsonb_build_object('variant_id', op.variant_id, 'sku', v.sku, 'price', op.price, 'moq', op.moq, 'list_price', v.price)
         FROM org_prices op JOIN variants v ON v.id = op.variant_id WHERE op.org_id = $1 ORDER BY v.sku",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await?;
    o["members"] = json!(members.into_iter().map(|r| r.0).collect::<Vec<_>>());
    o["prices"] = json!(prices.into_iter().map(|r| r.0).collect::<Vec<_>>());
    Ok(Json(o))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrgIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "created_at")]
    _created_at: Option<IgnoredAny>,
    #[serde(default, rename = "stripe_customer")]
    _stripe_customer: Option<IgnoredAny>,
    #[serde(default, rename = "members")]
    _members: Option<IgnoredAny>,
    #[serde(default, rename = "prices")]
    _prices: Option<IgnoredAny>,
    #[serde(default, rename = "orders")]
    _orders: Option<IgnoredAny>,

    name: String,
    abn: Option<String>,
    contact_email: String,
    contact_phone: Option<String>,
    status: String,
    #[serde(default)]
    discount_pct: i32,
    invoice_terms: Option<i32>,
    shipping_flat: Option<i64>,
    notes: Option<String>,
}

async fn update_org(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(o): Json<OrgIn>) -> AppResult<Json<Value>> {
    a.require(&["editor"])?;
    if !["pending", "approved", "rejected", "suspended"].contains(&o.status.as_str()) || !(0..=100).contains(&o.discount_pct) {
        return Err(AppError::bad("invalid_org", "Check status and discount (0–100)"));
    }
    if o.invoice_terms.is_some_and(|t| !(1..=90).contains(&t)) {
        return Err(AppError::bad("invalid_terms", "Invoice terms must be 1–90 days"));
    }
    let mut tx = st.db.begin().await?;
    let before = snap(&mut tx, "orgs", id).await?;
    sqlx::query(
        "UPDATE orgs SET name=$2, abn=$3, contact_email=$4, contact_phone=$5, status=$6, discount_pct=$7, invoice_terms=$8, shipping_flat=$9, notes=$10 WHERE id=$1",
    )
    .bind(id)
    .bind(o.name.trim())
    .bind(&o.abn)
    .bind(o.contact_email.trim())
    .bind(&o.contact_phone)
    .bind(&o.status)
    .bind(o.discount_pct)
    .bind(o.invoice_terms)
    .bind(o.shipping_flat)
    .bind(&o.notes)
    .execute(&mut *tx)
    .await?;
    if o.status == "approved" {
        // Link the contact's account if the application came in anonymously.
        let (members,): (i64,) = sqlx::query_as("SELECT count(*) FROM org_members WHERE org_id = $1").bind(id).fetch_one(&mut *tx).await?;
        if members == 0 {
            let cid: Option<(Uuid,)> = sqlx::query_as(
                "INSERT INTO customers (email) VALUES (lower($1)) ON CONFLICT (email) DO UPDATE SET email = EXCLUDED.email
                 RETURNING id",
            )
            .bind(o.contact_email.trim())
            .fetch_optional(&mut *tx)
            .await?;
            if let Some((cid,)) = cid {
                let r = sqlx::query("UPDATE customers SET org_id = $2 WHERE id = $1 AND org_id IS NULL").bind(cid).bind(id).execute(&mut *tx).await?;
                if r.rows_affected() > 0 {
                    sqlx::query("INSERT INTO org_members (org_id, customer_id, role) VALUES ($1,$2,'org_admin') ON CONFLICT DO NOTHING")
                        .bind(id)
                        .bind(cid)
                        .execute(&mut *tx)
                        .await?;
                }
            }
        }
    }
    let after = snap(&mut tx, "orgs", id).await?;
    let action = if before["status"] != after["status"] { format!("org.{}", o.status) } else { "org.update".into() };
    audit::record(&mut tx, &a.ctx(), &action, "org", Some(id.to_string()), Some(before.clone()), Some(after.clone())).await?;
    tx.commit().await?;
    if before["status"] != "approved" && o.status == "approved" {
        let inner = format!(
            "<h1 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;font-size:24px\">You're Approved</h1>
             <p>{} now has a Southstar operator account. Sign in to see contract pricing and bulk ordering.</p>
             <p><a href=\"{}/operators/portal\" style=\"color:#0a0a0a\">Open the operator portal →</a></p>",
            html_escape(o.name.trim()),
            st.cfg.site_url
        );
        let _ = st
            .mailer
            .send(Email {
                to: o.contact_email.trim(),
                subject: "Your Southstar operator account is approved",
                html: &email::layout("Approved", &inner, ""),
                text: "Your Southstar operator account is approved.",
                unsubscribe: None,
            })
            .await;
    }
    Ok(Json(after))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrgPrice {
    variant_id: Uuid,
    price: i64,
    #[serde(default = "one")]
    moq: i32,
}
fn one() -> i32 {
    1
}

async fn set_org_prices(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(prices): Json<Vec<OrgPrice>>) -> AppResult<Json<Value>> {
    a.require(&["editor"])?;
    let mut tx = st.db.begin().await?;
    let before: Vec<(Value,)> = sqlx::query_as("SELECT to_jsonb(p) FROM org_prices p WHERE org_id = $1").bind(id).fetch_all(&mut *tx).await?;
    sqlx::query("DELETE FROM org_prices WHERE org_id = $1").bind(id).execute(&mut *tx).await?;
    for p in &prices {
        if p.price < 0 || p.moq < 1 {
            return Err(AppError::bad("invalid_price", "Prices ≥ 0 and MOQ ≥ 1"));
        }
        sqlx::query("INSERT INTO org_prices (org_id, variant_id, price, moq) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(p.variant_id)
            .bind(p.price)
            .bind(p.moq)
            .execute(&mut *tx)
            .await?;
    }
    audit::record(&mut tx, &a.ctx(), "org.prices_update", "org", Some(id.to_string()),
        Some(json!(before.into_iter().map(|r| r.0).collect::<Vec<_>>())),
        Some(json!(prices.iter().map(|p| json!({"variant_id": p.variant_id, "price": p.price, "moq": p.moq})).collect::<Vec<_>>()))).await?;
    tx.commit().await?;
    Ok(ok())
}

// ── affiliates ─────────────────────────────────────────────────

async fn list_affiliates(State(st): State<AppState>, a: AdminUser, Query(q): Query<PageQ>) -> AppResult<Json<Value>> {
    a.require(&["editor"])?;
    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(f) - 'payout_details' || jsonb_build_object(
            'orders', (SELECT count(*) FROM affiliate_commissions c WHERE c.affiliate_id = f.id AND c.status <> 'reversed'),
            'revenue_aud', (SELECT COALESCE(sum(o.total_aud),0) FROM affiliate_commissions c JOIN orders o ON o.id = c.order_id WHERE c.affiliate_id = f.id AND c.status <> 'reversed'),
            'payable', (SELECT COALESCE(sum(amount),0) FROM affiliate_commissions c WHERE c.affiliate_id = f.id AND c.status = 'payable'),
            'held', (SELECT COALESCE(sum(amount),0) FROM affiliate_commissions c WHERE c.affiliate_id = f.id AND c.status = 'held'))
         FROM affiliates f WHERE ($1::text IS NULL OR f.status = $1) AND ($2::text IS NULL OR f.name ILIKE $2 OR f.code ILIKE $2)
         ORDER BY (f.status = 'pending') DESC, f.created_at DESC LIMIT $3 OFFSET $4",
    )
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .bind(q.like())
    .bind(q.limit())
    .bind(q.offset())
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn get_affiliate(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require(&["editor"])?;
    let mut c = st.db.acquire().await?;
    let mut f = snap(&mut c, "affiliates", id).await?;
    let comms: Vec<(Value,)> = sqlx::query_as(
        "SELECT jsonb_build_object('order_number', o.number, 'amount', c.amount, 'status', c.status, 'payable_at', c.payable_at, 'created_at', c.created_at)
         FROM affiliate_commissions c JOIN orders o ON o.id = c.order_id WHERE c.affiliate_id = $1 ORDER BY c.created_at DESC LIMIT 200",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await?;
    let payouts: Vec<(Value,)> = sqlx::query_as("SELECT to_jsonb(p) FROM affiliate_payouts p WHERE affiliate_id = $1 ORDER BY paid_at DESC")
        .bind(id)
        .fetch_all(&mut *c)
        .await?;
    f["commissions"] = json!(comms.into_iter().map(|r| r.0).collect::<Vec<_>>());
    f["payouts"] = json!(payouts.into_iter().map(|r| r.0).collect::<Vec<_>>());
    Ok(Json(f))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AffiliateIn {
    name: String,
    status: String,
    buyer_discount_pct: i32,
    commission_pct: i32,
    payout_details: Option<Value>,
}

async fn update_affiliate(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<AffiliateIn>) -> AppResult<Json<Value>> {
    a.require(&["editor"])?;
    if !["pending", "approved", "rejected", "suspended"].contains(&b.status.as_str())
        || !(0..=100).contains(&b.buyer_discount_pct)
        || !(0..=100).contains(&b.commission_pct)
    {
        return Err(AppError::bad("invalid_affiliate", "Check status and percentages (0–100)"));
    }
    let mut tx = st.db.begin().await?;
    let before = snap(&mut tx, "affiliates", id).await?;
    sqlx::query("UPDATE affiliates SET name=$2, status=$3, buyer_discount_pct=$4, commission_pct=$5, payout_details=COALESCE($6, payout_details) WHERE id=$1")
        .bind(id)
        .bind(b.name.trim())
        .bind(&b.status)
        .bind(b.buyer_discount_pct)
        .bind(b.commission_pct)
        .bind(&b.payout_details)
        .execute(&mut *tx)
        .await?;
    // Keep the affiliate's buyer code in sync (created on first approval).
    let code = before["code"].as_str().unwrap_or_default().to_string();
    sqlx::query(
        "INSERT INTO discount_codes (code, kind, value, source, affiliate_id, active, per_customer_limit)
         VALUES ($1, 'percent', $2, 'affiliate', $3, $4, 1)
         ON CONFLICT (code) DO UPDATE SET value = EXCLUDED.value, active = EXCLUDED.active
         WHERE discount_codes.affiliate_id = EXCLUDED.affiliate_id",
    )
    .bind(&code)
    .bind(b.buyer_discount_pct as i64)
    .bind(id)
    .bind(b.status == "approved" && b.buyer_discount_pct > 0)
    .execute(&mut *tx)
    .await?;
    let after = snap(&mut tx, "affiliates", id).await?;
    let action = if before["status"] != after["status"] { format!("affiliate.{}", b.status) } else { "affiliate.update".into() };
    audit::record(&mut tx, &a.ctx(), &action, "affiliate", Some(id.to_string()), Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    Ok(Json(after))
}

async fn payouts_csv(State(st): State<AppState>, a: AdminUser) -> AppResult<Response> {
    a.require(&[])?; // owner: money out
    let rows: Vec<(String, String, String, Option<Value>, i64, i64)> = sqlx::query_as(
        "SELECT f.name, f.email, f.code, f.payout_details, count(c.id), COALESCE(sum(c.amount),0)::bigint
         FROM affiliates f JOIN affiliate_commissions c ON c.affiliate_id = f.id AND c.status = 'payable'
         GROUP BY f.id HAVING sum(c.amount) > 0 ORDER BY f.name",
    )
    .fetch_all(&st.db)
    .await?;
    let mut out = String::from("name,email,code,bsb,account,orders,amount_aud\n");
    for r in rows {
        let pd = r.3.unwrap_or(Value::Null);
        let cells = [
            r.0,
            r.1,
            r.2,
            pd["bsb"].as_str().unwrap_or_default().to_string(),
            pd["account"].as_str().unwrap_or_default().to_string(),
            r.4.to_string(),
            format!("{:.2}", r.5 as f64 / 100.0),
        ];
        out.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    Ok(csv_response("affiliate-payouts.csv", out))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PayoutBody {
    reference: Option<String>,
}

/// Mark all currently payable commissions as paid under one payout record.
async fn record_payout(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<PayoutBody>) -> AppResult<Json<Value>> {
    a.require(&[])?;
    let mut tx = st.db.begin().await?;
    let (amount,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(amount),0)::bigint FROM affiliate_commissions WHERE affiliate_id = $1 AND status = 'payable'",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if amount <= 0 {
        return Err(AppError::unprocessable("nothing_payable", "Nothing payable for this affiliate"));
    }
    let (pid,): (Uuid,) = sqlx::query_as("INSERT INTO affiliate_payouts (affiliate_id, amount, reference) VALUES ($1,$2,$3) RETURNING id")
        .bind(id)
        .bind(amount)
        .bind(&b.reference)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("UPDATE affiliate_commissions SET status = 'paid', payout_id = $2 WHERE affiliate_id = $1 AND status = 'payable'")
        .bind(id)
        .bind(pid)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, &a.ctx(), "affiliate.payout", "affiliate", Some(id.to_string()), None,
        Some(json!({"payout_id": pid, "amount": amount, "reference": b.reference}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": pid, "amount": money::Money::new(amount, money::BASE) })))
}

/// Stripe `shipping_details` ({name, address:{line1,…}}) → flat address for the admin UI.
fn normalize_address(v: &Value) -> Value {
    if v.is_null() || v["line1"].is_string() {
        return v.clone();
    }
    let a = &v["address"];
    json!({
        "name": v["name"], "line1": a["line1"], "line2": a["line2"], "city": a["city"],
        "state": a["state"], "postcode": a["postal_code"], "country": a["country"],
    })
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct OrderRefundBody {
    amount: Option<i64>,
    #[serde(default)]
    restock: bool,
    reason: Option<String>,
}

/// Direct refund (no return flow): Stripe refund, status, commission reversal, optional restock.
async fn refund_order(
    State(st): State<AppState>,
    a: AdminUser,
    Path(id): Path<Uuid>,
    body: Option<Json<OrderRefundBody>>,
) -> AppResult<Json<Value>> {
    a.require(&["fulfilment"])?;
    let b = body.map(|b| b.0).unwrap_or_default();
    let (pi, total, status): (Option<String>, i64, String) =
        sqlx::query_as("SELECT stripe_payment_intent, total, status FROM orders WHERE id = $1")
            .bind(id)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
    if !["paid", "shipped", "delivered", "partially_refunded"].contains(&status.as_str()) {
        return Err(AppError::unprocessable("not_refundable", format!("A {status} order can not be refunded")));
    }
    let pi = pi.ok_or_else(|| AppError::unprocessable("no_payment", "This order has no card payment to refund"))?;
    let amount = b.amount.unwrap_or(total).clamp(1, total);
    let mut f: Form = vec![];
    kv(&mut f, "payment_intent", &pi);
    kv(&mut f, "amount", amount);
    kv(&mut f, "metadata[order_id]", id);
    if let Some(r) = &b.reason {
        kv(&mut f, "metadata[reason]", r);
    }
    let refund = stripe::post(&st, "/refunds", &f, Some(&format!("order-{id}-{amount}"))).await?;
    let full = amount >= total;
    let new_status = if full { "refunded" } else { "partially_refunded" };
    let mut tx = st.db.begin().await?;
    sqlx::query("UPDATE orders SET status = $2 WHERE id = $1").bind(id).bind(new_status).execute(&mut *tx).await?;
    if full {
        sqlx::query("UPDATE affiliate_commissions SET status = 'reversed' WHERE order_id = $1 AND status IN ('held','payable')")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if b.restock {
        sqlx::query("UPDATE variants v SET stock = v.stock + oi.qty FROM order_items oi WHERE oi.order_id = $1 AND oi.variant_id = v.id")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    audit::record(&mut tx, &a.ctx(), "order.refund", "order", Some(id.to_string()), Some(json!({"status": status})),
        Some(json!({"status": new_status, "amount": amount, "stripe_refund": refund["id"], "restock": b.restock}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "status": new_status })))
}

type OrderCsvRow = (i64, DateTime<Utc>, String, String, String, i64, i64, String, Option<String>, Option<String>, Option<String>);

async fn orders_csv(State(st): State<AppState>, a: AdminUser, Query(q): Query<OrdersQ>) -> AppResult<Response> {
    a.require(&["fulfilment"])?;
    let mut tx = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '30s'").execute(&mut *tx).await?;
    let rows: Vec<OrderCsvRow> = sqlx::query_as(
        "SELECT number, created_at, email, status, currency, total, total_aud, channel, source, discount_code, tracking
         FROM orders WHERE ($1::text IS NULL OR status = $1) ORDER BY created_at DESC LIMIT 50000",
    )
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut out = String::from("number,placed_at,email,status,currency,total,total_aud,channel,source,code,tracking\n");
    for r in rows {
        let total = if money::decimals(&r.4) == 0 { r.5.to_string() } else { format!("{:.2}", r.5 as f64 / 100.0) };
        let cells = [
            r.0.to_string(),
            r.1.to_rfc3339(),
            r.2,
            r.3,
            r.4,
            total,
            format!("{:.2}", r.6 as f64 / 100.0),
            attribution::label(&r.7).to_string(),
            r.8.unwrap_or_default(),
            r.9.unwrap_or_default(),
            r.10.unwrap_or_default(),
        ];
        out.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    Ok(csv_response("orders.csv", out))
}
