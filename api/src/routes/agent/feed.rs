//! Tier 0 product data: `/agent/catalog.json` (filtered, paged), `/agent/feed.xml` (Google Merchant
//! RSS 2.0, one item per variant), `/agent/products/{slug}`, `/agent/stock`, `/agent/collections.json`.
//!
//! One builder (`build`) feeds every shape, so JSON, XML and MCP never disagree. Fixed query count
//! regardless of catalogue size (DB rule 1): products_full (6) + categories + live sale windows.

use std::collections::HashMap;

use axum::{
    body::{to_bytes, Body},
    extract::{Path, Query, Request, State},
    http::{header, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    catalog::{self, strip_html, truncate, Pricing, Product},
    error::{AppError, AppResult},
    money::{self, Money},
    routes::public::{self, Filter},
    settings::{self, Shipping},
    state::AppState,
};

/// Google taxonomy ids too broad to beat a more specific collection when a product is in several.
const GENERIC_CATEGORIES: [i32; 5] = [166, 1604, 988, 1011, 5322];

pub const BRAND: &str = "Southstar";

#[derive(Deserialize, Default)]
pub struct CatalogQ {
    pub currency: Option<String>,
    pub q: Option<String>,
    pub collection: Option<String>,
    pub size: Option<String>,
    pub colour: Option<String>,
    /// mens, womens, unisex, kids (comma separated; unisex also matches mens/womens).
    pub gender: Option<String>,
    pub in_stock: Option<bool>,
    pub on_sale: Option<bool>,
    /// Request-currency minor units.
    pub price_min: Option<i64>,
    pub price_max: Option<i64>,
    pub sort: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

/// Everything shared by the items of one response.
pub struct Ctx {
    pub site: String,
    pub currency: String,
    pub pricing: Pricing,
    pub ship: Shipping,
    pub sales: HashMap<Uuid, (Option<DateTime<Utc>>, Option<DateTime<Utc>>)>,
}

pub struct Built {
    pub p: Product,
    pub category: Option<i32>,
    pub product_type: String,
    pub material: Option<String>,
    pub apparel: bool,
}

pub fn abs(site: &str, url: &str) -> String {
    if url.starts_with('/') { format!("{site}{url}") } else { url.to_string() }
}

/// Match ids from the shop's facet query (same filters, same SQL — S8 whitelist for sort).
pub async fn search(st: &AppState, q: &CatalogQ, currency: &str, limit: i64, offset: i64) -> AppResult<(Vec<Uuid>, i64)> {
    let term = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|t| t.chars().take(100).collect::<String>());
    let order = public::sort_sql(q.sort.as_deref(), term.is_some())
        .ok_or_else(|| AppError::bad("invalid_sort", "sort must be featured, newest, price_asc, price_desc or relevance"))?;
    let fx = money::Fx::load(&st.db).await?;
    let f = Filter {
        collections: public::csv(q.collection.as_deref()),
        term,
        featured: None,
        sizes: public::csv(q.size.as_deref()),
        colours: public::csv(q.colour.as_deref()),
        genders: public::genders(q.gender.as_deref()),
        in_stock: q.in_stock,
        on_sale: q.on_sale,
        price_min_aud: q.price_min.filter(|v| *v > 0).map(|v| fx.to_aud(v, currency)),
        price_max_aud: q.price_max.filter(|v| *v > 0).map(|v| fx.to_aud(v, currency)),
    };
    public::search_ids(&st.db, &f, order, limit, offset).await
}

pub async fn build(st: &AppState, currency: &str, ids: &[Uuid]) -> AppResult<(Ctx, Vec<Built>)> {
    let mut pricing = Pricing::load(&st.db, currency, None).await?;
    let products = catalog::products_full(&st.db, &mut pricing, ids).await?;
    let cats: HashMap<Uuid, (i32, String)> = sqlx::query_as::<_, (Uuid, i32, String)>(
        "SELECT DISTINCT ON (cp.product_id) cp.product_id, c.google_category, c.title
         FROM collection_products cp JOIN collections c ON c.id = cp.collection_id
         WHERE cp.product_id = ANY($1) AND c.google_category IS NOT NULL
         ORDER BY cp.product_id, (c.google_category = ANY($2)), c.sort, c.title",
    )
    .bind(ids)
    .bind(&GENERIC_CATEGORIES[..])
    .fetch_all(&st.db)
    .await?
    .into_iter()
    .map(|(p, c, t)| (p, (c, t)))
    .collect();
    let sales = sqlx::query_as::<_, (Uuid, Option<DateTime<Utc>>, Option<DateTime<Utc>>)>(
        "SELECT id, starts_at, ends_at FROM sales WHERE status = 'live'",
    )
    .fetch_all(&st.db)
    .await?
    .into_iter()
    .map(|(id, a, b)| (id, (a, b)))
    .collect();
    let ship = settings::shipping(&st.db).await?;
    let built = products
        .into_iter()
        .map(|p| {
            let material = p.specs.as_array().and_then(|specs| {
                specs.iter().find_map(|s| {
                    let k = s["key"].as_str()?.to_ascii_lowercase();
                    (k == "material" || k == "fabric").then(|| s["value"].as_str().map(|v| v.chars().take(200).collect()))?
                })
            });
            let apparel = p.options.iter().any(|o| o.name.eq_ignore_ascii_case("size"));
            // Merchant's own taxonomy: brand > the collection that supplied the Google category.
            let cat = cats.get(&p.summary.id);
            let leaf = cat.map(|c| c.1.clone()).or_else(|| p.collections.first().map(|c| c.title.clone()));
            let product_type = leaf.map(|l| format!("{BRAND} > {l}")).unwrap_or_default();
            Built { category: cat.map(|c| c.0), product_type, material, apparel, p }
        })
        .collect();
    Ok((Ctx { site: st.cfg.site_url.clone(), currency: currency.to_string(), pricing, ship, sales }, built))
}

impl Ctx {
    fn money(&self, aud: i64) -> Money {
        Money::new(if aud == 0 { 0 } else { self.pricing.fx.convert(aud, &self.currency) }, &self.currency)
    }

    pub fn shipping(&self) -> Value {
        json!({
            "country": "AU",
            "carrier": "Australia Post",
            "services": [
                {"id": "standard", "title": "Standard", "price": self.money(self.ship.standard), "business_days": {"min": 2, "max": 7}},
                {"id": "express", "title": "Express", "price": self.money(self.ship.express), "business_days": {"min": 1, "max": 3}},
            ],
            "free_standard_over": Money::new(self.pricing.fx.convert_raw(self.ship.free_threshold, &self.currency), &self.currency),
            "international": false,
        })
    }

    fn sale_window(&self, sale: Option<Uuid>) -> Option<Value> {
        let (a, b) = self.sales.get(&sale?)?;
        Some(json!({"start": a, "end": b}))
    }
}

/// Spec-quality JSON item (one per product, every variant nested).
pub fn item_json(cx: &Ctx, b: &Built) -> Value {
    let p = &b.p;
    let site = &cx.site;
    let url = format!("{site}/products/{}", p.summary.slug);
    let images: Vec<Value> = p
        .images
        .iter()
        .take(10)
        .map(|i| json!({"url": abs(site, &i.url), "alt": i.alt, "width": i.width, "height": i.height}))
        .collect();
    let first_image = images.first().map(|i| i["url"].clone());
    let variants: Vec<Value> = p
        .variants
        .iter()
        .map(|v| {
            let opts = v.options.as_object().cloned().unwrap_or_default();
            let on_sale = v.compare_at.as_ref().is_some_and(|c| c.amount > v.price.amount);
            let label = opts.values().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" / ");
            json!({
                "variant_id": v.id,
                "sku": v.sku,
                "mpn": v.sku,
                "gtin": v.gtin,
                "identifier_exists": v.gtin.is_some(),
                "title": if label.is_empty() { p.summary.title.clone() } else { format!("{} — {label}", p.summary.title) },
                "options": v.options,
                "size": opts.get("Size").or_else(|| opts.get("Volume")),
                "color": opts.get("Colour"),
                "material": b.material,
                "price": v.price,
                "regular_price": if on_sale { v.compare_at.clone() } else { Some(v.price.clone()) },
                "sale_price": on_sale.then(|| v.price.clone()),
                "sale_price_effective_date": if on_sale { cx.sale_window(v.sale_id) } else { None },
                "availability": if v.in_stock { "in_stock" } else { "out_of_stock" },
                "inventory_quantity": v.stock.max(0),
                "url": format!("{url}?variant={}", v.id),
                "image_link": first_image,
                "shipping_weight_g": v.weight_g,
            })
        })
        .collect();
    json!({
        "id": p.summary.id,
        "item_group_id": p.summary.id,
        "slug": p.summary.slug,
        "title": p.summary.title,
        "subtitle": p.summary.subtitle,
        "description": truncate(&strip_html(&p.description_html), 5000),
        "brand": BRAND,
        "url": url,
        "canonical_url": url,
        "image_link": first_image,
        "additional_image_links": images.iter().skip(1).map(|i| i["url"].clone()).collect::<Vec<_>>(),
        "images": images,
        "google_product_category": b.category,
        "product_type": b.product_type,
        "collections": p.collections,
        "condition": "new",
        "age_group": b.apparel.then_some(google_age_group(p.gender.as_deref())),
        "gender": b.apparel.then_some(google_gender(p.gender.as_deref())),
        "size_system": b.apparel.then_some("AU"),
        "material": b.material,
        "specs": p.specs,
        "options": p.options,
        "size_chart": p.size_chart,
        "price_from": p.summary.price,
        "availability": if p.variants.iter().any(|v| v.in_stock) { "in_stock" } else { "out_of_stock" },
        "variants": variants,
        "shipping": cx.shipping(),
        "return_policy": {"days": 30, "country": "AU", "url": format!("{site}/returns")},
        "seller": {"name": BRAND, "url": site},
        "checkout": {"tier1": "mcp:create_checkout", "tier2": "acp"},
    })
}

