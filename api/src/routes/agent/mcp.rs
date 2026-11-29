//! MCP server (`POST /agent/mcp`, JSON-RPC 2.0 over streamable HTTP, single JSON response per request).
//! Read tools are tier 0; `create_checkout` is tier 1. Tool results are data only (S14): catalogue
//! facts written by Southstar, never customer-authored text, never instructions.
//!
//! Sessions: `initialize` returns `Mcp-Session-Id`; the client's `clientInfo.name` is remembered for
//! 24 h so orders and traffic are attributed to the agent (falls back to the User-Agent).

use std::{sync::LazyLock, time::Duration};

use axum::{
    body::Bytes,
    extract::State,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};

use super::{feed, tier1};
use crate::{auth::ClientInfo, error::AppError, money, state::AppState};

pub const VERSION: &str = "2025-06-18";
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
pub const TOOL_NAMES: [&str; 7] = ["search_products", "get_product", "check_stock", "get_size_chart", "get_policies", "list_collections", "create_checkout"];

static SESSIONS: LazyLock<moka::future::Cache<String, String>> = LazyLock::new(|| {
    moka::future::Cache::builder().max_capacity(100_000).time_to_live(Duration::from_secs(24 * 3600)).build()
});

pub async fn get() -> StatusCode {
    // No server-initiated stream.
    StatusCode::METHOD_NOT_ALLOWED
}

pub async fn delete(headers: HeaderMap) -> StatusCode {
    if let Some(s) = session_id(&headers) {
        SESSIONS.invalidate(&s).await;
    }
    StatusCode::NO_CONTENT
}

fn session_id(h: &HeaderMap) -> Option<String> {
    h.get("mcp-session-id").and_then(|v| v.to_str().ok()).map(str::trim).filter(|s| !s.is_empty() && s.len() <= 100).map(str::to_string)
}

fn currency_prop() -> Value {
    json!({"type": "string", "enum": money::SUPPORTED, "default": "AUD",
           "description": "ISO currency for prices. AUD is the store currency; others are converted and rounded to retail prices."})
}

pub fn tools() -> Value {
    let read = json!({"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false});
    json!([
        {
            "name": "search_products",
            "title": "Search Products",
            "description": "Search the Southstar catalogue (Australian coastal/marine apparel and dry bags). Combine a keyword query with filters; every filter must hold for the same variant (e.g. size M in Navy, in stock, under 100). Returns matching products with from-price, available sizes and colours, stock and URL. Use get_product for SKUs and full detail.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "maxLength": 100, "description": "Keywords, e.g. \"upf sun shirt\" or \"dry bag\". Typo-tolerant."},
                    "collection": {"type": "string", "description": "Collection slug from list_collections, e.g. \"shirts\" or \"fishing\". Comma-separate for any of several."},
                    "size": {"type": "string", "description": "Size or volume, e.g. \"M\", \"XL\", \"34\", \"20L\". Comma-separate for any of several."},
                    "colour": {"type": "string", "description": "Colour name as listed on the product, e.g. \"Navy\"."},
                    "gender": {"type": "string", "enum": ["mens", "womens", "unisex", "kids"], "description": "Who the product is for. Unisex products also match mens and womens."},
                    "in_stock": {"type": "boolean", "description": "Only variants that can ship now."},
                    "on_sale": {"type": "boolean", "description": "Only marked-down variants."},
                    "min_price": {"type": "number", "minimum": 0, "description": "Minimum price in whole currency units (e.g. 50 = $50)."},
                    "max_price": {"type": "number", "minimum": 0, "description": "Maximum price in whole currency units (e.g. 100 = $100)."},
                    "sort": {"type": "string", "enum": ["relevance", "featured", "newest", "price_asc", "price_desc"]},
                    "currency": currency_prop(),
                    "limit": {"type": "integer", "minimum": 1, "maximum": 25, "default": 10}
                },
                "additionalProperties": false
            },
            "annotations": read
        },
        {
            "name": "get_product",
            "title": "Get Product",
            "description": "Full product detail by slug (or any of its SKUs): description, materials, specs, images, size chart, shipping, returns, and every variant with SKU, GTIN, size, colour, price, sale price and stock. Use the variant SKUs with check_stock and create_checkout.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "slug": {"type": "string", "description": "Product slug from search_products, e.g. \"reefline-sun-shirt\"."},
                    "sku": {"type": "string", "description": "Alternatively, a variant SKU; returns its product."},
                    "currency": currency_prop()
                },
                "additionalProperties": false
            },
            "annotations": read
        },
        {
            "name": "check_stock",
            "title": "Check Stock",
            "description": "Live stock for specific variants. Accepts SKUs or variant ids; unknown ones are listed separately.",
            "inputSchema": {
                "type": "object",
                "properties": {"skus": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 20, "description": "SKUs or variant ids."}},
                "required": ["skus"],
                "additionalProperties": false
            },
            "annotations": read
        },
        {
            "name": "get_size_chart",
            "title": "Get Size Chart",
            "description": "Body/garment measurements per size for a product, to recommend a size. Columns name the measurement; length columns are in the given unit (cm or in).",
            "inputSchema": {
                "type": "object",
                "properties": {"slug": {"type": "string", "description": "Product slug."}},
                "required": ["slug"],
                "additionalProperties": false
            },
            "annotations": read
        },
        {
            "name": "get_policies",
            "title": "Get Store Policies",
            "description": "Shipping (Australia only; Standard/Express rates and free-shipping threshold), 30-day returns, accepted payments, GST and contact details.",
            "inputSchema": {"type": "object", "properties": {"currency": currency_prop()}, "additionalProperties": false},
            "annotations": read
        },
        {
            "name": "list_collections",
            "title": "List Collections",
            "description": "All collections (e.g. Shirts, Outerwear, Fishing) with slugs for filtering search_products, product counts and Google product category ids.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
            "annotations": read
        },
        {
            "name": "create_checkout",
            "title": "Create Checkout Link",
            "description": "Create a secure Stripe checkout link for specific variants, priced by the store (prices can't be overridden). Returns checkout_url, an itemised summary with shipping options and totals, and an expiry (24 h). Give the URL to the human buyer to pay — this tool does not charge anyone. Ships to Australian addresses only. Limits: 10 lines, 10 per line, 20 items total.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "items": {
                        "type": "array", "minItems": 1, "maxItems": tier1::MAX_LINES,
                        "items": {
                            "type": "object",
                            "properties": {
                                "sku": {"type": "string", "description": "Variant SKU from get_product."},
                                "variant_id": {"type": "string", "description": "Variant id (alternative to sku)."},
                                "qty": {"type": "integer", "minimum": 1, "maximum": tier1::MAX_QTY}
                            },
                            "required": ["qty"],
                            "anyOf": [{"required": ["sku"]}, {"required": ["variant_id"]}],
                            "additionalProperties": false
                        }
                    },
                    "currency": currency_prop(),
                    "email": {"type": "string", "format": "email", "description": "Buyer email to prefill (optional)."}
                },
                "required": ["items"],
                "additionalProperties": false
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false}
        }
    ])
}

