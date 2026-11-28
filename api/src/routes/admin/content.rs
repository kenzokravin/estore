//! Admin: journal posts, pages (about etc.), image uploads.

use axum::{
    extract::{Multipart, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{de::IgnoredAny, Deserialize};
use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{
    catalog::{slugify, SeoIn},
    ok, PageQ,
};
use crate::{
    audit,
    auth::AdminUser,
    catalog::rich,
    error::{AppError, AppResult},
    sigv4,
    state::AppState,
};


pub fn router() -> Router<AppState> {
    Router::new()
        .route("/posts", get(list_posts).post(create_post))
        .route("/posts/{id}", get(get_post).put(update_post).delete(delete_post))
        .route("/posts/{id}/archive", post(archive_post))
        .route("/posts/{id}/unarchive", post(unarchive_post))
        .route("/pages", get(list_pages).post(create_page))
        .route("/pages/{id}", get(get_page).put(update_page).delete(delete_page))
        .route("/uploads", post(upload).layer(axum::extract::DefaultBodyLimit::max(MAX_UPLOAD + 64 * 1024)))
}

async fn snapshot(conn: &mut PgConnection, table: &str, id: Uuid) -> AppResult<Value> {
    let (v,): (Value,) = sqlx::query_as(&format!("SELECT to_jsonb(t) FROM {table} t WHERE id = $1"))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(v)
}

// ── posts ──────────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PostIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "created_at")]
    _created_at: Option<IgnoredAny>,
    #[serde(default, rename = "updated_at")]
    _updated_at: Option<IgnoredAny>,

    #[serde(default)]
    slug: String,
    title: String,
    #[serde(default)]
    excerpt: String,
    body_json: Option<Value>,
    #[serde(default)]
    body_html: String,
    cover: Option<Value>,
    #[serde(default)]
    tags: Vec<String>,
    author: Option<String>,
    #[serde(default = "draft")]
    status: String,
    #[serde(alias = "publish_at")]
    published_at: Option<DateTime<Utc>>,
    seo_title: Option<String>,
    seo_description: Option<String>,
    og_image: Option<String>,
    seo: Option<SeoIn>,
}

fn draft() -> String {
    "draft".into()
}

/// Admin UI shape: `publish_at`, nested `seo`, `scheduled` when published with a future date.
fn post_out(mut v: Value) -> Value {
    let future = v["published_at"]
        .as_str()
        .and_then(|d| DateTime::parse_from_rfc3339(d).ok())
        .is_some_and(|d| d > Utc::now());
    if v["status"] == "published" && future {
        v["status"] = json!("scheduled");
    }
    v["publish_at"] = v["published_at"].clone();
    if v.get("seo_title").is_some() {
        v["seo"] = json!({
            "title": v["seo_title"].as_str().unwrap_or_default(),
            "description": v["seo_description"].as_str().unwrap_or_default(),
            "og_image": v["og_image"],
        });
    }
    v
}

/// Editor payload: only `publish_at` (avoids the `published_at` alias colliding on round-trip).
fn post_detail(v: Value) -> Value {
    let mut v = post_out(v);
    if let Some(o) = v.as_object_mut() {
        o.remove("published_at");
    }
    v
}

/// Admin list status filter → static SQL (`scheduled` = published with a future date). `None` = all.
fn status_sql(status: Option<&str>) -> AppResult<&'static str> {
    Ok(match status.unwrap_or("") {
        "" | "all" => "true",
        "draft" => "status = 'draft'",
        "archived" => "status = 'archived'",
        "published" => "(status = 'published' AND (published_at IS NULL OR published_at <= now()))",
        "scheduled" => "(status = 'published' AND published_at > now())",
        _ => return Err(AppError::bad("invalid_status", "status must be all, published, draft, archived or scheduled")),
    })
}

