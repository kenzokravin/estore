use axum::{
    extract::{Path, Query, State},
    routing::{delete, get, patch, post},
    Json, Router,
};
use axum_extra::extract::CookieJar;
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    auth::{self, approved_org, MaybeCustomer, CART_COOKIE},
    cart::{self, CartView},
    catalog::{self as cat, Pricing, ProductSummary},
    discounts::{self, Buyer, Line},
    error::{AppError, AppResult},
    money,
    routes::public::CurrencyQ,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/cart", get(get_cart))
        .route("/cart/items", post(add_item))
        .route("/cart/items/{id}", patch(update_item).delete(remove_item))
        .route("/cart/code", post(apply_code).delete(remove_code))
        .route("/cart/reorder/{order_id}", post(reorder))
        .route("/cart/bulk", post(bulk_add))
        .route("/cart/clear", delete(clear))
        .route("/cart/suggestions", get(suggestions))
}

/// Cart "You Might Also Like" (PLAN 67): admin-pinned related items of the cart's products →
/// bought together with them (paid-order co-occurrence) → best sellers (90 days) → featured fill.
/// Never anything already in the cart; active and in stock only. Read-only: no cookie → no cart is
/// created (just popular items). One ranking query; not publicly cached (depends on the cart cookie).
async fn suggestions(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Query(q): Query<CurrencyQ>,
) -> AppResult<Json<Vec<ProductSummary>>> {
    let currency = money::normalize(q.currency.as_deref());
    let cart_id = jar.get(CART_COOKIE).and_then(|c| c.value().parse::<Uuid>().ok()).unwrap_or(Uuid::nil());
    let rows: Vec<(Uuid,)> = sqlx::query_as(
        "WITH incart AS (SELECT DISTINCT v.product_id AS id FROM cart_items ci
                         JOIN variants v ON v.id = ci.variant_id WHERE ci.cart_id = $1),
         paid AS (SELECT id, created_at FROM orders
                  WHERE status IN ('paid','invoiced','shipped','delivered','partially_refunded')),
         pinned AS (SELECT r.id, 0 AS tier, min(r.ord)::bigint AS score
                    FROM incart JOIN products p ON p.id = incart.id
                    CROSS JOIN LATERAL unnest(p.related_product_ids) WITH ORDINALITY AS r(id, ord)
                    GROUP BY r.id),
         co AS (SELECT v2.product_id AS id, 1 AS tier, -count(DISTINCT oi2.order_id)::bigint AS score
                FROM incart
                JOIN variants v1 ON v1.product_id = incart.id
                JOIN order_items oi1 ON oi1.variant_id = v1.id
                JOIN paid o ON o.id = oi1.order_id
                JOIN order_items oi2 ON oi2.order_id = oi1.order_id
                JOIN variants v2 ON v2.id = oi2.variant_id
                GROUP BY v2.product_id),
         pop AS (SELECT v.product_id AS id, 2 AS tier, -sum(oi.qty)::bigint AS score
                 FROM paid o JOIN order_items oi ON oi.order_id = o.id JOIN variants v ON v.id = oi.variant_id
                 WHERE o.created_at > now() - interval '90 days'
                 GROUP BY v.product_id),
         fill AS (SELECT p.id, 3 AS tier, p.sort::bigint AS score FROM products p
                  WHERE p.status = 'active' ORDER BY p.featured DESC, p.sort LIMIT 24),
         best AS (SELECT DISTINCT ON (id) id, tier, score
                  FROM (SELECT * FROM pinned UNION ALL SELECT * FROM co UNION ALL SELECT * FROM pop UNION ALL SELECT * FROM fill) c
                  ORDER BY id, tier, score)
         SELECT b.id FROM best b
         JOIN products p ON p.id = b.id AND p.status = 'active'
         WHERE NOT EXISTS (SELECT 1 FROM incart WHERE incart.id = b.id)
           AND EXISTS (SELECT 1 FROM variants v WHERE v.product_id = b.id AND v.stock > 0)
         ORDER BY b.tier, b.score, p.sort, p.id
         LIMIT 10",
    )
    .bind(cart_id)
    .fetch_all(&st.db)
    .await?;
    let ids: Vec<Uuid> = rows.into_iter().map(|r| r.0).collect();
    let org = approved_org(&st.db, c.as_ref()).await?;
    let mut pricing = Pricing::load(&st.db, &currency, org).await?;
    Ok(Json(cat::summaries(&st.db, &mut pricing, &ids).await?))
}

