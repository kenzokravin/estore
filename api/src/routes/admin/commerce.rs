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
    ledger, orders, refunds, stock,
    discounts::{DiscountRow, DISCOUNT_COLS},
    email::{self, Email},
    error::{AppError, AppResult},
    money,
    orders::html_escape,
    state::AppState,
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
    a.require_admin()?;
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
    a.require_admin()?;
    let mut c = st.db.acquire().await?;
    Ok(Json(discount_out(snap(&mut c, "discount_codes", id).await?)))
}

async fn upsert_discount(st: &AppState, a: &AdminUser, id: Option<Uuid>, mut d: DiscountIn) -> AppResult<Value> {
    a.require_admin()?;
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
    a.require_admin()?;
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
    a.require_admin()?;
    let per = q.per_page.unwrap_or(50).clamp(1, 100);
    let page = q.page.unwrap_or(1).max(1);
    let term = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let number: Option<i64> = term.and_then(|t| t.trim_start_matches('#').parse().ok());
    let like = term.map(|t| format!("%{t}%"));
    let cursor = super::parse_cursor(q.cursor.as_deref());
    let rows: Vec<(Value, i64)> = sqlx::query_as(
        "SELECT jsonb_build_object('id', o.id, 'number', o.number, 'flag', o.flag, 'email', o.email, 'status', o.status, 'currency', o.currency,
                 'placed_at', o.created_at, 'total_amount', o.total, 'radar_risk_level', o.radar_risk_level, 'total_aud', o.total_aud, 'channel', o.channel, 'source', o.source, 'created_at', o.created_at,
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
    a.require_admin()?;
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
    // Units already put back on the shelf by refunds (stock_movements 'return' for this order), per variant;
    // spread over the order's lines for that variant in line order so the UI can cap new restocks.
    let mut restocked: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT variant_id, sum(qty)::bigint FROM stock_movements
         WHERE reason = 'return' AND ref_type = 'order' AND ref_id = $1 GROUP BY variant_id",
    )
    .bind(o["number"].as_i64().unwrap_or(0).to_string())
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
            let qty = i["qty"].as_i64().unwrap_or(0);
            let vid = i["variant_id"].as_str().and_then(|v| v.parse::<Uuid>().ok());
            let done = match restocked.iter_mut().find(|r| Some(r.0) == vid) {
                Some(r) => {
                    let take = r.1.min(qty).max(0);
                    r.1 -= take;
                    take
                }
                None => 0,
            };
            i["restocked_qty"] = json!(done);
            i["restockable_qty"] = json!(if vid.is_some() { qty - done } else { 0 });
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
    let events: Vec<(Value,)> = sqlx::query_as(
        "SELECT jsonb_build_object('at', at, 'type', type, 'data', data, 'actor', actor) FROM order_events WHERE order_id = $1 ORDER BY at",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await?;
    o["events"] = json!(events.into_iter().map(|r| r.0).collect::<Vec<_>>());
    // Refund headroom for the refund form: total minus pending/approved/processed requests.
    let (claimed,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(amount), 0)::bigint FROM refund_requests WHERE order_id = $1 AND status IN ('pending','approved','processed')",
    )
    .bind(id)
    .fetch_one(&mut *c)
    .await?;
    let total = o["total_amount"].as_i64().unwrap_or(0);
    o["refundable"] = json!(money::Money::new((total - claimed).max(0), &cur));
    Ok(Json(o))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShipBody {
    carrier: Option<String>,
    tracking: String,
    /// Actual carrier cost (AUD cents) → shipping_cost ledger line.
    shipping_cost_aud: Option<i64>,
}

async fn ship_order(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<ShipBody>) -> AppResult<Json<Value>> {
    a.require_admin()?;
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
    if let Some(cost) = b.shipping_cost_aud.filter(|c| *c > 0) {
        sqlx::query("UPDATE orders SET shipping_cost_aud = $2 WHERE id = $1").bind(id).bind(cost).execute(&mut *tx).await?;
        ledger::post(&mut tx, "shipping", &id.to_string(), None, &format!("Shipping #{number}"),
            &[(ledger::SHIPPING_COST, cost), (ledger::BANK, -cost)]).await?;
    }
    orders::event(&mut tx, id, "shipped", json!({"carrier": carrier, "tracking": tracking}), &a.ctx()).await?;
    audit::record(&mut tx, &a.ctx(), "order.ship", "order", Some(id.to_string()),
        Some(json!({"status": before["status"], "tracking": before["tracking"]})),
        Some(json!({"carrier": carrier, "tracking": tracking}))).await?;
    tx.commit().await?;

    let track_url = if carrier.to_lowercase().contains("post") {
        format!("https://auspost.com.au/mypost/track/details/{}", url::form_urlencoded::byte_serialize(tracking.as_bytes()).collect::<String>())
    } else {
        String::new()
    };
    let link = if track_url.is_empty() {
        String::new()
    } else {
        format!("<p><a href=\"{}\" style=\"color:#0a0a0a\">Track your parcel →</a></p>", html_escape(&track_url))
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
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    let before = snap(&mut tx, "orders", id).await?;
    if before["status"] != "invoiced" && before["status"] != "pending" {
        return Err(AppError::unprocessable("not_cancellable", "Paid orders are refunded via a return, not cancelled"));
    }
    sqlx::query("UPDATE orders SET status = 'cancelled' WHERE id = $1").bind(id).execute(&mut *tx).await?;
    let number = before["number"].as_i64().unwrap_or(0);
    let items: Vec<(Uuid, i32, i64)> = sqlx::query_as(
        "SELECT variant_id, qty, COALESCE(unit_cost_aud, 0) FROM order_items WHERE order_id = $1 AND variant_id IS NOT NULL ORDER BY variant_id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    for (vid, qty, cost) in &items {
        stock::apply(&mut tx, stock::Move {
            variant_id: *vid, qty: *qty, reason: "cancel", ref_type: Some("order"), ref_id: Some(number.to_string()),
            unit_cost_aud: Some(*cost), note: None, actor: &a.email,
        }).await?;
    }
    // Reverse the order's ledger postings (invoiced orders were booked to receivables).
    let lines: Vec<(String, i64)> = sqlx::query_as(
        "SELECT account, (sum(credit) - sum(debit))::bigint FROM ledger_entries
         WHERE source_type IN ('order','commission') AND source_id = $1 GROUP BY account",
    )
    .bind(id.to_string())
    .fetch_all(&mut *tx)
    .await?;
    let refs: Vec<(&str, i64)> = lines.iter().map(|(a, v)| (a.as_str(), *v)).collect();
    ledger::post(&mut tx, "order_cancel", &id.to_string(), None, &format!("Order #{number} cancelled"), &refs).await?;
    sqlx::query("UPDATE affiliate_commissions SET status = 'reversed' WHERE order_id = $1").bind(id).execute(&mut *tx).await?;
    orders::event(&mut tx, id, "cancelled", json!({}), &a.ctx()).await?;
    audit::record(&mut tx, &a.ctx(), "order.cancel", "order", Some(id.to_string()), Some(json!({"status": before["status"]})), Some(json!({"status": "cancelled"}))).await?;
    tx.commit().await?;
    Ok(ok())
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
    /// Required with `restock` on a partial refund: which units go back on the shelf.
    restock_items: Option<Vec<RestockItemIn>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestockItemIn {
    variant_id: Option<Uuid>,
    order_item_id: Option<Uuid>,
    qty: i32,
}

/// Admin restock lines (by variant or order line) → variant lines scoped to this order.
async fn restock_lines(st: &AppState, order_id: Uuid, items: Option<Vec<RestockItemIn>>) -> AppResult<Option<Vec<refunds::RestockLine>>> {
    let Some(items) = items.filter(|i| !i.is_empty()) else { return Ok(None) };
    let lines: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as("SELECT id, variant_id FROM order_items WHERE order_id = $1")
        .bind(order_id)
        .fetch_all(&st.db)
        .await?;
    let mut out = vec![];
    for it in items {
        let vid = match (it.variant_id, it.order_item_id) {
            (Some(v), _) => Some(v),
            (None, Some(oi)) => lines.iter().find(|l| l.0 == oi).and_then(|l| l.1),
            _ => None,
        };
        let vid = vid.ok_or_else(|| AppError::unprocessable("invalid_restock", "Restock lines must match items on the order"))?;
        out.push(refunds::RestockLine { variant_id: vid, qty: it.qty });
    }
    Ok(Some(out))
}

/// Refund from the order page: creates a refund request; executes immediately unless it needs
/// superadmin approval (amount over the auto-approve limit or repeat refunder) and the caller isn't one.
async fn refund_order(
    State(st): State<AppState>,
    a: AdminUser,
    Path(id): Path<Uuid>,
    body: Option<Json<OrderRefundBody>>,
) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let b = body.map(|b| b.0).unwrap_or_default();
    let lines = restock_lines(&st, id, b.restock_items).await?;
    let req = refunds::request(&st, id, b.amount, b.reason.as_deref(), b.restock, lines, None, &a.ctx()).await?;
    if req.needs_approval && !a.is_super() {
        return Ok(Json(json!({ "ok": true, "status": "pending", "refund_id": req.id, "needs_approval": true })));
    }
    if req.needs_approval {
        // S21: over-threshold refunds need a fresh 2FA; without one the request stays pending for approval.
        if a.require_step_up().is_err() {
            return Ok(Json(json!({ "ok": true, "status": "pending", "refund_id": req.id, "needs_approval": true, "step_up_required": true })));
        }
    }
    refunds::process(&st, req.id, &a.ctx()).await?;
    Ok(Json(json!({ "ok": true, "status": "processed", "refund_id": req.id })))
}

type OrderCsvRow = (i64, DateTime<Utc>, String, String, String, i64, i64, String, Option<String>, Option<String>, Option<String>);

async fn orders_csv(State(st): State<AppState>, a: AdminUser, Query(q): Query<OrdersQ>) -> AppResult<Response> {
    a.require_admin()?;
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
