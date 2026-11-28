//! Cross-cutting middleware: CSRF origin check (S6), global per-IP rate limit (S13/S19),
//! public response cache, cache invalidation after admin writes.

use axum::{
    body::{to_bytes, Body},
    extract::{Request, State},
    http::{header, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{
    auth::{client_info, ADMIN_COOKIE, CUSTOMER_COOKIE},
    error::AppError,
    state::{AppState, Cached},
};

fn origin_of(url: &str) -> &str {
    // scheme://host[:port]
    let after = url.find("://").map(|i| i + 3).unwrap_or(0);
    match url[after..].find('/') {
        Some(j) => &url[..after + j],
        None => url,
    }
}

/// Reject cross-site state-changing requests. Server-to-server callers (Stripe webhook,
/// one-click unsubscribe from mail providers, agents) are exempt: they don't carry our cookies.
pub async fn origin_check(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let path = req.uri().path();
    let exempt = path.starts_with("/api/stripe/") || path.starts_with("/api/ses/") || path.starts_with("/agent") || path == "/api/unsubscribe";
    if !safe && !exempt {
        let h = req.headers();
        if h.get("sec-fetch-site").and_then(|v| v.to_str().ok()) == Some("cross-site") {
            return AppError::Forbidden.into_response();
        }
        if let Some(origin) = h.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
            if origin != origin_of(&st.cfg.site_url) {
                return AppError::Forbidden.into_response();
            }
        }
    }
    next.run(req).await
}

pub async fn global_limit(State(st): State<AppState>, req: Request, next: Next) -> Response {
    // Tier-2 ACP traffic arrives from a few platform IPs at volume: it has its own per-platform limit
    // (and failed auth is limited per IP) in `routes::agent::platform`.
    if req.uri().path().starts_with("/agent/acp/") {
        return next.run(req).await;
    }
    let (parts, body) = req.into_parts();
    let ip = client_info(&parts).ip;
    if let Err(e) = st.limits.global.ip(ip) {
        return e.into_response();
    }
    next.run(Request::from_parts(parts, body)).await
}

fn has_session(req: &Request) -> bool {
    req.headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|c| c.contains(&format!("{CUSTOMER_COOKIE}=")) || c.contains(&format!("{ADMIN_COOKIE}=")))
}

/// Cache anonymous GETs for 60 s (prices differ for signed-in operators, so sessions bypass).
pub async fn cache_public(State(st): State<AppState>, req: Request, next: Next) -> Response {
    if req.method() != Method::GET || has_session(&req) {
        return next.run(req).await;
    }
    let key = req.uri().to_string();
    if let Some(hit) = st.cache.get(&key).await {
        return (
            [(header::CONTENT_TYPE, hit.content_type), (header::HeaderName::from_static("x-cache"), "hit".into())],
            hit.body,
        )
            .into_response();
    }
    let res = next.run(req).await;
    if res.status() != StatusCode::OK || res.headers().contains_key(header::SET_COOKIE) {
        return res;
    }
    let (mut parts, body) = res.into_parts();
    let Ok(bytes) = to_bytes(body, 4 * 1024 * 1024).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let content_type = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/json")
        .to_string();
    st.cache.insert(key, Cached { content_type, body: bytes.clone() }).await;
    parts.headers.insert("x-cache", HeaderValue::from_static("miss"));
    Response::from_parts(parts, Body::from(bytes))
}

/// S21 customer token rotation: the customer extractor may swap the session token; this sets the new
/// cookie on the way out (unless the handler already set `ss_sid` itself, e.g. login/logout).
pub async fn session_cookie(State(st): State<AppState>, mut req: Request, next: Next) -> Response {
    let slot = crate::auth::RotatedToken::default();
    req.extensions_mut().insert(slot.clone());
    let mut res = next.run(req).await;
    let fresh = slot.0.lock().ok().and_then(|mut s| s.take());
    if let Some(token) = fresh {
        let sets_own = res.headers().get_all(header::SET_COOKIE).iter().any(|v| v.to_str().is_ok_and(|s| s.starts_with(&format!("{CUSTOMER_COOKIE}="))));
        if !sets_own {
            let c = crate::auth::cookie(&st, CUSTOMER_COOKIE, token, crate::auth::CUSTOMER_SESSION_DAYS);
            if let Ok(v) = HeaderValue::from_str(&c.to_string()) {
                res.headers_mut().append(header::SET_COOKIE, v);
            }
        }
    }
    res
}

/// Request timeout (S19): 15 s, except image uploads (decode + resize) at 60 s.
pub async fn timeout(req: Request, next: Next) -> Response {
    let secs = if req.uri().path() == "/api/admin/uploads" { 60 } else { 15 };
    match tokio::time::timeout(std::time::Duration::from_secs(secs), next.run(req)).await {
        Ok(res) => res,
        Err(_) => StatusCode::REQUEST_TIMEOUT.into_response(),
    }
}

/// After a successful admin mutation, drop cached public responses.
pub async fn invalidate_on_write(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let write = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let res = next.run(req).await;
    if write && res.status().is_success() {
        st.invalidate();
    }
    res
}

/// S23: headers for locally served uploads (`/api/uploads/*`, the dev/no-bucket media origin):
/// never sniffed, sandboxed if opened directly, same-site only, and documents always download.
pub async fn media_headers(req: Request, next: Next) -> Response {
    let pdf = req.uri().path().to_ascii_lowercase().ends_with(".pdf");
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox; default-src 'none'"));
    h.insert(header::HeaderName::from_static("cross-origin-resource-policy"), HeaderValue::from_static("same-site"));
    if pdf {
        h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static("attachment; filename=\"receipt.pdf\""));
    }
    res
}


#[cfg(test)]
mod tests {
    #[test]
    fn origin() {
        assert_eq!(super::origin_of("https://southstar.com.au/x/y"), "https://southstar.com.au");
        assert_eq!(super::origin_of("http://localhost:5173"), "http://localhost:5173");
    }
}