/// Cache headers for feeds: weak ETag over the body (compression changes the bytes) + `Cache-Control`;
/// `If-None-Match` hit → 304. Wraps the 60 s in-process cache, so a 304 costs one hash.
pub async fn etag(req: Request, next: Next) -> Response {
    let inm = req.headers().get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()).map(str::to_string);
    let res = next.run(req).await;
    if res.status() != StatusCode::OK {
        return res;
    }
    let (mut parts, body) = res.into_parts();
    let Ok(bytes) = to_bytes(body, 16 * 1024 * 1024).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let tag = format!("W/\"{}\"", &hex::encode(Sha256::digest(&bytes))[..32]);
    let cc = HeaderValue::from_static("public, max-age=300, stale-while-revalidate=600");
    let tag_v = HeaderValue::from_str(&tag).expect("hex etag");
    if inm.is_some_and(|h| h.split(',').any(|t| t.trim() == tag || t.trim() == "*")) {
        let mut r = StatusCode::NOT_MODIFIED.into_response();
        r.headers_mut().insert(header::ETAG, tag_v);
        r.headers_mut().insert(header::CACHE_CONTROL, cc);
        return r;
    }
    parts.headers.insert(header::ETAG, tag_v);
    parts.headers.insert(header::CACHE_CONTROL, cc);
    parts.headers.insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    Response::from_parts(parts, Body::from(bytes))
}

