//! Admin: products (nested options/variants/prices/images/specs) and collections.

use axum::{
    extract::{Path, Query, State},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde::de::IgnoredAny;
use serde_json::{json, Value};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{ok, PageQ};
use crate::{
    audit,
    auth::AdminUser,
    catalog::{rich, Image},
    money::{Money, BASE},
    error::{AppError, AppResult},
    money::SUPPORTED,
    state::AppState,
};


pub fn router() -> Router<AppState> {
    Router::new()
        .route("/products", get(list_products).post(create_product))
        .route("/products/{id}", get(get_product).put(update_product).delete(delete_product))
        .route("/collections", get(list_collections).post(create_collection))
        .route("/collections/{id}", get(get_collection).put(update_collection).delete(delete_collection))
        .route("/shop-categories", get(list_shop_categories).put(replace_shop_categories))
        .route("/size-charts", get(list_size_charts).post(create_size_chart))
        .route("/size-charts/{id}", get(get_size_chart).put(update_size_chart).delete(delete_size_chart))
}

// ── products ───────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct OptionIn {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct PriceIn {
    pub currency: String,
    pub price: i64,
    pub compare_at: Option<i64>,
}

/// Currency overrides: `[{currency, price, compare_at}]` or `{"NZD": 9995}`.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(untagged)]
pub enum PricesIn {
    List(Vec<PriceIn>),
    Map(std::collections::BTreeMap<String, Option<i64>>),
}

impl Default for PricesIn {
    fn default() -> Self {
        Self::List(vec![])
    }
}

