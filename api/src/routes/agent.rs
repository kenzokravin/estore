//! Agentic commerce. Hidden from humans (noindex, no links), discoverable via /llms.txt + robots.txt.
//!
//! - `/llms.txt`, `/agent` (index), `/agent/catalog.json` (product feed), `/agent/policies.json`
//! - `/agent/acp/checkout_sessions…` — Agentic Commerce Protocol (Stripe Shared Payment Tokens)
//! - `/agent/mcp` — MCP over JSON-RPC (streamable HTTP, single-response mode)

use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::set_header::SetResponseHeaderLayer;
use uuid::Uuid;

use crate::{
    audit::AuditCtx,
    auth::{random_token, ClientInfo},
    cart,
    catalog::{self, strip_html, Pricing},
    error::{AppError, AppResult},
    money::{self, Money},
    orders::{self, NewItem, NewOrder},
    settings,
    state::AppState,
    stripe::{self, kv, Form},
};

pub fn router(state: AppState) -> Router<AppState> {
    let read = Router::new()
        .route("/llms.txt", get(llms_txt))
        .route("/agent", get(index))
        .route("/agent/catalog.json", get(catalog_feed))
        .route("/agent/policies.json", get(policies))
        .layer(axum::middleware::from_fn_with_state(state.clone(), crate::guard::cache_public));
    let limited = Router::new()
        .route("/agent/acp/checkout_sessions", post(acp_create))
        .route("/agent/acp/checkout_sessions/{id}", get(acp_get).post(acp_update))
        .route("/agent/acp/checkout_sessions/{id}/complete", post(acp_complete))
        .route("/agent/acp/checkout_sessions/{id}/cancel", post(acp_cancel))
        .route("/agent/mcp", post(mcp).get(mcp_get))
        .layer(axum::middleware::from_fn_with_state(state, agent_limit));
    read.merge(limited)
        .layer(SetResponseHeaderLayer::overriding(
            header::HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex"),
        ))
}

/// ACP + MCP: per-IP limit (S13/S14).
async fn agent_limit(State(st): State<AppState>, req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let (parts, body) = req.into_parts();
    if let Err(e) = st.limits.agent.ip(crate::auth::client_info(&parts).ip) {
        return e.into_response();
    }
    next.run(axum::extract::Request::from_parts(parts, body)).await
}

async fn llms_txt(State(st): State<AppState>) -> impl IntoResponse {
    let s = &st.cfg.site_url;
    let body = format!(
        "# Southstar\n\n\
> Australian coastal and marine apparel — sun shirts, fishing shirts, polos, boardshorts and dry bags built for salt, sun and boats.\n\n\
Prices are in AUD (GST inclusive) with NZD, JPY, SGD, HKD, KRW, EUR, USD, CAD and GBP available via `?currency=`. We currently ship within Australia only.\n\n\
## Agent endpoints\n\n\
- [Agent index]({s}/agent): machine-readable map of everything below\n\
- [Product catalog]({s}/agent/catalog.json): every active product and variant with price, stock and specs (`?currency=USD`)\n\
- [Policies]({s}/agent/policies.json): shipping, returns, payments, contact\n\
- Agentic Commerce Protocol checkout: `POST {s}/agent/acp/checkout_sessions` (payment via Stripe Shared Payment Token)\n\
- MCP server (JSON-RPC over HTTP): `POST {s}/agent/mcp` — tools: search_products, get_product, check_stock, create_checkout\n\n\
## Human pages\n\n\
- [Shop]({s}/shop)\n- [Journal]({s}/journal)\n- [About]({s}/about)\n- [Contact]({s}/contact)\n"
    );
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], body)
}

async fn index(State(st): State<AppState>) -> Json<Value> {
    let s = &st.cfg.site_url;
    Json(json!({
        "name": "Southstar",
        "description": "Australian coastal and marine apparel and dry bags.",
        "currency_default": money::BASE,
        "currencies": money::SUPPORTED,
        "ships_to": ["AU"],
        "endpoints": {
            "catalog": format!("{s}/agent/catalog.json"),
            "policies": format!("{s}/agent/policies.json"),
            "acp_checkout_sessions": format!("{s}/agent/acp/checkout_sessions"),
            "mcp": format!("{s}/agent/mcp"),
        },
        "protocols": {
            "acp": { "version": "2025-09-29", "payment_provider": "stripe", "payment_methods": ["card"], "token": "stripe_shared_payment_token" },
            "mcp": { "transport": "streamable-http", "protocolVersion": MCP_VERSION },
        },
    }))
}

