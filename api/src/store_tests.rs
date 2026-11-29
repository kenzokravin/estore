//! Store settings: pause mode (PLAN 66), footer socials, cart suggestions (PLAN 67), banners (PLAN 68). Child of `tenant_tests`.

use axum::http::{Method, StatusCode};
use serde_json::json;

use super::ctx;

/// Validation + public shape only; never enables pause (that would close checkout for parallel tests).
#[tokio::test]
async fn pause_settings_validate_and_are_public() {
    let Some(t) = ctx().await else { return };
    let sup = t.admin("superadmin").await;
    let (_, before) = t.call(Method::GET, "/api/admin/settings", Some(sup.clone()), None).await;
    assert_eq!(before["pause"]["enabled"], false);

    for bad in [
        json!({"pause": {"enabled": false, "headline": "", "message": "x", "newsletter": true}}),
        json!({"pause": {"enabled": false, "headline": "x".repeat(81), "message": "", "newsletter": true}}),
        json!({"pause": {"enabled": false, "headline": "Hi", "message": "x".repeat(601), "newsletter": true}}),
        json!({"pause": {"enabled": false, "headline": "Hi", "message": "", "newsletter": true, "extra": 1}}),
    ] {
        let (s, b) = t.call(Method::PUT, "/api/admin/settings", Some(sup.clone()), Some(bad)).await;
        assert_eq!((s, b["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_pause")), "{b}");
    }

    let body = json!({"pause": {"enabled": false, "headline": "Back Soon", "message": "New drop landing.\nJoin the list.", "newsletter": true}});
    let (s, b) = t.call(Method::PUT, "/api/admin/settings", Some(sup.clone()), Some(body)).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    t.state.invalidate();
    let (_, public) = t.call(Method::GET, "/api/settings/public", None, None).await;
    assert_eq!(public["pause"]["enabled"], false);
    assert_eq!(public["pause"]["headline"], "Back Soon");
}

/// "#" placeholders survive a full settings save; real links are normalised; unsafe ones refused.
#[tokio::test]
async fn store_socials_keep_placeholders_and_refuse_unsafe_links() {
    let Some(t) = ctx().await else { return };
    let sup = t.admin("superadmin").await;
    let body = json!({"socials": {"instagram": "#", "youtube": "", "facebook": "southstar.au", "tiktok": "#"}});
    let (s, b) = t.call(Method::PUT, "/api/admin/settings", Some(sup.clone()), Some(body)).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let (_, got) = t.call(Method::GET, "/api/admin/settings", Some(sup.clone()), None).await;
    assert_eq!(got["socials"]["instagram"], "#");
    assert_eq!(got["socials"]["youtube"], "#");
    assert_eq!(got["socials"]["facebook"], "https://facebook.com/southstar.au");

    let bad = json!({"socials": {"instagram": "javascript:alert(1)", "youtube": "#", "facebook": "#", "tiktok": "#"}});
    let (s, _) = t.call(Method::PUT, "/api/admin/settings", Some(sup.clone()), Some(bad)).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    let reset = json!({"socials": {"instagram": "#", "youtube": "#", "facebook": "#", "tiktok": "#"}});
    t.call(Method::PUT, "/api/admin/settings", Some(sup), Some(reset)).await;
}

/// Enables pause, so it's ignored by default; run alone: `cargo test paused_store -- --ignored`.
#[tokio::test]
#[ignore]
async fn paused_store_refuses_checkout_and_agent_links() {
    let Some(t) = ctx().await else { return };
    let sup = t.admin("superadmin").await;
    let on = json!({"pause": {"enabled": true, "headline": "Back Soon", "message": "", "newsletter": true}});
    let (s, _) = t.call(Method::PUT, "/api/admin/settings", Some(sup.clone()), Some(on)).await;
    assert_eq!(s, StatusCode::OK);

    let (s, b) = t.call(Method::POST, "/api/checkout", None, Some(json!({"currency": "AUD"}))).await;
    let mcp = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "create_checkout", "arguments": {"items": [{"sku": "X", "qty": 1}]}}});
    let (_, m) = t.call(Method::POST, "/agent/mcp", None, Some(mcp)).await;

    let off = json!({"pause": {"enabled": false, "headline": "Back Soon", "message": "", "newsletter": true}});
    t.call(Method::PUT, "/api/admin/settings", Some(sup), Some(off)).await;

    assert_eq!((s, b["error"]["code"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("store_paused")), "{b}");
    assert!(m.to_string().contains("paused"), "{m}");
}