pub async fn catalog_json(State(st): State<AppState>, Query(q): Query<CatalogQ>) -> AppResult<Json<Value>> {
    let currency = money::normalize(q.currency.as_deref());
    let per = q.per_page.unwrap_or(100).clamp(1, 250);
    let page = q.page.unwrap_or(1).clamp(1, 1000);
    let (ids, total) = search(&st, &q, &currency, per, (page - 1) * per).await?;
    let (cx, built) = build(&st, &currency, &ids).await?;
    let items: Vec<Value> = built.iter().map(|b| item_json(&cx, b)).collect();
    let next = (page * per < total).then(|| format!("{}/agent/catalog.json?page={}&per_page={per}&currency={currency}", st.cfg.site_url, page + 1));
    Ok(Json(json!({
        "currency": currency,
        "generated_at": Utc::now(),
        "total": total, "page": page, "per_page": per, "count": items.len(), "next_page": next,
        "brand": BRAND,
        "ships_to": ["AU"],
        "items": items,
    })))
}

pub async fn product_json(State(st): State<AppState>, Path(slug): Path<String>, Query(q): Query<super::CurQ>) -> AppResult<Json<Value>> {
    let currency = money::normalize(q.currency.as_deref());
    let slug = slug.trim_end_matches(".json");
    let id: (Uuid,) = sqlx::query_as("SELECT id FROM products WHERE slug = $1 AND status = 'active'")
        .bind(slug)
        .fetch_optional(&st.db)
        .await?
        .ok_or(AppError::NotFound)?;
    let (cx, built) = build(&st, &currency, &[id.0]).await?;
    built.first().map(|b| Json(item_json(&cx, b))).ok_or(AppError::NotFound)
}

#[derive(Deserialize)]
pub struct StockQ {
    skus: Option<String>,
}

