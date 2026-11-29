use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::body::Bytes;
use sqlx::PgPool;

use crate::{config::Config, email::Mailer, error::AppError};

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub cfg: Arc<Config>,
    pub http: reqwest::Client,
    pub mailer: Arc<Mailer>,
    pub limits: Arc<Limits>,
    /// Public GET responses (catalogue, posts, settings, agent feed). 60 s TTL, cleared on admin writes.
    pub cache: moka::future::Cache<String, Cached>,
}

#[derive(Clone)]
pub struct Cached {
    pub content_type: String,
    pub body: Bytes,
}

impl AppState {
    pub fn new_cache() -> moka::future::Cache<String, Cached> {
        // Weighed by bytes (64 MiB): an entry count alone let `?x=1..2000` variants of a large
        // response (catalog feed) pin gigabytes of memory.
        moka::future::Cache::builder()
            .weigher(|k: &String, v: &Cached| (k.len() + v.body.len()).try_into().unwrap_or(u32::MAX))
            .max_capacity(64 * 1024 * 1024)
            .time_to_live(Duration::from_secs(60))
            .build()
    }

    /// Call after anything that changes public catalogue/content/stock.
    pub fn invalidate(&self) {
        self.cache.invalidate_all();
    }
}

/// Fixed-window in-memory limiter: `max` hits per `window` per key.
pub struct RateLimiter {
    max: u32,
    window: Duration,
    hits: Mutex<HashMap<String, (Instant, u32)>>,
}

impl RateLimiter {
    pub fn new(max: u32, window_secs: u64) -> Self {
        Self { max, window: Duration::from_secs(window_secs), hits: Mutex::new(HashMap::new()) }
    }

    pub fn check(&self, key: &str) -> bool {
        self.check_max(key, self.max)
    }

    /// Same window, caller-supplied ceiling (per-platform limits stored in the DB).
    pub fn check_max(&self, key: &str, max: u32) -> bool {
        let mut hits = self.hits.lock().expect("limiter poisoned");
        let now = Instant::now();
        if hits.len() > 50_000 {
            hits.retain(|_, (t, _)| now.duration_since(*t) < self.window);
        }
        let e = hits.entry(key.to_string()).or_insert((now, 0));
        if now.duration_since(e.0) >= self.window {
            *e = (now, 0);
        }
        e.1 += 1;
        e.1 <= max
    }

    pub fn ip(&self, ip: Option<IpAddr>) -> Result<(), AppError> {
        let key = ip.map(|i| i.to_string()).unwrap_or_default();
        if self.check(&key) { Ok(()) } else { Err(AppError::TooMany) }
    }
}

/// Per-purpose limiters (SECURITY.md S2, S5, S13, S19).
pub struct Limits {
    pub global: RateLimiter,       // every /api + /agent request, per IP
    pub login_ip: RateLimiter,     // admin + customer login, magic links
    pub login_account: RateLimiter, // per email, slows distributed stuffing
    pub codes: RateLimiter,        // discount code attempts
    pub checkout: RateLimiter,     // card-testing protection
    pub forms: RateLimiter,        // subscribe / contact / apply / register
    pub agent: RateLimiter,        // MCP (+ legacy ACP) per IP
    pub agent_read: RateLimiter,   // tier 0 discovery GETs per IP
    pub agent_link_ip: RateLimiter, // tier 1 checkout links per IP
    pub agent_link_session: RateLimiter, // tier 1 checkout links per MCP session
    pub agent_platform: RateLimiter, // tier 2, per platform (ceiling from agent_platforms)
    pub lockout_notice: RateLimiter, // S5: at most one lockout email per account per hour
    pub visit: RateLimiter, // /api/visit beacon (writes a row)
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            global: RateLimiter::new(300, 60),
            login_ip: RateLimiter::new(5, 60),
            login_account: RateLimiter::new(10, 900),
            codes: RateLimiter::new(10, 60),
            checkout: RateLimiter::new(5, 60),
            forms: RateLimiter::new(5, 60),
            agent: RateLimiter::new(60, 60),
            agent_read: RateLimiter::new(120, 60),
            agent_link_ip: RateLimiter::new(10, 600),
            agent_link_session: RateLimiter::new(5, 600),
            agent_platform: RateLimiter::new(120, 60),
            lockout_notice: RateLimiter::new(1, 3600),
            visit: RateLimiter::new(30, 60),
        }
    }
}
