//! Agentic-commerce integration tests (PLAN 35–39, SECURITY S13/S14/S23) through the full router:
//! tier-2 platform auth (bad key, bad signature, skew, idempotent replay, revoke, rotation overlap),
//! tier-1 checkout limits + server pricing, feed shape, GTIN validation and PDF upload screening.
//!
//! Same rules as `tenant_tests`: `DATABASE_URL` must name a `*_test` database, else every test skips.

use std::sync::Arc;

use axum::{
    body::{Body, Bytes},
    http::{header, HeaderMap, Method, Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::{
    auth::{hash_token, random_token},
    config::Config,
    email::Mailer,
    routes::agent::platform,
    state::{AppState, Limits},
};

struct Ctx {
    db: PgPool,
    app: Router,
}

async fn ctx() -> Option<Ctx> {
    let url = std::env::var("DATABASE_URL").ok()?;
    let name = url.rsplit('/').next()?.split('?').next()?.to_string();
    if !name.ends_with("_test") {
        eprintln!("skipping agent DB test: database `{name}` doesn't end in _test");
        return None;
    }
    let db = PgPool::connect(&url).await.expect("connect test db");
    sqlx::migrate!("./migrations").run(&db).await.expect("migrate test db");
    let dir = std::env::temp_dir().join(format!("ss-agent-tests-{}", tag()));
    let cfg = Config {
        database_url: url,
        bind: "127.0.0.1:0".into(),
        site_url: "https://shop.test".into(),
        stripe_secret: None,
        stripe_webhook_secret: None,
        s3: None,
        media_base_url: None,
        ses: None,
        mail_from: "test@southstar.test".into(),
        contact_inbox: "test@southstar.test".into(),
        fx_api_url: "http://127.0.0.1:9/".into(),
        seed: false,
        upload_dir: dir.to_string_lossy().into_owned(),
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
    Some(Ctx { db, app: crate::routes::app(state) })
}

fn tag() -> String {
    Uuid::new_v4().simple().to_string()[..10].to_string()
}

struct Res {
    status: StatusCode,
    headers: HeaderMap,
    bytes: Bytes,
}

impl Res {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap_or(Value::Null)
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

/// Test fixture: one active product, two variants (one with a GTIN), five images, a size chart and a
/// collection with a Google category.
struct Fixture {
    slug: String,
    title: String,
    sku_a: String,
    sku_b: String,
    variant_a: Uuid,
}

impl Ctx {
    async fn send(&self, method: Method, path: &str, headers: &[(&str, String)], body: Vec<u8>) -> Res {
        let mut req = Request::builder().method(method).uri(path);
        for (k, v) in headers {
            req = req.header(*k, v);
        }
        let res = self.app.clone().oneshot(req.body(Body::from(body)).unwrap()).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        Res { status, headers, bytes }
    }

    async fn json(&self, method: Method, path: &str, cookie: Option<&str>, body: Value) -> Res {
        let mut h = vec![("content-type", "application/json".to_string()), ("x-forwarded-for", "10.9.0.1".to_string())];
        if let Some(c) = cookie {
            h.push(("cookie", c.to_string()));
        }
        self.send(method, path, &h, body.to_string().into_bytes()).await
    }

    async fn superadmin(&self) -> String {
        let (id,): (Uuid,) = sqlx::query_as("INSERT INTO admins (email, password_hash, role) VALUES ($1, 'x', 'superadmin') RETURNING id")
            .bind(format!("agents-{}@agent.test", tag()))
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

    async fn fixture(&self) -> Fixture {
        let t = tag();
        let slug = format!("agent-test-shirt-{t}");
        let title = format!("Agenttest Shirt {t}");
        let (pid,): (Uuid,) = sqlx::query_as(
            "INSERT INTO products (slug, title, subtitle, description_html, specs, status, size_chart)
             VALUES ($1, $2, 'Test subtitle', $3, $4, 'active', $5) RETURNING id",
        )
        .bind(&slug)
        .bind(&title)
        .bind("<p>A long enough description for the feed quality checks, describing fabric, fit and how it handles salt and sun on long days on the water.</p>")
        .bind(json!([{"key": "Fabric", "value": "100% recycled polyester"}, {"key": "UPF", "value": "50+"}, {"key": "Fit", "value": "Regular"}]))
        .bind(json!({"unit": "cm", "columns": ["Size", "Chest"], "rows": [["M", "104"], ["L", "110"]]}))
        .fetch_one(&self.db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO product_options (product_id, name, vals, position) VALUES ($1, 'Size', ARRAY['M','L'], 0), ($1, 'Colour', ARRAY['Navy'], 1)")
            .bind(pid)
            .execute(&self.db)
            .await
            .unwrap();
        let sku_a = format!("AT-{t}-M");
        let sku_b = format!("AT-{t}-L");
        // A unique valid GTIN-13 per run: 12 random digits + check digit.
        let body: String = Uuid::new_v4().as_u128().to_string().chars().take(12).collect();
        let digits: Vec<u32> = body.chars().map(|c| c.to_digit(10).unwrap()).collect();
        let gtin = format!("{body}{}", crate::gtin::check_digit(&digits));
        let (variant_a,): (Uuid,) = sqlx::query_as(
            "INSERT INTO variants (product_id, sku, options, price, stock, position, gtin) VALUES ($1,$2,'{\"Size\":\"M\",\"Colour\":\"Navy\"}',8995,5,0,$3) RETURNING id",
        )
        .bind(pid)
        .bind(&sku_a)
        .bind(&gtin)
        .fetch_one(&self.db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO variants (product_id, sku, options, price, stock, position) VALUES ($1,$2,'{\"Size\":\"L\",\"Colour\":\"Navy\"}',8995,2,1)")
            .bind(pid)
            .bind(&sku_b)
            .execute(&self.db)
            .await
            .unwrap();
        for i in 0..5 {
            sqlx::query("INSERT INTO product_images (product_id, url, alt, width, height, position) VALUES ($1, $2, 'Shirt', 1200, 1500, $3)")
                .bind(pid)
                .bind(format!("/placeholders/p{i}.jpg"))
                .bind(i)
                .execute(&self.db)
                .await
                .unwrap();
        }
        let (cid,): (Uuid,) = sqlx::query_as("INSERT INTO collections (slug, title, google_category) VALUES ($1, 'Agent Test Shirts', 212) RETURNING id")
            .bind(format!("agent-test-{t}"))
            .fetch_one(&self.db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO collection_products (collection_id, product_id) VALUES ($1,$2)").bind(cid).bind(pid).execute(&self.db).await.unwrap();
        sqlx::query("INSERT INTO fx_rates (currency, rate) VALUES ('THB', 23.0) ON CONFLICT (currency) DO UPDATE SET rate = 23.0")
            .execute(&self.db)
            .await
            .unwrap();
        Fixture { slug, title, sku_a, sku_b, variant_a }
    }
}

/// Signed ACP request.
struct Acp<'a> {
    t: &'a Ctx,
    key: String,
    secret: String,
}

impl Acp<'_> {
    async fn call(&self, method: Method, path: &str, body: &Value, idem: Option<&str>, ts: Option<String>) -> Res {
        let raw = if body.is_null() { vec![] } else { body.to_string().into_bytes() };
        let ts = ts.unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
        let sig = platform::sign(&self.secret, &ts, &raw);
        let mut h = vec![
            ("authorization", format!("Bearer {}", self.key)),
            ("timestamp", ts),
            ("signature", sig),
            ("content-type", "application/json".to_string()),
        ];
        if let Some(k) = idem {
            h.push(("idempotency-key", k.to_string()));
        }
        self.t.send(method, path, &h, raw).await
    }
}

async fn create_platform(t: &Ctx, admin: &str) -> (Uuid, String, String) {
    let r = t.json(Method::POST, "/api/admin/agents/platforms", Some(admin), json!({"name": format!("TestPay {}", tag()), "rate_limit_per_min": 500})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let v = r.json();
    let id: Uuid = v["platform"]["id"].as_str().unwrap().parse().unwrap();
    (id, v["api_key"].as_str().unwrap().to_string(), v["signing_secret"].as_str().unwrap().to_string())
}

#[tokio::test]
async fn tier2_auth_signature_skew_and_idempotency() {
    let Some(t) = ctx().await else { return };
    let f = t.fixture().await;
    let admin = t.superadmin().await;
    let (pid, key, secret) = create_platform(&t, &admin).await;
    assert!(key.starts_with("ssk_") && secret.starts_with("sss_"));
    // Secrets are encrypted at rest and keys hashed: neither appears in the DB.
    let (sealed, hash): (Vec<u8>, String) = sqlx::query_as("SELECT secret_enc, key_hash FROM agent_platform_keys WHERE platform_id = $1")
        .bind(pid)
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&sealed).contains(&secret[4..]));
    assert_eq!(hash, hash_token(&key));
    // …nor in the audit log.
    let (audit,): (String,) = sqlx::query_as("SELECT after::text FROM audit_log WHERE entity_id = $1 AND action = 'agent_platform.create'")
        .bind(pid.to_string())
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert!(!audit.contains(&key) && !audit.contains(&secret));

    let body = json!({"items": [{"id": f.sku_a, "quantity": 1}], "currency": "AUD"});
    let path = "/agent/acp/checkout_sessions";

    // No key / wrong key → 401, ACP error shape.
    let r = t.send(Method::POST, path, &[("content-type", "application/json".into())], body.to_string().into_bytes()).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(r.json()["type"], "invalid_request");
    let bad = Acp { t: &t, key: format!("ssk_{}", random_token()), secret: secret.clone() };
    let r = bad.call(Method::POST, path, &body, Some("k-bad"), None).await;
    assert_eq!((r.status, r.json()["code"].as_str()), (StatusCode::UNAUTHORIZED, Some("unauthorized")));

    // Right key, wrong secret → invalid_signature.
    let wrong = Acp { t: &t, key: key.clone(), secret: "sss_wrong".into() };
    let r = wrong.call(Method::POST, path, &body, Some("k-sig"), None).await;
    assert_eq!((r.status, r.json()["code"].as_str()), (StatusCode::UNAUTHORIZED, Some("invalid_signature")));

    // Correctly signed but 6 minutes old → rejected.
    let acp = Acp { t: &t, key: key.clone(), secret: secret.clone() };
    let old = (chrono::Utc::now() - chrono::Duration::minutes(6)).to_rfc3339();
    let r = acp.call(Method::POST, path, &body, Some("k-old"), Some(old)).await;
    assert_eq!((r.status, r.json()["code"].as_str()), (StatusCode::UNAUTHORIZED, Some("timestamp_out_of_range")));

    // POST without Idempotency-Key → 400.
    let r = acp.call(Method::POST, path, &body, None, None).await;
    assert_eq!((r.status, r.json()["code"].as_str()), (StatusCode::BAD_REQUEST, Some("idempotency_key_required")));

    // Create → 201, priced on the server.
    let idem = format!("create-{}", tag());
    let r1 = acp.call(Method::POST, path, &body, Some(&idem), None).await;
    assert_eq!(r1.status, StatusCode::CREATED, "{}", r1.text());
    let s = r1.json();
    let sid = s["id"].as_str().unwrap().to_string();
    assert_eq!(s["line_items"][0]["base_amount"], 8995);
    assert_eq!(s["status"], "not_ready_for_payment");

    // Replay: identical bytes, flagged, and no second session.
    let r2 = acp.call(Method::POST, path, &body, Some(&idem), None).await;
    assert_eq!(r2.status, StatusCode::CREATED);
    assert_eq!(r2.bytes, r1.bytes);
    assert_eq!(r2.headers.get("idempotent-replayed").map(|v| v.to_str().unwrap()), Some("true"));
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM acp_sessions WHERE platform_id = $1").bind(pid).fetch_one(&t.db).await.unwrap();
    assert_eq!(n, 1);
    // Same key, different body → 409.
    let r = acp.call(Method::POST, path, &json!({"items": [{"id": f.sku_b, "quantity": 2}]}), Some(&idem), None).await;
    assert_eq!((r.status, r.json()["type"].as_str()), (StatusCode::CONFLICT, Some("request_not_idempotent")));

    // Update with an AU address → ready; non-AU → error message.
    let r = acp
        .call(Method::POST, &format!("{path}/{sid}"), &json!({"fulfillment_address": {"country": "NZ"}, "buyer": {"email": "b@x.test"}}), Some(&format!("u1-{}", tag())), None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.text().contains("Australia only"));
    let r = acp.call(Method::POST, &format!("{path}/{sid}"), &json!({"fulfillment_address": {"country": "AU"}}), Some(&format!("u2-{}", tag())), None).await;
    assert_eq!(r.json()["status"], "ready_for_payment");

    // Complete with no Stripe configured → graceful 503, failure logged, session released.
    let r = acp
        .call(Method::POST, &format!("{path}/{sid}/complete"), &json!({"payment_data": {"provider": "stripe", "token": "spt_test"}}), Some(&format!("c-{}", tag())), None)
        .await;
    assert_eq!((r.status, r.json()["code"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("payments_unavailable")));
    let (st,): (String,) = sqlx::query_as("SELECT status FROM acp_sessions WHERE id = $1").bind(&sid).fetch_one(&t.db).await.unwrap();
    assert_eq!(st, "ready_for_payment");
    let (fails,): (i64,) = sqlx::query_as("SELECT count(*) FROM agent_failures WHERE platform_id = $1 AND ref = $2").bind(pid).bind(&sid).fetch_one(&t.db).await.unwrap();
    assert_eq!(fails, 1);

    // Another platform can't see this session.
    let (_, key2, secret2) = create_platform(&t, &admin).await;
    let other = Acp { t: &t, key: key2, secret: secret2 };
    let r = other.call(Method::GET, &format!("{path}/{sid}"), &Value::Null, None, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // Rotation with overlap: old and new keys both work until the overlap ends.
    let r = t.json(Method::POST, &format!("/api/admin/agents/platforms/{pid}/rotate"), Some(&admin), json!({"overlap_hours": 2})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let rot = r.json();
    let fresh = Acp { t: &t, key: rot["api_key"].as_str().unwrap().into(), secret: rot["signing_secret"].as_str().unwrap().into() };
    assert_eq!(acp.call(Method::GET, &format!("{path}/{sid}"), &Value::Null, None, None).await.status, StatusCode::OK, "old key in overlap");
    assert_eq!(fresh.call(Method::GET, &format!("{path}/{sid}"), &Value::Null, None, None).await.status, StatusCode::OK, "new key");
    // Overlap over → old key refused.
    sqlx::query("UPDATE agent_platform_keys SET retires_at = now() - interval '1 second' WHERE key_hash = $1").bind(hash_token(&key)).execute(&t.db).await.unwrap();
    assert_eq!(acp.call(Method::GET, &format!("{path}/{sid}"), &Value::Null, None, None).await.status, StatusCode::UNAUTHORIZED);
    // Rotation with no overlap retires the previous key immediately.
    let r = t.json(Method::POST, &format!("/api/admin/agents/platforms/{pid}/rotate"), Some(&admin), json!({"overlap_hours": 0})).await;
    let newest = Acp { t: &t, key: r.json()["api_key"].as_str().unwrap().into(), secret: r.json()["signing_secret"].as_str().unwrap().into() };
    assert_eq!(fresh.call(Method::GET, &format!("{path}/{sid}"), &Value::Null, None, None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(newest.call(Method::GET, &format!("{path}/{sid}"), &Value::Null, None, None).await.status, StatusCode::OK);

    // Revoke is instant.
    let r = t.json(Method::POST, &format!("/api/admin/agents/platforms/{pid}/revoke"), Some(&admin), json!({})).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(newest.call(Method::GET, &format!("{path}/{sid}"), &Value::Null, None, None).await.status, StatusCode::UNAUTHORIZED);
    let (actions,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit_log WHERE entity_type = 'agent_platform' AND entity_id = $1")
        .bind(pid.to_string())
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert_eq!(actions, 4, "create + 2 rotations + revoke audited");

    // Platform admin is superadmin-only.
    let (aid,): (Uuid,) = sqlx::query_as("INSERT INTO admins (email, password_hash, role) VALUES ($1,'x','admin') RETURNING id")
        .bind(format!("plain-{}@agent.test", tag()))
        .fetch_one(&t.db)
        .await
        .unwrap();
    let tok = random_token();
    sqlx::query("INSERT INTO admin_sessions (token_hash, admin_id, expires_at, mfa_ok) VALUES ($1,$2, now() + interval '1 hour', true)")
        .bind(hash_token(&tok))
        .bind(aid)
        .execute(&t.db)
        .await
        .unwrap();
    let r = t.json(Method::GET, "/api/admin/agents/platforms", Some(&format!("ss_admin={tok}")), Value::Null).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

async fn mcp(t: &Ctx, ip: &str, session: Option<&str>, method: &str, params: Value) -> Res {
    let mut h = vec![("content-type", "application/json".to_string()), ("x-forwarded-for", ip.to_string()), ("user-agent", "Claude-User/1.0".to_string())];
    if let Some(s) = session {
        h.push(("mcp-session-id", s.to_string()));
    }
    t.send(Method::POST, "/agent/mcp", &h, json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string().into_bytes()).await
}

#[tokio::test]
async fn mcp_tools_and_tier1_checkout_limits() {
    let Some(t) = ctx().await else { return };
    let f = t.fixture().await;
    let ip = format!("10.{}.{}.7", rand_octet(), rand_octet());
    let r = mcp(&t, &ip, None, "initialize", json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": "Test Agent"}})).await;
    let session = r.headers.get("mcp-session-id").unwrap().to_str().unwrap().to_string();
    assert_eq!(r.json()["result"]["protocolVersion"], "2025-06-18");
    let r = mcp(&t, &ip, Some(&session), "tools/list", json!({})).await;
    let names: Vec<String> = r.json()["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    for n in ["search_products", "get_product", "check_stock", "get_size_chart", "get_policies", "list_collections", "create_checkout"] {
        assert!(names.contains(&n.to_string()), "{n}");
    }

    // Search with filters + currency.
    let r = mcp(&t, &ip, Some(&session), "tools/call", json!({"name": "search_products", "arguments": {"query": f.title, "size": "L", "in_stock": true, "currency": "THB"}})).await;
    let res = &r.json()["result"]["structuredContent"];
    assert_eq!(res["items"][0]["slug"], f.slug.as_str(), "{res}");
    assert_eq!(res["currency"], "THB");
    assert_eq!(res["items"][0]["price_from"]["formatted"], "฿2,090");
    let r = mcp(&t, &ip, Some(&session), "tools/call", json!({"name": "get_size_chart", "arguments": {"slug": f.slug}})).await;
    assert_eq!(r.json()["result"]["structuredContent"]["unit"], "cm");
    let r = mcp(&t, &ip, Some(&session), "tools/call", json!({"name": "nope", "arguments": {}})).await;
    assert_eq!(r.json()["error"]["code"], -32602);

    // Caps: per-line qty, units, lines.
    let call = |args: Value| {
        let (t, ip, session) = (&t, ip.clone(), session.clone());
        async move { mcp(t, &ip, Some(&session), "tools/call", json!({"name": "create_checkout", "arguments": args})).await.json()["result"].clone() }
    };
    let r = call(json!({"items": [{"sku": f.sku_a, "qty": 11}]})).await;
    assert_eq!(r["isError"], true);
    assert!(r["content"][0]["text"].as_str().unwrap().contains("1–10"));
    let r = call(json!({"items": [{"sku": "NOPE-123", "qty": 1}]})).await;
    assert!(r["content"][0]["text"].as_str().unwrap().contains("Unknown"));
    let r = call(json!({"items": [{"sku": f.sku_b, "qty": 3}]})).await;
    assert!(r["content"][0]["text"].as_str().unwrap().contains("only 2 in stock"), "{r}");

    // Server-side pricing even without Stripe: graceful error + the quote.
    let r = call(json!({"items": [{"variant_id": f.variant_a.to_string(), "qty": 2}], "currency": "AUD", "price": 1})).await;
    assert_eq!(r["isError"], true, "unknown args are rejected: {r}");
    let r = call(json!({"items": [{"variant_id": f.variant_a.to_string(), "qty": 2}], "currency": "AUD"})).await;
    assert_eq!(r["isError"], true);
    let q = &r["structuredContent"]["quote"];
    assert_eq!(q["subtotal"]["amount"], 17990, "{r}");
    assert_eq!(q["shipping"]["free_standard"], true);
    assert_eq!(q["total"]["amount"], 17990);
    let (failed,): (i64,) = sqlx::query_as("SELECT count(*) FROM agent_checkouts WHERE agent_name = 'test agent' AND status = 'failed' AND total = 17990")
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert!(failed >= 1);

    // Per-session limit: 5 link attempts per 10 minutes (3 used above), then refused.
    for _ in 0..4 {
        call(json!({"items": [{"sku": f.sku_a, "qty": 1}]})).await;
    }
    let r = call(json!({"items": [{"sku": f.sku_a, "qty": 1}]})).await;
    assert!(r["content"][0]["text"].as_str().unwrap().contains("Too many"), "{r}");
}

fn rand_octet() -> u8 {
    (Uuid::new_v4().as_u128() % 250) as u8 + 1
}

#[tokio::test]
async fn feeds_are_complete_and_cacheable() {
    let Some(t) = ctx().await else { return };
    let f = t.fixture().await;
    let r = t.send(Method::GET, &format!("/agent/catalog.json?q={}&currency=THB&in_stock=true", f.title.replace(' ', "+")), &[], vec![]).await;
    assert_eq!(r.status, StatusCode::OK);
    let item = &r.json()["items"][0];
    assert_eq!(item["slug"], f.slug.as_str());
    // Snapshot of the shape agents rely on.
    let mut keys: Vec<&str> = item.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        vec![
            "additional_image_links", "age_group", "availability", "brand", "canonical_url", "checkout", "collections", "condition", "description",
            "gender", "google_product_category", "id", "image_link", "images", "item_group_id", "material", "options", "price_from", "product_type",
            "return_policy", "seller", "shipping", "size_chart", "size_system", "slug", "specs", "subtitle", "title", "url", "variants"
        ]
    );
    assert_eq!(item["google_product_category"], 212);
    assert_eq!(item["images"].as_array().unwrap().len(), 5);
    assert!(item["image_link"].as_str().unwrap().starts_with("https://shop.test/"));
    assert_eq!(item["material"], "100% recycled polyester");
    let v0 = &item["variants"][0];
    let mut vkeys: Vec<&str> = v0.as_object().unwrap().keys().map(String::as_str).collect();
    vkeys.sort();
    assert_eq!(
        vkeys,
        vec![
            "availability", "color", "gtin", "identifier_exists", "image_link", "inventory_quantity", "material", "mpn", "options", "price",
            "regular_price", "sale_price", "sale_price_effective_date", "shipping_weight_g", "size", "sku", "title", "url", "variant_id"
        ]
    );
    assert_eq!(v0["identifier_exists"], true);
    assert_eq!(item["variants"][1]["identifier_exists"], false);
    assert_eq!(v0["price"]["currency"], "THB");
    assert_eq!(v0["price"]["formatted"], "฿2,090");
    assert_eq!(item["return_policy"]["days"], 30);
    assert_eq!(item["shipping"]["country"], "AU");

    // Filters reuse the shop facet query: size XS excludes it.
    let r = t.send(Method::GET, &format!("/agent/catalog.json?q={}&size=XS", f.title.replace(' ', "+")), &[], vec![]).await;
    assert_eq!(r.json()["total"], 0);
    let r = t.send(Method::GET, "/agent/catalog.json?sort=bogus", &[], vec![]).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // Google Merchant XML.
    let r = t.send(Method::GET, "/agent/feed.xml?currency=THB", &[], vec![]).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.headers[header::CONTENT_TYPE].to_str().unwrap().starts_with("application/rss+xml"));
    let xml = r.text();
    assert!(xml.contains("xmlns:g=\"http://base.google.com/ns/1.0\""));
    assert!(xml.contains(&format!("<g:id>{}</g:id>", f.sku_a)));
    assert!(xml.contains("<g:price>2090.00 THB</g:price>"));
    assert!(xml.contains("<g:google_product_category>212</g:google_product_category>"));
    let item_b = xml.split("<item>").find(|i| i.contains(&format!("<g:id>{}</g:id>", f.sku_b))).unwrap();
    assert!(item_b.contains("<g:identifier_exists>no</g:identifier_exists>") && !item_b.contains("<g:gtin>"));
    assert!(item_b.contains("<g:shipping><g:country>AU</g:country>"));

    // ETag + Cache-Control; If-None-Match → 304.
    let etag = r.headers[header::ETAG].to_str().unwrap().to_string();
    assert!(etag.starts_with("W/\""));
    assert!(r.headers[header::CACHE_CONTROL].to_str().unwrap().contains("max-age=300"));
    let r = t.send(Method::GET, "/agent/feed.xml?currency=THB", &[("if-none-match", etag.clone())], vec![]).await;
    assert_eq!(r.status, StatusCode::NOT_MODIFIED);
    assert_eq!(r.headers["x-robots-tag"].to_str().unwrap(), "noindex");

    let r = t.send(Method::GET, "/llms.txt", &[], vec![]).await;
    let txt = r.text();
    for needle in ["Tier 0", "Tier 1", "Tier 2", "THB", "create_checkout", "Idempotency-Key", "feed.xml"] {
        assert!(txt.contains(needle), "llms.txt mentions {needle}");
    }
}

#[tokio::test]
async fn gtin_is_validated_on_products() {
    let Some(t) = ctx().await else { return };
    let admin = t.superadmin().await;
    let r = t.json(Method::POST, "/api/admin/gtin/validate", Some(&admin), json!({"gtin": "4006381333932"})).await;
    assert_eq!(r.json()["valid"], false);
    let r = t.json(Method::POST, "/api/admin/gtin/validate", Some(&admin), json!({"gtin": "400 6381 333931"})).await;
    assert_eq!((r.json()["valid"].as_bool(), r.json()["gtin"].as_str()), (Some(true), Some("4006381333931")));
    let product = |gtin: &str| {
        json!({"slug": format!("gtin-{}", tag()), "title": "Gtin Test", "status": "draft",
               "variants": [{"sku": format!("GT-{}", tag()), "price": 1000, "gtin": gtin}]})
    };
    let r = t.json(Method::POST, "/api/admin/products", Some(&admin), product("12345678")).await;
    assert_eq!((r.status, r.json()["error"]["code"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("invalid_gtin")));
    let r = t.json(Method::POST, "/api/admin/products", Some(&admin), product("96385074")).await;
    if r.status == StatusCode::OK {
        // Same GTIN on another product → named conflict.
        let r2 = t.json(Method::POST, "/api/admin/products", Some(&admin), product("96385074")).await;
        assert_eq!((r2.status, r2.json()["error"]["code"].as_str()), (StatusCode::CONFLICT, Some("gtin_taken")));
    } else {
        // Another run already holds it — the conflict path is exactly what we want to see.
        assert_eq!(r.json()["error"]["code"], "gtin_taken", "{}", r.text());
    }
}

fn multipart(bytes: &[u8]) -> (String, Vec<u8>) {
    let b = "----ssboundary7MA4YWxkTrZu0gW";
    let mut body = format!("--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"../../evil.pdf\"\r\nContent-Type: application/pdf\r\n\r\n").into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{b}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={b}"), body)
}

#[tokio::test]
async fn pdf_uploads_are_screened_and_served_as_attachments() {
    let Some(t) = ctx().await else { return };
    let admin = t.superadmin().await;
    let upload = |pdf: Vec<u8>| {
        let (ct, body) = multipart(&pdf);
        let admin = admin.clone();
        let t = &t;
        async move { t.send(Method::POST, "/api/admin/uploads", &[("content-type", ct), ("cookie", admin)], body).await }
    };
    let evil = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /OpenAction << /S /JavaScript /JS (app.alert(1)) >> >>\nendobj\n%%EOF".to_vec();
    let r = upload(evil).await;
    assert_eq!((r.status, r.json()["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("pdf_rejected")));
    let clean = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n".to_vec();
    let r = upload(clean).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let url = r.json()["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("/api/uploads/") && url.ends_with(".pdf") && !url.contains("evil"), "random key, never the filename: {url}");
    let r = t.send(Method::GET, &url, &[], vec![]).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.headers[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("attachment"));
    assert_eq!(r.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(r.headers[header::CONTENT_SECURITY_POLICY], "sandbox; default-src 'none'");
    assert_eq!(r.headers["cross-origin-resource-policy"], "same-site");
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit_log WHERE action = 'upload.rejected' AND after->>'kind' = 'pdf'").fetch_one(&t.db).await.unwrap();
    assert!(n >= 1);
}
