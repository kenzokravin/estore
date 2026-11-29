//! Shop All category strip (PLAN 62). Child of `tenant_tests` (shares its `_test`-database harness).
//! The strip is one global list, so this is the only test that writes it.

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use uuid::Uuid;

use super::{ctx, tag};

#[tokio::test]
async fn admin_curates_strip_and_public_sees_active_stocked_tiles() {
    let Some(t) = ctx().await else { return };
    let tg = tag();
    let mut coll = Vec::new();
    for (i, with_product) in [true, true, false].into_iter().enumerate() {
        let (cid,): (Uuid,) = sqlx::query_as("INSERT INTO collections (slug, title) VALUES ($1, $1) RETURNING id")
            .bind(format!("sc{i}-{tg}"))
            .fetch_one(&t.db)
            .await
            .unwrap();
        if with_product {
            let (pid,): (Uuid,) = sqlx::query_as("INSERT INTO products (slug, title, status) VALUES ($1, 'Tile Tee', 'active') RETURNING id")
                .bind(format!("sc-p{i}-{tg}"))
                .fetch_one(&t.db)
                .await
                .unwrap();
            sqlx::query("INSERT INTO collection_products (collection_id, product_id) VALUES ($1, $2)")
                .bind(cid)
                .bind(pid)
                .execute(&t.db)
                .await
                .unwrap();
        }
        coll.push(cid);
    }

    // Unauthed admin → 404 (admin is hidden).
    let (s, _) = t.call(Method::GET, "/api/admin/shop-categories", None, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    let admin = t.admin("admin").await;
    let img = json!({"url": "/uploads/2026/11/x.jpg", "alt": "Jackets", "width": 800, "height": 1000, "srcset": null});
    let body = json!({"items": [
        {"collection_id": coll[1], "label": "Jackets", "image": img},
        {"collection_id": coll[0]},
        {"collection_id": coll[2]},                      // no active product → hidden publicly
    ]});
    let (s, saved) = t.call(Method::PUT, "/api/admin/shop-categories", Some(admin.clone()), Some(body)).await;
    assert_eq!(s, StatusCode::OK, "{saved}");
    assert_eq!(saved["items"].as_array().unwrap().len(), 3);

    let slugs = |v: &Value| v["items"].as_array().unwrap().iter().map(|i| i["slug"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let (_, public) = t.call(Method::GET, "/api/shop/categories", None, None).await;
    assert_eq!(slugs(&public), vec![format!("sc1-{tg}"), format!("sc0-{tg}")], "admin order, stocked only");
    assert_eq!(public["items"][0]["label"], "Jackets");
    assert_eq!(public["items"][0]["image"]["url"], "/uploads/2026/11/x.jpg");
    assert_eq!(public["items"][1]["label"], format!("sc0-{tg}"), "label falls back to collection title");

    // Deactivate + reorder; the admin write drops the public cache.
    let body = json!({"items": [{"collection_id": coll[0]}, {"collection_id": coll[1], "active": false}]});
    let (s, _) = t.call(Method::PUT, "/api/admin/shop-categories", Some(admin.clone()), Some(body)).await;
    assert_eq!(s, StatusCode::OK);
    let (_, public) = t.call(Method::GET, "/api/shop/categories", None, None).await;
    assert_eq!(slugs(&public), vec![format!("sc0-{tg}")]);

    // Validation: duplicates, unsafe image URLs, unknown collections.
    for (bad, code) in [
        (json!({"items": [{"collection_id": coll[0]}, {"collection_id": coll[0]}]}), "duplicate_category"),
        (json!({"items": [{"collection_id": coll[0], "image": {"url": "javascript:alert(1)", "alt": "", "width": 1, "height": 1, "srcset": null}}]}), "invalid_image"),
        (json!({"items": [{"collection_id": Uuid::new_v4()}]}), "unknown_collection"),
    ] {
        let (s, b) = t.call(Method::PUT, "/api/admin/shop-categories", Some(admin.clone()), Some(bad)).await;
        assert_eq!((s, b["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some(code)), "{b}");
    }

    // Audited.
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit_log WHERE action = 'shop_categories.update' AND at > now() - interval '1 minute'")
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert!(n >= 2);

    sqlx::query("DELETE FROM collections WHERE slug LIKE $1").bind(format!("sc_-{tg}")).execute(&t.db).await.unwrap();
}

/// A real admin path with the wrong method must look like any unknown path (404, not 405).
#[tokio::test]
async fn admin_wrong_method_is_404() {
    let Some(t) = ctx().await else { return };
    let (s, _) = t.call(Method::GET, "/api/admin/login", None, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = t.call(Method::DELETE, "/api/admin/shop-categories", Some(t.admin("admin").await), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}
