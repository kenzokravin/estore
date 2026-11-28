//! Agent traffic by agent name (admin Agents dashboard). Counted in memory per request and flushed to
//! `agent_traffic_daily` once a minute by the job runner — no per-request DB writes.

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

use axum::{extract::Request, middleware::Next, response::Response};

type Key = (chrono::NaiveDate, String, &'static str);
static HITS: LazyLock<Mutex<HashMap<Key, i64>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn hit(agent: &str, endpoint: &'static str) {
    let day = chrono::Utc::now().date_naive();
    if let Ok(mut m) = HITS.lock() {
        if m.len() < 10_000 {
            *m.entry((day, agent.to_string(), endpoint)).or_default() += 1;
        }
    }
}

fn endpoint(path: &str) -> Option<&'static str> {
    Some(match path {
        "/llms.txt" => "llms_txt",
        "/agent" => "index",
        "/agent/catalog.json" => "catalog",
        "/agent/feed.xml" => "feed_xml",
        "/agent/stock" => "stock",
        "/agent/collections.json" => "collections",
        "/agent/policies.json" => "policies",
        p if p.starts_with("/agent/products/") => "product",
        p if p.starts_with("/agent/acp/") => "acp",
        _ => return None, // MCP counts itself with the client's own name
    })
}

pub async fn count(req: Request, next: Next) -> Response {
    if let Some(ep) = endpoint(req.uri().path()) {
        // ACP calls are counted by platform name in `platform::auth` (the UA is just the HTTP client).
        if ep != "acp" {
            let ua = req.headers().get(axum::http::header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or_default();
            hit(super::agent_name(ua), ep);
        }
    }
    next.run(req).await
}

/// Move the in-memory counters into the daily table (one multi-row upsert).
pub async fn flush(db: &sqlx::PgPool) -> anyhow::Result<()> {
    let batch: Vec<(Key, i64)> = match HITS.lock() {
        Ok(mut m) => m.drain().collect(),
        Err(_) => return Ok(()),
    };
    if batch.is_empty() {
        return Ok(());
    }
    let days: Vec<chrono::NaiveDate> = batch.iter().map(|b| b.0 .0).collect();
    let names: Vec<String> = batch.iter().map(|b| b.0 .1.clone()).collect();
    let eps: Vec<String> = batch.iter().map(|b| b.0 .2.to_string()).collect();
    let hits: Vec<i64> = batch.iter().map(|b| b.1).collect();
    sqlx::query(
        "INSERT INTO agent_traffic_daily (day, agent_name, endpoint, hits)
         SELECT * FROM unnest($1::date[], $2::text[], $3::text[], $4::bigint[])
         ON CONFLICT (day, agent_name, endpoint) DO UPDATE SET hits = agent_traffic_daily.hits + EXCLUDED.hits",
    )
    .bind(&days)
    .bind(&names)
    .bind(&eps)
    .bind(&hits)
    .execute(db)
    .await?;
    Ok(())
}
