//! Customer accounts: password or magic link, orders, addresses, returns.

use axum::{
    extract::{Path, Query, State},
    response::Redirect,
    routing::{delete, get, post},
    Json, Router,
};
use axum_extra::extract::CookieJar;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    audit,
    auth::{self, ClientInfo, Customer, CUSTOMER_COOKIE},
    email::{self, Email},
    error::{AppError, AppResult},
    money,
    routes::subscribe::valid_email,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/account/register", post(register))
        .route("/account/login", post(login))
        .route("/account/logout", post(logout))
        .route("/account/magic-link", post(magic_request))
        .route("/account/magic", get(magic_verify))
        .route("/account/me", get(me))
        .route("/account/orders", get(orders))
        .route("/account/addresses", get(addresses).post(add_address))
        .route("/account/addresses/{id}", delete(delete_address))
        .route("/account/returns", get(list_returns).post(request_return))
}

/// Email-matched records (guest orders, affiliate by email) only count once the email is proven.
pub async fn verified(st: &AppState, c: &Customer) -> AppResult<bool> {
    let (v,): (bool,) = sqlx::query_as("SELECT email_verified_at IS NOT NULL FROM customers WHERE id = $1")
        .bind(c.id)
        .fetch_one(&st.db)
        .await?;
    Ok(v)
}

/// New session on every login (rotation): the previous cookie's session is revoked.
async fn start_session(st: &AppState, jar: CookieJar, customer_id: Uuid) -> AppResult<CookieJar> {
    if let Some(old) = jar.get(CUSTOMER_COOKIE) {
        sqlx::query("DELETE FROM customer_sessions WHERE token_hash = $1").bind(auth::hash_token(old.value())).execute(&st.db).await?;
    }
    let token = auth::random_token();
    sqlx::query("INSERT INTO customer_sessions (token_hash, customer_id, expires_at) VALUES ($1,$2, now() + interval '60 days')")
        .bind(auth::hash_token(&token))
        .bind(customer_id)
        .execute(&st.db)
        .await?;
    Ok(jar.add(auth::cookie(st, CUSTOMER_COOKIE, token, 60)))
}

#[derive(Deserialize)]
struct RegisterBody {
    email: String,
    password: String,
    name: Option<String>,
}

async fn register(
    State(st): State<AppState>,
    client: ClientInfo,
    jar: CookieJar,
    Json(b): Json<RegisterBody>,
) -> AppResult<(CookieJar, Json<Value>)> {
    st.limits.forms.ip(client.ip)?;
    let email = b.email.trim().to_ascii_lowercase();
    if !valid_email(&email) {
        return Err(AppError::bad("invalid_email", "Enter a valid email"));
    }
    if b.password.len() < 10 {
        return Err(AppError::bad("weak_password", "Use at least 10 characters"));
    }
    let hash = auth::hash_password(&b.password)?;
    // Existing (incl. passwordless) accounts must sign in by email link — no claiming by password.
    let row: Option<(Uuid,)> = sqlx::query_as(
        "INSERT INTO customers (email, password_hash, name) VALUES ($1,$2,$3) ON CONFLICT (email) DO NOTHING RETURNING id",
    )
    .bind(&email)
    .bind(&hash)
    .bind(b.name.as_deref().map(str::trim))
    .fetch_optional(&st.db)
    .await?;
    let (id,) = row.ok_or_else(|| AppError::unprocessable("email_taken", "An account with that email exists — sign in, or use an email link"))?;
    let jar = start_session(&st, jar, id).await?;
    Ok((jar, Json(json!({ "ok": true }))))
}

#[derive(Deserialize)]
struct LoginBody {
    email: String,
    password: String,
}

async fn login(
    State(st): State<AppState>,
    client: ClientInfo,
    jar: CookieJar,
    Json(b): Json<LoginBody>,
) -> AppResult<(CookieJar, Json<Value>)> {
    st.limits.login_ip.ip(client.ip)?;
    if !st.limits.login_account.check(&format!("c:{}", auth::normalize_email(&b.email))) {
        return Err(AppError::TooMany);
    }
    let row: Option<(Uuid, Option<String>)> =
        sqlx::query_as("SELECT id, password_hash FROM customers WHERE email = lower($1)")
            .bind(b.email.trim())
            .fetch_optional(&st.db)
            .await?;
    // Same error + same work whether the account exists or not.
    let ok = match row.as_ref().and_then(|r| r.1.as_deref()) {
        Some(h) => auth::verify_password(&b.password, h),
        None => {
            auth::dummy_verify(&b.password);
            false
        }
    };
    auth::login_event(&st.db, "customer", row.as_ref().map(|r| r.0), b.email.trim(), &client, ok).await;
    if !ok {
        return Err(AppError::unprocessable("invalid_credentials", "Email or password is incorrect"));
    }
    let jar = start_session(&st, jar, row.map(|r| r.0).unwrap_or_default()).await?;
    Ok((jar, Json(json!({ "ok": true }))))
}

