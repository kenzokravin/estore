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
    audit::{self, AuditCtx},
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

/// Resolve item ids (SKU or variant uuid) → variant ids, in request order (one query, S14/DB rule 1).
async fn resolve_items(st: &AppState, items: &[AcpItem]) -> AppResult<Vec<(Uuid, i32, String)>> {
    let keys: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT v.id, v.sku FROM variants v JOIN products p ON p.id = v.product_id
         WHERE p.status = 'active' AND (v.sku = ANY($1) OR v.id::text = ANY($1))",
    )
    .bind(&keys)
    .fetch_all(&st.db)
    .await?;
    Ok(items
        .iter()
        .filter_map(|it| {
            rows.iter()
                .find(|(id, sku)| *sku == it.id || id.to_string() == it.id)
                .map(|(vid, _)| (*vid, it.quantity.clamp(1, 99), it.id.clone()))
        })
        .collect())
}

/// Server-side price of a session's items + shipping (S1). The single source for both what we show
/// and what we charge, so the charged amount and the order lines can never diverge.
struct Quote {
    resolved: Vec<(Uuid, i32, String)>,
    lines: Vec<cart::PricedLine>,
    pricing: Pricing,
    requested: usize,
    items_total: i64,
    ship_amt: i64,
    total: i64,
    std_amt: i64,
    exp_amt: i64,
    selected: String,
}

async fn quote(st: &AppState, items: Value, currency: &str, option: Option<String>) -> AppResult<Quote> {
    let req: Vec<AcpItem> = serde_json::from_value(items).unwrap_or_default();
    let resolved = resolve_items(st, &req).await?;
    let triples: Vec<(Uuid, Uuid, i32)> = resolved.iter().map(|(v, q, _)| (Uuid::new_v4(), *v, *q)).collect();
    let (priced, pricing) = cart::price_lines(&st.db, &triples, currency, None).await?;
    let lines: Vec<cart::PricedLine> = priced.into_iter().map(|(_, l, _)| l).collect();
    let items_total: i64 = lines.iter().map(|l| l.unit * l.qty as i64).sum();
    let subtotal_aud: i64 = lines.iter().map(|l| l.aud_unit * l.qty as i64).sum();
    let ship = settings::shipping(&st.db).await?;
    let std_amt = if subtotal_aud >= ship.free_threshold { 0 } else { pricing.fx.convert(ship.standard, currency) };
    let exp_amt = pricing.fx.convert(ship.express, currency);
    let selected = option.unwrap_or_else(|| "standard".into());
    let ship_amt = if selected == "express" { exp_amt } else { std_amt };
    Ok(Quote {
        resolved,
        lines,
        pricing,
        requested: req.len(),
        items_total,
        ship_amt,
        total: items_total + ship_amt,
        std_amt,
        exp_amt,
        selected,
    })
}

/// Build the ACP CheckoutSession object from a stored row.
async fn render_session(st: &AppState, id: &str) -> AppResult<Value> {
    Ok(render(st, id).await?.0)
}