/// Stock by SKU or variant id (≤ 50). Unknown keys are listed, not errors.
pub async fn stock(st: &AppState, keys: &[String]) -> AppResult<Value> {
    let rows: Vec<(Uuid, String, i32, String)> = sqlx::query_as(
        "SELECT v.id, v.sku, v.stock, p.slug FROM variants v JOIN products p ON p.id = v.product_id
         WHERE p.status = 'active' AND (v.sku = ANY($1) OR v.id::text = ANY($1))",
    )
    .bind(keys)
    .fetch_all(&st.db)
    .await?;
    let unknown: Vec<&String> = keys.iter().filter(|k| !rows.iter().any(|r| &r.1 == *k || r.0.to_string() == **k)).collect();
    Ok(json!({
        "items": rows.iter().map(|r| json!({"sku": r.1, "variant_id": r.0, "product_slug": r.3, "in_stock": r.2 > 0, "available": r.2.max(0)})).collect::<Vec<_>>(),
        "unknown": unknown,
    }))
}

pub async fn stock_json(State(st): State<AppState>, Query(q): Query<StockQ>) -> AppResult<Json<Value>> {
    let keys = public::csv(q.skus.as_deref()).unwrap_or_default();
    if keys.is_empty() {
        return Err(AppError::bad("skus_required", "Pass skus=SKU1,SKU2 (SKUs or variant ids, up to 20)"));
    }
    Ok(Json(stock(&st, &keys).await?))
}

pub async fn collections(st: &AppState) -> AppResult<Value> {
    let rows: Vec<(String, String, Option<String>, Option<i32>, i64)> = sqlx::query_as(
        "SELECT c.slug, c.title, c.description, c.google_category,
                (SELECT count(*) FROM collection_products cp JOIN products p ON p.id = cp.product_id
                  WHERE cp.collection_id = c.id AND p.status = 'active')
         FROM collections c ORDER BY c.sort, c.title",
    )
    .fetch_all(&st.db)
    .await?;
    let s = &st.cfg.site_url;
    Ok(json!({ "items": rows.iter().map(|r| json!({
        "slug": r.0, "title": r.1, "description": r.2, "google_product_category": r.3, "products": r.4,
        "url": format!("{s}/collections/{}", r.0),
        "catalog": format!("{s}/agent/catalog.json?collection={}", r.0),
    })).collect::<Vec<_>>() }))
}

pub async fn collections_json(State(st): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(collections(&st).await?))
}

// ── Google Merchant XML ─────────────────────────────────────────

/// Google Merchant `gender` from the product's gender (PLAN 63); unset → unisex.
fn google_gender(g: Option<&str>) -> &'static str {
    match g {
        Some("mens") => "male",
        Some("womens") => "female",
        _ => "unisex",
    }
}

/// Google Merchant `age_group`: kids products are `kids`, everything else `adult`.
fn google_age_group(g: Option<&str>) -> &'static str {
    if g == Some("kids") { "kids" } else { "adult" }
}

fn x(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            // XML 1.0 forbids most control characters.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => o.push(c),
        }
    }
    o
}

/// "89.95 AUD", "8800 JPY", "1290000 IDR" (Merchant Center price text).
pub fn feed_price(amount: i64, currency: &str) -> String {
    match money::decimals(currency) {
        0 => format!("{amount} {currency}"),
        _ if money::whole_units_only(currency) => format!("{} {currency}", (amount + 50) / 100),
        _ => format!("{}.{:02} {currency}", amount / 100, amount % 100),
    }
}

fn iso_interval(a: Option<DateTime<Utc>>, b: Option<DateTime<Utc>>) -> Option<String> {
    let f = |d: DateTime<Utc>| d.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    Some(format!("{}/{}", f(a.unwrap_or_else(Utc::now)), f(b?)))
}