async fn logout(State(st): State<AppState>, jar: CookieJar) -> AppResult<(CookieJar, Json<Value>)> {
    if let Some(c) = jar.get(CUSTOMER_COOKIE) {
        sqlx::query("DELETE FROM customer_sessions WHERE token_hash = $1").bind(auth::hash_token(c.value())).execute(&st.db).await?;
    }
    Ok((jar.remove(auth::removal(CUSTOMER_COOKIE)), Json(json!({ "ok": true }))))
}

#[derive(Deserialize)]
struct MagicBody {
    email: String,
    next: Option<String>,
}

async fn magic_request(State(st): State<AppState>, client: ClientInfo, Json(b): Json<MagicBody>) -> AppResult<Json<Value>> {
    st.limits.login_ip.ip(client.ip)?;
    let email = b.email.trim().to_ascii_lowercase();
    if !st.limits.login_account.check(&format!("m:{}", auth::normalize_email(&email))) {
        return Err(AppError::TooMany);
    }
    if !valid_email(&email) {
        return Err(AppError::bad("invalid_email", "Enter a valid email"));
    }
    let token = auth::random_token();
    sqlx::query("INSERT INTO magic_links (token_hash, email, expires_at) VALUES ($1,$2, now() + interval '15 minutes')")
        .bind(auth::hash_token(&token))
        .bind(&email)
        .execute(&st.db)
        .await?;
    let next = b.next.filter(|n| n.starts_with('/') && !n.starts_with("//")).unwrap_or_else(|| "/account".into());
    let link = format!("{}/api/account/magic?token={token}&next={}", st.cfg.site_url, urlencode(&next));
    let inner = format!(
        "<h1 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;font-size:24px\">Sign In</h1>
         <p>Tap below to sign in. The link works once and expires in 15 minutes.</p>
         <p><a href=\"{link}\" style=\"display:inline-block;background:#0a0a0a;color:#fff;padding:14px 22px;text-decoration:none;font-family:'Inter Tight',Arial;text-transform:uppercase;letter-spacing:.08em;font-size:13px\">Sign In To Southstar</a></p>"
    );
    let html = email::layout("Sign in", &inner, "");
    if let Err(e) = st
        .mailer
        .send(Email { to: &email, subject: "Your Southstar sign-in link", html: &html, text: &format!("Sign in: {link}"), unsubscribe: None })
        .await
    {
        tracing::warn!(error = %e, "magic link email failed");
    }
    Ok(Json(json!({ "ok": true })))
}

fn urlencode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

#[derive(Deserialize)]
struct MagicQ {
    token: String,
    next: Option<String>,
}

async fn magic_verify(State(st): State<AppState>, client: ClientInfo, jar: CookieJar, Query(q): Query<MagicQ>) -> AppResult<(CookieJar, Redirect)> {
    let row: Option<(String,)> = sqlx::query_as(
        "UPDATE magic_links SET used_at = now() WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now() RETURNING email",
    )
    .bind(auth::hash_token(&q.token))
    .fetch_optional(&st.db)
    .await?;
    let Some((email,)) = row else { return Ok((jar, Redirect::to("/account/login?error=expired"))) };
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO customers (email, email_verified_at) VALUES ($1, now())
         ON CONFLICT (email) DO UPDATE SET email_verified_at = COALESCE(customers.email_verified_at, now()) RETURNING id",
    )
    .bind(&email)
    .fetch_one(&st.db)
    .await?;
    auth::login_event(&st.db, "customer", Some(id), &email, &client, true).await;
    let jar = start_session(&st, jar, id).await?;
    let next = q.next.filter(|n| n.starts_with('/') && !n.starts_with("//")).unwrap_or_else(|| "/account".into());
    Ok((jar, Redirect::to(&next)))
}

