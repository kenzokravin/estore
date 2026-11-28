use axum::{
    extract::{Path, Query, State},
    routing::get,
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, QueryBuilder};
use uuid::Uuid;

use crate::{
    auth::{approved_org, MaybeCustomer},
    catalog::{self, Pricing, ProductSummary},
    error::{AppError, AppResult},
    money::{self, Fx, Money},
    settings,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(|| async { Json(json!({"ok": true})) }))
        .route("/products", get(list_products))
        .route("/products/{slug}", get(get_product))
        .route("/collections", get(list_collections))
        .route("/collections/{slug}", get(get_collection))
        .route("/posts", get(list_posts))
        .route("/posts/{slug}", get(get_post))
        .route("/pages/{slug}", get(get_page))
        .route("/settings/public", get(public_settings))
        .route("/fx", get(fx))
}

#[derive(Deserialize, Default)]
pub struct CurrencyQ {
    pub currency: Option<String>,
}

#[derive(Deserialize)]
struct ListQ {
    currency: Option<String>,
    collection: Option<String>,
    featured: Option<bool>,
    q: Option<String>,
    sort: Option<String>,
    page: Option<i64>,
    per_page: Option<i64>,
    on_sale: Option<bool>,
}

#[derive(Serialize)]
pub struct Paged<T> {
    pub items: Vec<T>,
    pub total: i64,
}

async fn list_products(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    Query(q): Query<ListQ>,
) -> AppResult<Json<Paged<ProductSummary>>> {
    let currency = money::normalize(q.currency.as_deref());
    let per = q.per_page.unwrap_or(24).clamp(1, 100);
    let page = q.page.unwrap_or(1).max(1);

    let mut qb = QueryBuilder::new(
        "SELECT p.id, count(*) OVER () AS total FROM products p
         LEFT JOIN LATERAL (SELECT min(price) AS min_price FROM variants WHERE product_id = p.id) v ON true
         WHERE p.status = 'active'",
    );
    if let Some(coll) = q.collection.as_deref().filter(|s| !s.is_empty()) {
        qb.push(" AND p.id IN (SELECT cp.product_id FROM collection_products cp JOIN collections c ON c.id = cp.collection_id WHERE c.slug = ")
            .push_bind(coll.to_string())
            .push(")");
    }
    if q.featured == Some(true) {
        qb.push(" AND p.featured");
    }
    if q.on_sale == Some(true) {
        qb.push(" AND p.id IN (SELECT v.product_id FROM sale_variant_snapshot s JOIN sales sa ON sa.id = s.sale_id
                 JOIN variants v ON v.id = s.variant_id WHERE sa.status = 'live')");
    }
    // Full-text (GIN on products.search) with trigram fallback for typos.
    let term = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|t| t.chars().take(100).collect::<String>());
    if let Some(term) = &term {
        qb.push(" AND (p.search @@ websearch_to_tsquery('english', ").push_bind(term.clone())
            .push(") OR p.title % ").push_bind(term.clone()).push(")");
    }
    if let (Some(term), None) = (&term, q.sort.as_deref()) {
        qb.push(" ORDER BY ts_rank(p.search, websearch_to_tsquery('english', ").push_bind(term.clone())
            .push(")) DESC, similarity(p.title, ").push_bind(term.clone()).push(") DESC");
    } else {
    qb.push(match q.sort.as_deref() {
        Some("price_asc") => " ORDER BY v.min_price ASC NULLS LAST",
        Some("price_desc") => " ORDER BY v.min_price DESC NULLS LAST",
        Some("newest") => " ORDER BY p.created_at DESC",
        _ => " ORDER BY p.featured DESC, p.sort, p.created_at DESC",
    });
    }
    qb.push(" LIMIT ").push_bind(per).push(" OFFSET ").push_bind((page - 1) * per);
    let rows: Vec<(Uuid, i64)> = qb.build_query_as().fetch_all(&st.db).await?;
    let total = rows.first().map(|r| r.1).unwrap_or(0);
    let ids: Vec<Uuid> = rows.into_iter().map(|r| r.0).collect();

    let org = approved_org(&st.db, c.as_ref()).await?;
    let mut pricing = Pricing::load(&st.db, &currency, org).await?;
    let items = catalog::summaries(&st.db, &mut pricing, &ids).await?;
    Ok(Json(Paged { items, total }))
}

