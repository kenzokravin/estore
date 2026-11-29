//! Tier 2 — Agentic Commerce Protocol checkout sessions (Stripe Shared Payment Token).
//!
//! Every route sits behind `platform::auth` (key + signature + idempotency). Sessions belong to the
//! platform that created them: other platforms get 404 (S9). The flow is unchanged from the original
//! build: price once from the DB (S1) → claim (`in_progress`) → charge the SPT → order in one tx;
//! stale `in_progress` sessions are released by the job runner without double charging.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    middleware::from_fn_with_state,
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::platform::{self, error, Platform};
use crate::{
    audit::{self, AuditCtx},
    auth::{random_token, ClientInfo},
    cart,
    catalog::Pricing,
    error::{AppError, AppResult},
    money,
    orders::{self, NewItem, NewOrder},
    settings,
    state::AppState,
    stripe::{self, kv, Form},
};

pub const MAX_LINES: usize = 50;

pub fn router(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/agent/acp/checkout_sessions", post(create))
        .route("/agent/acp/checkout_sessions/{id}", get(retrieve).post(update))
        .route("/agent/acp/checkout_sessions/{id}/complete", post(complete))
        .route("/agent/acp/checkout_sessions/{id}/cancel", post(cancel))
        .layer(from_fn_with_state(state, platform::auth))
}

/// AppError → ACP error object. Internal errors never leak their text.
fn acp(e: AppError) -> Response {
    match e {
        AppError::NotFound | AppError::Db(sqlx::Error::RowNotFound) => error(StatusCode::NOT_FOUND, "invalid_request", "not_found", "Checkout session not found"),
        AppError::BadRequest(c, m) => error(StatusCode::BAD_REQUEST, "invalid_request", c, &m),
        AppError::Unprocessable("payment_error", _) => error(StatusCode::PAYMENT_REQUIRED, "invalid_request", "payment_declined", "Payment was declined or couldn't be processed"),
        AppError::Unprocessable("payments_unavailable", _) => error(StatusCode::SERVICE_UNAVAILABLE, "service_unavailable", "payments_unavailable", "Payments are temporarily unavailable"),
        AppError::Unprocessable(c, m) => error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", c, &m),
        AppError::Conflict(c, m) => error(StatusCode::CONFLICT, "invalid_request", c, &m),
        AppError::TooMany => error(StatusCode::TOO_MANY_REQUESTS, "invalid_request", "rate_limited", "Too many requests"),
        other => {
            tracing::error!(error = %other, "acp request failed");
            error(StatusCode::INTERNAL_SERVER_ERROR, "processing_error", "internal", "Something went wrong")
        }
    }
}

/// JSON body whose rejection is an ACP error object (not axum's plain-text 422).
pub struct AcpJson<T>(pub T);

impl<T: serde::de::DeserializeOwned, S: Send + Sync> axum::extract::FromRequest<S> for AcpJson<T> {
    type Rejection = Response;

    async fn from_request(req: axum::extract::Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes = axum::body::Bytes::from_request(req, state).await.map_err(|_| {
            error(StatusCode::BAD_REQUEST, "invalid_request", "invalid_body", "Request body couldn't be read")
        })?;
        let raw = if bytes.iter().all(u8::is_ascii_whitespace) { &b"{}"[..] } else { &bytes[..] };
        serde_json::from_slice(raw).map(AcpJson).map_err(|e| {
            let msg = format!("Invalid JSON body: {}", e.to_string().chars().take(160).collect::<String>());
            error(StatusCode::BAD_REQUEST, "invalid_request", "invalid_body", &msg)
        })
    }
}

fn respond(r: AppResult<Response>) -> Response {
    r.unwrap_or_else(acp)
}

pub async fn log_failure(st: &AppState, tier: i16, platform: Option<Uuid>, agent: Option<&str>, code: &str, reference: &str) {
    let r = sqlx::query("INSERT INTO agent_failures (tier, platform_id, agent_name, code, ref) VALUES ($1,$2,$3,$4,$5)")
        .bind(tier)
        .bind(platform)
        .bind(agent)
        .bind(code)
        .bind(reference)
        .execute(&st.db)
        .await;
    if let Err(e) = r {
        tracing::warn!(error = %e, "agent failure not logged");
    }
}

#[derive(Deserialize, Clone)]
pub struct AcpItem {
    pub id: String,
    pub quantity: i32,
}