/// Cart "You Might Also Like" never offers what's already in the cart; no cookie → popular items, no cart created.
#[tokio::test]
async fn cart_suggestions_exclude_cart_items() {
    let Some(t) = ctx().await else { return };
    let (s, anon) = t.call(Method::GET, "/api/cart/suggestions", None, None).await;
    assert_eq!(s, StatusCode::OK, "{anon}");
    let first = anon[0]["slug"].as_str().expect("seeded catalog has suggestions").to_string();

    let (cart,): (uuid::Uuid,) = sqlx::query_as("INSERT INTO carts DEFAULT VALUES RETURNING id").fetch_one(&t.db).await.unwrap();
    sqlx::query(
        "INSERT INTO cart_items (cart_id, variant_id, qty)
         SELECT $1, v.id, 1 FROM variants v JOIN products p ON p.id = v.product_id WHERE p.slug = $2 LIMIT 1",
    )
    .bind(cart)
    .bind(&first)
    .execute(&t.db)
    .await
    .unwrap();

    let (s, b) = t.call(Method::GET, "/api/cart/suggestions?currency=AUD", Some(format!("ss_cart={cart}")), None).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let slugs: Vec<&str> = b.as_array().unwrap().iter().filter_map(|p| p["slug"].as_str()).collect();
    assert!(!slugs.is_empty() && slugs.len() <= 10, "{b}");
    assert!(!slugs.contains(&first.as_str()), "{first} is in the cart but was suggested: {slugs:?}");
    sqlx::query("DELETE FROM carts WHERE id = $1").bind(cart).execute(&t.db).await.unwrap();
}

/// Banners: validation, page order, audit, and only active ones reach public settings.
#[tokio::test]
async fn banners_validate_order_and_publish_active_only() {
    let Some(t) = ctx().await else { return };
    let sup = t.admin("superadmin").await;
    let bar = |m: &str, link: Option<&str>, bg: &str, active: bool| json!({"message": m, "link": link, "bg": bg, "animate": true, "active": active});

    for (bad, code) in [
        (json!({"items": [bar("  ", None, "#000000", true)]}), "invalid_message"),
        (json!({"items": [bar(&"x".repeat(161), None, "#000000", true)]}), "invalid_message"),
        (json!({"items": [bar("Hi", Some("javascript:alert(1)"), "#000000", true)]}), "invalid_link"),
        (json!({"items": [bar("Hi", Some("//evil.com"), "#000000", true)]}), "invalid_link"),
        (json!({"items": [bar("Hi", None, "red;background:url(x)", true)]}), "invalid_colour"),
        (json!({"items": (0..7).map(|i| bar(&format!("m{i}"), None, "#000000", true)).collect::<Vec<_>>()}), "too_many_banners"),
    ] {
        let (s, b) = t.call(Method::PUT, "/api/admin/banners", Some(sup.clone()), Some(bad)).await;
        assert_eq!((s, b["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some(code)), "{b}");
    }

    let body = json!({"items": [
        bar("  Second   in line ", Some("/sale"), "#ff4f1f", true),
        bar("Hidden one", None, "#0A0A0A", false),
        bar("Third", Some("https://example.com/x"), "#1D3C55", true),
    ]});
    let (s, b) = t.call(Method::PUT, "/api/admin/banners", Some(sup.clone()), Some(body)).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["items"][0]["message"], "Second in line");
    assert_eq!(b["items"][0]["bg"], "#FF4F1F");
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit_log WHERE action = 'banners.update'").fetch_one(&t.db).await.unwrap();
    assert!(n >= 1);

    t.state.invalidate();
    let (_, public) = t.call(Method::GET, "/api/settings/public", None, None).await;
    let msgs: Vec<&str> = public["banners"].as_array().unwrap().iter().filter_map(|b| b["message"].as_str()).collect();
    assert_eq!(msgs, ["Second in line", "Third"]);

    let (s, _) = t.call(Method::PUT, "/api/admin/banners", Some(sup), Some(json!({"items": []}))).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = t.call(Method::GET, "/api/admin/banners", None, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "unauthed admin routes stay hidden");
}

