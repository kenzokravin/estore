use axum::{
    extract::{Path, Query, State},
    routing::get,
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::FromRow;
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
        .route("/products/{slug}/recommendations", get(recommendations))
        .route("/collections", get(list_collections))
        .route("/collections/{slug}", get(get_collection))
        .route("/shop/categories", get(shop_categories))
        .route("/search/trending", get(trending_searches))
        .route("/shop/popular", get(popular_products))
        .route("/posts", get(list_posts))
        .route("/posts/archive", get(posts_archive))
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
    /// Collection slug(s), comma separated (OR).
    collection: Option<String>,
    featured: Option<bool>,
    q: Option<String>,
    sort: Option<String>,
    page: Option<i64>,
    per_page: Option<i64>,
    on_sale: Option<bool>,
    in_stock: Option<bool>,
    /// Size values, comma separated (OR). Matches the `Size` option, else `Volume`.
    size: Option<String>,
    /// Colour values, comma separated (OR).
    colour: Option<String>,
    /// mens, womens, unisex, kids — comma separated (OR).
    gender: Option<String>,
    /// Bounds in the request currency's minor units (compared on the AUD effective price at the current FX rate).
    price_min: Option<i64>,
    price_max: Option<i64>,
}

#[derive(Serialize)]
pub struct Paged<T> {
    pub items: Vec<T>,
    pub total: i64,
}

/// Comma list → trimmed, de-duplicated values (capped). `None` when empty so SQL skips the filter.
pub fn csv(s: Option<&str>) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for v in s.unwrap_or_default().split(',').map(str::trim).filter(|v| !v.is_empty()).take(20) {
        let v: String = v.chars().take(60).collect();
        if !out.contains(&v) {
            out.push(v);
        }
    }
    (!out.is_empty()).then_some(out)
}

const GENDER_ORDER: &str = "ARRAY['womens', 'mens', 'unisex', 'kids']";

/// Gender filter values (whitelisted; unknown values dropped).
pub fn genders(s: Option<&str>) -> Option<Vec<String>> {
    csv(s)
        .map(|v| v.into_iter().map(|g| g.to_lowercase()).filter(|g| ["mens", "womens", "unisex", "kids"].contains(&g.as_str())).collect::<Vec<_>>())
        .filter(|v| !v.is_empty())
}

/// Normalised search term for trending: lowercase, single spaces, 2–40 chars of letters/digits/space/-/'.
fn trend_term(t: &str) -> Option<String> {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let n = t.chars().count();
    ((2..=40).contains(&n) && t.chars().all(|c| c.is_alphanumeric() || " -'".contains(c))).then_some(t)
}

/// Count a search that returned results (fire-and-forget; never slows or fails the response).
/// Cached responses don't reach here, which also caps how fast one term can climb.
fn record_search(st: &AppState, term: &str) {
    let Some(t) = trend_term(term) else { return };
    let db = st.db.clone();
    tokio::spawn(async move {
        let _ = sqlx::query(
            "INSERT INTO search_terms_daily (day, term) VALUES ((now() AT TIME ZONE 'Australia/Sydney')::date, $1)
             ON CONFLICT (day, term) DO UPDATE SET n = search_terms_daily.n + 1",
        )
        .bind(t)
        .execute(&db)
        .await;
    });
}

/// Top searches over the last 14 days (at least 2 searches each), for the search overlay (PLAN 64).
async fn trending_searches(State(st): State<AppState>) -> AppResult<Json<Value>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT term FROM search_terms_daily
         WHERE day >= (now() AT TIME ZONE 'Australia/Sydney')::date - 13
         GROUP BY term HAVING sum(n) >= 2 ORDER BY sum(n) DESC, term LIMIT 8",
    )
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "terms": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

const RELEVANCE: &str = "ts_rank(p.search, websearch_to_tsquery('english', $2)) DESC, similarity(p.title, $2) DESC, p.id";
const FEATURED: &str = "p.featured DESC, p.sort, p.created_at DESC, p.id";

/// Sort whitelist → static SQL fragment (SECURITY.md S8). `None` = unknown value (422).
pub fn sort_sql(sort: Option<&str>, has_q: bool) -> Option<&'static str> {
    Some(match sort.unwrap_or("") {
        "" | "relevance" if has_q => RELEVANCE,
        "" | "relevance" | "featured" => FEATURED,
        "newest" => "p.created_at DESC, p.id",
        "price_asc" => "m.min_eff ASC, p.sort, p.id",
        "price_desc" => "m.min_eff DESC, p.sort, p.id",
        _ => return None,
    })
}

