//! Attribution beacon. First touch kept in `ss_fvid` (1y), last touch in `ss_vid` (30d), affiliate in `ss_ref` (30d).

use axum::{extract::State, routing::post, Json, Router};
use axum_extra::extract::CookieJar;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    attribution,
    auth::{self, FIRST_VISIT_COOKIE, REF_COOKIE, VISIT_COOKIE},
    error::AppResult,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/visit", post(visit))
}

#[derive(Deserialize)]
struct Body {
    landing: Option<String>,
    referrer: Option<String>,
    utm_source: Option<String>,
    utm_medium: Option<String>,
    utm_campaign: Option<String>,
    utm_content: Option<String>,
    utm_term: Option<String>,
    #[serde(rename = "ref")]
    ref_code: Option<String>,
}

fn clip(s: Option<String>, n: usize) -> Option<String> {
    s.map(|s| s.trim().chars().take(n).collect::<String>()).filter(|s| !s.is_empty())
}

async fn visit(
    State(st): State<AppState>,
    client: crate::auth::ClientInfo,
    jar: CookieJar,
    Json(b): Json<Body>,
) -> AppResult<(CookieJar, Json<Value>)> {
    st.limits.visit.ip(client.ip)?;
    let referrer = clip(b.referrer, 500);
    let utm_source = clip(b.utm_source, 100);
    let utm_medium = clip(b.utm_medium, 100);
    let ref_code = clip(b.ref_code, 40).map(|r| r.to_ascii_uppercase());

    // Only record a new touch when something attributable arrived, or on first ever visit.
    let has_signal = ref_code.is_some() || utm_source.is_some() || utm_medium.is_some()
        || referrer.as_deref().is_some_and(|r| !r.contains(own_host(&st.cfg.site_url)));
    let first: Option<Uuid> = jar.get(FIRST_VISIT_COOKIE).and_then(|c| c.value().parse().ok());
    if !has_signal && first.is_some() {
        return Ok((jar, Json(json!({ "ok": true }))));
    }

    let (channel, source) = attribution::classify(
        referrer.as_deref(),
        utm_source.as_deref(),
        utm_medium.as_deref(),
        ref_code.as_deref(),
        own_host(&st.cfg.site_url),
    );
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO visits (landing, referrer, utm_source, utm_medium, utm_campaign, utm_content, utm_term, ref_code, channel, source, first_visit_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING id",
    )
    .bind(clip(b.landing, 500))
    .bind(&referrer)
    .bind(&utm_source)
    .bind(&utm_medium)
    .bind(clip(b.utm_campaign, 100))
    .bind(clip(b.utm_content, 100))
    .bind(clip(b.utm_term, 100))
    .bind(&ref_code)
    .bind(channel)
    .bind(&source)
    .bind(first)
    .fetch_one(&st.db)
    .await?;

    let mut jar = jar.add(auth::cookie(&st, VISIT_COOKIE, id.to_string(), 30));
    if first.is_none() {
        jar = jar.add(auth::cookie(&st, FIRST_VISIT_COOKIE, id.to_string(), 365));
    }
    if let Some(code) = ref_code {
        let r = sqlx::query("UPDATE affiliates SET clicks = clicks + 1 WHERE code = $1 AND status = 'approved'")
            .bind(&code)
            .execute(&st.db)
            .await?;
        if r.rows_affected() > 0 {
            jar = jar.add(auth::cookie(&st, REF_COOKIE, code, 30));
        }
    }
    Ok((jar, Json(json!({ "ok": true, "channel": channel }))))
}

fn own_host(site: &str) -> &str {
    site.split("://").nth(1).unwrap_or(site).split('/').next().unwrap_or(site)
}
