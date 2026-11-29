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
    /// For tests that drive module functions directly (payments_tests).
    state: AppState,
}

/// Saved payment methods, order lists, reorder (PLAN 51–55).
#[path = "payments_tests.rs"]
mod payments;

/// Journal archive + archived posts (PLAN 61).
#[path = "journal_tests.rs"]
mod journal;

/// Shop All category strip (PLAN 62).
#[path = "shop_categories_tests.rs"]
mod shop_categories;

/// Store pause + footer socials (PLAN 66).
#[path = "store_tests.rs"]
mod store;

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
        secret: "test-secret-test-secret-test-secret".into(),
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
    Some(Ctx { db, app: crate::routes::app(state.clone()), state })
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

    async fn admin_id(&self, cookie: &str) -> Uuid {
        let (id,): (Uuid,) = sqlx::query_as("SELECT admin_id FROM admin_sessions WHERE token_hash = $1")
            .bind(hash_token(cookie.trim_start_matches("ss_admin=")))
            .fetch_one(&self.db)
            .await
            .unwrap();
        id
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
async fn admin_cannot_reach_superadmin_areas() {
    let Some(t) = ctx().await else { return };
    let admin = t.admin("admin").await;
    for path in [
        "/api/admin/finance/pnl", "/api/admin/finance/reconciliation", "/api/admin/expenses", "/api/admin/finance/disputes",
        "/api/admin/settings", "/api/admin/audit", "/api/admin/webhooks", "/api/admin/logins", "/api/admin/admins",
        "/api/admin/data/timeseries?metrics=orders",
    ] {
        let (s, _) = t.get(path, &admin).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "admin → {path}");
    }
    for (m, path) in [(Method::POST, "/api/admin/expenses"), (Method::PUT, "/api/admin/settings"), (Method::POST, "/api/admin/admins")] {
        let (s, _) = t.call(m, path, Some(admin.clone()), Some(serde_json::json!({}))).await;
        assert!(s == StatusCode::FORBIDDEN || s == StatusCode::UNPROCESSABLE_ENTITY, "admin {path} → {s}");
    }
    // Admin's own areas (PLAN 19a).
    for path in ["/api/admin/products", "/api/admin/orders", "/api/admin/customers", "/api/admin/affiliates", "/api/admin/orgs",
                 "/api/admin/size-charts", "/api/admin/todo"] {
        let (s, _) = t.get(path, &admin).await;
        assert_eq!(s, StatusCode::OK, "admin → {path}");
    }
    let sup = t.admin("superadmin").await;
    for path in ["/api/admin/finance/pnl", "/api/admin/audit", "/api/admin/admins", "/api/admin/todo",
                 "/api/admin/data/timeseries?metrics=orders,net_profit&compare=prev",
                 "/api/admin/data/timeseries?metrics=orders,revenue_gross&split=product&compare=yoy"] {
        let (s, b) = t.get(path, &sup).await;
        assert_eq!(s, StatusCode::OK, "superadmin → {path}: {b}");
    }
    let (s, _) = t.get("/api/admin/data/timeseries?metrics=net_profit&split=channel", &sup).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "ledger metrics can't split");
    let (s, _) = t.get("/api/admin/data/timeseries?metrics=orders&grain=hour&from=2025-01-01&to=2025-03-01", &sup).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "range cap per grain");
    let (s, _) = t.get("/api/admin/data/timeseries?metrics=orders;drop", &sup).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "metric whitelist");
}

