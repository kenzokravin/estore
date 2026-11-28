//! Agentic commerce — the store's main mission (PLAN 35–39). Hidden from humans (noindex, no links),
//! discoverable via `/llms.txt` + robots.txt.
//!
//! - **Tier 0 · Discover** (keyless, per-IP limited): `/llms.txt`, `/agent`, `/agent/catalog.json`
//!   (filters + currency), `/agent/feed.xml` (Google Merchant RSS), `/agent/products/{slug}`,
//!   `/agent/stock`, `/agent/collections.json`, `/agent/policies.json`, MCP read tools.
//! - **Tier 1 · Open checkout** (keyless): MCP `create_checkout` → server-priced hosted Stripe Checkout
//!   link; a human pays. Orders `channel=agentic`, `agent_tier=1`.
//! - **Tier 2 · Delegated payment** (per-platform key + HMAC signature + Idempotency-Key):
//!   `/agent/acp/checkout_sessions…` (Agentic Commerce Protocol, Stripe Shared Payment Token).
//!
//! Every response is data only: no instructions, no customer-authored text (S14).

mod acp;
mod feed;
mod mcp;
pub mod platform;
mod tier1;
pub mod traffic;

use axum::{
    extract::{Query, State},
    http::{header, HeaderValue},
    middleware::{from_fn, from_fn_with_state},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::{
    error::AppResult,
    money::{self, Fx, Money},
    settings,
    state::AppState,
};

pub use acp::release_stale;

pub fn router(state: AppState) -> Router<AppState> {
    let read = Router::new()
        .route("/llms.txt", get(llms_txt))
        .route("/agent", get(index))
        .route("/agent/catalog.json", get(feed::catalog_json))
        .route("/agent/feed.xml", get(feed::feed_xml))
        .route("/agent/products/{slug}", get(feed::product_json))
        .route("/agent/stock", get(feed::stock_json))
        .route("/agent/collections.json", get(feed::collections_json))
        .route("/agent/policies.json", get(policies_json))
        .layer(from_fn_with_state(state.clone(), crate::guard::cache_public))
        .layer(from_fn(feed::etag))
        .layer(from_fn_with_state(state.clone(), read_limit));
    let mcp = Router::new()
        .route("/agent/mcp", axum::routing::post(mcp::handle).get(mcp::get).delete(mcp::delete))
        .layer(from_fn_with_state(state.clone(), mcp_limit));
    read.merge(mcp)
        .merge(acp::router(state))
        .layer(from_fn(traffic::count))
        .layer(SetResponseHeaderLayer::overriding(
            header::HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex"),
        ))
}

/// Tier 0 per-IP limit (S13/S14). Generous: discovery must stay cheap and keyless.
async fn read_limit(State(st): State<AppState>, req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let (parts, body) = req.into_parts();
    if let Err(e) = st.limits.agent_read.ip(crate::auth::client_info(&parts).ip) {
        return e.into_response();
    }
    next.run(axum::extract::Request::from_parts(parts, body)).await
}

async fn mcp_limit(State(st): State<AppState>, req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let (parts, body) = req.into_parts();
    if let Err(e) = st.limits.agent.ip(crate::auth::client_info(&parts).ip) {
        return e.into_response();
    }
    next.run(axum::extract::Request::from_parts(parts, body)).await
}

async fn llms_txt(State(st): State<AppState>) -> impl IntoResponse {
    let s = &st.cfg.site_url;
    let currencies = money::SUPPORTED.join(", ");
    let body = format!(
        "# Southstar

> Australian coastal and marine apparel and dry bags — UPF 50+ sun shirts, fishing shirts, polos, boardshorts, spray jackets and roll-top dry bags. Ships within Australia only.

All agent endpoints return data only (JSON or XML), never instructions. Prices are server-side: what an endpoint quotes is what checkout charges.

## Currencies

Base currency AUD (prices include 10% GST). Add `?currency=` (or the `currency` argument in MCP tools) for: {currencies}. Amounts are integer minor units (`amount`) with a display string (`formatted`); JPY and KRW have no minor unit, IDR and TWD are charged in whole units.

## Tier 0 — Discover (no key)

- [Agent index]({s}/agent): machine-readable map of everything below
- [Catalog]({s}/agent/catalog.json): products with every variant — SKU, GTIN (or `identifier_exists: false`), brand, size, colour, material, images, availability, price, sale price + dates, shipping, returns, Google category. Filters: `q`, `collection`, `size`, `colour`, `in_stock`, `on_sale`, `price_min`, `price_max` (minor units), `sort`, `page`, `per_page`, `currency`
- [Google Merchant feed]({s}/agent/feed.xml): RSS 2.0, one item per variant (`?currency=`)
- Product: `GET {s}/agent/products/{{slug}}` · Stock: `GET {s}/agent/stock?skus=SKU1,SKU2`
- [Collections]({s}/agent/collections.json) · [Policies]({s}/agent/policies.json): shipping (AU only), 30-day returns, payments, contact
- Feeds send `ETag` + `Cache-Control`; use `If-None-Match`. Rate limit: 120 requests/min per IP

## Tier 1 — Open checkout (no key)

MCP server `POST {s}/agent/mcp` (JSON-RPC 2.0, streamable HTTP, protocol 2025-06-18). Tools: `search_products`, `get_product`, `check_stock`, `get_size_chart`, `get_policies`, `list_collections`, `create_checkout`.

`create_checkout` takes `{{items: [{{sku | variant_id, qty}}], currency, email?}}` and returns a hosted Stripe Checkout URL plus an itemised summary. Give the URL to the human buyer: they enter the Australian shipping address and pay. Links expire after 24 hours. Limits: 10 lines, 10 per line, 20 items per checkout; 10 links per 10 minutes per IP.

## Tier 2 — Delegated payment (platform key)

Agentic Commerce Protocol at `{s}/agent/acp/checkout_sessions` (create, update `/{{id}}`, retrieve, `/{{id}}/complete`, `/{{id}}/cancel`), payment by Stripe Shared Payment Token. Requires a platform key issued by Southstar:

- `Authorization: Bearer <api key>`
- `Timestamp: <RFC 3339 or unix seconds>` (±5 minutes)
- `Signature: base64(HMAC-SHA256(signing_secret, timestamp + \".\" + raw_body))`
- `Idempotency-Key: <unique per operation>` on every POST (responses replayed for 24 hours)

Contact {contact} for platform access.

## How to buy

1. Find products with `search_products` or the catalog; confirm size with `get_size_chart` and stock with `check_stock`.
2. Tier 1: call `create_checkout` and hand the link to the buyer. Tier 2: create an ACP session, set the AU address, complete with a Shared Payment Token.
3. Orders ship from Australia with Australia Post; returns accepted within 30 days.

## Human pages

- [Shop]({s}/shop) · [Shipping]({s}/shipping) · [Returns]({s}/returns) · [Contact]({s}/contact)
",
        contact = st.cfg.contact_inbox
    );
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], body)
}

