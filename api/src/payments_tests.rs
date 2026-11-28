//! Saved payment methods, order lists and reorder (PLAN 51–55; SECURITY S1, S9, S21). Child of
//! `tenant_tests` (shares its `_test`-database harness and fixtures).

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{ctx, tag, Ctx};
use crate::{audit::AuditCtx, orders, reorder};

impl Ctx {
    /// Org member with a session → (customer id, cookie).
    async fn member(&self, org: Uuid, role: &str) -> (Uuid, String) {
        let (id, _, cookie) = self.customer(Some(org)).await;
        sqlx::query("INSERT INTO org_members (org_id, customer_id, role) VALUES ($1,$2,$3)")
            .bind(org)
            .bind(id)
            .bind(role)
            .execute(&self.db)
            .await
            .unwrap();
        (id, cookie)
    }

    /// Saved method row as the webhook would store it (no Stripe in tests).
    async fn method(&self, customer: Option<Uuid>, org: Option<Uuid>, kind: &str, last4: &str, exp: Option<(i32, i32)>) -> Uuid {
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO payment_methods (customer_id, org_id, stripe_pm, stripe_customer, type, brand, last4, exp_month, exp_year, bank_name, is_default)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,
                     NOT EXISTS (SELECT 1 FROM payment_methods WHERE customer_id = $1 OR org_id = $2)) RETURNING id",
        )
        .bind(customer)
        .bind(org)
        .bind(format!("pm_test_{}", tag()))
        .bind(format!("cus_test_{}", tag()))
        .bind(kind)
        .bind((kind == "card").then_some("visa"))
        .bind(last4)
        .bind(exp.map(|e| e.0))
        .bind(exp.map(|e| e.1))
        .bind((kind == "au_becs_debit").then_some("ANZ"))
        .fetch_one(&self.db)
        .await
        .unwrap();
        id
    }

    /// Active product with variants (price AUD cents, stock) → (product id, variant ids).
    async fn product(&self, variants: &[(i64, i32)]) -> (Uuid, Vec<Uuid>) {
        let (pid,): (Uuid,) = sqlx::query_as("INSERT INTO products (slug, title, status) VALUES ($1, 'Crew Tee', 'active') RETURNING id")
            .bind(format!("crew-{}", tag()))
            .fetch_one(&self.db)
            .await
            .unwrap();
        let mut ids = vec![];
        for (i, (price, stock)) in variants.iter().enumerate() {
            let (vid,): (Uuid,) = sqlx::query_as(
                "INSERT INTO variants (product_id, sku, price, stock, options) VALUES ($1, $2, $3, $4, $5) RETURNING id",
            )
            .bind(pid)
            .bind(format!("CT-{}-{i}", tag()))
            .bind(price)
            .bind(stock)
            .bind(json!({ "Size": SIZES[i % 5] }))
            .fetch_one(&self.db)
            .await
            .unwrap();
            ids.push(vid);
        }
        (pid, ids)
    }

    /// Past paid order of an org with (variant, qty, unit) lines.
    async fn org_order(&self, customer: Uuid, org: Uuid, lines: &[(Uuid, i32, i64)]) -> Uuid {
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO orders (customer_id, email, status, currency, subtotal, total, total_aud, channel, org_id)
             VALUES ($1, 'o@tenant.test', 'paid', 'AUD', 1, 1, 1, 'direct', $2) RETURNING id",
        )
        .bind(customer)
        .bind(org)
        .fetch_one(&self.db)
        .await
        .unwrap();
        for (vid, qty, unit) in lines {
            sqlx::query("INSERT INTO order_items (order_id, variant_id, sku, title, qty, unit, line) VALUES ($1,$2,'SKU','Crew Tee',$3,$4,$5)")
                .bind(id)
                .bind(vid)
                .bind(qty)
                .bind(unit)
                .bind(unit * *qty as i64)
                .execute(&self.db)
                .await
                .unwrap();
        }
        id
    }

    async fn send(&self, method: Method, path: &str, cookie: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call(method, path, Some(cookie.to_string()), body).await
    }
}

const SIZES: [&str; 5] = ["S", "M", "L", "XL", "2XL"];