async fn get_product(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    Path(slug): Path<String>,
    Query(q): Query<CurrencyQ>,
) -> AppResult<Json<catalog::Product>> {
    let currency = money::normalize(q.currency.as_deref());
    let org = approved_org(&st.db, c.as_ref()).await?;
    let mut pricing = Pricing::load(&st.db, &currency, org).await?;
    catalog::product_by_slug(&st.db, &mut pricing, &slug).await?.map(Json).ok_or(AppError::NotFound)
}

#[derive(Serialize, FromRow)]
struct CollectionLite {
    slug: String,
    title: String,
    hero: Option<Value>,
}

async fn list_collections(State(st): State<AppState>) -> AppResult<Json<Value>> {
    let items: Vec<CollectionLite> =
        sqlx::query_as("SELECT slug, title, hero FROM collections ORDER BY sort, title").fetch_all(&st.db).await?;
    Ok(Json(json!({ "items": items })))
}

#[derive(Serialize)]
struct CollectionOut {
    slug: String,
    title: String,
    description: Option<String>,
    hero: Option<Value>,
    products: Vec<ProductSummary>,
}

async fn get_collection(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    Path(slug): Path<String>,
    Query(q): Query<CurrencyQ>,
) -> AppResult<Json<CollectionOut>> {
    let currency = money::normalize(q.currency.as_deref());
    let (id, title, description, hero): (Uuid, String, Option<String>, Option<Value>) =
        sqlx::query_as("SELECT id, title, description, hero FROM collections WHERE slug = $1")
            .bind(&slug)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
    let ids: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>(
        "SELECT cp.product_id FROM collection_products cp JOIN products p ON p.id = cp.product_id
         WHERE cp.collection_id = $1 AND p.status = 'active' ORDER BY cp.position",
    )
    .bind(id)
    .fetch_all(&st.db)
    .await?
    .into_iter()
    .map(|r| r.0)
    .collect();
    let org = approved_org(&st.db, c.as_ref()).await?;
    let mut pricing = Pricing::load(&st.db, &currency, org).await?;
    let products = catalog::summaries(&st.db, &mut pricing, &ids).await?;
    Ok(Json(CollectionOut { slug, title, description, hero, products }))
}

#[derive(Serialize, FromRow)]
pub struct PostSummary {
    pub slug: String,
    pub title: String,
    pub excerpt: String,
    pub cover: Option<Value>,
    pub published_at: Option<DateTime<Utc>>,
    pub tags: Vec<String>,
    pub author: String,
}

#[derive(Deserialize)]
struct PostsQ {
    page: Option<i64>,
    tag: Option<String>,
    per_page: Option<i64>,
}

pub const POST_PUBLISHED: &str = "status = 'published' AND published_at IS NOT NULL AND published_at <= now()";

async fn list_posts(State(st): State<AppState>, Query(q): Query<PostsQ>) -> AppResult<Json<Paged<PostSummary>>> {
    let per = q.per_page.unwrap_or(12).clamp(1, 50);
    let page = q.page.unwrap_or(1).max(1);
    let tag = q.tag.filter(|t| !t.is_empty());
    let rows: Vec<(String, String, String, Option<Value>, Option<DateTime<Utc>>, Vec<String>, String, i64)> =
        sqlx::query_as(&format!(
            "SELECT slug, title, excerpt, cover, published_at, tags, author, count(*) OVER ()
             FROM posts WHERE {POST_PUBLISHED} AND ($1::text IS NULL OR $1 = ANY(tags))
             ORDER BY published_at DESC LIMIT $2 OFFSET $3"
        ))
        .bind(&tag)
        .bind(per)
        .bind((page - 1) * per)
        .fetch_all(&st.db)
        .await?;
    let total = rows.first().map(|r| r.7).unwrap_or(0);
    let items = rows
        .into_iter()
        .map(|r| PostSummary { slug: r.0, title: r.1, excerpt: r.2, cover: r.3, published_at: r.4, tags: r.5, author: r.6 })
        .collect();
    Ok(Json(Paged { items, total }))
}