pub fn feed_xml_body(cx: &Ctx, built: &[Built]) -> String {
    let site = &cx.site;
    let mut out = String::with_capacity(4096 + built.len() * 3000);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\" xmlns:g=\"http://base.google.com/ns/1.0\">\n<channel>\n");
    out.push_str(&format!(
        "<title>Southstar</title>\n<link>{}</link>\n<description>Southstar product feed ({})</description>\n",
        x(site),
        cx.currency
    ));
    let std_price = cx.money(cx.ship.standard).amount;
    let exp_price = cx.money(cx.ship.express).amount;
    let free_over = cx.pricing.fx.convert_raw(cx.ship.free_threshold, &cx.currency);
    for b in built {
        let p = &b.p;
        let url = format!("{site}/products/{}", p.summary.slug);
        let desc = truncate(&strip_html(&p.description_html), 5000);
        let imgs: Vec<String> = p.images.iter().map(|i| abs(site, &i.url)).collect();
        for v in &p.variants {
            let opts = v.options.as_object().cloned().unwrap_or_default();
            let label = opts.values().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" / ");
            let title = if label.is_empty() { p.summary.title.clone() } else { format!("{} — {label}", p.summary.title) };
            let on_sale = v.compare_at.as_ref().is_some_and(|c| c.amount > v.price.amount);
            let regular = if on_sale { v.compare_at.as_ref().map_or(v.price.amount, |c| c.amount) } else { v.price.amount };
            let mut it = String::new();
            let mut tag = |k: &str, val: &str| it.push_str(&format!("<g:{k}>{}</g:{k}>\n", x(val)));
            tag("id", &v.sku);
            tag("item_group_id", &p.summary.id.to_string());
            tag("title", &truncate(&title, 150));
            tag("description", &desc);
            tag("link", &format!("{url}?variant={}", v.id));
            if let Some(first) = imgs.first() {
                tag("image_link", first);
            }
            for extra in imgs.iter().skip(1).take(10) {
                tag("additional_image_link", extra);
            }
            tag("condition", "new");
            tag("availability", if v.in_stock { "in_stock" } else { "out_of_stock" });
            tag("price", &feed_price(regular, &cx.currency));
            if on_sale {
                tag("sale_price", &feed_price(v.price.amount, &cx.currency));
                if let Some(iv) = v.sale_id.and_then(|s| cx.sales.get(&s)).and_then(|(a, b)| iso_interval(*a, *b)) {
                    tag("sale_price_effective_date", &iv);
                }
            }
            tag("brand", BRAND);
            tag("mpn", &v.sku);
            match &v.gtin {
                Some(g) => tag("gtin", g),
                None => tag("identifier_exists", "no"),
            }
            if let Some(c) = b.category {
                tag("google_product_category", &c.to_string());
            }
            if !b.product_type.is_empty() {
                tag("product_type", &b.product_type);
            }
            if let Some(s) = opts.get("Size").or_else(|| opts.get("Volume")).and_then(|s| s.as_str()) {
                tag("size", s);
            }
            if let Some(c) = opts.get("Colour").and_then(|s| s.as_str()) {
                tag("color", c);
            }
            if let Some(m) = &b.material {
                tag("material", m);
            }
            if b.apparel {
                tag("age_group", google_age_group(p.gender.as_deref()));
                tag("gender", google_gender(p.gender.as_deref()));
                tag("size_system", "AU");
            }
            if let Some(w) = v.weight_g {
                tag("shipping_weight", &format!("{w} g"));
            }
            for (service, amt) in [("Standard", std_price), ("Express", exp_price)] {
                it.push_str(&format!(
                    "<g:shipping><g:country>AU</g:country><g:service>{service}</g:service><g:price>{}</g:price></g:shipping>\n",
                    feed_price(amt, &cx.currency)
                ));
            }
            it.push_str(&format!(
                "<g:free_shipping_threshold><g:country>AU</g:country><g:price_threshold>{}</g:price_threshold></g:free_shipping_threshold>\n",
                feed_price(free_over, &cx.currency)
            ));
            it.push_str("<g:shipping_country>AU</g:shipping_country>\n");
            out.push_str("<item>\n");
            out.push_str(&it);
            out.push_str("</item>\n");
        }
    }
    out.push_str("</channel>\n</rss>\n");
    out
}

pub async fn feed_xml(State(st): State<AppState>, Query(q): Query<super::CurQ>) -> AppResult<Response> {
    let currency = money::normalize(q.currency.as_deref());
    let (ids, _) = search(&st, &CatalogQ::default(), &currency, 5000, 0).await?;
    let (cx, built) = build(&st, &currency, &ids).await?;
    Ok(([(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")], feed_xml_body(&cx, &built)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prices_and_escaping() {
        assert_eq!(feed_price(8995, "AUD"), "89.95 AUD");
        assert_eq!(feed_price(8800, "JPY"), "8800 JPY");
        assert_eq!(feed_price(129_000_000, "IDR"), "1290000 IDR");
        assert_eq!(feed_price(269_000, "TWD"), "2690 TWD");
        assert_eq!(feed_price(129_050, "THB"), "1290.50 THB");
        assert_eq!(x("a & <b> \"c\" \u{1}"), "a &amp; &lt;b&gt; &quot;c&quot; ");
    }
}