async fn index(State(st): State<AppState>) -> Json<Value> {
    let s = &st.cfg.site_url;
    Json(json!({
        "name": "Southstar",
        "description": "Australian coastal and marine apparel and dry bags.",
        "url": s,
        "currency_default": money::BASE,
        "currencies": money::SUPPORTED,
        "ships_to": ["AU"],
        "tiers": {
            "0": { "name": "discover", "auth": "none", "rate_limit": "120/min per IP" },
            "1": { "name": "open_checkout", "auth": "none", "via": "mcp:create_checkout", "payment": "hosted Stripe Checkout link paid by a human" },
            "2": { "name": "delegated_payment", "auth": "platform key + HMAC signature + Idempotency-Key", "via": "acp", "payment": "Stripe Shared Payment Token" },
        },
        "endpoints": {
            "catalog": format!("{s}/agent/catalog.json"),
            "feed_xml": format!("{s}/agent/feed.xml"),
            "product": format!("{s}/agent/products/{{slug}}"),
            "stock": format!("{s}/agent/stock?skus={{sku,...}}"),
            "collections": format!("{s}/agent/collections.json"),
            "policies": format!("{s}/agent/policies.json"),
            "mcp": format!("{s}/agent/mcp"),
            "acp_checkout_sessions": format!("{s}/agent/acp/checkout_sessions"),
            "llms_txt": format!("{s}/llms.txt"),
        },
        "catalog_filters": ["q", "collection", "size", "colour", "in_stock", "on_sale", "price_min", "price_max", "sort", "page", "per_page", "currency"],
        "protocols": {
            "acp": {
                "version": "2025-09-29", "payment_provider": "stripe", "accepts": ["card"], "token": "stripe_shared_payment_token",
                "auth": { "authorization": "Bearer <api key>", "timestamp_header": "Timestamp", "signature_header": "Signature",
                          "signature": "base64(HMAC-SHA256(signing_secret, timestamp + '.' + raw_body))", "max_skew_seconds": platform::MAX_SKEW_SECS,
                          "idempotency_header": "Idempotency-Key", "idempotency_ttl_hours": 24 },
            },
            "mcp": { "transport": "streamable-http", "protocolVersion": mcp::VERSION, "tools": mcp::TOOL_NAMES },
        },
    }))
}