fn ids(v: &Value) -> Vec<String> {
    v["items"].as_array().map(|a| a.iter().filter_map(|m| m["id"].as_str().map(str::to_string)).collect()).unwrap_or_default()
}

#[tokio::test]
async fn saved_methods_are_tenant_scoped() {
    let Some(t) = ctx().await else { return };
    let (org_a, org_b) = (t.org().await, t.org().await);
    let (_, admin_a) = t.member(org_a, "org_admin").await;
    let (_, buyer_a) = t.member(org_a, "buyer").await;
    let (_, admin_b) = t.member(org_b, "org_admin").await;
    let pm_a = t.method(None, Some(org_a), "card", "4242", Some((12, 2031))).await;
    let pm_a2 = t.method(None, Some(org_a), "au_becs_debit", "6789", None).await;
    let pm_b = t.method(None, Some(org_b), "card", "1111", Some((1, 2032))).await;

    // Each org sees only its own; never a Stripe id.
    let (s, a) = t.get("/api/operator/payment-methods", &admin_a).await;
    assert_eq!(s, StatusCode::OK, "{a}");
    assert_eq!(ids(&a).len(), 2);
    assert!(ids(&a).contains(&pm_a.to_string()) && !ids(&a).contains(&pm_b.to_string()));
    assert_eq!(a["can_manage"], true);
    assert!(!a.to_string().contains("pm_test_") && !a.to_string().contains("cus_test_"), "stripe ids must not leak");
    let (_, b) = t.get("/api/operator/payment-methods", &admin_b).await;
    assert_eq!(ids(&b), vec![pm_b.to_string()]);

    // Buyers can see (to pay) but not manage.
    let (s, bl) = t.get("/api/operator/payment-methods", &buyer_a).await;
    assert_eq!((s, bl["can_manage"].clone()), (StatusCode::OK, json!(false)));
    let (s, e) = t.send(Method::DELETE, &format!("/api/operator/payment-methods/{pm_a}"), &buyer_a, None).await;
    assert_eq!((s, e["error"]["code"].as_str()), (StatusCode::FORBIDDEN, Some("org_admin_only")));
    let (s, _) = t.send(Method::POST, &format!("/api/operator/payment-methods/{pm_a2}/default"), &buyer_a, None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = t.send(Method::POST, "/api/operator/payment-methods/setup", &buyer_a, Some(json!({"type": "card"}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "buyer can't add");

    // Org B can't touch org A's method (404, not 403: ids don't leak existence).
    let (s, _) = t.send(Method::DELETE, &format!("/api/operator/payment-methods/{pm_a}"), &admin_b, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = t.send(Method::POST, &format!("/api/operator/payment-methods/{pm_a}/default"), &admin_b, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // …nor pay with it.
    let (_, vids) = t.product(&[(5000, 10)]).await;
    let (s, _) = t
        .send(Method::POST, "/api/operator/reorder/confirm", &admin_b, Some(json!({
            "lines": [{"variant_id": vids[0], "qty": 1}], "payment_method_id": pm_a, "idempotency_key": format!("key-{}", tag())
        })))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "org B must not charge org A's method");

    // Org admin sets default + removes (no Stripe configured → local only), all audited.
    let (s, _) = t.send(Method::POST, &format!("/api/operator/payment-methods/{pm_a2}/default"), &admin_a, None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = t.send(Method::DELETE, &format!("/api/operator/payment-methods/{pm_a2}"), &admin_a, None).await;
    assert_eq!(s, StatusCode::OK);
    let (_, a) = t.get("/api/operator/payment-methods", &admin_a).await;
    assert_eq!(ids(&a), vec![pm_a.to_string()]);
    assert_eq!(a["items"][0]["is_default"], true, "remaining method takes over as default");
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM audit_log WHERE entity_id = $1 AND action IN ('payment_method.default', 'payment_method.remove')",
    )
    .bind(org_a.to_string())
    .fetch_one(&t.db)
    .await
    .unwrap();
    assert_eq!(n, 2);
}

#[tokio::test]
async fn retail_methods_are_private_and_removal_needs_recent_auth() {
    let Some(t) = ctx().await else { return };
    let (x, _, x_cookie) = t.customer(None).await;
    let (y, _, y_cookie) = t.customer(None).await;
    let pm_x = t.method(Some(x), None, "card", "4242", Some((3, 2030))).await;
    let pm_y = t.method(Some(y), None, "card", "5555", Some((3, 2030))).await;

    let (s, b) = t.get("/api/account/payment-methods", &y_cookie).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ids(&b), vec![pm_y.to_string()]);
    let (s, _) = t.send(Method::DELETE, &format!("/api/account/payment-methods/{pm_x}"), &y_cookie, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "customer can't remove someone else's method");
    let (s, _) = t.send(Method::POST, &format!("/api/account/payment-methods/{pm_x}/default"), &y_cookie, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // Retail customers aren't operators.
    let (s, _) = t.get("/api/operator/payment-methods", &x_cookie).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // S21: last auth > 15 min → reauth_required.
    sqlx::query("UPDATE customer_sessions SET last_auth_at = now() - interval '1 hour' WHERE customer_id = $1").bind(x).execute(&t.db).await.unwrap();
    let (s, e) = t.send(Method::DELETE, &format!("/api/account/payment-methods/{pm_x}"), &x_cookie, None).await;
    assert_eq!((s, e["error"]["code"].as_str()), (StatusCode::FORBIDDEN, Some("reauth_required")));
    sqlx::query("UPDATE customer_sessions SET last_auth_at = now() WHERE customer_id = $1").bind(x).execute(&t.db).await.unwrap();
    let (s, _) = t.send(Method::DELETE, &format!("/api/account/payment-methods/{pm_x}"), &x_cookie, None).await;
    assert_eq!(s, StatusCode::OK);
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit_log WHERE action = 'payment_method.remove' AND entity_id = $1")
        .bind(x.to_string())
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn order_lists_are_tenant_scoped() {
    let Some(t) = ctx().await else { return };
    let (org_a, org_b) = (t.org().await, t.org().await);
    let (a, admin_a) = t.member(org_a, "buyer").await;
    let (b, admin_b) = t.member(org_b, "org_admin").await;
    let (_, v) = t.product(&[(5000, 50), (5000, 50)]).await;
    let order_a = t.org_order(a, org_a, &[(v[0], 12, 5000), (v[1], 6, 5000)]).await;
    let order_b = t.org_order(b, org_b, &[(v[0], 1, 5000)]).await;

    let (s, made) = t.send(Method::POST, "/api/operator/lists", &admin_a, Some(json!({"name": "Crew Uniform Pack", "from_order": order_a}))).await;
    assert_eq!(s, StatusCode::OK, "{made}");
    let list = made["id"].as_str().unwrap().to_string();
    assert_eq!(made["items"][0]["units"], 18);
    let (s, _) = t.send(Method::POST, "/api/operator/lists", &admin_a, Some(json!({"name": "crew uniform pack", "items": [{"variant_id": v[0], "qty": 1}]}))).await;
    assert_eq!(s, StatusCode::CONFLICT, "names are unique per org (case-insensitive)");
    // Org A can't seed a list from org B's order.
    let (s, _) = t.send(Method::POST, "/api/operator/lists", &admin_a, Some(json!({"name": "Theirs", "from_order": order_b}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Org B sees nothing and can't edit / delete / reorder A's list or order.
    let (_, lb) = t.get("/api/operator/lists", &admin_b).await;
    assert!(!ids(&lb).contains(&list));
    let (s, _) = t.send(Method::PUT, &format!("/api/operator/lists/{list}"), &admin_b, Some(json!({"name": "Mine now"}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = t.send(Method::DELETE, &format!("/api/operator/lists/{list}"), &admin_b, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = t.send(Method::POST, "/api/operator/reorder/review", &admin_b, Some(json!({"list_id": list}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = t.send(Method::POST, "/api/operator/reorder/review", &admin_b, Some(json!({"order_id": order_a}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Buyers (any member) manage lists; edits are audited.
    let (s, _) = t.send(Method::PUT, &format!("/api/operator/lists/{list}"), &admin_a, Some(json!({"items": [{"variant_id": v[1], "qty": 4}]}))).await;
    assert_eq!(s, StatusCode::OK);
    let (_, la) = t.get("/api/operator/lists", &admin_a).await;
    let mine = la["items"].as_array().unwrap().iter().find(|l| l["id"] == list.as_str()).unwrap().clone();
    assert_eq!((mine["units"].as_i64(), mine["items"].as_array().unwrap().len()), (Some(4), 1));
    let (s, _) = t.send(Method::DELETE, &format!("/api/operator/lists/{list}"), &admin_a, None).await;
    assert_eq!(s, StatusCode::OK);
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit_log WHERE entity_id = $1 AND action LIKE 'order_list.%'")
        .bind(org_a.to_string())
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert_eq!(n, 3);
}

#[tokio::test]
async fn reorder_review_reprices_and_checks_stock_and_moq() {
    let Some(t) = ctx().await else { return };
    let org = t.org().await;
    let (cid, cookie) = t.member(org, "org_admin").await;
    // v0 contract-priced (MOQ 5), v1 sold out, v2 short, v3 in-stock sibling.
    let (_, v) = t.product(&[(8000, 40), (8000, 0), (8000, 3), (8000, 50)]).await;
    sqlx::query("INSERT INTO org_prices (org_id, variant_id, price, moq) VALUES ($1,$2,6000,5)").bind(org).bind(v[0]).execute(&t.db).await.unwrap();
    let past = t.org_order(cid, org, &[(v[0], 6, 8000), (v[1], 2, 8000), (v[2], 5, 8000)]).await;

    let (s, r) = t.send(Method::POST, "/api/operator/reorder/review", &cookie, Some(json!({"order_id": past}))).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let line = |vid: Uuid| r["review"]["lines"].as_array().unwrap().iter().find(|l| l["variant_id"] == vid.to_string()).unwrap().clone();
    let l0 = line(v[0]);
    assert_eq!((l0["status"].as_str(), l0["unit"]["amount"].as_i64(), l0["was"]["amount"].as_i64()), (Some("ok"), Some(6000), Some(8000)), "re-priced at today's contract price");
    let l1 = line(v[1]);
    assert_eq!(l1["status"], "out_of_stock");
    let alts: Vec<&str> = l1["alternatives"].as_array().unwrap().iter().filter_map(|a| a["variant_id"].as_str()).collect();
    assert!(alts.contains(&v[3].to_string().as_str()), "same-product alternative offered");
    assert!(!alts.contains(&v[1].to_string().as_str()));
    assert_eq!(line(v[2])["status"], "insufficient_stock");
    assert_eq!(r["review"]["ok"], false);
    // Only OK lines are totalled: 6 × $60.
    assert_eq!(r["review"]["subtotal"]["amount"], 36000);

    // Edited lines: below MOQ is flagged.
    let (_, r) = t.send(Method::POST, "/api/operator/reorder/review", &cookie, Some(json!({"lines": [{"variant_id": v[0], "qty": 2}]}))).await;
    assert_eq!(r["review"]["lines"][0]["status"], "below_moq");

    // Confirm re-validates server-side (S1): bad lines are refused and nothing is created.
    let key = format!("key-{}", tag());
    let (s, e) = t
        .send(Method::POST, "/api/operator/reorder/confirm", &cookie, Some(json!({
            "lines": [{"variant_id": v[0], "qty": 6}, {"variant_id": v[1], "qty": 2}], "pay_by_invoice": true, "idempotency_key": key
        })))
        .await;
    assert_eq!((s, e["error"]["code"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("reorder_invalid")));
    // Valid lines, but this org has no invoice terms.
    let (s, e) = t
        .send(Method::POST, "/api/operator/reorder/confirm", &cookie, Some(json!({
            "lines": [{"variant_id": v[0], "qty": 6}, {"variant_id": v[3], "qty": 2}], "pay_by_invoice": true, "idempotency_key": key
        })))
        .await;
    assert_eq!(e["error"]["code"], "invoice_not_enabled", "{s}");
    // With terms, but Stripe isn't configured → graceful payments_unavailable, key freed, no order.
    sqlx::query("UPDATE orgs SET invoice_terms = 30 WHERE id = $1").bind(org).execute(&t.db).await.unwrap();
    let (s, e) = t
        .send(Method::POST, "/api/operator/reorder/confirm", &cookie, Some(json!({
            "lines": [{"variant_id": v[0], "qty": 6}], "pay_by_invoice": true, "idempotency_key": key
        })))
        .await;
    assert_eq!((s, e["error"]["code"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("payments_unavailable")));
    let (orders_n, attempts): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM orders WHERE org_id = $1 AND id <> $2), (SELECT count(*) FROM reorder_attempts WHERE org_id = $1)",
    )
    .bind(org)
    .bind(past)
    .fetch_one(&t.db)
    .await
    .unwrap();
    assert_eq!((orders_n, attempts), (0, 0));
    let (stock,): (i32,) = sqlx::query_as("SELECT stock FROM variants WHERE id = $1").bind(v[0]).fetch_one(&t.db).await.unwrap();
    assert_eq!(stock, 40, "no stock reserved");
}

#[tokio::test]
async fn reorder_confirm_is_idempotent_and_settles_once() {
    let Some(t) = ctx().await else { return };
    let org = t.org().await;
    let (cid, cookie) = t.member(org, "buyer").await;
    let (_, v) = t.product(&[(5000, 20)]).await;

    // A stored outcome is replayed for the same key (double click / retry) — no second order.
    let key = format!("key-{}", tag());
    sqlx::query("INSERT INTO reorder_attempts (customer_id, idempotency_key, org_id, status, response) VALUES ($1,$2,$3,'succeeded',$4)")
        .bind(cid)
        .bind(&key)
        .bind(org)
        .bind(json!({"status": "succeeded", "order_number": 4242}))
        .execute(&t.db)
        .await
        .unwrap();
    let body = json!({"lines": [{"variant_id": v[0], "qty": 1}], "pay_by_invoice": true, "idempotency_key": key});
    for _ in 0..2 {
        let (s, r) = t.send(Method::POST, "/api/operator/reorder/confirm", &cookie, Some(body.clone())).await;
        assert_eq!(s, StatusCode::OK, "{r}");
        assert_eq!((r["order_number"].as_i64(), r["replayed"].as_bool()), (Some(4242), Some(true)));
    }
    // In flight (claimed, no outcome yet) → 409, not a second charge.
    let key2 = format!("key-{}", tag());
    sqlx::query("INSERT INTO reorder_attempts (customer_id, idempotency_key, org_id) VALUES ($1,$2,$3)").bind(cid).bind(&key2).bind(org).execute(&t.db).await.unwrap();
    let (s, e) = t.send(Method::POST, "/api/operator/reorder/confirm", &cookie, Some(json!({"lines": [{"variant_id": v[0], "qty": 1}], "pay_by_invoice": true, "idempotency_key": key2}))).await;
    assert_eq!((s, e["error"]["code"].as_str()), (StatusCode::CONFLICT, Some("in_progress")));
    // Another org member can't replay someone else's key into their org's view.
    let (_, other) = t.member(t.org().await, "buyer").await;
    let (s, r) = t.send(Method::POST, "/api/operator/reorder/confirm", &other, Some(body.clone())).await;
    assert_ne!(r["order_number"], 4242, "keys are per customer: {s}");

    // Settlement through the shared order path: pending (stock reserved) → paid once, ledger once.
    let o = orders::NewOrder {
        customer_id: Some(cid),
        org_id: Some(org),
        email: "buyer@tenant.test".into(),
        status: "pending".into(),
        currency: "AUD".into(),
        subtotal: 10000,
        total: 10000,
        total_aud: 10000,
        net_aud: 10000,
        channel: "direct".into(),
        items: vec![orders::NewItem {
            variant_id: v[0], sku: "CT".into(), title: "Crew Tee".into(), options: json!({}), qty: 2, unit: 5000, line: 10000, sale_id: None,
        }],
        ..Default::default()
    };
    let mut tx = t.db.begin().await.unwrap();
    let (oid, number) = orders::create(&mut tx, &o, &AuditCtx::system()).await.unwrap();
    tx.commit().await.unwrap();
    let key3 = format!("key-{}", tag());
    sqlx::query("INSERT INTO reorder_attempts (customer_id, idempotency_key, org_id, order_id, status) VALUES ($1,$2,$3,$4,'pending')")
        .bind(cid).bind(&key3).bind(org).bind(oid).execute(&t.db).await.unwrap();
    // 3DS: client secret handed back, order stays pending.
    let r = reorder::settle(&t.state, oid, number, &json!({"id": "pi_x", "status": "requires_action", "client_secret": "pi_x_secret"})).await.unwrap();
    assert_eq!((r["status"].as_str(), r["client_secret"].as_str()), (Some("requires_action"), Some("pi_x_secret")));
    for _ in 0..2 {
        reorder::settle(&t.state, oid, number, &json!({"id": "pi_x", "status": "succeeded"})).await.unwrap();
    }
    let (status,): (String,) = sqlx::query_as("SELECT status FROM orders WHERE id = $1").bind(oid).fetch_one(&t.db).await.unwrap();
    assert_eq!(status, "paid");
    let (postings,): (i64,) = sqlx::query_as("SELECT count(DISTINCT at) FROM ledger_entries WHERE source_type = 'order' AND source_id = $1")
        .bind(oid.to_string())
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert_eq!(postings, 1, "revenue booked exactly once");
    let (att,): (String,) = sqlx::query_as("SELECT status FROM reorder_attempts WHERE order_id = $1").bind(oid).fetch_one(&t.db).await.unwrap();
    assert_eq!(att, "succeeded");
    // A late failure event can't un-pay it.
    reorder::fail(&t.state, oid, "late").await.unwrap();
    let (status,): (String,) = sqlx::query_as("SELECT status FROM orders WHERE id = $1").bind(oid).fetch_one(&t.db).await.unwrap();
    assert_eq!(status, "paid");

    // Decline on a second pending order → failed, stock back.
    let mut tx = t.db.begin().await.unwrap();
    let (oid2, n2) = orders::create(&mut tx, &o, &AuditCtx::system()).await.unwrap();
    tx.commit().await.unwrap();
    let (before,): (i32,) = sqlx::query_as("SELECT stock FROM variants WHERE id = $1").bind(v[0]).fetch_one(&t.db).await.unwrap();
    let r = reorder::settle(&t.state, oid2, n2, &json!({"id": "pi_y", "status": "requires_payment_method",
        "last_payment_error": {"message": "Your card was declined."}})).await.unwrap();
    assert_eq!(r["status"], "failed");
    let (after, st2): (i32, String) = sqlx::query_as("SELECT v.stock, o.status FROM variants v, orders o WHERE v.id = $1 AND o.id = $2")
        .bind(v[0]).bind(oid2).fetch_one(&t.db).await.unwrap();
    assert_eq!((after - before, st2.as_str()), (2, "failed"));
}

#[tokio::test]
async fn agents_cannot_reach_saved_methods() {
    let Some(t) = ctx().await else { return };
    // 1. Source guard: no agent / ACP / MCP module references saved methods, lists or reorder.
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut files = vec![];
    let mut stack = vec![std::path::PathBuf::from(root)];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                files.push(p);
            }
        }
    }
    let agentish = |p: &std::path::Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        s.contains("/routes/agent") || ["acp", "mcp", "agent"].iter().any(|k| p.file_stem().is_some_and(|f| f.to_string_lossy().starts_with(k)))
    };
    let checked: Vec<_> = files.iter().filter(|p| agentish(p)).collect();
    assert!(!checked.is_empty(), "agent sources found");
    for p in checked {
        let src = std::fs::read_to_string(p).unwrap();
        for banned in ["payment_methods", "order_lists", "reorder_attempts", "reorder::", "stripe_pm"] {
            assert!(!src.contains(banned), "{} references `{banned}` — saved methods must never be reachable by agents (PLAN 55)", p.display());
        }
    }

    // 2. Runtime: an operator cookie on agent endpoints never yields saved-method data.
    let org = t.org().await;
    let (_, cookie) = t.member(org, "org_admin").await;
    t.method(None, Some(org), "card", "4242", Some((12, 2031))).await;
    for path in ["/llms.txt", "/agent", "/agent/catalog.json", "/agent/policies.json"] {
        let (_, b) = t.send(Method::GET, path, &cookie, None).await;
        let s = b.to_string();
        assert!(!s.contains("pm_test_") && !s.contains("\"last4\""), "{path} leaked saved method data");
    }

    // 3. The module refuses an agent audit context outright.
    let agent = AuditCtx { actor_type: "agent", actor_id: None, actor_email: None, ip: None, user_agent: None };
    let r = std::panic::catch_unwind(|| crate::payment_methods::assert_not_agent(&agent));
    assert!(r.is_err() || r.unwrap().is_err());
}

#[tokio::test]
async fn admin_sees_methods_and_only_superadmin_removes() {
    let Some(t) = ctx().await else { return };
    let org = t.org().await;
    let pm = t.method(None, Some(org), "card", "4242", Some((12, 2031))).await;
    let admin = t.admin("admin").await;
    let sup = t.admin("superadmin").await;
    let (s, b) = t.get(&format!("/api/admin/payment-methods?org_id={org}"), &admin).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(ids(&b), vec![pm.to_string()]);
    assert_eq!(b["can_remove"], false);
    assert!(!b.to_string().contains("pm_test_"));
    let (s, _) = t.send(Method::DELETE, &format!("/api/admin/payment-methods/{pm}"), &admin, None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = t.send(Method::DELETE, &format!("/api/admin/payment-methods/{pm}"), &sup, None).await;
    assert_eq!(s, StatusCode::OK);
    let (actor,): (String,) = sqlx::query_as("SELECT actor_type FROM audit_log WHERE action = 'payment_method.remove' AND entity_id = $1")
        .bind(org.to_string())
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert_eq!(actor, "admin");
}

#[tokio::test]
async fn todo_flags_expiring_operator_cards_and_becs_failures() {
    let Some(t) = ctx().await else { return };
    let org = t.org().await;
    let now = chrono::Utc::now();
    use chrono::Datelike;
    let card = t.method(None, Some(org), "card", "4242", Some((now.month() as i32, now.year()))).await; // ends this month
    let becs = t.method(None, Some(org), "au_becs_debit", "6789", None).await;
    sqlx::query("UPDATE payment_methods SET mandate_failed_at = now(), mandate_failure = 'Account closed' WHERE id = $1").bind(becs).execute(&t.db).await.unwrap();
    let admin = t.admin("admin").await;
    // Restoring a fingerprint invalidates the 30 s To-Do cache.
    let fp = format!("operator_card_expiring:{card}:normal");
    t.send(Method::DELETE, &format!("/api/admin/todo/{fp}/dismiss"), &admin, None).await;
    let (s, b) = t.get("/api/admin/todo", &admin).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let items = b["items"].as_array().unwrap();
    let find = |src: &str, id: Uuid| items.iter().find(|i| i["source"] == src && i["entity_id"] == id.to_string()).cloned();
    assert_eq!(find("operator_card_expiring", card).expect("expiring card listed")["urgency"], "normal");
    assert_eq!(find("becs_mandate_failed", becs).expect("BECS failure listed")["urgency"], "high");
}

#[tokio::test]
async fn buy_again_adds_available_lines_only() {
    let Some(t) = ctx().await else { return };
    let (c, email, cookie) = t.customer(None).await;
    let (_, other_cookie) = {
        let (_, _, k) = t.customer(None).await;
        ((), k)
    };
    let (_, v) = t.product(&[(5000, 3), (5000, 0)]).await;
    let (oid, _) = t.order(c, &email, None, None).await;
    for (vid, qty) in [(v[0], 5), (v[1], 1)] {
        sqlx::query("INSERT INTO order_items (order_id, variant_id, sku, title, qty, unit, line) VALUES ($1,$2,'SKU','Crew Tee',$3,5000,5000)")
            .bind(oid).bind(vid).bind(qty).execute(&t.db).await.unwrap();
    }
    let (s, b) = t.send(Method::POST, &format!("/api/account/orders/{oid}/buy-again"), &cookie, None).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["added"], 1);
    let cart_qty: Vec<i64> = b["cart"]["items"].as_array().unwrap().iter().filter(|i| i["variant_id"] == v[0].to_string()).filter_map(|i| i["qty"].as_i64()).collect();
    assert_eq!(cart_qty, vec![3], "capped at stock");
    let reasons: Vec<&str> = b["skipped"].as_array().unwrap().iter().filter_map(|s| s["reason"].as_str()).collect();
    assert!(reasons.contains(&"Out of stock"));
    let (s, _) = t.send(Method::POST, &format!("/api/account/orders/{oid}/buy-again"), &other_cookie, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "can't buy again from someone else's order");
}