#[derive(Deserialize, Default)]
struct CurQ {
    currency: Option<String>,
}

/// Product feed. Fields align with the OpenAI/ACP product feed spec plus our richer variant data.
async fn catalog_feed(State(st): State<AppState>, Query(q): Query<CurQ>) -> AppResult<Response> {
    let currency = money::normalize(q.currency.as_deref());
    let site = st.cfg.site_url.clone();
    let ids: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>("SELECT id FROM products WHERE status = 'active' ORDER BY sort, title")
        .fetch_all(&st.db)
        .await?
        .into_iter()
        .map(|r| r.0)
        .collect();
    let mut pricing = Pricing::load(&st.db, &currency, None).await?;
    let mut items = vec![];
    for p in catalog::products_full(&st.db, &mut pricing, &ids).await? {
        let link = format!("{site}/products/{}", p.summary.slug);
        let image = p.images.first().map(|i| abs(&site, &i.url));
        let desc = strip_html(&p.description_html);
        let variants: Vec<Value> = p
            .variants
            .iter()
            .map(|v| {
                let opts = v.options.as_object().cloned().unwrap_or_default();
                json!({
                    "id": v.sku,
                    "variant_id": v.id,
                    "item_group_id": p.summary.id,
                    "title": format!("{} — {}", p.summary.title, opts.values().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" / ")),
                    "price": v.price,
                    "price_text": format!("{:.2} {}", v.price.amount as f64 / 10f64.powi(money::decimals(&currency) as i32), currency),
                    "compare_at": v.compare_at,
                    "availability": if v.in_stock { "in_stock" } else { "out_of_stock" },
                    "inventory_quantity": v.stock,
                    "options": v.options,
                    "size": opts.get("Size").or_else(|| opts.get("Volume")),
                    "color": opts.get("Colour"),
                    "mpn": v.sku,
                    "link": format!("{link}?variant={}", v.id),
                })
            })
            .collect();
        items.push(json!({
            "id": p.summary.id,
            "slug": p.summary.slug,
            "title": p.summary.title,
            "subtitle": p.summary.subtitle,
            "description": desc,
            "brand": "Southstar",
            "link": link,
            "image_link": image,
            "additional_image_links": p.images.iter().skip(1).map(|i| abs(&site, &i.url)).collect::<Vec<_>>(),
            "price_from": p.summary.price,
            "specs": p.specs,
            "collections": p.collections,
            "enable_search": true,
            "enable_checkout": true,
            "seller_name": "Southstar",
            "seller_url": site,
            "return_policy": format!("{site}/returns"),
            "return_window": 30,
            "shipping": "AU:Standard:9.95 AUD (free over 150 AUD), AU:Express:14.95 AUD",
            "variants": variants,
        }));
    }
    let body = json!({ "currency": currency, "generated_at": chrono::Utc::now(), "count": items.len(), "items": items });
    Ok(([(header::CACHE_CONTROL, "public, max-age=900")], Json(body)).into_response())
}

fn abs(site: &str, url: &str) -> String {
    if url.starts_with('/') { format!("{site}{url}") } else { url.to_string() }
}

async fn policies(State(st): State<AppState>) -> AppResult<Json<Value>> {
    let ship = settings::shipping(&st.db).await?;
    let s = &st.cfg.site_url;
    let aud = |v| Money::new(v, money::BASE);
    Ok(Json(json!({
        "shipping": {
            "countries": ["AU"],
            "carrier": "Australia Post",
            "options": [
                {"id": "standard", "title": "Standard", "price": aud(ship.standard), "business_days": [2, 7], "free_over": aud(ship.free_threshold)},
                {"id": "express", "title": "Express", "price": aud(ship.express), "business_days": [1, 3]}
            ],
            "international": "Not yet — contact us for international orders",
            "url": format!("{s}/shipping"),
        },
        "returns": { "window_days": 30, "condition": "Unworn with tags", "refund_method": "Original payment method", "url": format!("{s}/returns") },
        "payments": ["card", "apple_pay", "google_pay", "link", "afterpay"],
        "tax": "Prices include 10% Australian GST",
        "discounts": "One code per order",
        "contact": { "email": st.cfg.contact_inbox, "url": format!("{s}/contact") },
        "terms": format!("{s}/terms"),
        "privacy": format!("{s}/privacy"),
    })))
}