#[derive(FromRow)]
struct PostRow {
    slug: String,
    title: String,
    excerpt: String,
    cover: Option<Value>,
    published_at: Option<DateTime<Utc>>,
    tags: Vec<String>,
    author: String,
    body_html: String,
    seo_title: Option<String>,
    seo_description: Option<String>,
    og_image: Option<String>,
}

async fn get_post(State(st): State<AppState>, Path(slug): Path<String>) -> AppResult<Json<Value>> {
    let p: PostRow = sqlx::query_as(&format!(
        "SELECT slug, title, excerpt, cover, published_at, tags, author, body_html, seo_title, seo_description, og_image
         FROM posts WHERE slug = $1 AND {POST_PUBLISHED}"
    ))
    .bind(&slug)
    .fetch_optional(&st.db)
    .await?
    .ok_or(AppError::NotFound)?;
    let cover_url = p.cover.as_ref().and_then(|c| c["url"].as_str()).map(str::to_string);
    Ok(Json(json!({
        "slug": p.slug, "title": p.title, "excerpt": p.excerpt, "cover": p.cover,
        "published_at": p.published_at, "tags": p.tags, "author": p.author, "body_html": p.body_html,
        "seo": {
            "title": p.seo_title.unwrap_or_else(|| format!("{} | Southstar Journal", p.title)),
            "description": p.seo_description.unwrap_or(p.excerpt),
            "og_image": p.og_image.or(cover_url),
        }
    })))
}

async fn get_page(State(st): State<AppState>, Path(slug): Path<String>) -> AppResult<Json<Value>> {
    let (slug, title, body_html, seo_title, seo_description): (String, String, String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT slug, title, body_html, seo_title, seo_description FROM pages WHERE slug = $1")
            .bind(&slug)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
    let desc = seo_description.unwrap_or_else(|| catalog::truncate(&catalog::strip_html(&body_html), 155));
    Ok(Json(json!({
        "slug": slug, "title": title, "body_html": body_html,
        "seo": { "title": seo_title.unwrap_or_else(|| format!("{title} | Southstar")), "description": desc }
    })))
}

async fn public_settings(State(st): State<AppState>, Query(q): Query<CurrencyQ>) -> AppResult<Json<Value>> {
    let currency = money::normalize(q.currency.as_deref());
    let socials = settings::get(&st.db, "socials").await?.unwrap_or_else(|| json!({}));
    let abn = settings::get(&st.db, "abn").await?.unwrap_or(Value::Null);
    let ship = settings::shipping(&st.db).await?;
    let fx = Fx::load(&st.db).await?;
    Ok(Json(json!({
        "socials": socials,
        "abn": abn,
        "free_shipping_threshold": Money::new(fx.convert_raw(ship.free_threshold, &currency), &currency),
        "currencies": money::SUPPORTED,
        "ships_to": ["AU"],
    })))
}

async fn fx(State(st): State<AppState>) -> AppResult<Json<Value>> {
    let rows: Vec<(String, f64, DateTime<Utc>)> =
        sqlx::query_as("SELECT currency, rate, updated_at FROM fx_rates ORDER BY currency").fetch_all(&st.db).await?;
    Ok(Json(json!({
        "base": money::BASE,
        "rates": rows.iter().map(|r| (r.0.clone(), json!(r.1))).collect::<serde_json::Map<_, _>>(),
        "updated_at": rows.iter().map(|r| r.2).max(),
    })))
}
