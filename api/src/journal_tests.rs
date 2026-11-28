//! Journal archive + archived posts (PLAN 61). Child of `tenant_tests` (shares its `_test`-database
//! harness). Posts are tagged with a random tag so filters only see this run's rows.

use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

use super::{ctx, tag, Ctx};

impl Ctx {
    async fn raw_post(&self, slug: &str, status: &str, published_at: &str, tags: &[&str]) {
        sqlx::query(
            "INSERT INTO posts (slug, title, status, published_at, tags) VALUES ($1, $1, $2, $3::timestamptz, $4)",
        )
        .bind(slug)
        .bind(status)
        .bind(published_at)
        .bind(tags.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .execute(&self.db)
        .await
        .unwrap();
    }

    async fn public(&self, path: &str) -> (StatusCode, Value) {
        self.call(Method::GET, path, None, None).await
    }
}

fn slugs(v: &Value) -> Vec<String> {
    v["items"].as_array().unwrap().iter().map(|p| p["slug"].as_str().unwrap().to_string()).collect()
}

/// Count for one Sydney (year, month) in `GET /api/posts/archive`, 0 if absent.
fn month_count(archive: &Value, year: i64, month: i64) -> i64 {
    archive["years"]
        .as_array()
        .unwrap()
        .iter()
        .find(|y| y["year"] == year)
        .and_then(|y| y["months"].as_array().unwrap().iter().find(|m| m["month"] == month))
        .map_or(0, |m| m["count"].as_i64().unwrap())
}

#[tokio::test]
async fn archive_groups_by_sydney_month_and_filters() {
    let Some(t) = ctx().await else { return };
    let tg = format!("t{}", tag());
    let (_, before) = t.public("/api/posts/archive").await;

    // 2019-12-31T13:30Z = 1 Jan 2020 00:30 AEDT; 12:30Z = 31 Dec 2019 23:30 AEDT.
    let s = |k: &str| format!("{tg}-{k}");
    t.raw_post(&s("newyear"), "published", "2019-12-31T13:30:00Z", &[&tg]).await;
    t.raw_post(&s("nye"), "published", "2019-12-31T12:30:00Z", &[&tg]).await;
    t.raw_post(&s("old"), "archived", "2020-01-15T00:00:00Z", &[&tg, "history"]).await;
    t.raw_post(&s("draft"), "draft", "2020-01-10T00:00:00Z", &[&tg]).await;
    t.raw_post(&s("future"), "published", "2099-01-01T00:00:00Z", &[&tg]).await;
    t.state.invalidate();

    let (st, jan) = t.public(&format!("/api/posts?year=2020&month=1&tag={tg}&include_archived=true")).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(slugs(&jan), vec![s("old"), s("newyear")]);
    assert_eq!(jan["total"], 2);
    assert_eq!(jan["items"][0]["archived"], true);
    assert_eq!(jan["items"][1]["archived"], false);

    let (_, jan_live) = t.public(&format!("/api/posts?year=2020&month=1&tag={tg}")).await;
    assert_eq!(slugs(&jan_live), vec![s("newyear")], "archived excluded unless include_archived");

    let (_, dec) = t.public(&format!("/api/posts?year=2019&month=12&tag={tg}&include_archived=true")).await;
    assert_eq!(slugs(&dec), vec![s("nye")], "Sydney month bounds, not UTC");

    let (_, y2020) = t.public(&format!("/api/posts?year=2020&tag={tg}&include_archived=1")).await;
    assert_eq!(y2020["total"], 2);

    let (_, all) = t.public(&format!("/api/posts?tag={tg}&include_archived=true&per_page=1&page=2")).await;
    assert_eq!((all["total"].as_i64(), slugs(&all)), (Some(3), vec![s("newyear")]), "paged, newest first");

    let (_, after) = t.public("/api/posts/archive").await;
    assert_eq!(month_count(&after, 2020, 1) - month_count(&before, 2020, 1), 2);
    assert_eq!(month_count(&after, 2019, 12) - month_count(&before, 2019, 12), 1);
    let tags = after["tags"].as_array().unwrap();
    assert!(tags.contains(&json!({ "tag": tg, "count": 3 })), "draft + future posts don't count");
    let y = after["years"].as_array().unwrap();
    assert!(y.windows(2).all(|w| w[0]["year"].as_i64() > w[1]["year"].as_i64()), "years newest first");

    for bad in ["year=1999", "year=abc", "year=2020&month=13", "month=4", "include_archived=maybe", "year=2020&month=0"] {
        let (st, body) = t.public(&format!("/api/posts?{bad}")).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(body["error"]["code"], "invalid_filter", "{bad}");
    }
}

#[tokio::test]
async fn archived_post_leaves_feeds_but_stays_live() {
    let Some(t) = ctx().await else { return };
    let admin = t.admin("admin").await;
    let tg = format!("t{}", tag());
    let yesterday = (chrono::Utc::now() - chrono::Duration::days(1)).to_rfc3339();
    let (st, created) = t
        .call(
            Method::POST,
            "/api/admin/posts",
            Some(admin.clone()),
            Some(json!({ "title": format!("Archive Me {tg}"), "status": "published", "publish_at": yesterday, "tags": [tg] })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{created}");
    let id = created["id"].as_str().unwrap().to_string();
    let slug = created["slug"].as_str().unwrap().to_string();

    let (_, live) = t.public(&format!("/api/posts?tag={tg}")).await;
    assert_eq!(slugs(&live), vec![slug.clone()]);

    let (st, archived) = t.call(Method::POST, &format!("/api/admin/posts/{id}/archive"), Some(admin.clone()), None).await;
    assert_eq!(st, StatusCode::OK, "{archived}");
    assert_eq!(archived["status"], "archived");
    assert_eq!(archived["publish_at"], created["publish_at"], "keeps its date");

    // Main list (also what RSS, home and Keep Reading read) drops it; the archive keeps it; the URL works.
    let (_, main) = t.public(&format!("/api/posts?tag={tg}")).await;
    assert!(slugs(&main).is_empty());
    let (_, arch) = t.public(&format!("/api/posts?tag={tg}&include_archived=true")).await;
    assert_eq!(slugs(&arch), vec![slug.clone()]);
    assert_eq!(arch["items"][0]["archived"], true);
    let (st, post) = t.public(&format!("/api/posts/{slug}")).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(post["archived"], true);

    let (_, rows) = t.get(&format!("/api/admin/posts?status=archived&q=Archive%20Me%20{tg}"), &admin).await;
    assert_eq!(rows["total"], 1);
    assert_eq!(rows["counts"]["archived"], 1);
    assert_eq!(rows["items"][0]["id"], id.as_str());
    let (_, pub_rows) = t.get(&format!("/api/admin/posts?status=published&q=Archive%20Me%20{tg}"), &admin).await;
    assert_eq!(pub_rows["total"], 0);
    let (st, _) = t.get("/api/admin/posts?status=nope", &admin).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, again) = t.call(Method::POST, &format!("/api/admin/posts/{id}/archive"), Some(admin.clone()), None).await;
    assert_eq!((st, again["error"]["code"].as_str()), (StatusCode::CONFLICT, Some("not_published")));

    let (st, back) = t.call(Method::POST, &format!("/api/admin/posts/{id}/unarchive"), Some(admin.clone()), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(back["status"], "published");
    let (_, main) = t.public(&format!("/api/posts?tag={tg}")).await;
    assert_eq!(slugs(&main), vec![slug.clone()]);

    let actor = t.admin_id(&admin).await;
    let (actions,): (Vec<String>,) = sqlx::query_as(
        "SELECT array_agg(action ORDER BY at) FROM audit_log WHERE entity_type = 'post' AND entity_id = $1 AND actor_id = $2",
    )
    .bind(&id)
    .bind(actor)
    .fetch_one(&t.db)
    .await
    .unwrap();
    assert_eq!(actions, vec!["post.create", "post.archive", "post.unarchive"]);

    // Editor save with status archived is audited as an archive too.
    let mut body = back.clone();
    body["status"] = json!("archived");
    for k in ["created_at", "updated_at", "seo_title", "seo_description", "og_image"] {
        body.as_object_mut().unwrap().remove(k);
    }
    let (st, saved) = t.call(Method::PUT, &format!("/api/admin/posts/{id}"), Some(admin.clone()), Some(body)).await;
    assert_eq!((st, saved["status"].as_str()), (StatusCode::OK, Some("archived")), "{saved}");
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM audit_log WHERE entity_id = $1 AND action = 'post.archive'")
        .bind(&id)
        .fetch_one(&t.db)
        .await
        .unwrap();
    assert_eq!(n, 2);

    // Drafts can't be archived; journal route slugs are reserved.
    let (_, draft) = t
        .call(Method::POST, "/api/admin/posts", Some(admin.clone()), Some(json!({ "title": format!("Draft {tg}"), "tags": [tg] })))
        .await;
    let (st, _) = t.call(Method::POST, &format!("/api/admin/posts/{}/archive", draft["id"].as_str().unwrap()), Some(admin.clone()), None).await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (st, r) = t.call(Method::POST, "/api/admin/posts", Some(admin.clone()), Some(json!({ "title": "x", "slug": "archive" }))).await;
    assert_eq!((st, r["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("reserved_slug")));
    let (st, r) = t
        .call(Method::POST, "/api/admin/posts", Some(admin), Some(json!({ "title": format!("Never {tg}"), "status": "archived" })))
        .await;
    assert_eq!((st, r["error"]["code"].as_str()), (StatusCode::BAD_REQUEST, Some("archive_unpublished")));
}