async fn me(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let org: Option<(Uuid, String, String, String, Option<i32>)> = sqlx::query_as(
        "SELECT o.id, o.name, o.status, m.role, o.invoice_terms FROM org_members m JOIN orgs o ON o.id = m.org_id WHERE m.customer_id = $1 LIMIT 1",
    )
    .bind(c.id)
    .fetch_optional(&st.db)
    .await?;
    let aff: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, code, status FROM affiliates WHERE customer_id = $1 OR (lower(email) = lower($2) AND $3) LIMIT 1",
    )
    .bind(c.id)
    .bind(&c.email)
    .bind(verified(&st, &c).await?)
    .fetch_optional(&st.db)
    .await?;
    let sub: Option<(String,)> = sqlx::query_as("SELECT status FROM subscribers WHERE email = lower($1)")
        .bind(&c.email)
        .fetch_optional(&st.db)
        .await?;
    Ok(Json(json!({
        "id": c.id, "email": c.email, "name": c.name,
        "org": org.map(|o| json!({"id": o.0, "name": o.1, "status": o.2, "role": o.3, "invoice_terms": o.4})),
        "affiliate": aff.map(|a| json!({"id": a.0, "code": a.1, "status": a.2})),
        "newsletter": sub.map(|s| s.0),
    })))
}

#[derive(Serialize, FromRow)]
pub struct OrderRow {
    pub id: Uuid,
    pub number: i64,
    pub status: String,
    pub currency: String,
    pub subtotal: i64,
    pub discount: i64,
    pub shipping: i64,
    pub tax: i64,
    pub total: i64,
    pub carrier: Option<String>,
    pub tracking: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Orders + items with formatted money, for account/operator views.
pub async fn orders_json(st: &AppState, rows: Vec<OrderRow>) -> AppResult<Vec<Value>> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let items: Vec<(Uuid, Option<Uuid>, String, String, Value, i32, i64, i64)> = sqlx::query_as(
        "SELECT order_id, variant_id, sku, title, options, qty, unit, line FROM order_items WHERE order_id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(&st.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|o| {
            let its: Vec<Value> = items
                .iter()
                .filter(|i| i.0 == o.id)
                .map(|i| json!({
                    "variant_id": i.1, "sku": i.2, "title": i.3, "options": i.4, "qty": i.5,
                    "unit": money::Money::new(i.6, &o.currency), "line": money::Money::new(i.7, &o.currency)
                }))
                .collect();
            json!({
                "id": o.id, "number": o.number, "status": o.status, "created_at": o.created_at, "placed_at": o.created_at,
                "subtotal": money::Money::new(o.subtotal, &o.currency),
                "discount": money::Money::new(o.discount, &o.currency),
                "shipping": money::Money::new(o.shipping, &o.currency),
                "tax": money::Money::new(o.tax, &o.currency),
                "total": money::Money::new(o.total, &o.currency),
                "carrier": o.carrier, "tracking": o.tracking, "items": its
            })
        })
        .collect())
}

pub const ORDER_COLS: &str = "id, number, status, currency, subtotal, discount, shipping, tax, total, carrier, tracking, created_at";

async fn orders(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let rows: Vec<OrderRow> = sqlx::query_as(&format!(
        "SELECT {ORDER_COLS} FROM orders WHERE customer_id = $1 OR (lower(email) = lower($2) AND $3) ORDER BY created_at DESC LIMIT 100"
    ))
    .bind(c.id)
    .bind(&c.email)
    .bind(verified(&st, &c).await?)
    .fetch_all(&st.db)
    .await?;
    // Account list shows an item count; full lines under `lines`.
    let items: Vec<Value> = orders_json(&st, rows)
        .await?
        .into_iter()
        .map(|mut o| {
            let lines = o["items"].take();
            o["items"] = json!(lines.as_array().map(|l| l.iter().map(|i| i["qty"].as_i64().unwrap_or(0)).sum::<i64>()).unwrap_or(0));
            o["lines"] = lines;
            o
        })
        .collect();
    Ok(Json(json!({ "items": items })))
}

#[derive(Serialize, Deserialize, FromRow)]
struct Address {
    #[serde(default)]
    id: Option<Uuid>,
    name: String,
    line1: String,
    line2: Option<String>,
    city: String,
    state: String,
    postcode: String,
    #[serde(default = "au")]
    country: String,
    phone: Option<String>,
    #[serde(default)]
    is_default: bool,
}

fn au() -> String {
    "AU".into()
}