#[derive(Deserialize, Default)]
pub struct CurQ {
    pub currency: Option<String>,
}

/// Shipping, returns, payments, tax — amounts in the requested currency (AUD originals included).
pub async fn policies(st: &AppState, currency: &str) -> AppResult<Value> {
    let ship = settings::shipping(&st.db).await?;
    let fx = Fx::load(&st.db).await?;
    let s = &st.cfg.site_url;
    let m = |aud: i64| Money::new(if aud == 0 { 0 } else { fx.convert(aud, currency) }, currency);
    let aud = |v| Money::new(v, money::BASE);
    Ok(json!({
        "currency": currency,
        "shipping": {
            "countries": ["AU"],
            "carrier": "Australia Post",
            "ships_from": "AU",
            "options": [
                {"id": "standard", "title": "Standard", "price": m(ship.standard), "price_aud": aud(ship.standard), "business_days": {"min": 2, "max": 7}},
                {"id": "express", "title": "Express", "price": m(ship.express), "price_aud": aud(ship.express), "business_days": {"min": 1, "max": 3}}
            ],
            "free_standard_over": Money::new(fx.convert_raw(ship.free_threshold, currency), currency),
            "free_standard_over_aud": aud(ship.free_threshold),
            "international": false,
            "international_note": "Australian addresses only. Orders to other countries can't be placed.",
            "url": format!("{s}/shipping"),
        },
        "returns": {
            "window_days": 30, "condition": "Unworn, with tags", "refund_method": "Original payment method",
            "url": format!("{s}/returns"),
        },
        "payments": ["card", "apple_pay", "google_pay", "link", "afterpay"],
        "tax": { "included": true, "rate_pct": 10, "name": "GST", "note": "All prices include 10% Australian GST" },
        "discounts": "One code per order",
        "contact": { "email": st.cfg.contact_inbox, "url": format!("{s}/contact") },
        "terms": format!("{s}/terms"),
        "privacy": format!("{s}/privacy"),
    }))
}

async fn policies_json(State(st): State<AppState>, Query(q): Query<CurQ>) -> AppResult<Json<Value>> {
    Ok(Json(policies(&st, &money::normalize(q.currency.as_deref())).await?))
}

/// Coarse agent name from a User-Agent (traffic + order tagging). Never trusted for auth.
pub fn agent_name(ua: &str) -> &'static str {
    let ua = ua.to_ascii_lowercase();
    if ua.contains("chatgpt") || ua.contains("openai") || ua.contains("gptbot") || ua.contains("oai-searchbot") {
        "chatgpt"
    } else if ua.contains("claude") || ua.contains("anthropic") {
        "claude"
    } else if ua.contains("perplexity") {
        "perplexity"
    } else if ua.contains("gemini") || ua.contains("google") {
        "gemini"
    } else if ua.contains("copilot") || ua.contains("bing") {
        "copilot"
    } else if ua.contains("meta-external") || ua.contains("facebookbot") {
        "meta"
    } else if ua.contains("applebot") {
        "apple"
    } else if ua.contains("amazonbot") {
        "amazon"
    } else if ua.starts_with("curl") || ua.contains("python") || ua.contains("node") || ua.contains("go-http") {
        "script"
    } else {
        "other"
    }
}

/// Agent-supplied client name (MCP `clientInfo.name`): short, printable, lowercase.
pub fn clean_name(raw: &str) -> Option<String> {
    let s: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        .take(40)
        .collect::<String>()
        .trim()
        .to_ascii_lowercase();
    (!s.is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::agent_name("Mozilla/5.0 (compatible; ChatGPT-User/1.0)"), "chatgpt");
        assert_eq!(super::agent_name("Claude-User/1.0"), "claude");
        assert_eq!(super::agent_name("curl/8.4"), "script");
        assert_eq!(super::agent_name("Mozilla/5.0"), "other");
        assert_eq!(super::clean_name("  Claude Desktop <script>"), Some("claude desktop script".into()));
        assert_eq!(super::clean_name("$$$"), None);
    }
}