async fn list_posts(State(st): State<AppState>, a: AdminUser, Query(q): Query<PageQ>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let cond = status_sql(q.status.as_deref())?;
    let rows: Vec<(Value,)> = sqlx::query_as(&format!(
        "SELECT jsonb_build_object('id', id, 'slug', slug, 'title', title, 'status', status, 'published_at', published_at,
                'tags', tags, 'author', author, 'updated_at', updated_at, 'cover', cover)
         FROM posts WHERE ($1::text IS NULL OR title ILIKE $1) AND {cond}
         ORDER BY COALESCE(published_at, updated_at) DESC LIMIT $2 OFFSET $3"
    ))
    .bind(q.like())
    .bind(q.limit())
    .bind(q.offset())
    .fetch_all(&st.db)
    .await?;
    // Filter-chip counts (search applied, status not) in one pass; `total` = the selected status.
    let (all, published, draft, archived, scheduled): (i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*),
                count(*) FILTER (WHERE status = 'published' AND (published_at IS NULL OR published_at <= now())),
                count(*) FILTER (WHERE status = 'draft'),
                count(*) FILTER (WHERE status = 'archived'),
                count(*) FILTER (WHERE status = 'published' AND published_at > now())
         FROM posts WHERE ($1::text IS NULL OR title ILIKE $1)",
    )
    .bind(q.like())
    .fetch_one(&st.db)
    .await?;
    let total = match q.status.as_deref().unwrap_or("") {
        "published" => published,
        "draft" => draft,
        "archived" => archived,
        "scheduled" => scheduled,
        _ => all,
    };
    Ok(Json(json!({
        "items": rows.into_iter().map(|r| post_out(r.0)).collect::<Vec<_>>(),
        "total": total,
        "counts": { "all": all, "published": published, "draft": draft, "archived": archived, "scheduled": scheduled },
    })))
}

async fn get_post(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut c = st.db.acquire().await?;
    Ok(Json(post_detail(snapshot(&mut c, "posts", id).await?)))
}

async fn upsert_post(st: &AppState, a: &AdminUser, id: Option<Uuid>, mut p: PostIn) -> AppResult<Value> {
    a.require_admin()?;
    // "scheduled" = published with a future date.
    if p.status == "scheduled" {
        if p.published_at.is_none_or(|d| d <= Utc::now()) {
            return Err(AppError::bad("schedule_date", "Pick a future publish date"));
        }
        p.status = "published".into();
    }
    if let Some(seo) = p.seo.take() {
        p.seo_title = seo.title.filter(|s| !s.trim().is_empty());
        p.seo_description = seo.description.filter(|s| !s.trim().is_empty());
        p.og_image = seo.og_image.filter(|s| !s.trim().is_empty());
    }
    let slug = slugify(if p.slug.is_empty() { &p.title } else { &p.slug });
    if slug.is_empty() || !["draft", "published", "archived"].contains(&p.status.as_str()) {
        return Err(AppError::bad("invalid_post", "Title and a valid status are required"));
    }
    // `/journal/archive` and `/journal/tag/*` are routes, not posts.
    if RESERVED_SLUGS.contains(&slug.as_str()) {
        return Err(AppError::bad("reserved_slug", "That slug is used by the journal itself — pick another"));
    }
    // Archived = was published: it keeps its date and URL, so it needs a past publish date.
    if p.status == "archived" && p.published_at.is_none_or(|d| d > Utc::now()) {
        return Err(AppError::bad("archive_unpublished", "Only posts with a past publish date can be archived"));
    }
    if p.cover.as_ref().is_some_and(|c| c["alt"].as_str().unwrap_or_default().trim().is_empty()) {
        return Err(AppError::bad("alt_required", "Cover image needs alt text"));
    }
    // Publishing without a date = now; future date = scheduled.
    let published_at = match (&*p.status, p.published_at) {
        ("published", None) => Some(Utc::now()),
        (_, d) => d,
    };
    let body_html = rich(&st.db, &p.body_html).await?;
    let mut tx = st.db.begin().await?;
    let before = match id {
        Some(id) => Some(snapshot(&mut tx, "posts", id).await?),
        None => None,
    };
    let (pid,): (Uuid,) = sqlx::query_as(
        "INSERT INTO posts (id, slug, title, excerpt, body_json, body_html, cover, tags, author, status, published_at, seo_title, seo_description, og_image)
         VALUES (COALESCE($1, gen_random_uuid()), $2,$3,$4,$5,$6,$7,$8,COALESCE($9,'Southstar'),$10,$11,$12,$13,$14)
         ON CONFLICT (id) DO UPDATE SET slug = EXCLUDED.slug, title = EXCLUDED.title, excerpt = EXCLUDED.excerpt,
           body_json = EXCLUDED.body_json, body_html = EXCLUDED.body_html, cover = EXCLUDED.cover, tags = EXCLUDED.tags,
           author = EXCLUDED.author, status = EXCLUDED.status, published_at = EXCLUDED.published_at, seo_title = EXCLUDED.seo_title,
           seo_description = EXCLUDED.seo_description, og_image = EXCLUDED.og_image, updated_at = now()
         RETURNING id",
    )
    .bind(id)
    .bind(&slug)
    .bind(p.title.trim())
    .bind(p.excerpt.trim())
    .bind(&p.body_json)
    .bind(&body_html)
    .bind(&p.cover)
    .bind(&p.tags)
    .bind(&p.author)
    .bind(&p.status)
    .bind(published_at)
    .bind(&p.seo_title)
    .bind(&p.seo_description)
    .bind(&p.og_image)
    .fetch_one(&mut *tx)
    .await?;
    let after = snapshot(&mut tx, "posts", pid).await?;
    let action = match (&before, after["status"].as_str()) {
        (None, _) => "post.create",
        (Some(b), Some("archived")) if b["status"] != "archived" => "post.archive",
        (Some(b), Some(_)) if b["status"] == "archived" && after["status"] != "archived" => "post.unarchive",
        (Some(b), Some("published")) if b["status"] != "published" => "post.publish",
        _ => "post.update",
    };
    audit::record(&mut tx, &a.ctx(), action, "post", Some(pid.to_string()), before, Some(after.clone())).await?;
    tx.commit().await?;
    Ok(post_detail(after))
}