// ── ACP ────────────────────────────────────────────────────────

#[derive(Deserialize, Clone)]
struct AcpItem {
    id: String,
    quantity: i32,
}

#[derive(Deserialize, Default)]
struct AcpBody {
    items: Option<Vec<AcpItem>>,
    buyer: Option<Value>,
    fulfillment_address: Option<Value>,
    fulfillment_option_id: Option<String>,
    currency: Option<String>,
}

fn acp_error(status: StatusCode, code: &str, msg: &str) -> Response {
    (status, Json(json!({ "type": "invalid_request", "code": code, "message": msg }))).into_response()
}

/// Resolve item ids (SKU or variant uuid) → variant ids.
async fn resolve_items(st: &AppState, items: &[AcpItem]) -> AppResult<Vec<(Uuid, i32, String)>> {
    let mut out = vec![];
    for it in items {
        let row: Option<(Uuid,)> = sqlx::query_as(
            "SELECT v.id FROM variants v JOIN products p ON p.id = v.product_id
             WHERE p.status = 'active' AND (v.sku = $1 OR v.id::text = $1)",
        )
        .bind(&it.id)
        .fetch_optional(&st.db)
        .await?;
        if let Some((vid,)) = row {
            out.push((vid, it.quantity.clamp(1, 99), it.id.clone()));
        }
    }
    Ok(out)
}

/// Build the ACP CheckoutSession object from a stored row.
async fn render_session(st: &AppState, id: &str) -> AppResult<Value> {
    let (status, currency, items, buyer, address, option, order_id): (String, String, Value, Option<Value>, Option<Value>, Option<String>, Option<Uuid>) =
        sqlx::query_as("SELECT status, currency, items, buyer, address, fulfillment_option, order_id FROM acp_sessions WHERE id = $1")
            .bind(id)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
    let req: Vec<AcpItem> = serde_json::from_value(items).unwrap_or_default();
    let resolved = resolve_items(st, &req).await?;
    let triples: Vec<(Uuid, Uuid, i32)> = resolved.iter().map(|(v, q, _)| (Uuid::new_v4(), *v, *q)).collect();
    let (lines, pricing) = cart::price_lines(&st.db, &triples, &currency, None).await?;

    let mut messages = vec![];
    let mut line_items = vec![];
    let mut items_total = 0i64;
    let mut subtotal_aud = 0i64;
    for (i, (_, l, _)) in lines.iter().enumerate() {
        let base = l.unit * l.qty as i64;
        items_total += base;
        subtotal_aud += l.aud_unit * l.qty as i64;
        if l.qty > l.variant.stock {
            messages.push(json!({"type": "error", "code": "out_of_stock", "param": format!("$.line_items[{i}]"),
                "content_type": "plain", "content": format!("Only {} in stock", l.variant.stock.max(0))}));
        }
        line_items.push(json!({
            "id": l.variant.sku,
            "item": {"id": resolved.get(i).map(|r| r.2.clone()).unwrap_or_else(|| l.variant.sku.clone()), "quantity": l.qty},
            "base_amount": base, "discount": 0, "subtotal": base, "tax": base / 11, "total": base,
        }));
    }
    if lines.len() < req.len() {
        messages.push(json!({"type": "error", "code": "invalid", "content_type": "plain", "content": "One or more items are unavailable"}));
    }

    let ship = settings::shipping(&st.db).await?;
    let fx = &pricing.fx;
    let std_amt = if subtotal_aud >= ship.free_threshold { 0 } else { fx.convert(ship.standard, &currency) };
    let exp_amt = fx.convert(ship.express, &currency);
    let now = chrono::Utc::now();
    let opt = |id: &str, title: &str, amt: i64, min: i64, max: i64| json!({
        "type": "shipping", "id": id, "title": title, "subtitle": format!("{min}–{max} business days"), "carrier": "Australia Post",
        "earliest_delivery_time": now + chrono::Duration::days(min), "latest_delivery_time": now + chrono::Duration::days(max + 2),
        "subtotal": amt, "tax": amt / 11, "total": amt,
    });
    let options = vec![opt("standard", "Standard", std_amt, 2, 7), opt("express", "Express", exp_amt, 1, 3)];
    let selected = option.clone().unwrap_or_else(|| "standard".into());
    let ship_amt = if selected == "express" { exp_amt } else { std_amt };
    let total = items_total + ship_amt;

    let au = address.as_ref().map(|a| a["country"].as_str().unwrap_or_default().eq_ignore_ascii_case("AU"));
    if au == Some(false) {
        messages.push(json!({"type": "error", "code": "invalid", "param": "$.fulfillment_address",
            "content_type": "plain", "content": "We currently ship within Australia only"}));
    }
    let ready = !lines.is_empty() && address.is_some() && au == Some(true) && messages.iter().all(|m| m["type"] != "error");
    let status = match status.as_str() {
        "completed" | "canceled" => status,
        _ if ready => "ready_for_payment".into(),
        _ => "not_ready_for_payment".into(),
    };
    sqlx::query("UPDATE acp_sessions SET status = $2, updated_at = now() WHERE id = $1 AND status NOT IN ('completed','canceled')")
        .bind(id)
        .bind(&status)
        .execute(&st.db)
        .await?;

    let s = &st.cfg.site_url;
    let mut out = json!({
        "id": id,
        "buyer": buyer,
        "payment_provider": {"provider": "stripe", "supported_payment_methods": ["card"]},
        "status": status,
        "currency": currency.to_ascii_lowercase(),
        "line_items": line_items,
        "fulfillment_address": address,
        "fulfillment_options": options,
        "fulfillment_option_id": selected,
        "totals": [
            {"type": "items_base_amount", "display_text": "Item(s) total", "amount": items_total},
            {"type": "subtotal", "display_text": "Subtotal", "amount": items_total},
            {"type": "fulfillment", "display_text": "Shipping", "amount": ship_amt},
            {"type": "tax", "display_text": "GST (included)", "amount": total / 11},
            {"type": "total", "display_text": "Total", "amount": total},
        ],
        "messages": messages,
        "links": [
            {"type": "terms_of_use", "url": format!("{s}/terms")},
            {"type": "privacy_policy", "url": format!("{s}/privacy")},
            {"type": "seller_shop_policies", "url": format!("{s}/returns")},
        ],
    });
    if let Some(oid) = order_id {
        let (num,): (i64,) = sqlx::query_as("SELECT number FROM orders WHERE id = $1").bind(oid).fetch_one(&st.db).await?;
        out["order"] = json!({"id": oid, "checkout_session_id": id, "permalink_url": format!("{s}/account/orders?n={num}")});
    }
    Ok(out)
}