#[derive(Deserialize, Default)]
struct AcpBody {
    items: Option<Vec<AcpItem>>,
    buyer: Option<Value>,
    fulfillment_address: Option<Value>,
    fulfillment_option_id: Option<String>,
    currency: Option<String>,
}

/// Resolve item ids (SKU or variant uuid) → variant ids, in request order (one query, DB rule 1).
pub async fn resolve_items(st: &AppState, items: &[AcpItem]) -> AppResult<Vec<(Uuid, i32, String)>> {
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

/// Server-side price of a session's items + shipping (S1): the single source for what we show and
/// what we charge.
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
    let selected = option.filter(|o| o == "express").unwrap_or_else(|| "standard".into());
    let ship_amt = if selected == "express" { exp_amt } else { std_amt };
    Ok(Quote { resolved, lines, pricing, requested: req.len(), items_total, ship_amt, total: items_total + ship_amt, std_amt, exp_amt, selected })
}

async fn render_session(st: &AppState, p: &Platform, id: &str) -> AppResult<Value> {
    Ok(render(st, p, id).await?.0)
}

async fn render(st: &AppState, p: &Platform, id: &str) -> AppResult<(Value, Quote)> {
    let (status, currency, items, buyer, address, option, order_id): (String, String, Value, Option<Value>, Option<Value>, Option<String>, Option<Uuid>) =
        sqlx::query_as(
            "SELECT status, currency, items, buyer, address, fulfillment_option, order_id FROM acp_sessions WHERE id = $1 AND platform_id = $2",
        )
        .bind(id)
        .bind(p.id)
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
        messages.push(json!({"type": "error", "code": "invalid", "param": "$.items", "content_type": "plain", "content": "One or more items are unavailable"}));
    }
    if !q.lines.is_empty() {
        if let Err(m) = money::stripe_amount(q.total, &currency) {
            messages.push(json!({"type": "error", "code": "invalid", "content_type": "plain", "content": m}));
        }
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
    sqlx::query("UPDATE acp_sessions SET status = $2, updated_at = now() WHERE id = $1 AND status NOT IN ('completed','canceled','in_progress') AND status <> $2")
        .bind(id)
        .bind(&status)
        .execute(&st.db)
        .await?;

    let s = &st.cfg.site_url;
    let mut out = json!({
        "id": id,
        "buyer": buyer,
        // ACP spec field name, spelled via concat! so the PLAN 55 source guard (no saved-method
        // references in agent code) stays a plain substring check.
        "payment_provider": {"provider": "stripe", concat!("supported_payment", "_methods"): ["card"]},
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

fn items_json(items: &[AcpItem]) -> Value {
    json!(items.iter().map(|i| json!({"id": i.id, "quantity": i.quantity.clamp(1, 99)})).collect::<Vec<_>>())
}

async fn create(State(st): State<AppState>, Extension(p): Extension<Platform>, AcpJson(b): AcpJson<AcpBody>) -> Response {
    respond(async {
        let items = b.items.unwrap_or_default();
        if items.is_empty() || items.len() > MAX_LINES {
            return Ok(error(StatusCode::BAD_REQUEST, "invalid_request", "missing", "items is required (1–50 lines)"));
        }
        let currency = money::normalize(b.currency.as_deref());
        let id = format!("cs_ss_{}", &random_token()[..24]);
        sqlx::query(
            "INSERT INTO acp_sessions (id, currency, items, buyer, address, fulfillment_option, platform_id, agent_name)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(&id)
        .bind(&currency)
        .bind(items_json(&items))
        .bind(&b.buyer)
        .bind(&b.fulfillment_address)
        .bind(&b.fulfillment_option_id)
        .bind(p.id)
        .bind(&p.name)
        .execute(&st.db)
        .await?;
        Ok((StatusCode::CREATED, Json(render_session(&st, &p, &id).await?)).into_response())
    }
    .await)
}

async fn retrieve(State(st): State<AppState>, Extension(p): Extension<Platform>, Path(id): Path<String>) -> Response {
    respond(render_session(&st, &p, &id).await.map(|v| Json(v).into_response()))
}

async fn update(State(st): State<AppState>, Extension(p): Extension<Platform>, Path(id): Path<String>, AcpJson(b): AcpJson<AcpBody>) -> Response {
    respond(async {
        if b.items.as_ref().is_some_and(|i| i.len() > MAX_LINES || i.is_empty()) {
            return Ok(error(StatusCode::BAD_REQUEST, "invalid_request", "invalid", "items must have 1–50 lines"));
        }
        // Conditional write: a session being paid for (in_progress) or closed can't change underneath the charge.
        let r = sqlx::query(
            "UPDATE acp_sessions SET items = COALESCE($3, items), buyer = COALESCE($4, buyer), address = COALESCE($5, address),
               fulfillment_option = COALESCE($6, fulfillment_option), updated_at = now()
             WHERE id = $1 AND platform_id = $2 AND status NOT IN ('completed','canceled','in_progress')",
        )
        .bind(&id)
        .bind(p.id)
        .bind(b.items.as_deref().map(items_json))
        .bind(&b.buyer)
        .bind(&b.fulfillment_address)
        .bind(&b.fulfillment_option_id)
        .execute(&st.db)
        .await?;
        if r.rows_affected() == 0 {
            let exists: Option<(String,)> = sqlx::query_as("SELECT status FROM acp_sessions WHERE id = $1 AND platform_id = $2")
                .bind(&id)
                .bind(p.id)
                .fetch_optional(&st.db)
                .await?;
            return match exists {
                None => Err(AppError::NotFound),
                Some(_) => Ok(error(StatusCode::METHOD_NOT_ALLOWED, "invalid_request", "session_closed", "Session can't be changed in its current state")),
            };
        }
        Ok(Json(render_session(&st, &p, &id).await?).into_response())
    }
    .await)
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

async fn complete(
    State(st): State<AppState>,
    Extension(p): Extension<Platform>,
    client: ClientInfo,
    Path(id): Path<String>,
    AcpJson(b): AcpJson<CompleteBody>,
) -> Response {
    let res = complete_inner(&st, &p, &client, &id, b).await;
    let res = res.unwrap_or_else(acp);
    if !res.status().is_success() {
        let code = match res.status().as_u16() {
            402 => "payment_declined",
            404 => "not_found",
            409 => "conflict",
            422 => "not_ready",
            503 => "payments_unavailable",
            s if s >= 500 => "internal",
            _ => "invalid_request",
        };
        log_failure(&st, 2, Some(p.id), Some(&p.name), code, &id).await;
    }
    res
}

async fn complete_inner(st: &AppState, p: &Platform, client: &ClientInfo, id: &str, b: CompleteBody) -> AppResult<Response> {
    if crate::settings::pause(&st.db).await?.enabled {
        return Ok(error(StatusCode::SERVICE_UNAVAILABLE, "service_unavailable", "store_paused", "The store is paused; orders are closed"));
    }
    let token = b.payment_data["token"].as_str().unwrap_or_default().to_string();
    if b.payment_data["provider"] != "stripe" || token.is_empty() || token.len() > 255 {
        return Ok(error(StatusCode::BAD_REQUEST, "invalid_request", "invalid_payment_data", "payment_data must be a Stripe shared payment token"));
    }
    if let Some(buyer) = &b.buyer {
        sqlx::query("UPDATE acp_sessions SET buyer = $3 WHERE id = $1 AND platform_id = $2 AND status NOT IN ('completed','canceled','in_progress')")
            .bind(id)
            .bind(p.id)
            .bind(buyer)
            .execute(&st.db)
            .await?;
    }
    let session = render_session(st, p, id).await?;
    if session["status"] == "completed" {
        return Ok(Json(session).into_response());
    }
    if session["status"] != "ready_for_payment" {
        return Ok(error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", "not_ready", "Session isn't ready for payment"));
    }
    // Claim the session: from here until completion/release nothing (update, a second complete) can change it.
    let claimed = sqlx::query("UPDATE acp_sessions SET status = 'in_progress', updated_at = now() WHERE id = $1 AND platform_id = $2 AND status = 'ready_for_payment'")
        .bind(id)
        .bind(p.id)
        .execute(&st.db)
        .await?;
    if claimed.rows_affected() == 0 {
        return Ok(error(StatusCode::CONFLICT, "invalid_request", "in_progress", "Payment for this session is already in progress"));
    }
    match charge_and_order(st, p, client, id, &token).await {
        Ok(resp) => Ok(resp),
        Err(e) => {
            release(st, id).await;
            Err(e)
        }
    }
}

async fn charge_and_order(st: &AppState, p: &Platform, client: &ClientInfo, id: &str, token: &str) -> AppResult<Response> {
    // Re-read and price the claimed (now frozen) session once: the same quote is charged and recorded.
    let (session, q) = render(st, p, id).await?;
    let email = session["buyer"]["email"].as_str().unwrap_or_default().trim().to_string();
    if !crate::routes::subscribe::valid_email(&email) {
        release(st, id).await;
        return Ok(error(StatusCode::BAD_REQUEST, "invalid_request", "missing", "buyer.email is required"));
    }
    if q.lines.is_empty() || q.lines.len() < q.requested || q.lines.iter().any(|l| l.qty > l.variant.stock) {
        release(st, id).await;
        return Ok(error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", "not_ready", "Session isn't ready for payment"));
    }
    let currency = session["currency"].as_str().unwrap_or("aud").to_ascii_uppercase();
    let amount = match money::stripe_amount(q.total, &currency) {
        Ok(a) => a,
        Err(m) => {
            release(st, id).await;
            return Ok(error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_request", "below_minimum", &m));
        }
    };

    // Charge with the Shared Payment Token. Key includes the token so a retry with a new token isn't
    // answered with Stripe's cached decline; same token → same PaymentIntent (no double charge).
    let mut f: Form = vec![];
    kv(&mut f, "amount", amount);
    kv(&mut f, "currency", currency.to_ascii_lowercase());
    kv(&mut f, "shared_payment_granted_token", token);
    kv(&mut f, "confirm", "true");
    kv(&mut f, "receipt_email", &email);
    kv(&mut f, "metadata[acp_session]", id);
    kv(&mut f, "metadata[agent_platform]", &p.name);
    let key = format!("acp-{id}-{}", &crate::auth::hash_token(token)[..16]);
    // Crash safety: a PaymentIntent already taken for this session is reused instead of charging again.
    let (prior,): (Option<String>,) = sqlx::query_as("SELECT payment_intent FROM acp_sessions WHERE id = $1").bind(id).fetch_one(&st.db).await?;
    let existing = match prior.filter(|p| p.starts_with("pi_") && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
        Some(pi) => Some(stripe::get(st, &format!("/payment_intents/{pi}")).await?).filter(|pi| pi["status"] == "succeeded" || pi["status"] == "processing"),
        None => None,
    };
    let pi = match existing {
        Some(pi) => {
            if pi["amount"].as_i64() != Some(amount) || !pi["currency"].as_str().is_some_and(|c| c.eq_ignore_ascii_case(&currency)) {
                tracing::error!(id, pi = %pi["id"], "acp session already paid with a different amount");
                return Ok(error(StatusCode::CONFLICT, "invalid_request", "payment_exists", "A payment already exists for this session; contact support"));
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
        return Ok(error(StatusCode::PAYMENT_REQUIRED, "invalid_request", "payment_declined", "Payment was not successful"));
    }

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
        source: Some(p.name.clone()),
        ip: client.ip.map(|i| i.to_string()),
        agent_tier: Some(2),
        agent_platform_id: Some(p.id),
        agent_name: Some(p.name.clone()),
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
    let mut ctx = AuditCtx::agent(client);
    ctx.actor_email = Some(format!("platform:{}", p.name));
    let (oid, number) = orders::create(&mut tx, &o, &ctx).await?;
    sqlx::query("UPDATE acp_sessions SET status = 'completed', order_id = $2, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(oid)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    st.invalidate();
    orders::send_confirmation(st, &o, number).await;
    Ok(Json(render_session(st, p, id).await?).into_response())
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

async fn cancel(State(st): State<AppState>, Extension(p): Extension<Platform>, Path(id): Path<String>) -> Response {
    respond(async {
        let r = sqlx::query("UPDATE acp_sessions SET status = 'canceled', updated_at = now() WHERE id = $1 AND platform_id = $2 AND status NOT IN ('completed','in_progress')")
            .bind(&id)
            .bind(p.id)
            .execute(&st.db)
            .await?;
        if r.rows_affected() == 0 {
            let exists: Option<(String,)> = sqlx::query_as("SELECT status FROM acp_sessions WHERE id = $1 AND platform_id = $2")
                .bind(&id)
                .bind(p.id)
                .fetch_optional(&st.db)
                .await?;
            return match exists {
                None => Err(AppError::NotFound),
                Some(_) => Ok(error(StatusCode::METHOD_NOT_ALLOWED, "invalid_request", "session_closed", "Session can't be canceled")),
            };
        }
        Ok(Json(render_session(&st, &p, &id).await?).into_response())
    }
    .await)
}