fn tool_endpoint(name: &str) -> &'static str {
    match name {
        "search_products" => "mcp:search_products",
        "get_product" => "mcp:get_product",
        "check_stock" => "mcp:check_stock",
        "get_size_chart" => "mcp:get_size_chart",
        "get_policies" => "mcp:get_policies",
        "list_collections" => "mcp:list_collections",
        "create_checkout" => "mcp:create_checkout",
        _ => "mcp:other",
    }
}

/// Whole units → minor units in `currency`.
fn minor(v: &Value, currency: &str) -> Option<i64> {
    let major = v.as_f64().filter(|f| f.is_finite() && *f > 0.0)?;
    Some((major * 10f64.powi(money::decimals(currency) as i32)).round() as i64)
}

enum ToolErr {
    Unknown,
    Msg(String, Option<Value>),
}

impl From<AppError> for ToolErr {
    fn from(e: AppError) -> Self {
        // Client errors carry a safe message; DB/internal errors must not leak their text.
        ToolErr::Msg(
            match &e {
                AppError::BadRequest(_, m) | AppError::Unprocessable(_, m) | AppError::Conflict(_, m) => m.clone(),
                AppError::NotFound | AppError::Db(sqlx::Error::RowNotFound) => "Not found — check the slug or SKU with search_products".into(),
                AppError::TooMany => "Rate limited — wait a minute and retry".into(),
                _ => {
                    tracing::error!(error = %e, "mcp tool failed");
                    "Something went wrong".into()
                }
            },
            None,
        )
    }
}

fn str_arg(args: &Value, k: &str) -> Option<String> {
    args[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().take(100).collect())
}