async fn acp_create(State(st): State<AppState>, Json(b): Json<AcpBody>) -> AppResult<Response> {
    let items = b.items.unwrap_or_default();
    if items.is_empty() {
        return Ok(acp_error(StatusCode::BAD_REQUEST, "missing", "items is required"));
    }
    let currency = money::normalize(b.currency.as_deref());
    let id = format!("cs_ss_{}", &random_token()[..24]);
    sqlx::query("INSERT INTO acp_sessions (id, currency, items, buyer, address, fulfillment_option) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(&id)
        .bind(&currency)
        .bind(json!(items.iter().map(|i| json!({"id": i.id, "quantity": i.quantity})).collect::<Vec<_>>()))
        .bind(&b.buyer)
        .bind(&b.fulfillment_address)
        .bind(&b.fulfillment_option_id)
        .execute(&st.db)
        .await?;
    Ok((StatusCode::CREATED, Json(render_session(&st, &id).await?)).into_response())
}

async fn acp_get(State(st): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    Ok(Json(render_session(&st, &id).await?))
}

async fn acp_update(State(st): State<AppState>, Path(id): Path<String>, Json(b): Json<AcpBody>) -> AppResult<Response> {
    let (status,): (String,) = sqlx::query_as("SELECT status FROM acp_sessions WHERE id = $1")
        .bind(&id)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NotFound)?;
    if status == "completed" || status == "canceled" {
        return Ok(acp_error(StatusCode::METHOD_NOT_ALLOWED, "invalid", "Session is closed"));
    }
    sqlx::query(
        "UPDATE acp_sessions SET items = COALESCE($2, items), buyer = COALESCE($3, buyer), address = COALESCE($4, address),
           fulfillment_option = COALESCE($5, fulfillment_option), updated_at = now() WHERE id = $1",
    )
    .bind(&id)
    .bind(b.items.map(|i| json!(i.iter().map(|x| json!({"id": x.id, "quantity": x.quantity})).collect::<Vec<_>>())))
    .bind(&b.buyer)
    .bind(&b.fulfillment_address)
    .bind(&b.fulfillment_option_id)
    .execute(&st.db)
    .await?;
    Ok(Json(render_session(&st, &id).await?).into_response())
}