/// Shared CTEs for the product page + facets. Binds: $1 collections, $2 q, $3 featured, $4 sizes,
/// $5 colours, $6 in_stock, $7 on_sale, $8 price_min_aud, $9 price_max_aud, $10 genders.
/// Gender: unisex products also match `mens` / `womens` (PLAN 63).
/// `vflag` = one row per variant of a matching active product, with its effective AUD price (live
/// sales applied, mirroring money::sale_amount) and one boolean per filter, so every facet can apply
/// "all filters except its own" (disjunctive faceting) without another scan.
const LIST_CTE: &str = "
WITH pf AS (
    SELECT p.id,
           ($1::text[] IS NULL OR EXISTS (
               SELECT 1 FROM collection_products cp JOIN collections c ON c.id = cp.collection_id
               WHERE cp.product_id = p.id AND c.slug = ANY($1))) AS coll_ok,
           p.gender,
           ($10::text[] IS NULL OR p.gender = ANY($10)
              OR (p.gender = 'unisex' AND $10 && ARRAY['mens', 'womens'])) AS g_ok
    FROM products p
    WHERE p.status = 'active'
      AND ($2::text IS NULL OR p.search @@ websearch_to_tsquery('english', $2) OR p.title % $2)
      AND ($3::bool IS NOT TRUE OR p.featured)
),
vf AS (
    SELECT v.product_id, pf.coll_ok, pf.gender, pf.g_ok, x.eff,
           COALESCE(v.options->>'Size', v.options->>'Volume') AS size,
           v.options->>'Colour' AS colour,
           v.stock > 0 AS in_stock,
           (x.eff < v.price OR COALESCE(v.compare_at, 0) > v.price) AS on_sale
    FROM pf
    JOIN variants v ON v.product_id = pf.id
    LEFT JOIN LATERAL (
        SELECT min(LEAST(v.price, CASE WHEN sa.type = 'set_price' THEN GREATEST(sa.value, 0)
                                       WHEN r.raw <= 0 THEN r.raw
                                       ELSE (r.raw + 99) / 100 * 100 - 5 END)) AS aud
        FROM sale_variant_snapshot s
        JOIN sales sa ON sa.id = s.sale_id AND sa.status = 'live'
        CROSS JOIN LATERAL (SELECT GREATEST(CASE sa.type WHEN 'percent' THEN v.price * (100 - LEAST(GREATEST(sa.value, 0), 90)) / 100
                                                         ELSE v.price - sa.value END, 0) AS raw) r
        WHERE s.variant_id = v.id
    ) sl ON true
    CROSS JOIN LATERAL (SELECT COALESCE(sl.aud, v.price) AS eff) x
),
vflag AS (
    SELECT vf.*,
           ($4::text[] IS NULL OR size = ANY($4)) AS s_ok,
           ($5::text[] IS NULL OR colour = ANY($5)) AS c_ok,
           ($6::bool IS NOT TRUE OR in_stock) AS st_ok,
           ($7::bool IS NOT TRUE OR on_sale) AS sa_ok,
           (($8::bigint IS NULL OR eff >= $8) AND ($9::bigint IS NULL OR eff <= $9)) AS pr_ok
    FROM vf
)";

const SIZE_ORDER: &str = "array_position(ARRAY['XXS','XS','S','M','L','XL','XXL','XXXL'], size),
    (CASE WHEN size ~ '^[0-9]+' THEN substring(size from '^[0-9]+')::int END), size";

#[derive(Serialize, Deserialize)]
struct FacetValue {
    value: String,
    count: i64,
}

#[derive(Serialize, Deserialize)]
struct FacetCollection {
    slug: String,
    title: String,
    count: i64,
}

#[derive(Serialize)]
struct Facets {
    collections: Vec<FacetCollection>,
    sizes: Vec<FacetValue>,
    colours: Vec<FacetValue>,
    genders: Vec<FacetValue>,
    price_min: Option<Money>,
    price_max: Option<Money>,
    in_stock: i64,
    on_sale: i64,
}

#[derive(Serialize)]
struct ProductList {
    items: Vec<ProductSummary>,
    total: i64,
    page: i64,
    per_page: i64,
    facets: Facets,
}