async fn create_post(State(st): State<AppState>, a: AdminUser, Json(p): Json<PostIn>) -> AppResult<Json<Value>> {
    Ok(Json(upsert_post(&st, &a, None, p).await?))
}

async fn update_post(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(p): Json<PostIn>) -> AppResult<Json<Value>> {
    Ok(Json(upsert_post(&st, &a, Some(id), p).await?))
}

const RESERVED_SLUGS: [&str; 2] = ["archive", "tag"];

/// Row action: archive (published → archived) / unarchive (archived → published). The post keeps its
/// date + URL. Audited `post.archive` / `post.unarchive`; public caches drop via `invalidate_on_write`.
async fn set_archived(st: &AppState, a: &AdminUser, id: Uuid, archive: bool) -> AppResult<Value> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    let before = snapshot(&mut tx, "posts", id).await?;
    let (from, to, action) = if archive { ("published", "archived", "post.archive") } else { ("archived", "published", "post.unarchive") };
    let updated = sqlx::query(
        "UPDATE posts SET status = $2, updated_at = now()
         WHERE id = $1 AND status = $3 AND published_at IS NOT NULL AND published_at <= now()",
    )
    .bind(id)
    .bind(to)
    .bind(from)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(if archive {
            AppError::Conflict("not_published", "Only live published posts can be archived".into())
        } else {
            AppError::Conflict("not_archived", "This post isn't archived".into())
        });
    }
    let after = snapshot(&mut tx, "posts", id).await?;
    audit::record(&mut tx, &a.ctx(), action, "post", Some(id.to_string()), Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    Ok(post_detail(after))
}

async fn archive_post(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    Ok(Json(set_archived(&st, &a, id, true).await?))
}

async fn unarchive_post(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    Ok(Json(set_archived(&st, &a, id, false).await?))
}

async fn delete_post(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    let before = snapshot(&mut tx, "posts", id).await?;
    sqlx::query("DELETE FROM posts WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "post.delete", "post", Some(id.to_string()), Some(before), None).await?;
    tx.commit().await?;
    Ok(ok())
}

// ── pages ──────────────────────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageIn {
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "updated_at")]
    _updated_at: Option<IgnoredAny>,

    #[serde(default)]
    slug: String,
    title: String,
    body_json: Option<Value>,
    #[serde(default)]
    body_html: String,
    seo_title: Option<String>,
    seo_description: Option<String>,
    seo: Option<SeoIn>,
}