#[tokio::test]
async fn data_timeseries_gap_fills_in_sydney_time() {
    let Some(t) = ctx().await else { return };
    let sup = t.admin("superadmin").await;
    let (c, email, _) = t.customer(None).await;
    // 2020-03-10 23:30 UTC = 2020-03-11 10:30 AEDT: must land in the 11th's bucket.
    let (id, _) = t.order(c, &email, None, None).await;
    sqlx::query("UPDATE orders SET created_at = '2020-03-10T23:30:00Z', channel = 'instagram' WHERE id = $1").bind(id).execute(&t.db).await.unwrap();
    let (s, b) = t.get("/api/admin/data/timeseries?metrics=orders,revenue_gross&from=2020-03-09&to=2020-03-12&grain=day", &sup).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let pts = b["series"][0]["points"].as_array().unwrap();
    assert_eq!(pts.len(), 4, "gap-filled days");
    assert_eq!(pts[2]["t"], "2020-03-11T00:00:00");
    assert!(pts[2]["v"].as_i64().unwrap() >= 1);
    assert_eq!(pts[1]["v"], 0, "nothing on the 10th in Sydney time");
    let (s, b) = t.get("/api/admin/data/timeseries?metrics=orders&from=2020-03-11&to=2020-03-11&split=channel&compare=prev", &sup).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert!(b["series"].as_array().unwrap().iter().any(|s| s["split"] == "Instagram"));
    assert_eq!(b["compare"]["from"], "2020-03-10");
}