async fn list_products(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    Query(q): Query<ListQ>,
) -> AppResult<Json<ProductList>> {
    let currency = money::normalize(q.currency.as_deref());
    let per = q.per_page.unwrap_or(24).clamp(1, 100);
    let page = q.page.unwrap_or(1).clamp(1, 1000);
    let term = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|t| t.chars().take(100).collect::<String>());
    let order = sort_sql(q.sort.as_deref(), term.is_some())
        .ok_or_else(|| AppError::bad("invalid_sort", "sort must be featured, newest, price_asc, price_desc or relevance"))?;
    let fx = Fx::load(&st.db).await?;
    let price_min = q.price_min.filter(|v| *v > 0).map(|v| fx.to_aud(v, &currency));
    let price_max = q.price_max.filter(|v| *v > 0).map(|v| fx.to_aud(v, &currency));
    let colls = csv(q.collection.as_deref());
    let sizes = csv(q.size.as_deref());
    let colours = csv(q.colour.as_deref());
    let genders = genders(q.gender.as_deref());
    let featured = q.featured.filter(|f| *f);
    let in_stock = q.in_stock.filter(|f| *f);
    let on_sale = q.on_sale.filter(|f| *f);

    let facet_sql = format!(
        "{LIST_CTE}
        SELECT
          (SELECT COALESCE(jsonb_agg(jsonb_build_object('value', size, 'count', n) ORDER BY {SIZE_ORDER}), '[]')
             FROM (SELECT size, count(DISTINCT product_id) AS n FROM vflag
                   WHERE size IS NOT NULL AND coll_ok AND c_ok AND st_ok AND sa_ok AND pr_ok AND g_ok GROUP BY size) s),
          (SELECT COALESCE(jsonb_agg(jsonb_build_object('value', colour, 'count', n) ORDER BY colour), '[]')
             FROM (SELECT colour, count(DISTINCT product_id) AS n FROM vflag
                   WHERE colour IS NOT NULL AND coll_ok AND s_ok AND st_ok AND sa_ok AND pr_ok AND g_ok GROUP BY colour) s),
          (SELECT COALESCE(jsonb_agg(jsonb_build_object('slug', c.slug, 'title', c.title, 'count', COALESCE(n.n, 0)) ORDER BY c.sort, c.title), '[]')
             FROM collections c
             LEFT JOIN (SELECT cp.collection_id, count(DISTINCT cp.product_id) AS n
                        FROM collection_products cp
                        JOIN (SELECT DISTINCT product_id FROM vflag WHERE s_ok AND c_ok AND st_ok AND sa_ok AND pr_ok AND g_ok) ok
                          ON ok.product_id = cp.product_id
                        GROUP BY cp.collection_id) n ON n.collection_id = c.id),
          (SELECT min(eff) FROM vflag WHERE coll_ok AND s_ok AND c_ok AND st_ok AND sa_ok AND g_ok),
          (SELECT max(eff) FROM vflag WHERE coll_ok AND s_ok AND c_ok AND st_ok AND sa_ok AND g_ok),
          (SELECT count(DISTINCT product_id) FROM vflag WHERE in_stock AND coll_ok AND s_ok AND c_ok AND sa_ok AND pr_ok AND g_ok),
          (SELECT count(DISTINCT product_id) FROM vflag WHERE on_sale AND coll_ok AND s_ok AND c_ok AND st_ok AND pr_ok AND g_ok),
          (SELECT COALESCE(jsonb_agg(jsonb_build_object('value', g, 'count', n) ORDER BY array_position({GENDER_ORDER}, g)), '[]')
             FROM (SELECT g, count(DISTINCT product_id) AS n FROM vflag
                   CROSS JOIN LATERAL unnest(CASE gender WHEN 'unisex' THEN ARRAY['mens', 'womens', 'unisex'] ELSE ARRAY[gender] END) AS g
                   WHERE gender IS NOT NULL AND coll_ok AND s_ok AND c_ok AND st_ok AND sa_ok AND pr_ok GROUP BY g) s)"
    );
    let filter = Filter {
        collections: colls.clone(),
        term: term.clone(),
        featured,
        sizes: sizes.clone(),
        colours: colours.clone(),
        genders: genders.clone(),
        in_stock,
        on_sale,
        price_min_aud: price_min,
        price_max_aud: price_max,
    };
    let page_q = search_ids(&st.db, &filter, order, per, (page - 1) * per);
    let facet_q = sqlx::query_as::<_, (Value, Value, Value, Option<i64>, Option<i64>, i64, i64, Value)>(&facet_sql)
        .bind(&colls)
        .bind(&term)
        .bind(featured)
        .bind(&sizes)
        .bind(&colours)
        .bind(in_stock)
        .bind(on_sale)
        .bind(price_min)
        .bind(price_max)
        .bind(&genders)
        .fetch_one(&st.db);
    let ((ids, total), f) = tokio::try_join!(page_q, async { facet_q.await.map_err(AppError::from) })?;
    let org = approved_org(&st.db, c.as_ref()).await?;
    let mut pricing = Pricing::load(&st.db, &currency, org).await?;
    let items = catalog::summaries(&st.db, &mut pricing, &ids).await?;
    let facets = Facets {
        sizes: serde_json::from_value(f.0).unwrap_or_default(),
        colours: serde_json::from_value(f.1).unwrap_or_default(),
        collections: serde_json::from_value(f.2).unwrap_or_default(),
        price_min: f.3.map(|a| Money::new(fx.convert(a, &currency), &currency)),
        price_max: f.4.map(|a| Money::new(fx.convert(a, &currency), &currency)),
        in_stock: f.5,
        on_sale: f.6,
        genders: serde_json::from_value(f.7).unwrap_or_default(),
    };
    if let Some(t) = &term {
        if page == 1 && total > 0 {
            record_search(&st, t);
        }
    }
    Ok(Json(ProductList { items, total, page, per_page: per, facets }))
}