/// Page ref in the URL may be a uuid or a slug (admin UI uses slugs).
async fn page_id(conn: &mut PgConnection, key: &str) -> AppResult<Option<Uuid>> {
    if let Ok(id) = key.parse::<Uuid>() {
        return Ok(Some(id));
    }
    let row: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM pages WHERE slug = $1").bind(key).fetch_optional(&mut *conn).await?;
    Ok(row.map(|r| r.0))
}

fn page_out(mut v: Value) -> Value {
    v["seo"] = json!({
        "title": v["seo_title"].as_str().unwrap_or_default(),
        "description": v["seo_description"].as_str().unwrap_or_default(),
        "og_image": null,
    });
    v
}

async fn list_pages(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT jsonb_build_object('id', id, 'slug', slug, 'title', title, 'updated_at', updated_at) FROM pages ORDER BY slug",
    )
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn get_page(State(st): State<AppState>, a: AdminUser, Path(key): Path<String>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut c = st.db.acquire().await?;
    let id = page_id(&mut c, &key).await?.ok_or(AppError::NotFound)?;
    Ok(Json(page_out(snapshot(&mut c, "pages", id).await?)))
}

async fn upsert_page(st: &AppState, a: &AdminUser, id: Option<Uuid>, mut p: PageIn) -> AppResult<Value> {
    a.require_admin()?;
    if let Some(seo) = p.seo.take() {
        p.seo_title = seo.title.filter(|s| !s.trim().is_empty());
        p.seo_description = seo.description.filter(|s| !s.trim().is_empty());
    }
    let body_html = rich(&st.db, &p.body_html).await?;
    let slug = slugify(if p.slug.is_empty() { &p.title } else { &p.slug });
    if slug.is_empty() {
        return Err(AppError::bad("invalid_page", "Title is required"));
    }
    let mut tx = st.db.begin().await?;
    let before = match id {
        Some(id) => Some(snapshot(&mut tx, "pages", id).await?),
        None => None,
    };
    let (pid,): (Uuid,) = sqlx::query_as(
        "INSERT INTO pages (id, slug, title, body_json, body_html, seo_title, seo_description)
         VALUES (COALESCE($1, gen_random_uuid()), $2,$3,$4,$5,$6,$7)
         ON CONFLICT (id) DO UPDATE SET slug = EXCLUDED.slug, title = EXCLUDED.title, body_json = EXCLUDED.body_json,
           body_html = EXCLUDED.body_html, seo_title = EXCLUDED.seo_title, seo_description = EXCLUDED.seo_description, updated_at = now()
         RETURNING id",
    )
    .bind(id)
    .bind(&slug)
    .bind(p.title.trim())
    .bind(&p.body_json)
    .bind(&body_html)
    .bind(&p.seo_title)
    .bind(&p.seo_description)
    .fetch_one(&mut *tx)
    .await?;
    let after = snapshot(&mut tx, "pages", pid).await?;
    let action = if before.is_some() { "page.update" } else { "page.create" };
    audit::record(&mut tx, &a.ctx(), action, "page", Some(pid.to_string()), before, Some(after.clone())).await?;
    tx.commit().await?;
    Ok(page_out(after))
}

async fn create_page(State(st): State<AppState>, a: AdminUser, Json(p): Json<PageIn>) -> AppResult<Json<Value>> {
    Ok(Json(upsert_page(&st, &a, None, p).await?))
}

/// PUT by uuid or slug; an unknown slug creates the page (admin edits fixed pages like `shipping`).
async fn update_page(State(st): State<AppState>, a: AdminUser, Path(key): Path<String>, Json(mut p): Json<PageIn>) -> AppResult<Json<Value>> {
    let mut c = st.db.acquire().await?;
    let id = page_id(&mut c, &key).await?;
    drop(c);
    if id.is_none() && p.slug.is_empty() {
        p.slug = key;
    }
    Ok(Json(upsert_page(&st, &a, id, p).await?))
}