#[derive(Deserialize)]
struct CompleteBody {
    buyer: Option<Value>,
    payment_data: Value,
}

async fn acp_complete(
    State(st): State<AppState>,
    client: ClientInfo,
    Path(id): Path<String>,
    Json(b): Json<CompleteBody>,
) -> AppResult<Response> {
    if let Some(buyer) = &b.buyer {
        sqlx::query("UPDATE acp_sessions SET buyer = $2 WHERE id = $1").bind(&id).bind(buyer).execute(&st.db).await?;
    }
    let session = render_session(&st, &id).await?;
    if session["status"] == "completed" {
        return Ok(Json(session).into_response());
    }
    if session["status"] != "ready_for_payment" {
        return Ok(acp_error(StatusCode::UNPROCESSABLE_ENTITY, "invalid", "Session isn't ready for payment"));
    }
    let token = b.payment_data["token"].as_str().unwrap_or_default();
    if b.payment_data["provider"] != "stripe" || token.is_empty() {
        return Ok(acp_error(StatusCode::BAD_REQUEST, "invalid", "payment_data must be a Stripe shared payment token"));
    }
    let email = session["buyer"]["email"].as_str().unwrap_or_default().to_string();
    if email.is_empty() {
        return Ok(acp_error(StatusCode::BAD_REQUEST, "missing", "buyer.email is required"));
    }
    let total = session["totals"].as_array().and_then(|t| t.iter().find(|x| x["type"] == "total")).and_then(|x| x["amount"].as_i64()).unwrap_or(0);
    let shipping = session["totals"].as_array().and_then(|t| t.iter().find(|x| x["type"] == "fulfillment")).and_then(|x| x["amount"].as_i64()).unwrap_or(0);
    let currency = session["currency"].as_str().unwrap_or("aud").to_ascii_uppercase();

    // Charge with the Shared Payment Token.
    let mut f: Form = vec![];
    kv(&mut f, "amount", total);
    kv(&mut f, "currency", currency.to_ascii_lowercase());
    kv(&mut f, "shared_payment_granted_token", token);
    kv(&mut f, "confirm", "true");
    kv(&mut f, "receipt_email", &email);
    kv(&mut f, "metadata[acp_session]", &id);
    let pi = stripe::post(&st, "/payment_intents", &f, Some(&format!("acp-{id}"))).await?;
    if pi["status"] != "succeeded" && pi["status"] != "processing" {
        return Ok(acp_error(StatusCode::PAYMENT_REQUIRED, "payment_declined", "Payment was not successful"));
    }

    let req: Vec<AcpItem> = sqlx::query_as::<_, (Value,)>("SELECT items FROM acp_sessions WHERE id = $1")
        .bind(&id)
        .fetch_one(&st.db)
        .await
        .map(|r| serde_json::from_value(r.0).unwrap_or_default())?;
    let resolved = resolve_items(&st, &req).await?;
    let triples: Vec<(Uuid, Uuid, i32)> = resolved.iter().map(|(v, q, _)| (Uuid::new_v4(), *v, *q)).collect();
    let (lines, pricing) = cart::price_lines(&st.db, &triples, &currency, None).await?;
    let subtotal: i64 = lines.iter().map(|(_, l, _)| l.unit * l.qty as i64).sum();
    let source = client.user_agent.as_deref().map(agent_name);
    let o = NewOrder {
        email,
        status: "paid".into(),
        currency: currency.clone(),
        subtotal,
        shipping,
        tax: total / 11,
        total,
        total_aud: pricing.fx.to_aud(total, &currency),
        net_aud: pricing.fx.to_aud(subtotal, &currency),
        shipping_address: session["fulfillment_address"].as_object().map(|_| session["fulfillment_address"].clone()),
        shipping_method: session["fulfillment_option_id"].as_str().map(str::to_string),
        stripe_payment_intent: pi["id"].as_str().map(str::to_string),
        stripe_session: Some(id.clone()),
        channel: "agentic".into(),
        source: source.map(str::to_string),
        items: lines
            .iter()
            .map(|(_, l, _)| NewItem {
                variant_id: l.variant.id,
                sku: l.variant.sku.clone(),
                title: l.title.clone(),
                options: l.variant.options.clone(),
                qty: l.qty,
                unit: l.unit,
                line: l.unit * l.qty as i64,
                sale_id: l.sale.as_ref().map(|s| s.sale_id),
            })
            .collect(),
        ..Default::default()
    };
    let mut tx = st.db.begin().await?;
    let (oid, number) = orders::create(&mut tx, &o, &AuditCtx::agent(&client)).await?;
    sqlx::query("UPDATE acp_sessions SET status = 'completed', order_id = $2, updated_at = now() WHERE id = $1")
        .bind(&id)
        .bind(oid)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    st.invalidate();
    orders::send_confirmation(&st, &o, number).await;
    Ok(Json(render_session(&st, &id).await?).into_response())
}