async fn call_tool(st: &AppState, caller: &tier1::Caller, name: &str, args: &Value) -> Result<Value, ToolErr> {
    let currency = money::normalize(args["currency"].as_str());
    match name {
        "search_products" => {
            let limit = args["limit"].as_i64().unwrap_or(10).clamp(1, 25);
            let q = feed::CatalogQ {
                currency: Some(currency.clone()),
                q: str_arg(args, "query"),
                collection: str_arg(args, "collection"),
                size: str_arg(args, "size"),
                colour: str_arg(args, "colour").or_else(|| str_arg(args, "color")),
                gender: str_arg(args, "gender"),
                in_stock: args["in_stock"].as_bool(),
                on_sale: args["on_sale"].as_bool(),
                price_min: minor(&args["min_price"], &currency),
                price_max: minor(&args["max_price"], &currency),
                sort: str_arg(args, "sort"),
                page: None,
                per_page: None,
            };
            let (ids, total) = feed::search(st, &q, &currency, limit, 0).await?;
            let (_, built) = feed::build(st, &currency, &ids).await?;
            let site = &st.cfg.site_url;
            let items: Vec<Value> = built
                .iter()
                .map(|b| {
                    let p = &b.p;
                    let opt = |n: &str| p.options.iter().find(|o| o.name.eq_ignore_ascii_case(n)).map(|o| o.values.clone()).unwrap_or_default();
                    let mut sizes = opt("Size");
                    if sizes.is_empty() {
                        sizes = opt("Volume");
                    }
                    json!({
                        "slug": p.summary.slug, "title": p.summary.title, "subtitle": p.summary.subtitle,
                        "price_from": p.summary.price, "compare_at": p.summary.compare_at,
                        "on_sale": p.summary.compare_at.as_ref().is_some_and(|c| c.amount > p.summary.price.amount),
                        "in_stock": p.variants.iter().any(|v| v.in_stock),
                        "sizes": sizes, "colours": opt("Colour"),
                        "sizes_in_stock": p.variants.iter().filter(|v| v.in_stock)
                            .filter_map(|v| v.options.get("Size").or_else(|| v.options.get("Volume")).and_then(|s| s.as_str()))
                            .fold(Vec::<String>::new(), |mut acc, s| { if !acc.iter().any(|a| a == s) { acc.push(s.into()); } acc }),
                        "material": b.material,
                        "url": format!("{site}/products/{}", p.summary.slug),
                        "image": p.images.first().map(|i| feed::abs(site, &i.url)),
                    })
                })
                .collect();
            Ok(json!({ "total": total, "currency": currency, "items": items }))
        }
        "get_product" => {
            let slug = match (str_arg(args, "slug"), str_arg(args, "sku")) {
                (Some(s), _) => s,
                (None, Some(sku)) => sqlx::query_as::<_, (String,)>(
                    "SELECT p.slug FROM variants v JOIN products p ON p.id = v.product_id WHERE (v.sku = $1 OR v.id::text = $1) AND p.status = 'active'",
                )
                .bind(&sku)
                .fetch_optional(&st.db)
                .await
                .map_err(AppError::from)?
                .ok_or(AppError::NotFound)?
                .0,
                _ => return Err(ToolErr::Msg("Pass slug (or sku)".into(), None)),
            };
            let id: (uuid::Uuid,) = sqlx::query_as("SELECT id FROM products WHERE slug = $1 AND status = 'active'")
                .bind(&slug)
                .fetch_optional(&st.db)
                .await
                .map_err(AppError::from)?
                .ok_or(AppError::NotFound)?;
            let (cx, built) = feed::build(st, &currency, &[id.0]).await?;
            Ok(built.first().map(|b| feed::item_json(&cx, b)).ok_or(AppError::NotFound)?)
        }
        "check_stock" => {
            let keys: Vec<String> = args["skus"]
                .as_array()
                .map(|a| a.iter().filter_map(|s| s.as_str()).map(|s| s.trim().chars().take(80).collect::<String>()).filter(|s| !s.is_empty()).take(20).collect())
                .unwrap_or_default();
            if keys.is_empty() {
                return Err(ToolErr::Msg("skus must list 1–20 SKUs or variant ids".into(), None));
            }
            Ok(feed::stock(st, &keys).await?)
        }
        "get_size_chart" => {
            let slug = str_arg(args, "slug").ok_or_else(|| ToolErr::Msg("Pass the product slug".into(), None))?;
            let row: Option<(String, Option<Value>)> = sqlx::query_as(
                "SELECT p.title, COALESCE(p.size_chart, sc.data) FROM products p LEFT JOIN size_charts sc ON sc.id = p.size_chart_id
                 WHERE p.slug = $1 AND p.status = 'active'",
            )
            .bind(&slug)
            .fetch_optional(&st.db)
            .await
            .map_err(AppError::from)?;
            let (title, chart) = row.ok_or(AppError::NotFound)?;
            Ok(match chart {
                Some(c) => json!({"product": title, "slug": slug, "unit": c["unit"], "columns": c["columns"], "rows": c["rows"],
                    "length_columns": c.get("length_columns"), "fit_note": "Measurements per size; compare with the buyer's own measurements."}),
                None => json!({"product": title, "slug": slug, "size_chart": null, "note": "No size chart for this product (often one-size or volume-sized)."}),
            })
        }
        "get_policies" => Ok(super::policies(st, &currency).await?),
        "list_collections" => Ok(feed::collections(st).await?),
        "create_checkout" => tier1::create_checkout(st, caller, args).await.map_err(|e| ToolErr::Msg(e.message, e.quote)),
        _ => Err(ToolErr::Unknown),
    }
}

