//! Admin: announcement bars above the storefront header (PLAN 68). Replace-all like shop categories.

use axum::{extract::State, routing::get, Json, Router};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{json, Value};
use sqlx::PgConnection;

use crate::{
    audit,
    auth::AdminUser,
    error::{AppError, AppResult},
    state::AppState,
};

pub const MAX_BARS: usize = 6;

pub fn router() -> Router<AppState> {
    Router::new().route("/banners", get(list).put(replace))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BarsIn {
    items: Vec<BarIn>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BarIn {
    message: String,
    #[serde(default)]
    link: Option<String>,
    bg: String,
    #[serde(default)]
    animate: bool,
    #[serde(default = "yes")]
    active: bool,
    #[serde(default, rename = "id")]
    _id: Option<IgnoredAny>,
    #[serde(default, rename = "position")]
    _position: Option<IgnoredAny>,
}

fn yes() -> bool {
    true
}

/// `#RRGGBB` only (no names, no `url()`, nothing that could escape a style attribute).
pub fn colour_ok(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Same-site path (`/sale`, not `//evil`) or an https URL. Blank → no link.
pub fn link_ok(l: &str) -> bool {
    l.len() <= 500
        && !l.chars().any(|c| c.is_control() || c.is_whitespace())
        && ((l.starts_with('/') && !l.starts_with("//") && !l.starts_with("/\\")) || l.starts_with("https://"))
}

async fn load(conn: &mut PgConnection) -> AppResult<Value> {
    let (items,): (Value,) = sqlx::query_as(
        "SELECT COALESCE(jsonb_agg(jsonb_build_object(
                'id', id, 'message', message, 'link', link, 'bg', bg, 'animate', animate,
                'active', active, 'position', position) ORDER BY position), '[]'::jsonb)
         FROM announcement_bars",
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(json!({ "items": items }))
}

/// Storefront shape (public settings): active bars in page order.
pub async fn public(db: &sqlx::PgPool) -> AppResult<Value> {
    let (items,): (Value,) = sqlx::query_as(
        "SELECT COALESCE(jsonb_agg(jsonb_build_object('id', id, 'message', message, 'link', link, 'bg', bg, 'animate', animate)
                ORDER BY position), '[]'::jsonb)
         FROM announcement_bars WHERE active",
    )
    .fetch_one(db)
    .await?;
    Ok(items)
}

async fn list(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_admin()?;
    let mut conn = st.db.acquire().await?;
    Ok(Json(load(&mut conn).await?))
}

/// Replaces every bar in one transaction (order = array order), audited `banners.update`.
async fn replace(State(st): State<AppState>, a: AdminUser, Json(body): Json<BarsIn>) -> AppResult<Json<Value>> {
    a.require_admin()?;
    if body.items.len() > MAX_BARS {
        return Err(AppError::bad("too_many_banners", "Up to 6 banners"));
    }
    let mut messages = Vec::with_capacity(body.items.len());
    let mut links = Vec::with_capacity(body.items.len());
    for it in &body.items {
        let m = it.message.split_whitespace().collect::<Vec<_>>().join(" ");
        if m.is_empty() || m.chars().count() > 160 {
            return Err(AppError::bad("invalid_message", "Each banner needs a message of up to 160 characters"));
        }
        let l = it.link.as_deref().map(str::trim).filter(|l| !l.is_empty());
        if l.is_some_and(|l| !link_ok(l)) {
            return Err(AppError::bad("invalid_link", "Links must be a page on this site (/sale) or start with https://"));
        }
        if !colour_ok(&it.bg) {
            return Err(AppError::bad("invalid_colour", "Pick a background colour"));
        }
        messages.push(m);
        links.push(l.map(String::from));
    }
    let bgs: Vec<String> = body.items.iter().map(|i| i.bg.to_ascii_uppercase()).collect();
    let animate: Vec<bool> = body.items.iter().map(|i| i.animate).collect();
    let active: Vec<bool> = body.items.iter().map(|i| i.active).collect();

    let mut tx = st.db.begin().await?;
    let before = load(&mut tx).await?;
    sqlx::query("DELETE FROM announcement_bars").execute(&mut *tx).await?;
    sqlx::query(
        "INSERT INTO announcement_bars (message, link, bg, animate, active, position)
         SELECT m, l, b, an, ac, (n - 1)::int
         FROM unnest($1::text[], $2::text[], $3::text[], $4::bool[], $5::bool[]) WITH ORDINALITY AS t(m, l, b, an, ac, n)",
    )
    .bind(&messages)
    .bind(&links)
    .bind(&bgs)
    .bind(&animate)
    .bind(&active)
    .execute(&mut *tx)
    .await?;
    let after = load(&mut tx).await?;
    audit::record(&mut tx, &a.ctx(), "banners.update", "announcement_bars", None, Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    Ok(Json(after))
}

#[cfg(test)]
mod tests {
    #[test]
    fn colours_and_links() {
        assert!(super::colour_ok("#ff4f1f") && super::colour_ok("#0A0A0A"));
        for bad in ["red", "#fff", "#12345g", "#1234567", "url(x)", "#ff4f1f;x"] {
            assert!(!super::colour_ok(bad), "{bad}");
        }
        assert!(super::link_ok("/sale") && super::link_ok("/collections/fishing?x=1") && super::link_ok("https://example.com/a"));
        for bad in ["//evil.com", r"/\evil.com", "javascript:alert(1)", "http://x.com", "data:text/html,x", "/a b", "sale"] {
            assert!(!super::link_ok(bad), "{bad}");
        }
    }
}