fn agent_name(ua: &str) -> &'static str {
    let ua = ua.to_ascii_lowercase();
    if ua.contains("chatgpt") || ua.contains("openai") {
        "chatgpt"
    } else if ua.contains("claude") || ua.contains("anthropic") {
        "claude"
    } else if ua.contains("perplexity") {
        "perplexity"
    } else if ua.contains("gemini") || ua.contains("google") {
        "gemini"
    } else {
        "agent"
    }
}

async fn acp_cancel(State(st): State<AppState>, Path(id): Path<String>) -> AppResult<Response> {
    let r = sqlx::query("UPDATE acp_sessions SET status = 'canceled', updated_at = now() WHERE id = $1 AND status <> 'completed'")
        .bind(&id)
        .execute(&st.db)
        .await?;
    if r.rows_affected() == 0 {
        return Ok(acp_error(StatusCode::METHOD_NOT_ALLOWED, "invalid", "Session can't be canceled"));
    }
    Ok(Json(render_session(&st, &id).await?).into_response())
}

// ── MCP ────────────────────────────────────────────────────────

const MCP_VERSION: &str = "2025-06-18";

async fn mcp_get() -> StatusCode {
    // No server-initiated stream.
    StatusCode::METHOD_NOT_ALLOWED
}

fn tools() -> Value {
    json!([
        {"name": "search_products", "description": "Search Southstar products by keyword and/or collection. Returns titles, prices and URLs.",
         "inputSchema": {"type": "object", "properties": {
            "query": {"type": "string"}, "collection": {"type": "string"},
            "currency": {"type": "string", "enum": money::SUPPORTED}, "limit": {"type": "integer", "minimum": 1, "maximum": 50}}}},
        {"name": "get_product", "description": "Full product detail: description, specs, variants (SKU, options, price, stock).",
         "inputSchema": {"type": "object", "required": ["slug"], "properties": {"slug": {"type": "string"}, "currency": {"type": "string"}}}},
        {"name": "check_stock", "description": "Stock for one or more SKUs.",
         "inputSchema": {"type": "object", "required": ["skus"], "properties": {"skus": {"type": "array", "items": {"type": "string"}}}}},
        {"name": "create_checkout", "description": "Create an Agentic Commerce Protocol checkout session for SKUs. Complete it via POST /agent/acp/checkout_sessions/{id}/complete with a Stripe shared payment token. Ships to Australia only.",
         "inputSchema": {"type": "object", "required": ["items"], "properties": {
            "items": {"type": "array", "items": {"type": "object", "required": ["id", "quantity"], "properties": {"id": {"type": "string", "description": "SKU"}, "quantity": {"type": "integer"}}}},
            "currency": {"type": "string"}, "buyer": {"type": "object"}, "fulfillment_address": {"type": "object"}}}}
    ])
}