/// Product filters shared by the shop list and the agent catalog / MCP search (one SQL path).
/// Prices are AUD minor units (effective price, live sales applied).
#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub collections: Option<Vec<String>>,
    pub term: Option<String>,
    pub featured: Option<bool>,
    pub sizes: Option<Vec<String>>,
    pub colours: Option<Vec<String>>,
    pub genders: Option<Vec<String>>,
    pub in_stock: Option<bool>,
    pub on_sale: Option<bool>,
    pub price_min_aud: Option<i64>,
    pub price_max_aud: Option<i64>,
}

/// Matching product ids (page) + total, ordered by a whitelisted `sort_sql` fragment.
pub async fn search_ids(db: &sqlx::PgPool, f: &Filter, order: &'static str, limit: i64, offset: i64) -> AppResult<(Vec<Uuid>, i64)> {
    let sql = format!(
        "{LIST_CTE},
        m AS (SELECT product_id, min(eff) AS min_eff FROM vflag
              WHERE coll_ok AND s_ok AND c_ok AND st_ok AND sa_ok AND pr_ok AND g_ok GROUP BY product_id)
        SELECT p.id, count(*) OVER () FROM m JOIN products p ON p.id = m.product_id
        ORDER BY {order} LIMIT $11 OFFSET $12"
    );
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(&sql)
        .bind(&f.collections)
        .bind(&f.term)
        .bind(f.featured.filter(|x| *x))
        .bind(&f.sizes)
        .bind(&f.colours)
        .bind(f.in_stock.filter(|x| *x))
        .bind(f.on_sale.filter(|x| *x))
        .bind(f.price_min_aud)
        .bind(f.price_max_aud)
        .bind(&f.genders)
        .bind(limit)
        .bind(offset)
        .fetch_all(db)
        .await?;
    let total = rows.first().map(|r| r.1).unwrap_or(0);
    Ok((rows.into_iter().map(|r| r.0).collect(), total))
}

