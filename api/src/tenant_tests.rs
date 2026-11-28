//! Cross-tenant access tests (SECURITY.md S9), run against a real Postgres through the full router.
//!
//! `DATABASE_URL` must point at a database whose name ends in `_test` (e.g.
//! `postgres://southstar:southstar@localhost:5432/southstar_test`); otherwise every test is skipped so
//! `cargo test` never writes into a dev/prod database. Migrations run on first use; fixtures use random
//! suffixes, so the tests are re-runnable and can run in parallel.

use std::sync::Arc;

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::{
    auth::{hash_token, random_token},
    config::Config,
    email::Mailer,
    state::{AppState, Limits},
};

fn test_db_url() -> Option<String> {
    let url = std::env::var("DATABASE_URL").ok()?;
    let name = url.rsplit('/').next()?.split('?').next()?;
    if name.ends_with("_test") {
        Some(url)
    } else {
        eprintln!("skipping DB test: DATABASE_URL database `{name}` doesn't end in _test");
        None
    }
}

struct Ctx {
    db: PgPool,
    app: Router,
}

async fn ctx() -> Option<Ctx> {
    let url = test_db_url()?;
    let db = PgPool::connect(&url).await.expect("connect test db");
    // Parallel tests race on the first migration run; sqlx takes an advisory lock, so just run it.
    sqlx::migrate!("./migrations").run(&db).await.expect("migrate test db");
    let cfg = Config {
        database_url: url,
        bind: "127.0.0.1:0".into(),
        site_url: "http://localhost:5173".into(),
        stripe_secret: None,
        stripe_webhook_secret: None,
        s3: None,
        media_base_url: None,
        ses: None,
        mail_from: "test@southstar.test".into(),
        contact_inbox: "test@southstar.test".into(),
        fx_api_url: "http://127.0.0.1:9/".into(),
        seed: false,
        upload_dir: std::env::temp_dir().to_string_lossy().into_owned(),
        secure_cookies: false,
        totp_enforce: false,
        sns_topic_arns: vec![],
    };
    let http = reqwest::Client::new();
    let state = AppState {
        mailer: Arc::new(Mailer::new(None, cfg.mail_from.clone(), http.clone())),
        limits: Arc::new(Limits::default()),
        cache: AppState::new_cache(),
        db: db.clone(),
        http,
        cfg: Arc::new(cfg),
    };
    Some(Ctx { db, app: crate::routes::app(state) })
}

fn tag() -> String {
    Uuid::new_v4().simple().to_string()[..10].to_string()
}

impl Ctx {
    async fn call(&self, method: Method, path: &str, cookie: Option<String>, body: Option<Value>) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        let req = match body {
            Some(b) => req.header(header::CONTENT_TYPE, "application/json").body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn get(&self, path: &str, cookie: &str) -> (StatusCode, Value) {
        self.call(Method::GET, path, Some(cookie.to_string()), None).await
    }

    /// Verified customer with a session → (id, email, cookie).
    async fn customer(&self, org: Option<Uuid>) -> (Uuid, String, String) {
        let email = format!("cust-{}@tenant.test", tag());
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO customers (email, password_hash, email_verified_at, org_id) VALUES ($1, 'x', now(), $2) RETURNING id",
        )
        .bind(&email)
        .bind(org)
        .fetch_one(&self.db)
        .await
        .unwrap();
        let token = random_token();
        sqlx::query("INSERT INTO customer_sessions (token_hash, customer_id, expires_at) VALUES ($1,$2, now() + interval '1 hour')")
            .bind(hash_token(&token))
            .bind(id)
            .execute(&self.db)
            .await
            .unwrap();
        (id, email, format!("ss_sid={token}"))
    }