async fn render(st: &AppState, id: &str) -> AppResult<(Value, Quote)> {
    let (status, currency, items, buyer, address, option, order_id): (String, String, Value, Option<Value>, Option<Value>, Option<String>, Option<Uuid>) =
        sqlx::query_as("SELECT status, currency, items, buyer, address, fulfillment_option, order_id FROM acp_sessions WHERE id = $1")
            .bind(id)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
    let q = quote(st, items, &currency, option).await?;

    let mut messages = vec![];
    let mut line_items = vec![];
    for (i, l) in q.lines.iter().enumerate() {
        let base = l.unit * l.qty as i64;
        if l.qty > l.variant.stock {
            messages.push(json!({"type": "error", "code": "out_of_stock", "param": format!("$.line_items[{i}]"),
                "content_type": "plain", "content": format!("Only {} in stock", l.variant.stock.max(0))}));
        }
        line_items.push(json!({
            "id": l.variant.sku,
            "item": {"id": q.resolved.get(i).map(|r| r.2.clone()).unwrap_or_else(|| l.variant.sku.clone()), "quantity": l.qty},
            "base_amount": base, "discount": 0, "subtotal": base, "tax": base / 11, "total": base,
        }));
    }
    if q.lines.len() < q.requested {
        messages.push(json!({"type": "error", "code": "invalid", "content_type": "plain", "content": "One or more items are unavailable"}));
    }

    let now = chrono::Utc::now();
    let opt = |id: &str, title: &str, amt: i64, min: i64, max: i64| json!({
        "type": "shipping", "id": id, "title": title, "subtitle": format!("{min}–{max} business days"), "carrier": "Australia Post",
        "earliest_delivery_time": now + chrono::Duration::days(min), "latest_delivery_time": now + chrono::Duration::days(max + 2),
        "subtotal": amt, "tax": amt / 11, "total": amt,
    });
    let options = vec![opt("standard", "Standard", q.std_amt, 2, 7), opt("express", "Express", q.exp_amt, 1, 3)];

    let au = address.as_ref().map(|a| a["country"].as_str().unwrap_or_default().eq_ignore_ascii_case("AU"));
    if au == Some(false) {
        messages.push(json!({"type": "error", "code": "invalid", "param": "$.fulfillment_address",
            "content_type": "plain", "content": "We currently ship within Australia only"}));
    }
    let ready = !q.lines.is_empty() && address.is_some() && au == Some(true) && messages.iter().all(|m| m["type"] != "error");
    let status = match status.as_str() {
        "completed" | "canceled" | "in_progress" => status,
        _ if ready => "ready_for_payment".into(),
        _ => "not_ready_for_payment".into(),
    };
    sqlx::query("UPDATE acp_sessions SET status = $2, updated_at = now() WHERE id = $1 AND status NOT IN ('completed','canceled','in_progress')")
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
        "fulfillment_option_id": q.selected,
        "totals": [
            {"type": "items_base_amount", "display_text": "Item(s) total", "amount": q.items_total},
            {"type": "subtotal", "display_text": "Subtotal", "amount": q.items_total},
            {"type": "fulfillment", "display_text": "Shipping", "amount": q.ship_amt},
            {"type": "tax", "display_text": "GST (included)", "amount": q.total / 11},
            {"type": "total", "display_text": "Total", "amount": q.total},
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
    Ok((out, q))
}

async fn acp_create(State(st): State<AppState>, Json(b): Json<AcpBody>) -> AppResult<Response> {
    let items = b.items.unwrap_or_default();
    if items.is_empty() || items.len() > 50 {
        return Ok(acp_error(StatusCode::BAD_REQUEST, "missing", "items is required (max 50)"));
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
    if b.items.as_ref().is_some_and(|i| i.len() > 50) {
        return Ok(acp_error(StatusCode::BAD_REQUEST, "invalid", "At most 50 items"));
    }
    // Conditional write: a session being paid for (in_progress) or closed can't change underneath the charge.
    let r = sqlx::query(
        "UPDATE acp_sessions SET items = COALESCE($2, items), buyer = COALESCE($3, buyer), address = COALESCE($4, address),
           fulfillment_option = COALESCE($5, fulfillment_option), updated_at = now()
         WHERE id = $1 AND status NOT IN ('completed','canceled','in_progress')",
    )
    .bind(&id)
    .bind(b.items.map(|i| json!(i.iter().map(|x| json!({"id": x.id, "quantity": x.quantity})).collect::<Vec<_>>())))
    .bind(&b.buyer)
    .bind(&b.fulfillment_address)
    .bind(&b.fulfillment_option_id)
    .execute(&st.db)
    .await?;
    if r.rows_affected() == 0 {
        let exists: Option<(String,)> = sqlx::query_as("SELECT status FROM acp_sessions WHERE id = $1").bind(&id).fetch_optional(&st.db).await?;
        return match exists {
            None => Err(AppError::NotFound),
            Some(_) => Ok(acp_error(StatusCode::METHOD_NOT_ALLOWED, "invalid", "Session is closed")),
        };
    }
    Ok(Json(render_session(&st, &id).await?).into_response())
}

#[derive(Deserialize)]
struct CompleteBody {
    buyer: Option<Value>,
    payment_data: Value,
}

async fn release(st: &AppState, id: &str) {
    let r = sqlx::query("UPDATE acp_sessions SET status = 'ready_for_payment', updated_at = now() WHERE id = $1 AND status = 'in_progress'")
        .bind(id)
        .execute(&st.db)
        .await;
    if let Err(e) = r {
        tracing::warn!(error = %e, id, "acp session not released");
    }
}

async fn acp_complete(
    State(st): State<AppState>,
    client: ClientInfo,
    Path(id): Path<String>,
    Json(b): Json<CompleteBody>,
) -> AppResult<Response> {
    let token = b.payment_data["token"].as_str().unwrap_or_default().to_string();
    if b.payment_data["provider"] != "stripe" || token.is_empty() {
        return Ok(acp_error(StatusCode::BAD_REQUEST, "invalid", "payment_data must be a Stripe shared payment token"));
    }
    if let Some(buyer) = &b.buyer {
        sqlx::query("UPDATE acp_sessions SET buyer = $2 WHERE id = $1 AND status NOT IN ('completed','canceled','in_progress')")
            .bind(&id)
            .bind(buyer)
            .execute(&st.db)
            .await?;
    }
    let session = render_session(&st, &id).await?;
    if session["status"] == "completed" {
        return Ok(Json(session).into_response());
    }
    if session["status"] != "ready_for_payment" {
        return Ok(acp_error(StatusCode::UNPROCESSABLE_ENTITY, "invalid", "Session isn't ready for payment"));
    }
    // Claim the session: from here until completion/release nothing (update, a second complete) can change it.
    let claimed = sqlx::query("UPDATE acp_sessions SET status = 'in_progress', updated_at = now() WHERE id = $1 AND status = 'ready_for_payment'")
        .bind(&id)
        .execute(&st.db)
        .await?;
    if claimed.rows_affected() == 0 {
        return Ok(acp_error(StatusCode::CONFLICT, "in_progress", "Payment for this session is already in progress"));
    }
    match charge_and_order(&st, &client, &id, &token).await {
        Ok(resp) => Ok(resp),
        Err(e) => {
            release(&st, &id).await;
            Err(e)
        }
    }
}

async fn charge_and_order(st: &AppState, client: &ClientInfo, id: &str, token: &str) -> AppResult<Response> {
    // Re-read and price the claimed (now frozen) session once: the same quote is charged and recorded.
    let (session, q) = render(st, id).await?;
    let email = session["buyer"]["email"].as_str().unwrap_or_default().trim().to_string();
    if !crate::routes::subscribe::valid_email(&email) {
        release(st, id).await;
        return Ok(acp_error(StatusCode::BAD_REQUEST, "missing", "buyer.email is required"));
    }
    if q.lines.is_empty() || q.lines.len() < q.requested || q.lines.iter().any(|l| l.qty > l.variant.stock) {
        release(st, id).await;
        return Ok(acp_error(StatusCode::UNPROCESSABLE_ENTITY, "invalid", "Session isn't ready for payment"));
    }
    let currency = session["currency"].as_str().unwrap_or("aud").to_ascii_uppercase();

    // Charge with the Shared Payment Token. Key includes the token so a retry with a new token isn't
    // answered with Stripe's cached decline; same token → same PaymentIntent (no double charge).
    let mut f: Form = vec![];
    kv(&mut f, "amount", q.total);
    kv(&mut f, "currency", currency.to_ascii_lowercase());
    kv(&mut f, "shared_payment_granted_token", token);
    kv(&mut f, "confirm", "true");
    kv(&mut f, "receipt_email", &email);
    kv(&mut f, "metadata[acp_session]", id);
    let key = format!("acp-{id}-{}", &crate::auth::hash_token(token)[..16]);
    // Crash safety: a PaymentIntent already taken for this session (recorded below, or recovered by the
    // stale-session tick) is reused instead of charging again — even if the retry brings a new token.
    let (prior,): (Option<String>,) = sqlx::query_as("SELECT payment_intent FROM acp_sessions WHERE id = $1").bind(id).fetch_one(&st.db).await?;
    let existing = match prior.filter(|p| p.starts_with("pi_") && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
        Some(p) => Some(stripe::get(st, &format!("/payment_intents/{p}")).await?).filter(|pi| pi["status"] == "succeeded" || pi["status"] == "processing"),
        None => None,
    };
    let pi = match existing {
        Some(pi) => {
            if pi["amount"].as_i64() != Some(q.total) || !pi["currency"].as_str().is_some_and(|c| c.eq_ignore_ascii_case(&currency)) {
                // The session changed after a charge was already taken: never charge twice, hand to a human.
                tracing::error!(id, pi = %pi["id"], "acp session already paid with a different amount");
                return Ok(acp_error(StatusCode::CONFLICT, "payment_exists", "A payment already exists for this session; contact support"));
            }
            pi
        }
        None => {
            let pi = stripe::post(st, "/payment_intents", &f, Some(&key)).await?;
            sqlx::query("UPDATE acp_sessions SET payment_intent = $2 WHERE id = $1").bind(id).bind(pi["id"].as_str()).execute(&st.db).await?;
            pi
        }
    };
    if pi["status"] != "succeeded" && pi["status"] != "processing" {
        release(st, id).await;
        return Ok(acp_error(StatusCode::PAYMENT_REQUIRED, "payment_declined", "Payment was not successful"));
    }

    let source = client.user_agent.as_deref().map(agent_name);
    let mut o = NewOrder {
        email,
        status: "paid".into(),
        currency: currency.clone(),
        subtotal: q.items_total,
        shipping: q.ship_amt,
        tax: q.total / 11,
        total: q.total,
        total_aud: q.pricing.fx.to_aud(q.total, &currency),
        net_aud: q.pricing.fx.to_aud(q.items_total, &currency),
        shipping_address: session["fulfillment_address"].as_object().map(|_| session["fulfillment_address"].clone()),
        shipping_method: Some(q.selected.clone()),
        stripe_payment_intent: pi["id"].as_str().map(str::to_string),
        stripe_session: Some(id.to_string()),
        channel: "agentic".into(),
        source: source.map(str::to_string),
        ip: client.ip.map(|i| i.to_string()),
        items: q
            .lines
            .iter()
            .map(|l| NewItem {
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
    // S1: what Stripe captured must equal what we priced.
    if let Some(got) = pi["amount"].as_i64().filter(|a| *a != q.total) {
        o.flags.push(format!("amount_mismatch:expected={},got={got}", q.total));
    }
    let mut tx = st.db.begin().await?;
    let (oid, number) = orders::create(&mut tx, &o, &AuditCtx::agent(client)).await?;
    sqlx::query("UPDATE acp_sessions SET status = 'completed', order_id = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(oid)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    st.invalidate();
    orders::send_confirmation(st, &o, number).await;
    Ok(Json(render_session(st, id).await?).into_response())
}

/// Background tick: a session stuck `in_progress` for > 10 min with no order means the process died
/// mid-completion. Put it back to `ready_for_payment` (audited) so the agent can retry. If Stripe already
/// holds a PaymentIntent for it, record that on the session first: the retried completion then reuses
/// it, so the buyer is never charged twice.
pub async fn release_stale(st: &AppState) -> anyhow::Result<()> {
    let stale: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT id, payment_intent FROM acp_sessions
         WHERE status = 'in_progress' AND order_id IS NULL AND updated_at < now() - interval '10 minutes' LIMIT 50",
    )
    .fetch_all(&st.db)
    .await?;
    for (id, pi) in stale {
        let mut found = pi.clone();
        if found.is_none() && st.cfg.stripe_secret.is_some() {
            let q = format!("metadata['acp_session']:'{}'", id.replace(['\'', '\\'], ""));
            let path = format!("/payment_intents/search?query={}", url::form_urlencoded::byte_serialize(q.as_bytes()).collect::<String>());
            match stripe::get(st, &path).await {
                Ok(r) => {
                    found = r["data"].as_array().and_then(|d| {
                        d.iter().find(|p| p["status"] == "succeeded" || p["status"] == "processing").and_then(|p| p["id"].as_str()).map(str::to_string)
                    });
                }
                Err(e) => {
                    // Can't prove there's no charge: leave it for the next tick rather than risk a double charge.
                    tracing::warn!(error = %e, id, "acp stale check: stripe search failed");
                    continue;
                }
            }
        }
        let mut tx = st.db.begin().await?;
        let r = sqlx::query(
            "UPDATE acp_sessions SET status = 'ready_for_payment', payment_intent = COALESCE(payment_intent, $2), updated_at = now()
             WHERE id = $1 AND status = 'in_progress' AND order_id IS NULL",
        )
        .bind(&id)
        .bind(&found)
        .execute(&mut *tx)
        .await?;
        if r.rows_affected() > 0 {
            audit::record(&mut tx, &AuditCtx::system(), "acp.session_released", "acp_session", Some(id.clone()),
                Some(json!({"status": "in_progress"})), Some(json!({"status": "ready_for_payment", "payment_intent": found}))).await?;
        }
        tx.commit().await?;
        tracing::warn!(id, payment_intent = ?found, "released stale acp session");
    }
    Ok(())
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
    let r = sqlx::query("UPDATE acp_sessions SET status = 'canceled', updated_at = now() WHERE id = $1 AND status NOT IN ('completed','in_progress')")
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
            let rows: Vec<(String, i32)> = sqlx::query_as(
                "SELECT v.sku, v.stock FROM variants v JOIN products p ON p.id = v.product_id WHERE p.status = 'active' AND v.sku = ANY($1)",
            )
            .bind(&skus)
            .fetch_all(&st.db)
            .await?;
            Ok(json!({ "items": rows.iter().map(|r| json!({"sku": r.0, "stock": r.1, "in_stock": r.1 > 0})).collect::<Vec<_>>() }))
        }
        "create_checkout" => {
            let items: Vec<AcpItem> = serde_json::from_value(args["items"].clone())
                .map_err(|_| AppError::bad("invalid_items", "items must be [{id, quantity}]"))?;
            if items.is_empty() || items.len() > 50 {
                return Err(AppError::bad("invalid_items", "items must have 1–50 entries"));
            }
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
                Err(e) => {
                    // Client errors carry a safe message; DB/internal errors must not leak their text.
                    let text = match &e {
                        AppError::BadRequest(_, m) | AppError::Unprocessable(_, m) | AppError::Conflict(_, m) => m.clone(),
                        AppError::NotFound | AppError::Db(sqlx::Error::RowNotFound) => "Not found".into(),
                        _ => {
                            tracing::error!(error = %e, "mcp tool failed");
                            "Something went wrong".into()
                        }
                    };
                    Ok(json!({"content": [{"type": "text", "text": text}], "isError": true}))
                }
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