/// "You May Also Like": admin-pinned → co-purchased (order_items co-occurrence) → same collection →
/// featured fill. Excludes the product itself and anything out of stock. One ranking query.
async fn recommendations(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    Path(slug): Path<String>,
    Query(q): Query<CurrencyQ>,
) -> AppResult<Json<Vec<ProductSummary>>> {
    let currency = money::normalize(q.currency.as_deref());
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "WITH me AS (SELECT id, related_product_ids FROM products WHERE slug = $1 AND status = 'active'),
         pinned AS (SELECT r.id, 0 AS tier, r.ord::bigint AS score
                    FROM me, unnest(me.related_product_ids) WITH ORDINALITY AS r(id, ord)),
         co AS (SELECT v2.product_id AS id, 1 AS tier, -count(DISTINCT oi2.order_id) AS score
                FROM me
                JOIN variants v1 ON v1.product_id = me.id
                JOIN order_items oi1 ON oi1.variant_id = v1.id
                JOIN orders o ON o.id = oi1.order_id AND o.status IN ('paid','invoiced','shipped','delivered','partially_refunded')
                JOIN order_items oi2 ON oi2.order_id = oi1.order_id
                JOIN variants v2 ON v2.id = oi2.variant_id
                WHERE v2.product_id <> me.id
                GROUP BY v2.product_id),
         same AS (SELECT cp2.product_id AS id, 2 AS tier, min(cp2.position)::bigint AS score
                  FROM me
                  JOIN collection_products cp1 ON cp1.product_id = me.id
                  JOIN collection_products cp2 ON cp2.collection_id = cp1.collection_id
                  GROUP BY cp2.product_id),
         fill AS (SELECT p.id, 3 AS tier, p.sort::bigint AS score FROM products p
                  WHERE p.status = 'active' ORDER BY p.featured DESC, p.sort LIMIT 12),
         best AS (SELECT DISTINCT ON (id) id, tier, score
                  FROM (SELECT * FROM pinned UNION ALL SELECT * FROM co UNION ALL SELECT * FROM same UNION ALL SELECT * FROM fill) c
                  ORDER BY id, tier, score)
         SELECT b.id FROM best b
         JOIN me ON me.id <> b.id
         JOIN products p ON p.id = b.id AND p.status = 'active'
         WHERE EXISTS (SELECT 1 FROM variants v WHERE v.product_id = b.id AND v.stock > 0)
         ORDER BY b.tier, b.score, p.sort, p.id
         LIMIT 4",
    )
    .bind(&slug)
    .fetch_all(&st.db)
    .await?;
    let ids: Vec<Uuid> = rows.into_iter().map(|r| r.0).collect();
    let org = approved_org(&st.db, c.as_ref()).await?;
    let mut pricing = Pricing::load(&st.db, &currency, org).await?;
    Ok(Json(catalog::summaries(&st.db, &mut pricing, &ids).await?))
}

/// Home page carousel (PLAN 65): best sellers by units on paid orders in the last 90 days, then
/// featured/sort order as fill. Active and in stock only. One ranking query.
async fn popular_products(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    Query(q): Query<CurrencyQ>,
) -> AppResult<Json<Vec<ProductSummary>>> {
    let currency = money::normalize(q.currency.as_deref());
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "WITH sold AS (SELECT v.product_id, sum(oi.qty) AS units
                       FROM orders o
                       JOIN order_items oi ON oi.order_id = o.id
                       JOIN variants v ON v.id = oi.variant_id
                       WHERE o.status IN ('paid','invoiced','shipped','delivered','partially_refunded')
                         AND o.created_at > now() - interval '90 days'
                       GROUP BY v.product_id)
         SELECT p.id FROM products p
         LEFT JOIN sold s ON s.product_id = p.id
         WHERE p.status = 'active' AND EXISTS (SELECT 1 FROM variants v WHERE v.product_id = p.id AND v.stock > 0)
         ORDER BY COALESCE(s.units, 0) DESC, p.featured DESC, p.sort, p.id
         LIMIT 12",
    )
    .fetch_all(&st.db)
    .await?;
    let ids: Vec<Uuid> = rows.into_iter().map(|r| r.0).collect();
    let org = approved_org(&st.db, c.as_ref()).await?;
    let mut pricing = Pricing::load(&st.db, &currency, org).await?;
    Ok(Json(catalog::summaries(&st.db, &mut pricing, &ids).await?))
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

/// Shop All tile strip (PLAN 62): active tiles in admin order, skipping collections with no active product.
async fn shop_categories(State(st): State<AppState>) -> AppResult<Json<Value>> {
    let (items,): (Value,) = sqlx::query_as(
        "SELECT COALESCE(jsonb_agg(jsonb_build_object(
                'slug', c.slug, 'label', COALESCE(sc.label, c.title), 'image', COALESCE(sc.image, c.hero)
              ) ORDER BY sc.position), '[]'::jsonb)
         FROM shop_categories sc JOIN collections c ON c.id = sc.collection_id
         WHERE sc.active AND EXISTS (
           SELECT 1 FROM collection_products cp JOIN products p ON p.id = cp.product_id
           WHERE cp.collection_id = c.id AND p.status = 'active')",
    )
    .fetch_one(&st.db)
    .await?;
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
    /// Archived posts stay live at their URL but leave the main list / RSS (PLAN 61).
    pub archived: bool,
}