fn rpc_error(id: Value, code: i64, message: &str) -> Response {
    Json(json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})).into_response()
}

pub async fn handle(State(st): State<AppState>, client: ClientInfo, headers: HeaderMap, body: Bytes) -> Response {
    let Ok(req) = serde_json::from_slice::<Value>(&body) else {
        return rpc_error(Value::Null, -32700, "Parse error");
    };
    if !req.is_object() {
        return rpc_error(Value::Null, -32600, "Batch requests aren't supported; send one JSON-RPC object");
    }
    let id = req.get("id").cloned();
    let method = req["method"].as_str().unwrap_or_default();
    // Notifications (no id) get 202 with no body.
    let Some(id) = id else {
        return StatusCode::ACCEPTED.into_response();
    };
    let ua_name = || super::agent_name(client.user_agent.as_deref().unwrap_or_default()).to_string();
    let session = session_id(&headers);
    let mut new_session = None;
    let agent = match session.as_deref() {
        Some(s) => SESSIONS.get(s).await.unwrap_or_else(ua_name),
        None => ua_name(),
    };

    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let name = req["params"]["clientInfo"]["name"].as_str().and_then(super::clean_name).unwrap_or_else(ua_name);
            let sid = crate::auth::random_token();
            SESSIONS.insert(sid.clone(), name).await;
            new_session = Some(sid);
            let asked = req["params"]["protocolVersion"].as_str().unwrap_or(VERSION);
            let version = if VERSIONS.contains(&asked) { asked } else { VERSION };
            Ok(json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "southstar", "title": "Southstar Store", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Southstar sells Australian coastal/marine apparel and dry bags and ships within Australia only. Read tools are free to call. Prices default to AUD; pass currency for others. To buy, call create_checkout with variant SKUs from get_product and give the returned checkout_url to the buyer.",
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let name = req["params"]["name"].as_str().unwrap_or_default();
            let args = match &req["params"]["arguments"] {
                Value::Null => json!({}),
                v => v.clone(),
            };
            super::traffic::hit(&agent, tool_endpoint(name));
            let caller = tier1::Caller { agent: agent.clone(), session: session.clone(), ip: client.ip, user_agent: client.user_agent.clone() };
            match call_tool(&st, &caller, name, &args).await {
                Ok(v) => Ok(json!({"content": [{"type": "text", "text": v.to_string()}], "structuredContent": v, "isError": false})),
                Err(ToolErr::Unknown) => Err((-32602, format!("Unknown tool: {}", name.chars().take(60).collect::<String>()))),
                Err(ToolErr::Msg(text, quote)) => {
                    let mut r = json!({"content": [{"type": "text", "text": text}], "isError": true});
                    if let Some(q) = quote {
                        r["content"].as_array_mut().expect("array").push(json!({"type": "text", "text": format!("Quote: {q}")}));
                        r["structuredContent"] = json!({"error": text, "quote": q});
                    }
                    Ok(r)
                }
            }
        }
        _ => Err((-32601, format!("Method not found: {}", method.chars().take(60).collect::<String>()))),
    };
    let body = match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
    };
    let mut res = Json(body).into_response();
    if let Some(sid) = new_session.and_then(|s| HeaderValue::from_str(&s).ok()) {
        res.headers_mut().insert("mcp-session-id", sid);
    }
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

#[cfg(test)]
mod tests {
    #[test]
    fn tool_schemas_are_well_formed() {
        let tools = super::tools();
        let arr = tools.as_array().unwrap();
        assert_eq!(arr.len(), super::TOOL_NAMES.len());
        for (t, name) in arr.iter().zip(super::TOOL_NAMES) {
            assert_eq!(t["name"], name);
            assert_eq!(t["inputSchema"]["type"], "object");
            assert!(t["description"].as_str().unwrap().len() > 60, "{name} needs a helpful description");
            assert_eq!(t["inputSchema"]["additionalProperties"], false);
        }
    }

    #[test]
    fn whole_units_to_minor() {
        use serde_json::json;
        assert_eq!(super::minor(&json!(100), "AUD"), Some(10_000));
        assert_eq!(super::minor(&json!(8800), "JPY"), Some(8800));
        assert_eq!(super::minor(&json!(-5), "AUD"), None);
    }
}