    async fn order(&self, customer: Uuid, email: &str, org: Option<Uuid>, affiliate: Option<Uuid>) -> (Uuid, i64) {
        let (id, number): (Uuid, i64) = sqlx::query_as(
            "INSERT INTO orders (customer_id, email, status, currency, subtotal, total, total_aud, channel, org_id, affiliate_id)
             VALUES ($1,$2,'paid','AUD',5000,5000,5000,'direct',$3,$4) RETURNING id, number",
        )
        .bind(customer)
        .bind(email)
        .bind(org)
        .bind(affiliate)
        .fetch_one(&self.db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO order_items (order_id, sku, title, qty, unit, line) VALUES ($1, 'T-1', 'Tee', 1, 5000, 5000)")
            .bind(id)
            .execute(&self.db)
            .await
            .unwrap();
        (id, number)
    }

    async fn admin(&self, role: &str) -> String {
        let (id,): (Uuid,) = sqlx::query_as("INSERT INTO admins (email, password_hash, role) VALUES ($1, 'x', $2) RETURNING id")
            .bind(format!("{role}-{}@tenant.test", tag()))
            .bind(role)
            .fetch_one(&self.db)
            .await
            .unwrap();
        let token = random_token();
        sqlx::query("INSERT INTO admin_sessions (token_hash, admin_id, expires_at, mfa_ok) VALUES ($1,$2, now() + interval '1 hour', true)")
            .bind(hash_token(&token))
            .bind(id)
            .execute(&self.db)
            .await
            .unwrap();
        format!("ss_admin={token}")
    }

    async fn org(&self) -> Uuid {
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO orgs (name, contact_email, status) VALUES ($1, $2, 'approved') RETURNING id",
        )
        .bind(format!("Org {}", tag()))
        .bind(format!("org-{}@tenant.test", tag()))
        .fetch_one(&self.db)
        .await
        .unwrap();
        id
    }
}

fn numbers(v: &Value) -> Vec<i64> {
    v["items"].as_array().map(|a| a.iter().filter_map(|o| o["number"].as_i64()).collect()).unwrap_or_default()
}

#[tokio::test]
async fn customer_cannot_read_another_customers_orders_or_returns() {
    let Some(t) = ctx().await else { return };
    let (a, a_email, a_cookie) = t.customer(None).await;
    let (b, b_email, b_cookie) = t.customer(None).await;
    let (_, a_num) = t.order(a, &a_email, None, None).await;
    let (b_order, b_num) = t.order(b, &b_email, None, None).await;
    sqlx::query("INSERT INTO returns (order_id, reason) VALUES ($1, 'tenant-test')").bind(b_order).execute(&t.db).await.unwrap();

    let (s, body) = t.get("/api/account/orders", &a_cookie).await;
    assert_eq!(s, StatusCode::OK);
    let seen = numbers(&body);
    assert!(seen.contains(&a_num), "A sees own order");
    assert!(!seen.contains(&b_num), "A must not see B's order");

    let (s, body) = t.get("/api/account/returns", &a_cookie).await;
    assert_eq!(s, StatusCode::OK);
    assert!(!body.to_string().contains(&b_order.to_string()), "A must not see B's returns");

    // Requesting a return on B's order is refused and creates nothing.
    let (s, _) = t
        .call(Method::POST, "/api/account/returns", Some(a_cookie.clone()), Some(serde_json::json!({"order_id": b_order, "reason": "x", "items": []})))
        .await;
    assert!(s.is_client_error(), "return on someone else's order → 4xx, got {s}");
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM refund_requests WHERE order_id = $1").bind(b_order).fetch_one(&t.db).await.unwrap();
    assert_eq!(n, 0);

    // B still sees their own.
    let (_, body) = t.get("/api/account/orders", &b_cookie).await;
    assert!(numbers(&body).contains(&b_num));
}

#[tokio::test]
async fn operator_cannot_see_other_orgs_orders_or_prices() {
    let Some(t) = ctx().await else { return };
    let (org_a, org_b) = (t.org().await, t.org().await);
    let (a, a_email, a_cookie) = t.customer(Some(org_a)).await;
    let (b, b_email, _) = t.customer(Some(org_b)).await;
    for (org, c) in [(org_a, a), (org_b, b)] {
        sqlx::query("INSERT INTO org_members (org_id, customer_id, role) VALUES ($1,$2,'org_admin')").bind(org).bind(c).execute(&t.db).await.unwrap();
    }
    let (_, a_num) = t.order(a, &a_email, Some(org_a), None).await;
    let (_, b_num) = t.order(b, &b_email, Some(org_b), None).await;
    // One active product; org B has a distinctive contract price on it.
    let slug = format!("tenant-{}", tag());
    let (pid,): (Uuid,) = sqlx::query_as("INSERT INTO products (slug, title, status) VALUES ($1, 'Tenant Tee', 'active') RETURNING id")
        .bind(&slug)
        .fetch_one(&t.db)
        .await
        .unwrap();
    let (vid,): (Uuid,) = sqlx::query_as("INSERT INTO variants (product_id, sku, price, stock) VALUES ($1, $2, 8000, 10) RETURNING id")
        .bind(pid)
        .bind(format!("TT-{}", tag()))
        .fetch_one(&t.db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO org_prices (org_id, variant_id, price, moq) VALUES ($1,$2, 1234, 7)").bind(org_b).bind(vid).execute(&t.db).await.unwrap();

    let (s, body) = t.get("/api/operator/orders", &a_cookie).await;
    assert_eq!(s, StatusCode::OK);
    let seen = numbers(&body);
    assert!(seen.contains(&a_num));
    assert!(!seen.contains(&b_num), "org A must not see org B's orders");

    let (s, body) = t.get("/api/operator/catalog", &a_cookie).await;
    assert_eq!(s, StatusCode::OK);
    let variant = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["variants"].as_array().cloned().unwrap_or_default())
        .find(|v| v["id"] == vid.to_string())
        .expect("variant listed");
    assert_ne!(variant["price"]["amount"], 1234, "org A must not get org B's contract price");
    assert_ne!(variant["moq"], 7, "org A must not get org B's MOQ");
}