#[derive(Deserialize, Default)]
pub struct PostsQ {
    pub page: Option<i64>,
    pub tag: Option<String>,
    pub per_page: Option<i64>,
    /// Australia/Sydney calendar year (2000–2100).
    pub year: Option<String>,
    /// 1–12; needs `year`.
    pub month: Option<String>,
    /// Also list archived posts (archive / month / tag pages). Default false.
    pub include_archived: Option<String>,
}

/// Validated `/api/posts` filter.
#[derive(Debug, PartialEq, Eq)]
pub struct PostFilter {
    pub page: i64,
    pub per_page: i64,
    pub tag: Option<String>,
    pub year: Option<i32>,
    pub month: Option<i32>,
    pub include_archived: bool,
}

fn bad_filter(msg: &str) -> AppError {
    AppError::bad("invalid_filter", msg.to_string())
}

fn int_param(v: &Option<String>, name: &str, lo: i32, hi: i32) -> AppResult<Option<i32>> {
    match v.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => match s.parse::<i32>() {
            Ok(n) if (lo..=hi).contains(&n) => Ok(Some(n)),
            _ => Err(bad_filter(&format!("{name} must be {lo}–{hi}"))),
        },
    }
}

impl PostsQ {
    pub fn validate(&self) -> AppResult<PostFilter> {
        let year = int_param(&self.year, "year", 2000, 2100)?;
        let month = int_param(&self.month, "month", 1, 12)?;
        if month.is_some() && year.is_none() {
            return Err(bad_filter("month needs a year"));
        }
        let include_archived = match self.include_archived.as_deref().map(str::trim) {
            None | Some("") | Some("false") | Some("0") => false,
            Some("true") | Some("1") => true,
            _ => return Err(bad_filter("include_archived must be true or false")),
        };
        let tag = self.tag.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        if tag.as_ref().is_some_and(|t| t.chars().count() > 60) {
            return Err(bad_filter("tag is too long"));
        }
        Ok(PostFilter {
            page: self.page.unwrap_or(1).clamp(1, 1000),
            per_page: self.per_page.unwrap_or(12).clamp(1, 100),
            tag,
            year,
            month,
            include_archived,
        })
    }
}

/// Reachable at its URL + listed in the archive / month / tag pages and sitemap: published or archived.
pub const POST_VISIBLE: &str = "status IN ('published','archived') AND published_at IS NOT NULL AND published_at <= now()";

/// Paged post list. Year/month bounds are Australia/Sydney wall time, computed once per query (a
/// constant range on `published_at`, so `posts_visible_published_idx` applies).
pub async fn post_list(db: &sqlx::PgPool, f: &PostFilter) -> AppResult<Paged<PostSummary>> {
    type Row = (String, String, String, Option<Value>, Option<DateTime<Utc>>, Vec<String>, String, bool, i64);
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "WITH b AS (
            SELECT make_timestamp($4, COALESCE($5, 1), 1, 0, 0, 0) AT TIME ZONE 'Australia/Sydney' AS lo,
                   (make_timestamp($4, COALESCE($5, 1), 1, 0, 0, 0)
                      + CASE WHEN $5::int IS NULL THEN interval '1 year' ELSE interval '1 month' END) AT TIME ZONE 'Australia/Sydney' AS hi
         )
         SELECT slug, title, excerpt, cover, published_at, tags, author, status = 'archived', count(*) OVER ()
         FROM posts, b
         WHERE {POST_VISIBLE} AND (status = 'published' OR $1)
           AND ($2::text IS NULL OR $2 = ANY(tags))
           AND ($4::int IS NULL OR (published_at >= b.lo AND published_at < b.hi))
         ORDER BY published_at DESC, slug LIMIT $3 OFFSET $6"
    ))
    .bind(f.include_archived)
    .bind(&f.tag)
    .bind(f.per_page)
    .bind(f.year)
    .bind(f.month)
    .bind((f.page - 1) * f.per_page)
    .fetch_all(db)
    .await?;
    let total = rows.first().map(|r| r.8).unwrap_or(0);
    let items = rows
        .into_iter()
        .map(|r| PostSummary { slug: r.0, title: r.1, excerpt: r.2, cover: r.3, published_at: r.4, tags: r.5, author: r.6, archived: r.7 })
        .collect();
    Ok(Paged { items, total })
}