impl PricesIn {
    pub fn list(&self) -> Vec<PriceIn> {
        match self {
            Self::List(l) => l.clone(),
            Self::Map(m) => m
                .iter()
                .filter_map(|(c, p)| p.map(|p| PriceIn { currency: c.to_ascii_uppercase(), price: p, compare_at: None }))
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct VariantIn {
    pub id: Option<Uuid>,
    pub sku: String,
    #[serde(default)]
    pub options: Value,
    #[serde(alias = "price_aud")]
    pub price: i64,
    #[serde(alias = "compare_at_aud")]
    pub compare_at: Option<i64>,
    /// Opening stock for a new variant only; ignored for existing ones (use `/inventory/adjust`).
    #[serde(default)]
    pub stock: i32,
    pub weight_g: Option<i32>,
    #[serde(default)]
    pub prices: PricesIn,
    /// GTIN-8/12/13/14 (PLAN 39); empty = none. Check digit validated.
    #[serde(default)]
    pub gtin: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct SeoIn {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub og_image: Option<String>,
}

fn nonempty(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[derive(Debug, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct ProductIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "created_at")]
    _created_at: Option<IgnoredAny>,
    #[serde(default, rename = "updated_at")]
    _updated_at: Option<IgnoredAny>,

    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    pub description_json: Option<Value>,
    #[serde(default)]
    pub description_html: String,
    #[serde(default = "empty_arr")]
    pub specs: Value,
    #[serde(default = "draft")]
    pub status: String,
    #[serde(default)]
    pub featured: bool,
    #[serde(default)]
    pub badges: Vec<String>,
    /// mens | womens | unisex | kids, or null (PLAN 63).
    #[serde(default)]
    pub gender: Option<String>,
    pub seo_title: Option<String>,
    pub seo_description: Option<String>,
    pub og_image: Option<String>,
    #[serde(default)]
    pub sort: i32,
    #[serde(default)]
    pub options: Vec<OptionIn>,
    #[serde(default)]
    pub variants: Vec<VariantIn>,
    #[serde(default)]
    pub images: Vec<Image>,
    #[serde(default)]
    pub collection_ids: Vec<Uuid>,
    /// Collection slugs (admin UI) — merged into `collection_ids`.
    #[serde(default)]
    pub collections: Vec<String>,
    /// Nested SEO (admin UI) — overrides flat seo_* fields when present.
    pub seo: Option<SeoIn>,
    /// Shared chart from `size_charts`.
    #[serde(default)]
    pub size_chart_id: Option<Uuid>,
    /// Per-product chart (wins over `size_chart_id`). Same shape as `size_charts.data`.
    #[serde(default)]
    pub size_chart: Option<Value>,
    /// Admin-pinned "You May Also Like", in order.
    #[serde(default)]
    pub related_product_ids: Vec<Uuid>,
}

fn empty_arr() -> Value {
    json!([])
}
fn draft() -> String {
    "draft".into()
}

async fn log_price(conn: &mut PgConnection, vid: Uuid, cur: &str, old: Option<i64>, new: Option<i64>, actor: &str) -> AppResult<()> {
    sqlx::query("INSERT INTO price_history (variant_id, currency, old_amount, new_amount, actor) VALUES ($1,$2,$3,$4,$5)")
        .bind(vid)
        .bind(cur)
        .bind(old)
        .bind(new)
        .bind(actor)
        .execute(conn)
        .await?;
    Ok(())
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    for ch in s.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

fn validate(p: &mut ProductIn) -> AppResult<()> {
    p.slug = slugify(if p.slug.is_empty() { &p.title } else { &p.slug });
    if p.title.trim().is_empty() || p.slug.is_empty() {
        return Err(AppError::bad("invalid_product", "Title is required"));
    }
    if !["draft", "active", "archived"].contains(&p.status.as_str()) {
        return Err(AppError::bad("invalid_status", "Status must be draft, active or archived"));
    }
    if !p.specs.is_array() {
        return Err(AppError::bad("invalid_specs", "Specs must be a list of {key, value}"));
    }
    if !p.images.iter().all(image_ok) {
        return Err(AppError::bad("invalid_image", "Upload the image again"));
    }
    if p.images.iter().any(|i| i.alt.trim().is_empty()) {
        return Err(AppError::bad("alt_required", "Every image needs alt text"));
    }
    if p.images.iter().any(|i| i.colour.as_deref().is_some_and(|c| c.trim().chars().count() > 60)) {
        return Err(AppError::bad("invalid_image_colour", "Image colours are up to 60 characters"));
    }
    for v in &p.variants {
        if v.sku.trim().is_empty() || v.price < 0 || v.stock < 0 {
            return Err(AppError::bad("invalid_variant", "Each variant needs a SKU, a price ≥ 0 and stock ≥ 0"));
        }
        if v.prices.list().iter().any(|pr| !SUPPORTED.contains(&pr.currency.as_str()) || pr.currency == "AUD" || pr.price < 0) {
            return Err(AppError::bad("invalid_price", "Currency overrides must use a supported non-AUD currency"));
        }
        // Stripe charges IDR/TWD in whole units only (PLAN 50).
        if let Some(pr) = v.prices.list().iter().find(|pr| crate::money::whole_units_only(&pr.currency) && (pr.price % 100 != 0 || pr.compare_at.is_some_and(|c| c % 100 != 0))) {
            return Err(AppError::bad("invalid_price", format!("{} prices must be whole units (no cents)", pr.currency)));
        }
    }
    let mut seen_gtin: Vec<String> = Vec::new();
    for v in p.variants.iter_mut() {
        v.gtin = crate::gtin::normalize(v.gtin.as_deref().unwrap_or_default())
            .map_err(|m| AppError::unprocessable("invalid_gtin", format!("{}: {m}", v.sku.trim())))?;
        if let Some(g) = &v.gtin {
            if seen_gtin.contains(g) {
                return Err(AppError::unprocessable("invalid_gtin", format!("{}: GTIN {g} is used by another variant", v.sku.trim())));
            }
            seen_gtin.push(g.clone());
        }
    }
    if let Some(seo) = p.seo.take() {
        p.seo_title = nonempty(seo.title);
        p.seo_description = nonempty(seo.description);
        p.og_image = nonempty(seo.og_image);
    }
    p.subtitle = nonempty(p.subtitle.take());
    p.size_chart = match p.size_chart.take() {
        Some(v) if !v.is_null() => Some(chart_data(v)?),
        _ => None,
    };
    let mut seen = Vec::new();
    p.related_product_ids.retain(|id| {
        let fresh = !seen.contains(id);
        seen.push(*id);
        fresh
    });
    p.related_product_ids.truncate(12);
    Ok(())
}

/// Size chart table: `{unit: "cm"|"in", columns: [..], rows: [[..]], length_columns?: [idx]}`.
/// `length_columns` = columns the storefront converts on the cm/in toggle (default: every
/// column after the first whose cells are numeric).
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChartData {
    pub unit: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_columns: Option<Vec<usize>>,
    /// Read-only echo from the public shape; ignored.
    #[serde(default, rename = "name", skip_serializing)]
    pub _name: Option<IgnoredAny>,
}

pub fn chart_data(v: Value) -> AppResult<Value> {
    let bad = |m: &str| AppError::bad("invalid_size_chart", m);
    let mut c: ChartData = serde_json::from_value(v).map_err(|e| bad(&format!("Size chart: {e}")))?;
    if c.unit != "cm" && c.unit != "in" {
        return Err(bad("Unit must be cm or in"));
    }
    let trim = |s: &mut String| *s = s.trim().chars().take(40).collect();
    c.columns.iter_mut().for_each(trim);
    if c.columns.is_empty() || c.columns.len() > 12 || c.columns.iter().any(String::is_empty) {
        return Err(bad("1–12 named columns required"));
    }
    if c.rows.is_empty() || c.rows.len() > 40 {
        return Err(bad("1–40 rows required"));
    }
    for r in &mut c.rows {
        if r.len() != c.columns.len() {
            return Err(bad("Every row needs one cell per column"));
        }
        r.iter_mut().for_each(trim);
    }
    if let Some(l) = &mut c.length_columns {
        l.sort_unstable();
        l.dedup();
        if l.iter().any(|i| *i >= c.columns.len()) {
            return Err(bad("length_columns index out of range"));
        }
    }
    Ok(json!(c))
}

#[derive(Serialize, FromRow)]
struct ProductListRow {
    id: Uuid,
    slug: String,
    title: String,
    status: String,
    featured: bool,
    variants: i64,
    stock: i64,
    min_price: Option<i64>,
    #[sqlx(skip)]
    price: Option<Money>,
    image: Option<String>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

async fn list_products(State(st): State<AppState>, a: AdminUser, Query(q): Query<PageQ>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut rows: Vec<ProductListRow> = sqlx::query_as(
        "SELECT p.id, p.slug, p.title, p.status, p.featured,
                (SELECT count(*) FROM variants v WHERE v.product_id = p.id) AS variants,
                (SELECT COALESCE(sum(stock),0) FROM variants v WHERE v.product_id = p.id)::bigint AS stock,
                (SELECT min(price) FROM variants v WHERE v.product_id = p.id) AS min_price,
                (SELECT url FROM product_images i WHERE i.product_id = p.id ORDER BY position LIMIT 1) AS image,
                p.updated_at
         FROM products p
         WHERE ($1::text IS NULL OR p.title ILIKE $1 OR p.slug ILIKE $1)
           AND ($2::text IS NULL OR p.status = $2)
         ORDER BY p.sort, p.updated_at DESC LIMIT $3 OFFSET $4",
    )
    .bind(q.like())
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .bind(q.limit())
    .bind(q.offset())
    .fetch_all(&st.db)
    .await?;
    for r in &mut rows {
        r.price = Some(Money::new(r.min_price.unwrap_or(0), BASE));
    }
    let (total,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM products WHERE ($1::text IS NULL OR title ILIKE $1 OR slug ILIKE $1) AND ($2::text IS NULL OR status = $2)",
    )
    .bind(q.like())
    .bind(q.status.as_deref().filter(|s| !s.is_empty()))
    .fetch_one(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows, "total": total })))
}

/// Full nested product (also used as audit snapshot).
pub async fn load_product(conn: &mut PgConnection, id: Uuid) -> AppResult<Value> {
    let p: Value = sqlx::query_as::<_, (Value,)>(
        "SELECT to_jsonb(p) - 'created_at' - 'search' FROM products p WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(AppError::NotFound)?
    .0;
    let options: Vec<(String, Vec<String>)> =
        sqlx::query_as("SELECT name, vals FROM product_options WHERE product_id = $1 ORDER BY position")
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
    let variants: Vec<(Uuid, String, Value, i64, Option<i64>, i32, Option<i32>, Option<String>)> = sqlx::query_as(
        "SELECT id, sku, options, price, compare_at, stock, weight_g, gtin FROM variants WHERE product_id = $1 ORDER BY position, sku",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let vids: Vec<Uuid> = variants.iter().map(|v| v.0).collect();
    let prices: Vec<(Uuid, String, i64, Option<i64>)> = sqlx::query_as(
        "SELECT variant_id, currency, price, compare_at FROM variant_prices WHERE variant_id = ANY($1) ORDER BY currency",
    )
    .bind(&vids)
    .fetch_all(&mut *conn)
    .await?;
    let images: Vec<Image> = sqlx::query_as(
        "SELECT url, alt, width, height, srcset, colour FROM product_images WHERE product_id = $1 ORDER BY position",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let colls: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT cp.collection_id, c.slug FROM collection_products cp JOIN collections c ON c.id = cp.collection_id WHERE cp.product_id = $1",
    )
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
    let mut out = p;
    out["options"] = json!(options.into_iter().map(|(name, values)| json!({"name": name, "values": values})).collect::<Vec<_>>());
    out["variants"] = json!(variants
        .iter()
        .map(|v| json!({
            "id": v.0, "sku": v.1, "options": v.2, "price_aud": v.3, "compare_at_aud": v.4, "stock": v.5, "weight_g": v.6, "gtin": v.7,
            "prices": prices.iter().filter(|p| p.0 == v.0).map(|p| (p.1.clone(), json!(p.2))).collect::<serde_json::Map<_, _>>()
        }))
        .collect::<Vec<_>>());
    out["images"] = json!(images);
    out["collection_ids"] = json!(colls.iter().map(|c| c.0).collect::<Vec<_>>());
    out["collections"] = json!(colls.iter().map(|c| c.1.clone()).collect::<Vec<_>>());
    out["seo"] = json!({
        "title": out["seo_title"].as_str().unwrap_or_default(),
        "description": out["seo_description"].as_str().unwrap_or_default(),
        "og_image": out["og_image"],
    });
    if out["subtitle"].is_null() {
        out["subtitle"] = json!("");
    }
    Ok(out)
}

async fn get_product(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut conn = st.db.acquire().await?;
    Ok(Json(load_product(&mut conn, id).await?))
}

async fn write_nested(conn: &mut PgConnection, id: Uuid, p: &ProductIn, actor: &str) -> AppResult<()> {
    // Snapshot prices/stock to log price_history + stock movements for editor changes.
    let old: Vec<(Uuid, i64, i32)> = sqlx::query_as("SELECT id, price, stock FROM variants WHERE product_id = $1")
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
    let old_over: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT vp.variant_id, vp.currency, vp.price FROM variant_prices vp JOIN variants v ON v.id = vp.variant_id WHERE v.product_id = $1",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM product_options WHERE product_id = $1").bind(id).execute(&mut *conn).await?;
    for (i, o) in p.options.iter().enumerate() {
        sqlx::query("INSERT INTO product_options (product_id, name, vals, position) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(o.name.trim())
            .bind(&o.values)
            .bind(i as i32)
            .execute(&mut *conn)
            .await?;
    }
    sqlx::query("DELETE FROM product_images WHERE product_id = $1").bind(id).execute(&mut *conn).await?;
    for (i, im) in p.images.iter().enumerate() {
        sqlx::query("INSERT INTO product_images (product_id, url, alt, width, height, srcset, position, colour) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
            .bind(id)
            .bind(&im.url)
            .bind(im.alt.trim())
            .bind(im.width)
            .bind(im.height)
            .bind(&im.srcset)
            .bind(i as i32)
            .bind(im.colour.as_deref().map(str::trim).filter(|c| !c.is_empty()))
            .execute(&mut *conn)
            .await?;
    }
    // GTINs are unique store-wide: name the clash instead of a bare 409.
    let gtins: Vec<String> = p.variants.iter().filter_map(|v| v.gtin.clone()).collect();
    if !gtins.is_empty() {
        let mine: Vec<Uuid> = p.variants.iter().filter_map(|v| v.id).collect();
        let clash: Option<(String, String)> = sqlx::query_as(
            "SELECT gtin, sku FROM variants WHERE gtin = ANY($1) AND NOT (id = ANY($2)) LIMIT 1",
        )
        .bind(&gtins)
        .bind(&mine)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some((g, sku)) = clash {
            return Err(AppError::Conflict("gtin_taken", format!("GTIN {g} is already assigned to {sku}")));
        }
    }
    // Variants: upsert by id so carts/orders keep references; drop ones no longer present.
    let keep: Vec<Uuid> = p.variants.iter().filter_map(|v| v.id).collect();
    sqlx::query("DELETE FROM variants WHERE product_id = $1 AND NOT (id = ANY($2))")
        .bind(id)
        .bind(&keep)
        .execute(&mut *conn)
        .await?;
    for (i, v) in p.variants.iter().enumerate() {
        let opts = if v.options.is_object() { v.options.clone() } else { json!({}) };
        let (vid,): (Uuid,) = sqlx::query_as(
            "INSERT INTO variants (id, product_id, sku, options, price, compare_at, stock, weight_g, position, gtin)
             VALUES (COALESCE($1, gen_random_uuid()), $2,$3,$4,$5,$6,$7,$8,$9,$10)
             ON CONFLICT (id) DO UPDATE SET sku = EXCLUDED.sku, options = EXCLUDED.options, price = EXCLUDED.price,
               compare_at = EXCLUDED.compare_at, weight_g = EXCLUDED.weight_g, position = EXCLUDED.position, gtin = EXCLUDED.gtin
             WHERE variants.product_id = EXCLUDED.product_id
             RETURNING id",
        )
        .bind(v.id)
        .bind(id)
        .bind(v.sku.trim())
        .bind(opts)
        .bind(v.price)
        .bind(v.compare_at)
        .bind(v.stock)
        .bind(v.weight_g)
        .bind(i as i32)
        .bind(&v.gtin)
        .fetch_one(&mut *conn)
        .await?;
        let prev = old.iter().find(|o| o.0 == vid);
        if prev.map(|o| o.1) != Some(v.price) {
            log_price(conn, vid, "AUD", prev.map(|o| o.1), Some(v.price), actor).await?;
        }
        // Stock is only set here for a brand-new variant (opening count). Existing variants ignore the
        // editor's `stock` (it's a read-only echo): an absolute write would clobber sales/receipts that
        // landed while the editor was open. Changes go through POST /inventory/adjust (delta + reason).
        if prev.is_none() {
            crate::stock::record(conn, &crate::stock::Move {
                variant_id: vid, qty: v.stock, reason: "initial",
                ref_type: Some("product_editor"), ref_id: None, unit_cost_aud: None, note: None, actor,
            }).await?;
        }
        let new_list = v.prices.list();
        for (cur, old_amt) in old_over.iter().filter(|o| o.0 == vid).map(|o| (o.1.clone(), o.2)) {
            let new_amt = new_list.iter().find(|x| x.currency == cur).map(|x| x.price);
            if new_amt != Some(old_amt) {
                log_price(conn, vid, &cur, Some(old_amt), new_amt, actor).await?;
            }
        }
        for pr in new_list.iter().filter(|x| !old_over.iter().any(|o| o.0 == vid && o.1 == x.currency)) {
            log_price(conn, vid, &pr.currency, None, Some(pr.price), actor).await?;
        }
        sqlx::query("DELETE FROM variant_prices WHERE variant_id = $1").bind(vid).execute(&mut *conn).await?;
        for pr in &v.prices.list() {
            sqlx::query("INSERT INTO variant_prices (variant_id, currency, price, compare_at) VALUES ($1,$2,$3,$4)")
                .bind(vid)
                .bind(&pr.currency)
                .bind(pr.price)
                .bind(pr.compare_at)
                .execute(&mut *conn)
                .await?;
        }
    }
    sqlx::query("DELETE FROM collection_products WHERE product_id = $1").bind(id).execute(&mut *conn).await?;
    for cid in &p.collection_ids {
        sqlx::query(
            "INSERT INTO collection_products (collection_id, product_id, position)
             VALUES ($1, $2, COALESCE((SELECT max(position)+1 FROM collection_products WHERE collection_id = $1), 0))",
        )
        .bind(cid)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn upsert_product(st: &AppState, a: &AdminUser, id: Option<Uuid>, mut p: ProductIn) -> AppResult<Value> {
    a.require_admin()?;
    validate(&mut p)?;
    p.description_html = rich(&st.db, &p.description_html).await?;
    if !p.collections.is_empty() {
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM collections WHERE slug = ANY($1)")
            .bind(&p.collections)
            .fetch_all(&st.db)
            .await?;
        for (id,) in ids {
            if !p.collection_ids.contains(&id) {
                p.collection_ids.push(id);
            }
        }
    }
    if let Some(cid) = p.size_chart_id {
        let exists: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM size_charts WHERE id = $1").bind(cid).fetch_optional(&st.db).await?;
        if exists.is_none() {
            return Err(AppError::bad("invalid_size_chart", "Unknown size chart"));
        }
    }
    let mut tx = st.db.begin().await?;
    let before = match id {
        Some(id) => Some(load_product(&mut tx, id).await?),
        None => None,
    };
    let (pid,): (Uuid,) = sqlx::query_as(
        "INSERT INTO products (id, slug, title, subtitle, description_json, description_html, specs, status, featured, badges,
            seo_title, seo_description, og_image, sort, size_chart_id, size_chart, gender)
         VALUES (COALESCE($1, gen_random_uuid()), $2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)
         ON CONFLICT (id) DO UPDATE SET slug = EXCLUDED.slug, title = EXCLUDED.title, subtitle = EXCLUDED.subtitle,
            description_json = CASE WHEN EXCLUDED.description_json IS NULL AND EXCLUDED.description_html = products.description_html
                THEN products.description_json ELSE EXCLUDED.description_json END,
            description_html = EXCLUDED.description_html, specs = EXCLUDED.specs,
            status = EXCLUDED.status, featured = EXCLUDED.featured, badges = EXCLUDED.badges, seo_title = EXCLUDED.seo_title,
            seo_description = EXCLUDED.seo_description, og_image = EXCLUDED.og_image, sort = EXCLUDED.sort,
            size_chart_id = EXCLUDED.size_chart_id, size_chart = EXCLUDED.size_chart, gender = EXCLUDED.gender, updated_at = now()
         RETURNING id",
    )
    .bind(id)
    .bind(&p.slug)
    .bind(p.title.trim())
    .bind(&p.subtitle)
    .bind(&p.description_json)
    .bind(&p.description_html)
    .bind(&p.specs)
    .bind(&p.status)
    .bind(p.featured)
    .bind(&p.badges)
    .bind(&p.seo_title)
    .bind(&p.seo_description)
    .bind(&p.og_image)
    .bind(p.sort)
    .bind(p.size_chart_id)
    .bind(&p.size_chart)
    .bind(&p.gender)
    .fetch_one(&mut *tx)
    .await?;
    // Pinned related products: keep order, drop self and unknown ids.
    sqlx::query(
        "UPDATE products SET related_product_ids = ARRAY(
             SELECT u.x FROM unnest($2::uuid[]) WITH ORDINALITY AS u(x, ord)
             JOIN products r ON r.id = u.x WHERE u.x <> $1 ORDER BY u.ord)
         WHERE id = $1",
    )
    .bind(pid)
    .bind(&p.related_product_ids)
    .execute(&mut *tx)
    .await?;
    write_nested(&mut tx, pid, &p, &a.email).await?;
    let after = load_product(&mut tx, pid).await?;
    let action = if before.is_some() { "product.update" } else { "product.create" };
    audit::record(&mut tx, &a.ctx(), action, "product", Some(pid.to_string()), before, Some(after.clone())).await?;
    tx.commit().await?;
    Ok(after)
}

async fn create_product(State(st): State<AppState>, a: AdminUser, Json(p): Json<ProductIn>) -> AppResult<Json<Value>> {
    Ok(Json(upsert_product(&st, &a, None, p).await?))
}

async fn update_product(
    State(st): State<AppState>,
    a: AdminUser,
    Path(id): Path<Uuid>,
    Json(p): Json<ProductIn>,
) -> AppResult<Json<Value>> {
    Ok(Json(upsert_product(&st, &a, Some(id), p).await?))
}

async fn delete_product(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    let before = load_product(&mut tx, id).await?;
    let (orders,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM order_items oi JOIN variants v ON v.id = oi.variant_id WHERE v.product_id = $1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if orders > 0 {
        // Keep order history intact: archive instead of hard delete.
        sqlx::query("UPDATE products SET status = 'archived', updated_at = now() WHERE id = $1").bind(id).execute(&mut *tx).await?;
        audit::record(&mut tx, &a.ctx(), "product.archive", "product", Some(id.to_string()), Some(before), Some(json!({"status": "archived"}))).await?;
    } else {
        sqlx::query("DELETE FROM products WHERE id = $1").bind(id).execute(&mut *tx).await?;
        audit::record(&mut tx, &a.ctx(), "product.delete", "product", Some(id.to_string()), Some(before), None).await?;
    }
    tx.commit().await?;
    Ok(ok())
}

// ── collections ────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CollectionIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "created_at")]
    _created_at: Option<IgnoredAny>,
    #[serde(default, rename = "products")]
    _products: Option<IgnoredAny>,
    #[serde(default)]
    slug: String,
    title: String,
    description: Option<String>,
    hero: Option<Value>,
    #[serde(default)]
    sort: i32,
    /// None = leave membership unchanged (list rows only carry a count).
    product_ids: Option<Vec<Uuid>>,
    /// Google product taxonomy id for agent feeds (e.g. 212 = Shirts & Tops).
    #[serde(default)]
    google_category: Option<i32>,
}

async fn load_collection(conn: &mut PgConnection, id: Uuid) -> AppResult<Value> {
    let (mut c,): (Value,) = sqlx::query_as("SELECT to_jsonb(c) FROM collections c WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?;
    let pids: Vec<(Uuid,)> =
        sqlx::query_as("SELECT product_id FROM collection_products WHERE collection_id = $1 ORDER BY position")
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
    c["product_ids"] = json!(pids.into_iter().map(|p| p.0).collect::<Vec<_>>());
    Ok(c)
}

async fn list_collections(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT to_jsonb(c) || jsonb_build_object('products', (SELECT count(*) FROM collection_products cp WHERE cp.collection_id = c.id))
         FROM collections c ORDER BY sort, title",
    )
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn get_collection(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut conn = st.db.acquire().await?;
    Ok(Json(load_collection(&mut conn, id).await?))
}

async fn upsert_collection(st: &AppState, a: &AdminUser, id: Option<Uuid>, c: CollectionIn) -> AppResult<Value> {
    a.require_admin()?;
    let slug = slugify(if c.slug.is_empty() { &c.title } else { &c.slug });
    if slug.is_empty() {
        return Err(AppError::bad("invalid_collection", "Title is required"));
    }
    if let Some(h) = c.hero.as_ref().filter(|h| !h.is_null()) {
        let ok = serde_json::from_value::<Image>(h.clone()).is_ok_and(|i| image_ok(&i));
        if !ok {
            return Err(AppError::bad("invalid_image", "Upload the hero image again"));
        }
    }
    if c.google_category.is_some_and(|g| !(1..=9_999_999).contains(&g)) {
        return Err(AppError::bad("invalid_google_category", "Google category must be a taxonomy id like 212"));
    }
    let mut tx = st.db.begin().await?;
    let before = match id {
        Some(id) => Some(load_collection(&mut tx, id).await?),
        None => None,
    };
    let (cid,): (Uuid,) = sqlx::query_as(
        "INSERT INTO collections (id, slug, title, description, hero, sort, google_category) VALUES (COALESCE($1, gen_random_uuid()), $2,$3,$4,$5,$6,$7)
         ON CONFLICT (id) DO UPDATE SET slug = EXCLUDED.slug, title = EXCLUDED.title, description = EXCLUDED.description,
           hero = EXCLUDED.hero, sort = EXCLUDED.sort, google_category = EXCLUDED.google_category
         RETURNING id",
    )
    .bind(id)
    .bind(&slug)
    .bind(c.title.trim())
    .bind(&c.description)
    .bind(&c.hero)
    .bind(c.sort)
    .bind(c.google_category)
    .fetch_one(&mut *tx)
    .await?;
    if let Some(pids) = &c.product_ids {
    sqlx::query("DELETE FROM collection_products WHERE collection_id = $1").bind(cid).execute(&mut *tx).await?;
    for (i, pid) in pids.iter().enumerate() {
        sqlx::query("INSERT INTO collection_products (collection_id, product_id, position) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
            .bind(cid)
            .bind(pid)
            .bind(i as i32)
            .execute(&mut *tx)
            .await?;
    }
    }
    let after = load_collection(&mut tx, cid).await?;
    let action = if before.is_some() { "collection.update" } else { "collection.create" };
    audit::record(&mut tx, &a.ctx(), action, "collection", Some(cid.to_string()), before, Some(after.clone())).await?;
    tx.commit().await?;
    Ok(after)
}

async fn create_collection(State(st): State<AppState>, a: AdminUser, Json(c): Json<CollectionIn>) -> AppResult<Json<Value>> {
    Ok(Json(upsert_collection(&st, &a, None, c).await?))
}

async fn update_collection(
    State(st): State<AppState>,
    a: AdminUser,
    Path(id): Path<Uuid>,
    Json(c): Json<CollectionIn>,
) -> AppResult<Json<Value>> {
    Ok(Json(upsert_collection(&st, &a, Some(id), c).await?))
}

async fn delete_collection(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    let before = load_collection(&mut tx, id).await?;
    sqlx::query("DELETE FROM collections WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "collection.delete", "collection", Some(id.to_string()), Some(before), None).await?;
    tx.commit().await?;
    Ok(ok())
}

// ── shop categories (Shop All tile strip, PLAN 62) ─────────────

const MAX_SHOP_CATEGORIES: usize = 24;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShopCategoriesIn {
    items: Vec<ShopCategoryIn>,
}

/// Order of `items` is the display order. Display-only fields from the list response are ignored.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShopCategoryIn {
    collection_id: Uuid,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    image: Option<Image>,
    #[serde(default = "yes")]
    active: bool,
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "slug")]
    _slug: Option<IgnoredAny>,
    #[serde(default, rename = "title")]
    _title: Option<IgnoredAny>,
    #[serde(default, rename = "hero")]
    _hero: Option<IgnoredAny>,
    #[serde(default, rename = "products")]
    _products: Option<IgnoredAny>,
    #[serde(default, rename = "position")]
    _position: Option<IgnoredAny>,
}

fn yes() -> bool {
    true
}

/// Uploaded media (`/…` or https). Rejects `javascript:`/`data:` and the like before they reach an `<img src>`.
pub fn image_ok(i: &Image) -> bool {
    let u = i.url.trim();
    (u.starts_with('/') && !u.starts_with("//") || u.starts_with("https://"))
        && u.len() <= 1000
        && i.alt.len() <= 300
        && (1..=20_000).contains(&i.width)
        && (1..=20_000).contains(&i.height)
}

async fn load_shop_categories(conn: &mut PgConnection) -> AppResult<Value> {
    let (items,): (Value,) = sqlx::query_as(
        "SELECT COALESCE(jsonb_agg(jsonb_build_object(
                'id', sc.id, 'collection_id', sc.collection_id, 'label', sc.label, 'image', sc.image,
                'active', sc.active, 'position', sc.position,
                'slug', c.slug, 'title', c.title, 'hero', c.hero,
                'products', (SELECT count(*) FROM collection_products cp WHERE cp.collection_id = c.id)
              ) ORDER BY sc.position), '[]'::jsonb)
         FROM shop_categories sc JOIN collections c ON c.id = sc.collection_id",
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(json!({ "items": items }))
}

async fn list_shop_categories(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut conn = st.db.acquire().await?;
    Ok(Json(load_shop_categories(&mut conn).await?))
}

/// Replaces the whole strip in one transaction (order = array order), audited `shop_categories.update`.
async fn replace_shop_categories(
    State(st): State<AppState>,
    a: AdminUser,
    Json(body): Json<ShopCategoriesIn>,
) -> AppResult<Json<Value>> {
    a.require_admin()?;
    if body.items.len() > MAX_SHOP_CATEGORIES {
        return Err(AppError::bad("too_many_categories", "Up to 24 categories"));
    }
    let mut seen = std::collections::HashSet::new();
    for it in &body.items {
        if !seen.insert(it.collection_id) {
            return Err(AppError::bad("duplicate_category", "Each collection can appear once"));
        }
        if it.label.as_deref().is_some_and(|l| l.trim().chars().count() > 40) {
            return Err(AppError::bad("invalid_label", "Labels are up to 40 characters"));
        }
        if it.image.as_ref().is_some_and(|i| !image_ok(i)) {
            return Err(AppError::bad("invalid_image", "Upload the image again"));
        }
    }
    let ids: Vec<Uuid> = body.items.iter().map(|i| i.collection_id).collect();
    let mut tx = st.db.begin().await?;
    let (known,): (i64,) = sqlx::query_as("SELECT count(*) FROM collections WHERE id = ANY($1)")
        .bind(&ids)
        .fetch_one(&mut *tx)
        .await?;
    if known as usize != ids.len() {
        return Err(AppError::bad("unknown_collection", "A selected collection no longer exists"));
    }
    let before = load_shop_categories(&mut tx).await?;
    sqlx::query("DELETE FROM shop_categories").execute(&mut *tx).await?;
    let labels: Vec<Option<String>> = body
        .items
        .iter()
        .map(|i| i.label.as_deref().map(str::trim).filter(|l| !l.is_empty()).map(String::from))
        .collect();
    let images: Vec<Option<Value>> =
        body.items.iter().map(|i| i.image.as_ref().map(|im| json!(im))).collect();
    let active: Vec<bool> = body.items.iter().map(|i| i.active).collect();
    // One statement for the whole list (no per-row round trips).
    sqlx::query(
        "INSERT INTO shop_categories (collection_id, label, image, active, position)
         SELECT c, l, i, a, (n - 1)::int FROM unnest($1::uuid[], $2::text[], $3::jsonb[], $4::bool[]) WITH ORDINALITY AS t(c, l, i, a, n)",
    )
    .bind(&ids)
    .bind(&labels)
    .bind(&images)
    .bind(&active)
    .execute(&mut *tx)
    .await?;
    let after = load_shop_categories(&mut tx).await?;
    audit::record(&mut tx, &a.ctx(), "shop_categories.update", "shop_categories", None, Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    Ok(Json(after))
}

// ── size charts ────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeChartIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "products")]
    _products: Option<IgnoredAny>,
    #[serde(default, rename = "created_at")]
    _created_at: Option<IgnoredAny>,
    #[serde(default, rename = "updated_at")]
    _updated_at: Option<IgnoredAny>,
    name: String,
    data: Value,
}

const CHART_SELECT: &str = "SELECT to_jsonb(sc) || jsonb_build_object('products',
        (SELECT count(*) FROM products p WHERE p.size_chart_id = sc.id)) FROM size_charts sc";

async fn load_chart(conn: &mut PgConnection, id: Uuid) -> AppResult<Value> {
    let (v,): (Value,) = sqlx::query_as(&format!("{CHART_SELECT} WHERE sc.id = $1"))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(v)
}

async fn list_size_charts(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let rows: Vec<(Value,)> = sqlx::query_as(&format!("{CHART_SELECT} ORDER BY lower(sc.name)")).fetch_all(&st.db).await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn get_size_chart(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut conn = st.db.acquire().await?;
    Ok(Json(load_chart(&mut conn, id).await?))
}

async fn upsert_size_chart(st: &AppState, a: &AdminUser, id: Option<Uuid>, c: SizeChartIn) -> AppResult<Value> {
    a.require_admin()?;
    let name: String = c.name.trim().chars().take(80).collect();
    if name.is_empty() {
        return Err(AppError::bad("invalid_size_chart", "Name is required"));
    }
    let data = chart_data(c.data)?;
    let mut tx = st.db.begin().await?;
    let before = match id {
        Some(id) => Some(load_chart(&mut tx, id).await?),
        None => None,
    };
    let dup: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM size_charts WHERE lower(name) = lower($1) AND id IS DISTINCT FROM $2")
        .bind(&name)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    if dup.is_some() {
        return Err(AppError::bad("duplicate_name", "A size chart with that name exists"));
    }
    let (cid,): (Uuid,) = sqlx::query_as(
        "INSERT INTO size_charts (id, name, data) VALUES (COALESCE($1, gen_random_uuid()), $2, $3)
         ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, data = EXCLUDED.data, updated_at = now()
         RETURNING id",
    )
    .bind(id)
    .bind(&name)
    .bind(&data)
    .fetch_one(&mut *tx)
    .await?;
    let after = load_chart(&mut tx, cid).await?;
    let action = if before.is_some() { "size_chart.update" } else { "size_chart.create" };
    audit::record(&mut tx, &a.ctx(), action, "size_chart", Some(cid.to_string()), before, Some(after.clone())).await?;
    tx.commit().await?;
    Ok(after)
}

async fn create_size_chart(State(st): State<AppState>, a: AdminUser, Json(c): Json<SizeChartIn>) -> AppResult<Json<Value>> {
    Ok(Json(upsert_size_chart(&st, &a, None, c).await?))
}

async fn update_size_chart(
    State(st): State<AppState>,
    a: AdminUser,
    Path(id): Path<Uuid>,
    Json(c): Json<SizeChartIn>,
) -> AppResult<Json<Value>> {
    Ok(Json(upsert_size_chart(&st, &a, Some(id), c).await?))
}

/// Products using the chart fall back to none (FK `ON DELETE SET NULL`).
async fn delete_size_chart(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    let before = load_chart(&mut tx, id).await?;
    sqlx::query("DELETE FROM size_charts WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "size_chart.delete", "size_chart", Some(id.to_string()), Some(before), None).await?;
    tx.commit().await?;
    Ok(ok())
}