#[tokio::test]
async fn todo_is_role_filtered_and_dismissable() {
    let Some(t) = ctx().await else { return };
    let admin = t.admin("admin").await;
    let sup = t.admin("superadmin").await;
    // A pending operator application → normal item for both roles.
    let (org,): (Uuid,) = sqlx::query_as("INSERT INTO orgs (name, contact_email, status) VALUES ($1, $2, 'pending') RETURNING id")
        .bind(format!("Todo Org {}", tag()))
        .bind(format!("todo-{}@tenant.test", tag()))
        .fetch_one(&t.db)
        .await
        .unwrap();
    let fp = format!("operator_pending:{org}:normal");
    // Bust the 30 s cache (another test may have filled it) with a harmless restore.
    t.call(Method::DELETE, &format!("/api/admin/todo/{fp}/dismiss"), Some(admin.clone()), None).await;
    let (s, body) = t.get("/api/admin/todo", &admin).await;
    assert_eq!(s, StatusCode::OK);
    let items = body["items"].as_array().unwrap();
    assert!(items.iter().any(|i| i["fingerprint"] == fp.as_str() && i["cleared"].is_null()), "{body}");
    assert!(items.iter().all(|i| !["dispute_due", "webhook_failed", "payout_unreconciled", "commissions_payable", "acp_released"]
        .contains(&i["source"].as_str().unwrap())), "superadmin-only sources must not reach admin");
    // Admin can't touch a superadmin-only source; junk fingerprints are refused.
    let (s, _) = t.call(Method::POST, "/api/admin/todo/dispute_due:dp_x:critical/dismiss", Some(admin.clone()), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = t.call(Method::POST, "/api/admin/todo/nope:x:low/dismiss", Some(admin.clone()), None).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    // Dismiss → cleared for everyone (cache invalidated) and audited; restore → back.
    let (s, _) = t.call(Method::POST, &format!("/api/admin/todo/{fp}/dismiss"), Some(admin.clone()), None).await;
    assert_eq!(s, StatusCode::OK);
    let (_, body) = t.get("/api/admin/todo", &sup).await;
    let it = body["items"].as_array().unwrap().iter().find(|i| i["fingerprint"] == fp.as_str()).cloned().unwrap();
    assert_eq!(it["cleared"]["action"], "dismiss");
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit_log WHERE action = 'todo.dismiss' AND entity_id = $1").bind(&fp).fetch_one(&t.db).await.unwrap();
    assert_eq!(n, 1);
    let (s, _) = t.call(Method::POST, &format!("/api/admin/todo/{fp}/snooze"), Some(admin.clone()), Some(serde_json::json!({"days": 3}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "only 1 or 7 days");
    let (s, _) = t.call(Method::DELETE, &format!("/api/admin/todo/{fp}/dismiss"), Some(admin.clone()), None).await;
    assert_eq!(s, StatusCode::OK);
    let (_, body) = t.get("/api/admin/todo", &admin).await;
    assert!(body["items"].as_array().unwrap().iter().any(|i| i["fingerprint"] == fp.as_str() && i["cleared"].is_null()));
    // Bulk: only fingerprints the caller can see now are cleared; unknown ones are skipped; one audit row.
    let ghost = format!("operator_pending:{}:normal", Uuid::new_v4());
    let (s, b) = t.call(Method::POST, "/api/admin/todo/dismiss-all", Some(admin.clone()), Some(serde_json::json!({"fingerprints": [fp, ghost]}))).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["dismissed"], 1);
    assert_eq!(b["skipped"], 1);
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM todo_dismissals WHERE fingerprint = $1").bind(&ghost).fetch_one(&t.db).await.unwrap();
    assert_eq!(n, 0, "never clears items the caller didn't see");
    let (s, b) = t.call(Method::POST, "/api/admin/todo/dismiss-all", Some(admin.clone()), Some(serde_json::json!({"fingerprints": ["dispute_due:dp_1:critical"]}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{b}");
    let (s, b) = t.call(Method::POST, "/api/admin/todo/restore-all", Some(admin.clone()), Some(serde_json::json!({"fingerprints": [fp]}))).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["restored"], 1);
    // Condition clears → the item goes by itself (after the cache turns over).
    sqlx::query("UPDATE orgs SET status = 'approved' WHERE id = $1").bind(org).execute(&t.db).await.unwrap();
    t.call(Method::DELETE, &format!("/api/admin/todo/{fp}/dismiss"), Some(admin.clone()), None).await;
    let (_, body) = t.get("/api/admin/todo", &admin).await;
    assert!(!body["items"].as_array().unwrap().iter().any(|i| i["fingerprint"] == fp.as_str()));
}

#[tokio::test]
async fn admin_users_invite_role_and_last_superadmin_guard() {
    let Some(t) = ctx().await else { return };
    let sup = t.admin("superadmin").await;
    let me = t.admin_id(&sup).await;
    let email = format!("invitee-{}@tenant.test", tag());
    let (s, body) = t.call(Method::POST, "/api/admin/admins", Some(sup.clone()), Some(serde_json::json!({"email": email, "name": "Ivy", "role": "admin"}))).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let invitee: Uuid = body["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(body["admin"]["status"], "invited");
    let (s, _) = t.call(Method::POST, "/api/admin/admins", Some(sup.clone()), Some(serde_json::json!({"email": email, "role": "admin"}))).await;
    assert_eq!(s, StatusCode::CONFLICT, "duplicate invite");
    // Invited accounts can't sign in.
    let (s, _) = t.call(Method::POST, "/api/admin/login", None, Some(serde_json::json!({"email": email, "password": "whatever-long-pw"}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    // Accept with a known token (the real one is only emailed).
    let token = random_token();
    sqlx::query("INSERT INTO admin_invites (token_hash, admin_id, expires_at) VALUES ($1,$2, now() + interval '48 hours')")
        .bind(hash_token(&token))
        .bind(invitee)
        .execute(&t.db)
        .await
        .unwrap();
    let (s, info) = t.call(Method::GET, &format!("/api/admin/invite/{token}"), None, None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(info["email"], email.as_str());
    let (s, _) = t.call(Method::POST, &format!("/api/admin/invite/{token}"), None, Some(serde_json::json!({"password": "short"}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, acc) = t.call(Method::POST, &format!("/api/admin/invite/{token}"), None, Some(serde_json::json!({"password": "a-long-enough-password"}))).await;
    assert_eq!(s, StatusCode::OK, "{acc}");
    let (s, _) = t.call(Method::POST, &format!("/api/admin/invite/{token}"), None, Some(serde_json::json!({"password": "a-long-enough-password"}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "one-time link");
    let (status,): (String,) = sqlx::query_as("SELECT status FROM admins WHERE id = $1").bind(invitee).fetch_one(&t.db).await.unwrap();
    assert_eq!(status, "active");

    // Self-demotion refused; role change kills the target's sessions; 2FA reset clears the secret.
    let (s, _) = t.call(Method::PUT, &format!("/api/admin/admins/{me}"), Some(sup.clone()), Some(serde_json::json!({"role": "admin"}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    sqlx::query("UPDATE admins SET totp_secret = 'JBSWY3DPEHPK3PXP' WHERE id = $1").bind(invitee).execute(&t.db).await.unwrap();
    let (s, _) = t.call(Method::POST, &format!("/api/admin/admins/{invitee}/reset-2fa"), Some(sup.clone()), None).await;
    assert_eq!(s, StatusCode::OK);
    let (secret,): (Option<String>,) = sqlx::query_as("SELECT totp_secret FROM admins WHERE id = $1").bind(invitee).fetch_one(&t.db).await.unwrap();
    assert!(secret.is_none());
    let (s, _) = t.call(Method::PUT, &format!("/api/admin/admins/{invitee}"), Some(sup.clone()), Some(serde_json::json!({"role": "superadmin"}))).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = t.call(Method::POST, &format!("/api/admin/admins/{invitee}/deactivate"), Some(sup.clone()), None).await;
    assert_eq!(s, StatusCode::OK);
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM admin_sessions WHERE admin_id = $1").bind(invitee).fetch_one(&t.db).await.unwrap();
    assert_eq!(n, 0, "deactivate kills sessions");
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit_log WHERE entity_type = 'admin' AND entity_id = $1 AND action IN
        ('admin.invite','admin.invite_accepted','admin.totp_reset','admin.role_change','admin.deactivate')")
        .bind(invitee.to_string())
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert_eq!(n, 5, "every step audited");

    // Guard: inside a transaction where `me` is the only active superadmin, demote/deactivate → 409.
    // The lock keeps parallel tests from adding a superadmin mid-check (they wait for the rollback).
    let mut tx = t.db.begin().await.unwrap();
    sqlx::query("LOCK TABLE admins IN SHARE ROW EXCLUSIVE MODE").execute(&mut *tx).await.unwrap();
    sqlx::query("UPDATE admins SET status = 'deactivated' WHERE role = 'superadmin' AND status = 'active' AND id <> $1")
        .bind(me)
        .execute(&mut *tx)
        .await
        .unwrap();
    let r = crate::routes::admin::users::guard_last_superadmin(&mut tx, me).await;
    assert!(matches!(r, Err(crate::error::AppError::Conflict("last_superadmin", _))));
    tx.rollback().await.unwrap();
    let mut tx = t.db.begin().await.unwrap();
    assert!(crate::routes::admin::users::guard_last_superadmin(&mut tx, me).await.is_ok(), "other superadmins exist outside the tx");
    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn affiliate_socials_are_normalised() {
    let Some(t) = ctx().await else { return };
    let admin = t.admin("admin").await;
    let (c, email, cookie) = t.customer(None).await;
    let (id,): (Uuid,) = sqlx::query_as("INSERT INTO affiliates (customer_id, name, email, code, status) VALUES ($1,'Aff',$2,$3,'approved') RETURNING id")
        .bind(c)
        .bind(&email)
        .bind(format!("SOC{}", tag().to_ascii_uppercase()))
        .fetch_one(&t.db)
        .await
        .unwrap();
    let (s, b) = t.call(Method::PUT, &format!("/api/admin/affiliates/{id}"), Some(admin.clone()),
        Some(serde_json::json!({"socials": {"instagram": "@reefjack", "x": "https://twitter.com/reefjack"}}))).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let (s, b) = t.get(&format!("/api/admin/affiliates/{id}"), &admin).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(b["socials"]["instagram"], "https://instagram.com/reefjack");
    assert_eq!(b["socials"]["x"], "https://x.com/reefjack");
    let (s, _) = t.call(Method::PUT, &format!("/api/admin/affiliates/{id}"), Some(admin.clone()),
        Some(serde_json::json!({"socials": {"instagram": "https://evil.example/reefjack"}}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "host allowlist");
    // Affiliate edits their own; must keep at least one.
    let (s, b) = t.call(Method::PUT, "/api/affiliate/socials", Some(cookie.clone()), Some(serde_json::json!({"socials": {"website": "reefjack.com.au"}}))).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["socials"]["website"], "https://reefjack.com.au");
    let (s, _) = t.call(Method::PUT, "/api/affiliate/socials", Some(cookie), Some(serde_json::json!({"socials": {}}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn sessions_step_up_force_sign_out_and_reauth() {
    let Some(t) = ctx().await else { return };
    // ── S21 step-up: an admin with TOTP needs a code verified on this session in the last 12 h.
    let sup = t.admin("superadmin").await;
    let sup_id = t.admin_id(&sup).await;
    sqlx::query("UPDATE admins SET totp_secret = 'JBSWY3DPEHPK3PXP' WHERE id = $1").bind(sup_id).execute(&t.db).await.unwrap();
    let (s, b) = t.call(Method::PUT, "/api/admin/settings", Some(sup.clone()), Some(serde_json::json!({}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert_eq!(b["error"]["code"], "step_up_required");
    sqlx::query("UPDATE admin_sessions SET mfa_at = now() - interval '13 hours' WHERE admin_id = $1").bind(sup_id).execute(&t.db).await.unwrap();
    let (s, _) = t.call(Method::PUT, "/api/admin/settings", Some(sup.clone()), Some(serde_json::json!({}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "older than 12 h");
    let (s, _) = t.call(Method::POST, "/api/admin/step-up", Some(sup.clone()), Some(serde_json::json!({"code": "000000"}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "wrong code");
    sqlx::query("UPDATE admin_sessions SET mfa_at = now() WHERE admin_id = $1").bind(sup_id).execute(&t.db).await.unwrap();
    let (s, b) = t.call(Method::PUT, "/api/admin/settings", Some(sup.clone()), Some(serde_json::json!({"admin_session_days": 120}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "session length capped: {b}");

    // ── S22 per-user sign-out: epoch bump + delete; the old cookie is dead immediately.
    let victim = t.admin("admin").await;
    let victim_id = t.admin_id(&victim).await;
    let (s, _) = t.get("/api/admin/products", &victim).await;
    assert_eq!(s, StatusCode::OK);
    let (s, b) = t.get(&format!("/api/admin/admins/{victim_id}/sessions"), &sup).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(b["items"].as_array().unwrap().len(), 1);
    let (s, _) = t.call(Method::POST, &format!("/api/admin/admins/{victim_id}/sign-out"), Some(sup.clone()), None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = t.get("/api/admin/products", &victim).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "signed out");
    // A session row left at an old epoch is refused even if it wasn't deleted.
    let again = t.admin("admin").await;
    let again_id = t.admin_id(&again).await;
    sqlx::query("UPDATE admins SET session_epoch = session_epoch + 1 WHERE id = $1").bind(again_id).execute(&t.db).await.unwrap();
    let (s, _) = t.get("/api/admin/products", &again).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "epoch mismatch");
    // Global sign-outs need the typed phrase (the real thing would sign out parallel tests).
    let (s, _) = t.call(Method::POST, "/api/admin/sessions/revoke-admins", Some(sup.clone()), Some(serde_json::json!({"confirm": "yes"}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, _) = t.call(Method::POST, "/api/admin/sessions/revoke-customers", Some(sup.clone()), Some(serde_json::json!({"confirm": "sign out"}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let admin = t.admin("admin").await;
    let (s, _) = t.get("/api/admin/sessions", &admin).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "superadmin only");
    let (s, b) = t.get("/api/admin/sessions", &sup).await;
    assert_eq!(s, StatusCode::OK);
    assert!(b["admin_sessions"].as_i64().unwrap() >= 1);

    // ── S21 customer re-auth for addresses/returns after 15 min.
    let (cid, _, cookie) = t.customer(None).await;
    sqlx::query("UPDATE customers SET password_hash = $2 WHERE id = $1")
        .bind(cid)
        .bind(crate::auth::hash_password("correct horse battery").unwrap())
        .execute(&t.db)
        .await
        .unwrap();
    sqlx::query("UPDATE customer_sessions SET last_auth_at = now() - interval '1 hour' WHERE customer_id = $1").bind(cid).execute(&t.db).await.unwrap();
    let addr = serde_json::json!({"name": "A", "line1": "1 Wharf St", "city": "Hobart", "state": "TAS", "postcode": "7000", "country": "AU"});
    let (s, b) = t.call(Method::POST, "/api/account/addresses", Some(cookie.clone()), Some(addr.clone())).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{b}");
    assert_eq!(b["error"]["code"], "reauth_required");
    let (s, _) = t.call(Method::POST, "/api/account/reauth", Some(cookie.clone()), Some(serde_json::json!({"password": "nope"}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (s, _) = t.call(Method::POST, "/api/account/reauth", Some(cookie.clone()), Some(serde_json::json!({"password": "correct horse battery"}))).await;
    assert_eq!(s, StatusCode::OK);
    let (s, b) = t.call(Method::POST, "/api/account/addresses", Some(cookie.clone()), Some(addr)).await;
    assert!(s.is_success(), "{s} {b}");

    // ── S21 rotation: a day-old token is swapped (Set-Cookie); the old one works for a short grace.
    sqlx::query("UPDATE customer_sessions SET rotated_at = now() - interval '2 days' WHERE customer_id = $1").bind(cid).execute(&t.db).await.unwrap();
    let req = Request::builder().uri("/api/account/me").header(header::COOKIE, &cookie).body(Body::empty()).unwrap();
    let res = t.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let set = res.headers().get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    assert!(set.starts_with("ss_sid=") && !set.starts_with(&format!("{cookie};")), "rotated cookie: {set}");
    let fresh = set.split(';').next().unwrap().to_string();
    let (s, _) = t.get("/api/account/me", &cookie).await;
    assert_eq!(s, StatusCode::OK, "old token within grace");
    let (s, _) = t.get("/api/account/me", &fresh).await;
    assert_eq!(s, StatusCode::OK, "new token");
    // Admin force sign-out for the customer.
    let (s, _) = t.call(Method::POST, &format!("/api/admin/customers/{cid}/sign-out"), Some(sup.clone()), None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = t.get("/api/account/me", &fresh).await;
    assert!(s == StatusCode::UNAUTHORIZED || s == StatusCode::NOT_FOUND, "customer signed out: {s}");
}

#[tokio::test]
async fn newsletter_tracking_and_stats() {
    let Some(t) = ctx().await else { return };
    let (sub,): (Uuid,) = sqlx::query_as("INSERT INTO subscribers (email, status, token, confirmed_at, source) VALUES ($1,'confirmed',$2, now(), 'footer') RETURNING id")
        .bind(format!("nl-{}@tenant.test", tag()))
        .bind(random_token())
        .fetch_one(&t.db)
        .await
        .unwrap();
    let (camp,): (Uuid,) = sqlx::query_as(
        "INSERT INTO campaigns (subject, status, links) VALUES ('Test', 'sent', ARRAY['http://localhost:5173/shop','https://x.com/southstar']) RETURNING id",
    )
    .fetch_one(&t.db)
    .await
    .unwrap();
    let (send,): (Uuid,) = sqlx::query_as("INSERT INTO campaign_sends (campaign_id, subscriber_id, sent_at) VALUES ($1,$2, now() - interval '1 minute') RETURNING id")
        .bind(camp)
        .bind(sub)
        .fetch_one(&t.db)
        .await
        .unwrap();
    let tk = crate::routes::email_track::sign("test-secret-test-secret-test-secret", send);
    let raw = |uri: String, ua: &'static str| Request::builder().uri(uri).header(header::USER_AGENT, ua).body(Body::empty()).unwrap();
    // Forged / unknown link index never redirects off-site.
    let res = t.app.clone().oneshot(raw(format!("/api/e/c/{tk}?u=9"), "Mozilla/5.0 (Macintosh) Safari")).await.unwrap();
    assert_eq!(res.headers()[header::LOCATION], "http://localhost:5173");
    let bad = format!("{}.{}", Uuid::new_v4().simple(), "00".repeat(16));
    let res = t.app.clone().oneshot(raw(format!("/api/e/c/{bad}?u=0"), "Mozilla/5.0 Safari")).await.unwrap();
    assert_eq!(res.headers()[header::LOCATION], "http://localhost:5173");
    // Scanner click is stored as bot and not counted.
    t.app.clone().oneshot(raw(format!("/api/e/c/{tk}?u=1"), "Mozilla/5.0 (compatible; Mimecast Scanner)")).await.unwrap();
    // Human click → our link gets UTMs; external link untouched.
    let res = t.app.clone().oneshot(raw(format!("/api/e/c/{tk}?u=0"), "Mozilla/5.0 (Macintosh) Safari")).await.unwrap();
    assert_eq!(res.status(), StatusCode::FOUND);
    let loc = res.headers()[header::LOCATION].to_str().unwrap().to_string();
    assert!(loc.starts_with("http://localhost:5173/shop?") && loc.contains("utm_source=newsletter"), "{loc}");
    assert_eq!(res.headers()["x-robots-tag"], "noindex, nofollow");
    // Open pixel (proxy UA flagged).
    let res = t.app.clone().oneshot(raw(format!("/api/e/o/{tk}.gif"), "Mozilla/5.0")).await.unwrap();
    assert_eq!(res.headers()[header::CONTENT_TYPE], "image/gif");
    let (clicks, opened, bots): (i32, bool, i64) = sqlx::query_as(
        "SELECT s.click_count, s.opened_at IS NOT NULL, (SELECT count(*) FROM campaign_clicks c WHERE c.send_id = s.id AND c.bot) FROM campaign_sends s WHERE s.id = $1",
    )
    .bind(send)
    .fetch_one(&t.db)
    .await
    .unwrap();
    assert_eq!((clicks, opened, bots), (1, true, 1));
    // Unsubscribe attributed to the campaign.
    let (token,): (String,) = sqlx::query_as("SELECT token FROM subscribers WHERE id = $1").bind(sub).fetch_one(&t.db).await.unwrap();
    let res = t.app.clone().oneshot(raw(format!("/api/unsubscribe?token={token}&s={tk}"), "Mozilla/5.0")).await.unwrap();
    assert!(res.status().is_redirection());
    let (uc,): (Option<Uuid>,) = sqlx::query_as("SELECT unsubscribed_campaign_id FROM subscribers WHERE id = $1").bind(sub).fetch_one(&t.db).await.unwrap();
    assert_eq!(uc, Some(camp));
    // Stats: both roles; campaign list carries per-campaign numbers.
    let admin = t.admin("admin").await;
    let (s, b) = t.get("/api/admin/subscribers/stats", &admin).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert!(b["sends"]["unique_clicks"].as_i64().unwrap() >= 1);
    assert!(b["rates"]["ctr_pct"].is_number());
    let (s, b) = t.get("/api/admin/campaigns", &admin).await;
    assert_eq!(s, StatusCode::OK);
    let c = b["items"].as_array().unwrap().iter().find(|c| c["id"] == camp.to_string()).unwrap().clone();
    assert_eq!(c["unique_clicks"], 1);
    assert_eq!(c["unsubscribes"], 1);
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