async fn list_posts(State(st): State<AppState>, Query(q): Query<PostsQ>) -> AppResult<Json<Paged<PostSummary>>> {
    Ok(Json(post_list(&st.db, &q.validate()?).await?))
}

/// `GET /api/posts/archive`: published + archived posts grouped by Sydney year → month (newest first),
/// plus tag counts. One aggregate query.
async fn posts_archive(State(st): State<AppState>) -> AppResult<Json<Value>> {
    let (years, tags): (Value, Value) = sqlx::query_as(&format!(
        "WITH v AS (SELECT published_at AT TIME ZONE 'Australia/Sydney' AS local, tags FROM posts WHERE {POST_VISIBLE}),
         m AS (SELECT extract(year FROM local)::int AS y, extract(month FROM local)::int AS mo, count(*) AS n FROM v GROUP BY 1, 2),
         yr AS (SELECT y, sum(n)::bigint AS n, jsonb_agg(jsonb_build_object('month', mo, 'count', n) ORDER BY mo DESC) AS months
                FROM m GROUP BY y)
         SELECT (SELECT COALESCE(jsonb_agg(jsonb_build_object('year', y, 'count', n, 'months', months) ORDER BY y DESC), '[]') FROM yr),
                (SELECT COALESCE(jsonb_agg(jsonb_build_object('tag', t, 'count', n) ORDER BY n DESC, t), '[]')
                   FROM (SELECT t, count(*) AS n FROM v, unnest(v.tags) AS t GROUP BY t) x)"
    ))
    .fetch_one(&st.db)
    .await?;
    Ok(Json(json!({ "years": years, "tags": tags })))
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
    archived: bool,
}

/// Archived posts stay reachable (200, same canonical) — only drafts / future posts 404.
async fn get_post(State(st): State<AppState>, Path(slug): Path<String>) -> AppResult<Json<Value>> {
    let p: PostRow = sqlx::query_as(&format!(
        "SELECT slug, title, excerpt, cover, published_at, tags, author, body_html, seo_title, seo_description, og_image,
                status = 'archived' AS archived
         FROM posts WHERE slug = $1 AND {POST_VISIBLE}"
    ))
    .bind(&slug)
    .fetch_optional(&st.db)
    .await?
    .ok_or(AppError::NotFound)?;
    let cover_url = p.cover.as_ref().and_then(|c| c["url"].as_str()).map(str::to_string);
    Ok(Json(json!({
        "slug": p.slug, "title": p.title, "excerpt": p.excerpt, "cover": p.cover,
        "published_at": p.published_at, "tags": p.tags, "author": p.author, "body_html": p.body_html,
        "archived": p.archived,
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
    let pause = settings::pause(&st.db).await?;
    let banners = crate::routes::admin::banners::public(&st.db).await?;
    Ok(Json(json!({
        "pause": pause,
        "banners": banners,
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

#[cfg(test)]
mod post_filter_tests {
    use super::PostsQ;

    fn q(year: Option<&str>, month: Option<&str>, arch: Option<&str>) -> PostsQ {
        PostsQ { year: year.map(Into::into), month: month.map(Into::into), include_archived: arch.map(Into::into), ..Default::default() }
    }

    #[test]
    fn validates_year_month_and_flag() {
        let f = q(Some("2026"), Some("11"), Some("true")).validate().unwrap();
        assert_eq!((f.year, f.month, f.include_archived, f.page, f.per_page), (Some(2026), Some(11), true, 1, 12));
        assert!(!q(None, None, None).validate().unwrap().include_archived);
        assert!(!q(None, None, Some("0")).validate().unwrap().include_archived);
        for bad in [
            q(Some("1999"), None, None),
            q(Some("abc"), None, None),
            q(Some("2026"), Some("13"), None),
            q(Some("2026"), Some("0"), None),
            q(None, Some("5"), None),
            q(None, None, Some("yes")),
        ] {
            assert!(bad.validate().is_err());
        }
        assert!(PostsQ { tag: Some("x".repeat(61)), ..Default::default() }.validate().is_err());
        let f = PostsQ { tag: Some("  ".into()), per_page: Some(500), ..Default::default() }.validate().unwrap();
        assert_eq!((f.tag, f.per_page), (None, 100));
    }
}