/// Existing cart from cookie, or a fresh one (cookie set on the returned jar).
pub async fn ensure_cart(
    st: &AppState,
    jar: CookieJar,
    customer_id: Option<Uuid>,
) -> AppResult<(Uuid, CookieJar)> {
    if let Some(id) = jar.get(CART_COOKIE).and_then(|c| c.value().parse::<Uuid>().ok()) {
        let found: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE carts SET updated_at = now(), customer_id = COALESCE(customer_id, $2) WHERE id = $1 RETURNING id",
        )
        .bind(id)
        .bind(customer_id)
        .fetch_optional(&st.db)
        .await?;
        if found.is_some() {
            return Ok((id, jar));
        }
    }
    let (id,): (Uuid,) = sqlx::query_as("INSERT INTO carts (customer_id) VALUES ($1) RETURNING id")
        .bind(customer_id)
        .fetch_one(&st.db)
        .await?;
    let jar = jar.add(auth::cookie(st, CART_COOKIE, id.to_string(), 30));
    Ok((id, jar))
}

async fn respond(
    st: &AppState,
    jar: CookieJar,
    cart_id: Uuid,
    currency: &str,
    c: Option<&auth::Customer>,
) -> AppResult<(CookieJar, Json<CartView>)> {
    sqlx::query("UPDATE carts SET currency = $2 WHERE id = $1").bind(cart_id).bind(currency).execute(&st.db).await?;
    let priced = cart::price_cart(&st.db, cart_id, currency, c).await?;
    Ok((jar, Json(priced.view)))
}