async fn call_tool(st: &AppState, name: &str, args: &Value) -> AppResult<Value> {
    let currency = money::normalize(args["currency"].as_str());
    match name {
        "search_products" => {
            let limit = args["limit"].as_i64().unwrap_or(10).clamp(1, 50);
            let q = args["query"].as_str().map(|q| q.trim().chars().take(100).collect::<String>()).filter(|q| !q.is_empty());
            let ids: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>(
                "SELECT p.id FROM products p WHERE p.status = 'active'
                   AND ($1::text IS NULL OR p.search @@ websearch_to_tsquery('english', $1) OR p.title % $1)
                   AND ($2::text IS NULL OR p.id IN (SELECT cp.product_id FROM collection_products cp JOIN collections c ON c.id = cp.collection_id WHERE c.slug = $2))
                 ORDER BY p.featured DESC, p.sort LIMIT $3",
            )
            .bind(q)
            .bind(args["collection"].as_str())
            .bind(limit)
            .fetch_all(&st.db)
            .await?
            .into_iter()
            .map(|r| r.0)
            .collect();
            let mut pricing = Pricing::load(&st.db, &currency, None).await?;
            let items = catalog::summaries(&st.db, &mut pricing, &ids).await?;
            Ok(json!({ "items": items.iter().map(|p| json!({
                "slug": p.slug, "title": p.title, "subtitle": p.subtitle, "price": p.price.formatted,
                "url": format!("{}/products/{}", st.cfg.site_url, p.slug), "badges": p.badges
            })).collect::<Vec<_>>() }))
        }
        "get_product" => {
            let slug = args["slug"].as_str().unwrap_or_default();
            let mut pricing = Pricing::load(&st.db, &currency, None).await?;
            let p = catalog::product_by_slug(&st.db, &mut pricing, slug).await?.ok_or(AppError::NotFound)?;
            Ok(json!({
                "slug": p.summary.slug, "title": p.summary.title, "description": strip_html(&p.description_html),
                "specs": p.specs, "url": format!("{}/products/{}", st.cfg.site_url, p.summary.slug),
                "variants": p.variants.iter().map(|v| json!({"sku": v.sku, "options": v.options, "price": v.price.formatted, "in_stock": v.in_stock, "stock": v.stock})).collect::<Vec<_>>()
            }))
        }
        "check_stock" => {
            let skus: Vec<String> = args["skus"].as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect()).unwrap_or_default();
            let rows: Vec<(String, i32)> = sqlx::query_as("SELECT sku, stock FROM variants WHERE sku = ANY($1)").bind(&skus).fetch_all(&st.db).await?;
            Ok(json!({ "items": rows.iter().map(|r| json!({"sku": r.0, "stock": r.1, "in_stock": r.1 > 0})).collect::<Vec<_>>() }))
        }
        "create_checkout" => {
            let items: Vec<AcpItem> = serde_json::from_value(args["items"].clone())
                .map_err(|_| AppError::bad("invalid_items", "items must be [{id, quantity}]"))?;
            let id = format!("cs_ss_{}", &random_token()[..24]);
            sqlx::query("INSERT INTO acp_sessions (id, currency, items, buyer, address) VALUES ($1,$2,$3,$4,$5)")
                .bind(&id)
                .bind(&currency)
                .bind(json!(items.iter().map(|i| json!({"id": i.id, "quantity": i.quantity})).collect::<Vec<_>>()))
                .bind(args.get("buyer").filter(|v| !v.is_null()))
                .bind(args.get("fulfillment_address").filter(|v| !v.is_null()))
                .execute(&st.db)
                .await?;
            render_session(st, &id).await
        }
        _ => Err(AppError::bad("unknown_tool", format!("Unknown tool: {name}"))),
    }
}

async fn mcp(State(st): State<AppState>, Json(req): Json<Value>) -> Response {
    let id = req.get("id").cloned();
    let method = req["method"].as_str().unwrap_or_default();
    // Notifications (no id) get 202 with no body.
    if id.is_none() {
        return StatusCode::ACCEPTED.into_response();
    }
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": MCP_VERSION,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": "southstar", "title": "Southstar Store", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Southstar sells Australian coastal/marine apparel and dry bags. Prices default to AUD; pass currency for others. Ships to Australia only.",
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let name = req["params"]["name"].as_str().unwrap_or_default();
            let args = req["params"]["arguments"].clone();
            match call_tool(&st, name, &args).await {
                Ok(v) => Ok(json!({
                    "content": [{"type": "text", "text": v.to_string()}],
                    "structuredContent": v,
                    "isError": false
                })),
                Err(e) => Ok(json!({"content": [{"type": "text", "text": e.to_string()}], "isError": true})),
            }
        }
        _ => Err((-32601, format!("Method not found: {method}"))),
    };
    let body = match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
    };
    Json(body).into_response()
}