async fn addresses(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let rows: Vec<Address> = sqlx::query_as(
        "SELECT id, name, line1, line2, city, state, postcode, country, phone, is_default FROM addresses WHERE customer_id = $1 ORDER BY is_default DESC, name",
    )
    .bind(c.id)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows })))
}

async fn add_address(State(st): State<AppState>, c: Customer, Json(a): Json<Address>) -> AppResult<Json<Value>> {
    if a.country != "AU" {
        return Err(AppError::unprocessable("au_only", "We currently ship within Australia only"));
    }
    let mut tx = st.db.begin().await?;
    if a.is_default {
        sqlx::query("UPDATE addresses SET is_default = false WHERE customer_id = $1").bind(c.id).execute(&mut *tx).await?;
    }
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO addresses (customer_id, name, line1, line2, city, state, postcode, country, phone, is_default)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) RETURNING id",
    )
    .bind(c.id)
    .bind(&a.name)
    .bind(&a.line1)
    .bind(&a.line2)
    .bind(&a.city)
    .bind(&a.state)
    .bind(&a.postcode)
    .bind(&a.country)
    .bind(&a.phone)
    .bind(a.is_default)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id })))
}

async fn delete_address(State(st): State<AppState>, c: Customer, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    sqlx::query("DELETE FROM addresses WHERE id = $1 AND customer_id = $2").bind(id).bind(c.id).execute(&st.db).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ReturnBody {
    order_id: Uuid,
    items: Value,
    reason: Option<String>,
}

async fn request_return(State(st): State<AppState>, c: Customer, Json(b): Json<ReturnBody>) -> AppResult<Json<Value>> {
    let days: i64 = crate::settings::get(&st.db, "store").await?.and_then(|v| v["returns_days"].as_i64()).unwrap_or(30);
    let ok: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM orders WHERE id = $1 AND (customer_id = $2 OR (lower(email) = lower($3) AND $5))
         AND status IN ('paid','shipped','delivered') AND created_at > now() - make_interval(days => $4::int)",
    )
    .bind(b.order_id)
    .bind(c.id)
    .bind(&c.email)
    .bind(days as i32)
    .bind(verified(&st, &c).await?)
    .fetch_optional(&st.db)
    .await?;
    if ok.is_none() {
        return Err(AppError::unprocessable("return_ineligible", format!("Returns are accepted within {days} days of purchase")));
    }
    let mut tx = st.db.begin().await?;
    let (id,): (Uuid,) = sqlx::query_as("INSERT INTO returns (order_id, items, reason) VALUES ($1,$2,$3) RETURNING id")
        .bind(b.order_id)
        .bind(&b.items)
        .bind(b.reason.as_deref().map(|r| r.chars().take(1000).collect::<String>()))
        .fetch_one(&mut *tx)
        .await?;
    audit::record(&mut tx, &c.ctx(), "return.request", "return", Some(id.to_string()), None,
        Some(json!({"order_id": b.order_id, "items": b.items}))).await?;
    // Amount = Σ unit × qty for the listed order items (else the whole order).
    let mut amount = 0i64;
    for it in b.items.as_array().cloned().unwrap_or_default() {
        let (Some(oi), Some(qty)) = (it["order_item_id"].as_str().and_then(|s| s.parse::<Uuid>().ok()), it["qty"].as_i64()) else { continue };
        let unit: Option<(i64, i32)> = sqlx::query_as("SELECT unit, qty FROM order_items WHERE id = $1 AND order_id = $2")
            .bind(oi)
            .bind(b.order_id)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some((u, max)) = unit {
            amount += u * qty.clamp(0, max as i64);
        }
    }
    tx.commit().await?;
    let req = crate::refunds::request(&st, b.order_id, (amount > 0).then_some(amount), b.reason.as_deref(), true, Some(id), &c.ctx()).await?;
    Ok(Json(json!({ "id": id, "refund_id": req.id, "status": "requested" })))
}

async fn list_returns(State(st): State<AppState>, c: Customer) -> AppResult<Json<Value>> {
    let rows: Vec<(Uuid, i64, String, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT r.id, o.number, r.status, r.reason, r.created_at FROM returns r JOIN orders o ON o.id = r.order_id
         WHERE o.customer_id = $1 OR (lower(o.email) = lower($2) AND $3) ORDER BY r.created_at DESC",
    )
    .bind(c.id)
    .bind(&c.email)
    .bind(verified(&st, &c).await?)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| json!({"id": r.0, "order_number": r.1, "status": r.2, "reason": r.3, "created_at": r.4})).collect::<Vec<_>>() })))
}