async fn delete_page(State(st): State<AppState>, a: AdminUser, Path(key): Path<String>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut tx = st.db.begin().await?;
    let id = page_id(&mut tx, &key).await?.ok_or(AppError::NotFound)?;
    let before = snapshot(&mut tx, "pages", id).await?;
    sqlx::query("DELETE FROM pages WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "page.delete", "page", Some(id.to_string()), Some(before), None).await?;
    tx.commit().await?;
    Ok(ok())
}

// ── uploads ────────────────────────────────────────────────────

const MAX_UPLOAD: usize = 10 * 1024 * 1024;
const MAX_PIXELS: u64 = 40_000_000;
const WIDTHS: [u32; 3] = [640, 1280, 1920];

/// Re-encoded output: (key suffix, bytes, content type, width, height).
type Rendition = (String, Vec<u8>, &'static str, u32, u32);

/// Decode by magic bytes (JPEG/PNG/WebP only — no SVG, S11), strip metadata by re-encoding,
/// and emit responsive widths. CPU-bound → run on the blocking pool.
fn process_image(bytes: Vec<u8>) -> Result<Vec<Rendition>, AppError> {
    use image::{codecs::jpeg::JpegEncoder, ImageFormat, ImageReader};
    let fmt = image::guess_format(&bytes).map_err(|_| AppError::bad("bad_type", "Upload a JPG, PNG or WebP image"))?;
    if !matches!(fmt, ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP) {
        return Err(AppError::bad("bad_type", "Upload a JPG, PNG or WebP image"));
    }
    let (w, h) = imagesize::blob_size(&bytes)
        .map(|s| (s.width as u64, s.height as u64))
        .map_err(|_| AppError::bad("bad_image", "Couldn't read that image"))?;
    if w * h > MAX_PIXELS {
        return Err(AppError::bad("too_large", "Image dimensions are too large"));
    }
    let mut reader = ImageReader::with_format(std::io::Cursor::new(&bytes), fmt);
    reader.no_limits();
    let img = reader.decode().map_err(|_| AppError::bad("bad_image", "Couldn't read that image"))?;
    let alpha = img.color().has_alpha();
    let mut out = vec![];
    let mut widths: Vec<u32> = WIDTHS.iter().copied().filter(|x| *x < img.width()).collect();
    widths.push(img.width().min(2400));
    widths.dedup();
    for tw in widths {
        let r = if tw < img.width() { img.resize(tw, u32::MAX, image::imageops::FilterType::CatmullRom) } else { img.clone() };
        let mut buf = vec![];
        let (ext, ct) = if alpha {
            r.write_to(&mut std::io::Cursor::new(&mut buf), ImageFormat::Png).map_err(anyhow::Error::from)?;
            ("png", "image/png")
        } else {
            JpegEncoder::new_with_quality(&mut buf, 85).encode_image(&r.to_rgb8()).map_err(anyhow::Error::from)?;
            ("jpg", "image/jpeg")
        };
        out.push((format!("-{}.{ext}", r.width()), buf, ct, r.width(), r.height()));
    }
    Ok(out)
}

async fn store(st: &AppState, key: &str, bytes: Vec<u8>, ct: &str) -> AppResult<String> {
    match &st.cfg.s3 {
        Some(s3) => {
            let target: url::Url = format!("{}/{}/{}", s3.endpoint.trim_end_matches('/'), s3.bucket, key)
                .parse()
                .map_err(anyhow::Error::from)?;
            let cache = "public, max-age=31536000, immutable";
            // S23: documents download, never render inline on the media origin.
            let disposition = if ct == "application/pdf" { "attachment; filename=\"receipt.pdf\"" } else { "inline" };
            let signed = sigv4::sign(
                "PUT",
                &target,
                &s3.region,
                "s3",
                &bytes,
                &[("cache-control", cache), ("content-disposition", disposition), ("content-type", ct), ("x-amz-acl", "public-read")],
                &s3.access_key,
                &s3.secret_key,
            );
            let mut req = st
                .http
                .put(target.clone())
                .header("content-type", ct)
                .header("x-amz-acl", "public-read")
                .header("cache-control", cache)
                .header("content-disposition", disposition)
                .body(bytes);
            for (k, v) in signed.headers {
                req = req.header(k, v);
            }
            let res = req.send().await.map_err(anyhow::Error::from)?;
            if !res.status().is_success() {
                let t = res.text().await.unwrap_or_default();
                return Err(anyhow::anyhow!("s3 upload failed: {t}").into());
            }
            Ok(match &st.cfg.media_base_url {
                Some(base) => format!("{}/{key}", base.trim_end_matches('/')),
                None => target.to_string(),
            })
        }
        None => {
            let path = std::path::Path::new(&st.cfg.upload_dir).join(key);
            if let Some(dir) = path.parent() {
                tokio::fs::create_dir_all(dir).await.map_err(anyhow::Error::from)?;
            }
            tokio::fs::write(&path, &bytes).await.map_err(anyhow::Error::from)?;
            Ok(format!("/api/uploads/{key}"))
        }
    }
}

/// Multipart `file` (+ optional `alt`) → `Image` with `srcset`. Keys are random UUIDs (no user paths).
async fn upload(State(st): State<AppState>, a: AdminUser, mut mp: Multipart) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut file: Option<Vec<u8>> = None;
    let mut alt = String::new();
    while let Some(field) = mp.next_field().await.map_err(|e| AppError::bad("bad_upload", e.to_string()))? {
        match field.name() {
            Some("file") => {
                let bytes = field.bytes().await.map_err(|_| AppError::bad("too_large", "Images must be under 10 MB"))?;
                file = Some(bytes.to_vec());
            }
            Some("alt") => alt = field.text().await.unwrap_or_default().chars().take(300).collect(),
            _ => {}
        }
    }
    let bytes = file.ok_or_else(|| AppError::bad("no_file", "Attach an image"))?;
    if bytes.len() > MAX_UPLOAD {
        return Err(AppError::bad("too_large", "Images must be under 10 MB"));
    }
    // S23: PDF receipts. Screened for active content (incl. inside compressed object streams), stored
    // under a random key (the original filename is never used) and always served as an attachment.
    if crate::pdf::is_pdf(&bytes) {
        let size = bytes.len();
        let screened = tokio::task::spawn_blocking(move || crate::pdf::screen(&bytes).map(|_| bytes)).await.map_err(anyhow::Error::from)?;
        let bytes = match screened {
            Ok(b) => b,
            Err(r) => {
                let mut tx = st.db.begin().await?;
                audit::record(&mut tx, &a.ctx(), "upload.rejected", "upload", None, None,
                    Some(json!({"kind": "pdf", "reason": format!("{r:?}"), "bytes": size}))).await?;
                tx.commit().await?;
                return Err(AppError::bad("pdf_rejected", r.message()));
            }
        };
        let key = format!("{}/{}.pdf", Utc::now().format("%Y/%m"), Uuid::new_v4());
        let url = store(&st, &key, bytes, "application/pdf").await?;
        let out = json!({ "url": url, "kind": "pdf", "bytes": size });
        let mut tx = st.db.begin().await?;
        audit::record(&mut tx, &a.ctx(), "upload.create", "upload", Some(key), None, Some(out.clone())).await?;
        tx.commit().await?;
        return Ok(Json(out));
    }
    let renditions = tokio::task::spawn_blocking(move || process_image(bytes)).await.map_err(anyhow::Error::from)??;
    let base = format!("{}/{}", Utc::now().format("%Y/%m"), Uuid::new_v4());
    let mut srcset = vec![];
    let mut main = None;
    for (suffix, data, ct, w, h) in renditions {
        let url = store(&st, &format!("{base}{suffix}"), data, ct).await?;
        srcset.push(format!("{url} {w}w"));
        main = Some((url, w, h));
    }
    let (url, width, height) = main.ok_or_else(|| AppError::bad("bad_image", "Couldn't read that image"))?;
    let image = json!({ "url": url, "alt": alt.trim(), "width": width, "height": height, "srcset": srcset.join(", ") });
    let mut tx = st.db.begin().await?;
    audit::record(&mut tx, &a.ctx(), "upload.create", "upload", Some(base), None, Some(image.clone())).await?;
    tx.commit().await?;
    Ok(Json(image))
}