#[tokio::test]
async fn affiliate_only_sees_own_stats() {
    let Some(t) = ctx().await else { return };
    let (a, a_email, a_cookie) = t.customer(None).await;
    let (b, b_email, _) = t.customer(None).await;
    let (buyer, buyer_email, _) = t.customer(None).await;
    let mut ids = vec![];
    for (c, email) in [(a, &a_email), (b, &b_email)] {
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO affiliates (customer_id, name, email, code, status) VALUES ($1, 'Aff', $2, $3, 'approved') RETURNING id",
        )
        .bind(c)
        .bind(email)
        .bind(format!("AFF{}", tag().to_ascii_uppercase()))
        .fetch_one(&t.db)
        .await
        .unwrap();
        ids.push(id);
    }
    let (b_order, b_num) = t.order(buyer, &buyer_email, None, Some(ids[1])).await;
    sqlx::query("INSERT INTO affiliate_commissions (affiliate_id, order_id, amount, payable_at) VALUES ($1,$2, 777, now())")
        .bind(ids[1])
        .bind(b_order)
        .execute(&t.db)
        .await
        .unwrap();
    let (b_code,): (String,) = sqlx::query_as("SELECT code FROM affiliates WHERE id = $1").bind(ids[1]).fetch_one(&t.db).await.unwrap();

    let (s, body) = t.get("/api/affiliate/me", &a_cookie).await;
    assert_eq!(s, StatusCode::OK);
    let text = body.to_string();
    assert!(!text.contains(&b_code), "affiliate A must not see B's code");
    assert!(!text.contains(&format!("\"{b_num}\"")) && !text.contains(&format!(":{b_num},")), "A must not see B's orders");
    assert!(!text.contains("777"), "A must not see B's commission");
}

#[tokio::test]
async fn editor_cannot_reach_finance() {
    let Some(t) = ctx().await else { return };
    let editor = t.admin("editor").await;
    for path in ["/api/admin/finance/pnl", "/api/admin/finance/reconciliation", "/api/admin/expenses", "/api/admin/finance/disputes", "/api/admin/customers"] {
        let (s, _) = t.get(path, &editor).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "editor → {path}");
    }
    let (s, _) = t.call(Method::POST, "/api/admin/expenses", Some(editor.clone()), Some(serde_json::json!({}))).await;
    assert!(s == StatusCode::FORBIDDEN || s == StatusCode::UNPROCESSABLE_ENTITY, "editor POST expenses → {s}");
    // Sanity: editor does reach their own area.
    let (s, _) = t.get("/api/admin/products", &editor).await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn fulfilment_cannot_reach_settings_or_owner_areas() {
    let Some(t) = ctx().await else { return };
    let ful = t.admin("fulfilment").await;
    for path in ["/api/admin/settings", "/api/admin/audit", "/api/admin/affiliates", "/api/admin/affiliates/flags", "/api/admin/webhooks", "/api/admin/finance/pnl"] {
        let (s, _) = t.get(path, &ful).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "fulfilment → {path}");
    }
    let (s, _) = t.call(Method::PUT, "/api/admin/settings", Some(ful.clone()), Some(serde_json::json!({}))).await;
    assert!(s == StatusCode::FORBIDDEN || s == StatusCode::UNPROCESSABLE_ENTITY, "fulfilment PUT settings → {s}");
    let (s, _) = t.get("/api/admin/orders", &ful).await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn unauthenticated_admin_is_hidden() {
    let Some(t) = ctx().await else { return };
    let (s, _) = t.call(Method::GET, "/api/admin/orders", None, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (_, _, customer) = t.customer(None).await;
    let (s, _) = t.get("/api/admin/orders", &customer).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "a customer session is not an admin session");
}