async fn get_cart(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Query(q): Query<CurrencyQ>,
) -> AppResult<(CookieJar, Json<CartView>)> {
    let (id, jar) = ensure_cart(&st, jar, c.as_ref().map(|c| c.id)).await?;
    respond(&st, jar, id, &money::normalize(q.currency.as_deref()), c.as_ref()).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddItem {
    variant_id: Uuid,
    qty: i32,
}

async fn check_stock(st: &AppState, variant_id: Uuid, qty: i32) -> AppResult<()> {
    let (stock,): (i32,) = sqlx::query_as(
        "SELECT v.stock FROM variants v JOIN products p ON p.id = v.product_id WHERE v.id = $1 AND p.status = 'active'",
    )
    .bind(variant_id)
    .fetch_optional(&st.db)
    .await?
    .ok_or_else(|| AppError::unprocessable("variant_unavailable", "That option isn't available"))?;
    if qty > stock {
        return Err(AppError::unprocessable(
            "insufficient_stock",
            if stock <= 0 { "Sold out".to_string() } else { format!("Only {stock} left") },
        ));
    }
    Ok(())
}

async fn add_item(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Query(q): Query<CurrencyQ>,
    Json(b): Json<AddItem>,
) -> AppResult<(CookieJar, Json<CartView>)> {
    if !(1..=99).contains(&b.qty) {
        return Err(AppError::bad("invalid_qty", "Quantity must be between 1 and 99"));
    }
    let (id, jar) = ensure_cart(&st, jar, c.as_ref().map(|c| c.id)).await?;
    let (existing,): (i64,) =
        sqlx::query_as("SELECT COALESCE(sum(qty), 0) FROM cart_items WHERE cart_id = $1 AND variant_id = $2")
            .bind(id)
            .bind(b.variant_id)
            .fetch_one(&st.db)
            .await?;
    check_stock(&st, b.variant_id, existing as i32 + b.qty).await?;
    sqlx::query(
        "INSERT INTO cart_items (cart_id, variant_id, qty) VALUES ($1,$2,$3)
         ON CONFLICT (cart_id, variant_id) DO UPDATE SET qty = cart_items.qty + EXCLUDED.qty",
    )
    .bind(id)
    .bind(b.variant_id)
    .bind(b.qty)
    .execute(&st.db)
    .await?;
    respond(&st, jar, id, &money::normalize(q.currency.as_deref()), c.as_ref()).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Qty {
    qty: i32,
}

async fn update_item(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Path(item): Path<Uuid>,
    Query(q): Query<CurrencyQ>,
    Json(b): Json<Qty>,
) -> AppResult<(CookieJar, Json<CartView>)> {
    if b.qty > 99 {
        return Err(AppError::bad("invalid_qty", "Quantity must be between 1 and 99"));
    }
    let (id, jar) = ensure_cart(&st, jar, c.as_ref().map(|c| c.id)).await?;
    if b.qty <= 0 {
        sqlx::query("DELETE FROM cart_items WHERE id = $1 AND cart_id = $2").bind(item).bind(id).execute(&st.db).await?;
    } else {
        let (vid,): (Uuid,) = sqlx::query_as("SELECT variant_id FROM cart_items WHERE id = $1 AND cart_id = $2")
            .bind(item)
            .bind(id)
            .fetch_optional(&st.db)
            .await?
            .ok_or(AppError::NotFound)?;
        check_stock(&st, vid, b.qty).await?;
        sqlx::query("UPDATE cart_items SET qty = $3 WHERE id = $1 AND cart_id = $2")
            .bind(item)
            .bind(id)
            .bind(b.qty)
            .execute(&st.db)
            .await?;
    }
    respond(&st, jar, id, &money::normalize(q.currency.as_deref()), c.as_ref()).await
}

async fn remove_item(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Path(item): Path<Uuid>,
    Query(q): Query<CurrencyQ>,
) -> AppResult<(CookieJar, Json<CartView>)> {
    let (id, jar) = ensure_cart(&st, jar, c.as_ref().map(|c| c.id)).await?;
    sqlx::query("DELETE FROM cart_items WHERE id = $1 AND cart_id = $2").bind(item).bind(id).execute(&st.db).await?;
    respond(&st, jar, id, &money::normalize(q.currency.as_deref()), c.as_ref()).await
}

async fn clear(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Query(q): Query<CurrencyQ>,
) -> AppResult<(CookieJar, Json<CartView>)> {
    let (id, jar) = ensure_cart(&st, jar, c.as_ref().map(|c| c.id)).await?;
    sqlx::query("DELETE FROM cart_items WHERE cart_id = $1").bind(id).execute(&st.db).await?;
    respond(&st, jar, id, &money::normalize(q.currency.as_deref()), c.as_ref()).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CodeBody {
    code: String,
}

async fn apply_code(
    State(st): State<AppState>,
    client: auth::ClientInfo,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Query(q): Query<CurrencyQ>,
    Json(b): Json<CodeBody>,
) -> AppResult<(CookieJar, Json<CartView>)> {
    st.limits.codes.ip(client.ip)?;
    let currency = money::normalize(q.currency.as_deref());
    let (id, jar) = ensure_cart(&st, jar, c.as_ref().map(|c| c.id)).await?;
    let priced = cart::price_cart(&st.db, id, &currency, c.as_ref()).await?;
    let d = discounts::find(&st.db, &b.code)
        .await?
        .ok_or_else(|| AppError::unprocessable("code_invalid", "That code isn't valid"))?;
    if let Some(existing) = &priced.view.code {
        if !existing.eq_ignore_ascii_case(&d.code) {
            return Err(AppError::unprocessable(
                "code_not_combinable",
                format!("Only one code per order — remove {existing} first"),
            ));
        }
    }
    let lines: Vec<Line> = priced.lines.iter().map(|l| l.discount_line()).collect();
    let buyer = Buyer {
        customer_id: c.as_ref().map(|c| c.id),
        email: c.as_ref().map(|c| c.email.as_str()),
        is_operator: priced.org_id.is_some(),
    };
    discounts::evaluate(&st.db, &d, &lines, &buyer, &priced.pricing.fx, &currency).await?;
    sqlx::query("UPDATE carts SET discount_id = $2 WHERE id = $1").bind(id).bind(d.id).execute(&st.db).await?;
    respond(&st, jar, id, &currency, c.as_ref()).await
}

async fn remove_code(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Query(q): Query<CurrencyQ>,
) -> AppResult<(CookieJar, Json<CartView>)> {
    let (id, jar) = ensure_cart(&st, jar, c.as_ref().map(|c| c.id)).await?;
    sqlx::query("UPDATE carts SET discount_id = NULL WHERE id = $1").bind(id).execute(&st.db).await?;
    respond(&st, jar, id, &money::normalize(q.currency.as_deref()), c.as_ref()).await
}

#[derive(Deserialize)]
struct BulkBody {
    items: Vec<AddItem>,
}

/// Operator bulk grid: set quantities for many variants at once (enforces MOQ).
async fn bulk_add(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Query(q): Query<CurrencyQ>,
    Json(b): Json<BulkBody>,
) -> AppResult<(CookieJar, Json<CartView>)> {
    let org = auth::approved_org(&st.db, c.as_ref()).await?.ok_or(AppError::Forbidden)?;
    let (id, jar) = ensure_cart(&st, jar, c.as_ref().map(|c| c.id)).await?;
    let moqs: Vec<(Uuid, i32)> = sqlx::query_as("SELECT variant_id, moq FROM org_prices WHERE org_id = $1")
        .bind(org)
        .fetch_all(&st.db)
        .await?;
    if b.items.len() > 500 || b.items.iter().any(|i| i.qty > 10_000) {
        return Err(AppError::bad("invalid_qty", "Bulk orders are limited to 10,000 per line"));
    }
    let mut tx = st.db.begin().await?;
    for it in b.items.iter().filter(|i| i.qty > 0) {
        let moq = moqs.iter().find(|m| m.0 == it.variant_id).map(|m| m.1).unwrap_or(1);
        if it.qty < moq {
            return Err(AppError::unprocessable("below_moq", format!("Minimum order is {moq} for one of the items")));
        }
        sqlx::query(
            "INSERT INTO cart_items (cart_id, variant_id, qty) VALUES ($1,$2,$3)
             ON CONFLICT (cart_id, variant_id) DO UPDATE SET qty = EXCLUDED.qty",
        )
        .bind(id)
        .bind(it.variant_id)
        .bind(it.qty)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    respond(&st, jar, id, &money::normalize(q.currency.as_deref()), c.as_ref()).await
}

/// Copy a previous order's items into the cart.
async fn reorder(
    State(st): State<AppState>,
    MaybeCustomer(c): MaybeCustomer,
    jar: CookieJar,
    Path(order_id): Path<Uuid>,
    Query(q): Query<CurrencyQ>,
) -> AppResult<(CookieJar, Json<CartView>)> {
    let cust = c.as_ref().ok_or(AppError::Unauthorized)?;
    let (id, jar) = ensure_cart(&st, jar, Some(cust.id)).await?;
    let verified = crate::routes::account::verified(&st, cust).await?;
    // Own orders (guest ones only once the email is verified) or the operator org's orders; active products only.
    let res = sqlx::query(&format!(
        "INSERT INTO cart_items (cart_id, variant_id, qty)
         SELECT $4, oi.variant_id, LEAST(oi.qty, 99) FROM order_items oi JOIN orders o ON o.id = oi.order_id
         JOIN variants v ON v.id = oi.variant_id JOIN products p ON p.id = v.product_id AND p.status = 'active'
         WHERE o.id = $5 AND ({} OR (o.org_id IS NOT NULL AND o.org_id = $6))
         ON CONFLICT (cart_id, variant_id) DO UPDATE SET qty = LEAST(cart_items.qty + EXCLUDED.qty, 99)",
        crate::routes::account::owns_order(1, 2, 3)
    ))
    .bind(cust.id)
    .bind(&cust.email)
    .bind(verified)
    .bind(id)
    .bind(order_id)
    .bind(crate::auth::approved_org(&st.db, Some(cust)).await?)
    .execute(&st.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    respond(&st, jar, id, &money::normalize(q.currency.as_deref()), c.as_ref()).await
}
