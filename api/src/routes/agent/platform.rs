//! Tier 2 platform authentication (PLAN 37, SECURITY S13/S14) for `/agent/acp/*`:
//!
//! 1. `Authorization: Bearer <key>` — SHA-256 looked up in `agent_platform_keys`; the platform must be
//!    active and unexpired and the key not retired (rotation overlap). Unknown, revoked, expired and
//!    retired keys get the same answer.
//! 2. Per-platform rate limit (`rate_limit_per_min`).
//! 3. `Timestamp` (RFC 3339 or unix seconds, ±5 min) + `Signature` =
//!    base64(HMAC-SHA256(signing_secret, timestamp + "." + raw_body)), compared in constant time. The
//!    secret is stored AES-256-GCM encrypted (`secretbox`), bound to its key row.
//! 4. `Idempotency-Key` on every POST: the first response (non-5xx) is stored for 24 h and replayed
//!    byte-for-byte; the same key with a different request → 409.
//!
//! Errors use the ACP shape `{type, code, message}` and never echo internals.

use axum::{
    body::{to_bytes, Body, Bytes},
    extract::{Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use base64::Engine;
use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    auth::{client_info, hash_token, random_token},
    secretbox,
    state::AppState,
};

pub const MAX_SKEW_SECS: i64 = 300;
pub const KEY_PREFIX: &str = "ssk_";
pub const SECRET_PREFIX: &str = "sss_";
const MAX_IDEMPOTENCY_KEY: usize = 255;
const MAX_STORED_RESPONSE: usize = 512 * 1024;

/// Authenticated platform, attached to the request for handlers.
#[derive(Clone, Debug)]
pub struct Platform {
    pub id: Uuid,
    pub name: String,
}

pub fn error(status: StatusCode, kind: &str, code: &str, message: &str) -> Response {
    (status, Json(json!({ "type": kind, "code": code, "message": message }))).into_response()
}

fn unauthorized(code: &str, message: &str) -> Response {
    let mut r = error(StatusCode::UNAUTHORIZED, "invalid_request", code, message);
    r.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    r
}

/// A freshly issued key + signing secret (shown once, never stored in plain text).
pub struct Issued {
    pub key: String,
    pub secret: String,
}

impl Issued {
    pub fn new() -> Self {
        Self { key: format!("{KEY_PREFIX}{}", random_token()), secret: format!("{SECRET_PREFIX}{}", random_token()) }
    }
    pub fn prefix(&self) -> String {
        self.key.chars().take(12).collect()
    }
}

/// Store a key pair for a platform (hash + encrypted secret). Returns the key row id.
pub async fn store_key(conn: &mut sqlx::PgConnection, session_secret: &str, platform_id: Uuid, issued: &Issued) -> sqlx::Result<Uuid> {
    let hash = hash_token(&issued.key);
    let sealed = secretbox::seal(&secretbox::key(session_secret), hash.as_bytes(), issued.secret.as_bytes());
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO agent_platform_keys (platform_id, key_hash, key_prefix, secret_enc) VALUES ($1,$2,$3,$4) RETURNING id",
    )
    .bind(platform_id)
    .bind(&hash)
    .bind(issued.prefix())
    .bind(sealed)
    .fetch_one(conn)
    .await?;
    Ok(id)
}

/// Signature over `timestamp + "." + body` (base64, standard alphabet).
#[cfg_attr(not(test), allow(dead_code))] // used by tests and documented for platforms
pub fn sign(secret: &str, timestamp: &str, body: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(mac(secret, timestamp, body))
}

fn mac(secret: &str, timestamp: &str, body: &[u8]) -> Vec<u8> {
    let mut m = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac any key");
    m.update(timestamp.as_bytes());
    m.update(b".");
    m.update(body);
    m.finalize().into_bytes().to_vec()
}

/// Accepts base64 (std or url-safe, padded or not) or hex; `v1=` prefix and comma-separated lists
/// (several signatures during secret rotation) are allowed.
pub fn verify(secret: &str, timestamp: &str, body: &[u8], header: &str) -> bool {
    let expected = mac(secret, timestamp, body);
    header.split(',').map(str::trim).map(|s| s.strip_prefix("v1=").unwrap_or(s)).any(|s| {
        let decoded = [
            base64::engine::general_purpose::STANDARD.decode(s).ok(),
            base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).ok(),
            hex::decode(s).ok(),
        ];
        decoded.into_iter().flatten().any(|d| secretbox::constant_eq(&d, &expected))
    })
}

/// RFC 3339 or unix seconds → unix seconds.
pub fn parse_ts(s: &str) -> Option<i64> {
    let s = s.trim();
    s.parse::<i64>().ok().or_else(|| chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp()))
}

pub fn skew_ok(ts: i64, now: i64) -> bool {
    (now - ts).abs() <= MAX_SKEW_SECS
}

fn hdr<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    h.get(name).and_then(|v| v.to_str().ok()).map(str::trim).filter(|v| !v.is_empty())
}

pub async fn auth(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let (parts, body) = req.into_parts();
    let ip = client_info(&parts).ip;
    let h = &parts.headers;
    let Some(key) = hdr(h, "authorization").and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer "))).map(str::trim) else {
        if st.limits.agent.ip(ip).is_err() {
            return error(StatusCode::TOO_MANY_REQUESTS, "invalid_request", "rate_limited", "Too many requests");
        }
        return unauthorized("unauthorized", "Missing API key (Authorization: Bearer <key>)");
    };
    let row: Result<Option<(Uuid, Vec<u8>, Uuid, String, i32)>, _> = sqlx::query_as(
        "SELECT k.id, k.secret_enc, p.id, p.name, p.rate_limit_per_min
         FROM agent_platform_keys k JOIN agent_platforms p ON p.id = k.platform_id
         WHERE k.key_hash = $1 AND p.status = 'active'
           AND (p.expires_at IS NULL OR p.expires_at > now()) AND (k.retires_at IS NULL OR k.retires_at > now())",
    )
    .bind(hash_token(key))
    .fetch_optional(&st.db)
    .await;
    let (_key_id, sealed, pid, name, rate) = match row {
        Ok(Some(r)) => r,
        Ok(None) => {
            // Failed auth is limited per IP so key guessing can't ride the per-platform budget.
            if st.limits.agent.ip(ip).is_err() {
                return error(StatusCode::TOO_MANY_REQUESTS, "invalid_request", "rate_limited", "Too many requests");
            }
            return unauthorized("unauthorized", "Invalid API key");
        }
        Err(e) => {
            tracing::error!(error = %e, "acp auth lookup failed");
            return error(StatusCode::SERVICE_UNAVAILABLE, "service_unavailable", "unavailable", "Try again shortly");
        }
    };
    if !st.limits.agent_platform.check_max(&pid.to_string(), rate.max(1) as u32) {
        let mut r = error(StatusCode::TOO_MANY_REQUESTS, "invalid_request", "rate_limited", "Rate limit exceeded for this platform");
        r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
        return r;
    }
    let Ok(bytes) = to_bytes(body, 1024 * 1024).await else {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "invalid_request", "too_large", "Request body is too large");
    };

    // Signature over timestamp + "." + raw body.
    let (Some(ts_raw), Some(sig)) = (hdr(h, "timestamp"), hdr(h, "signature")) else {
        return unauthorized("signature_required", "Timestamp and Signature headers are required");
    };
    let Some(ts) = parse_ts(ts_raw) else {
        return unauthorized("invalid_timestamp", "Timestamp must be RFC 3339 or unix seconds");
    };
    if !skew_ok(ts, chrono::Utc::now().timestamp()) {
        return unauthorized("timestamp_out_of_range", "Timestamp is more than 5 minutes from server time");
    }
    let key_hash = hash_token(key);
    let Some(secret) = secretbox::open(&secretbox::key(&st.cfg.secret), key_hash.as_bytes(), &sealed).and_then(|s| String::from_utf8(s).ok()) else {
        tracing::error!(platform = %pid, "acp signing secret undecryptable (AGENT_SECRET_KEY changed?)");
        return error(StatusCode::SERVICE_UNAVAILABLE, "service_unavailable", "unavailable", "Try again shortly");
    };
    if !verify(&secret, ts_raw, &bytes, sig) {
        return unauthorized("invalid_signature", "Signature doesn't match the request");
    }

    super::traffic::hit(&name, "acp");
    // Throttled last-used stamp (one write per platform per minute at most).
    let _ = sqlx::query("UPDATE agent_platforms SET last_used_at = now() WHERE id = $1 AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')")
        .bind(pid)
        .execute(&st.db)
        .await;

    let platform = Platform { id: pid, name };
    let method = parts.method.clone();
    let path = parts.uri.path().to_string();
    let request_id = hdr(h, "request-id").map(|s| s.chars().take(100).collect::<String>());

    // Idempotency (POST only — GET retrieve is naturally idempotent).
    let idem = if method == Method::POST {
        let Some(k) = hdr(h, "idempotency-key").map(str::to_string) else {
            return error(StatusCode::BAD_REQUEST, "invalid_request", "idempotency_key_required", "Idempotency-Key header is required");
        };
        if k.len() > MAX_IDEMPOTENCY_KEY || !k.bytes().all(|b| (0x21..0x7f).contains(&b)) {
            return error(StatusCode::BAD_REQUEST, "invalid_request", "invalid_idempotency_key", "Idempotency-Key must be 1–255 visible ASCII characters");
        }
        let body_hash = hex::encode(Sha256::digest(&bytes));
        match claim(&st, pid, &k, method.as_str(), &path, &body_hash).await {
            Ok(Claim::Fresh) => Some(k),
            Ok(Claim::Replay(status, stored)) => {
                let mut r = (StatusCode::from_u16(status as u16).unwrap_or(StatusCode::OK), stored).into_response();
                r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
                r.headers_mut().insert("idempotent-replayed", HeaderValue::from_static("true"));
                return r;
            }
            Ok(Claim::Conflict) => {
                return error(StatusCode::CONFLICT, "request_not_idempotent", "idempotency_conflict",
                    "This Idempotency-Key was used with a different request");
            }
            Ok(Claim::InFlight) => {
                return error(StatusCode::CONFLICT, "request_not_idempotent", "idempotency_in_progress",
                    "A request with this Idempotency-Key is still being processed");
            }
            Err(e) => {
                tracing::error!(error = %e, "idempotency claim failed");
                return error(StatusCode::SERVICE_UNAVAILABLE, "service_unavailable", "unavailable", "Try again shortly");
            }
        }
    } else {
        None
    };

    let mut req = Request::from_parts(parts, Body::from(bytes));
    req.extensions_mut().insert(platform);
    let res = next.run(req).await;
    let (mut rp, rbody) = res.into_parts();
    let out = to_bytes(rbody, 4 * 1024 * 1024).await.unwrap_or_else(|_| Bytes::new());
    if let Some(k) = idem {
        let status = rp.status.as_u16();
        let r = if status >= 500 || out.len() > MAX_STORED_RESPONSE {
            // Server errors aren't a final answer: let the platform retry with the same key.
            sqlx::query("DELETE FROM agent_idempotency WHERE platform_id = $1 AND key = $2").bind(pid).bind(&k).execute(&st.db).await
        } else {
            sqlx::query("UPDATE agent_idempotency SET status = $3, response = $4 WHERE platform_id = $1 AND key = $2")
                .bind(pid)
                .bind(&k)
                .bind(status as i16)
                .bind(out.to_vec())
                .execute(&st.db)
                .await
        };
        if let Err(e) = r {
            tracing::error!(error = %e, "idempotency store failed");
        }
    }
    if let Some(id) = request_id.and_then(|v| HeaderValue::from_str(&v).ok()) {
        rp.headers.insert("request-id", id);
    }
    Response::from_parts(rp, Body::from(out))
}

enum Claim {
    Fresh,
    Replay(i16, Vec<u8>),
    Conflict,
    InFlight,
}

async fn claim(st: &AppState, pid: Uuid, key: &str, method: &str, path: &str, body_hash: &str) -> sqlx::Result<Claim> {
    // Expired keys (> 24 h) are free again.
    sqlx::query("DELETE FROM agent_idempotency WHERE platform_id = $1 AND key = $2 AND created_at < now() - interval '24 hours'")
        .bind(pid)
        .bind(key)
        .execute(&st.db)
        .await?;
    let fresh: Option<(i32,)> = sqlx::query_as(
        "INSERT INTO agent_idempotency (platform_id, key, method, path, body_hash) VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (platform_id, key) DO NOTHING RETURNING 1",
    )
    .bind(pid)
    .bind(key)
    .bind(method)
    .bind(path)
    .bind(body_hash)
    .fetch_optional(&st.db)
    .await?;
    if fresh.is_some() {
        return Ok(Claim::Fresh);
    }
    let prior: Option<(String, String, String, Option<i16>, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT method, path, body_hash, status, response FROM agent_idempotency WHERE platform_id = $1 AND key = $2",
    )
    .bind(pid)
    .bind(key)
    .fetch_optional(&st.db)
    .await?;
    Ok(match prior {
        None => Claim::InFlight, // deleted between the two statements (a 5xx finished): ask to retry
        Some((m, p, b, _, _)) if m != method || p != path || !secretbox::constant_eq(b.as_bytes(), body_hash.as_bytes()) => Claim::Conflict,
        Some((_, _, _, Some(status), Some(body))) => Claim::Replay(status, body),
        Some(_) => Claim::InFlight,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures() {
        let body = br#"{"items":[{"id":"SS-TP-M-N","quantity":1}]}"#;
        let ts = "2026-11-28T10:00:00Z";
        let sig = sign("sss_secret", ts, body);
        assert!(verify("sss_secret", ts, body, &sig));
        assert!(verify("sss_secret", ts, body, &format!("v1={sig}")));
        assert!(verify("sss_secret", ts, body, &format!("deadbeef, {sig}")), "rotation lists");
        let hexsig = hex::encode(base64::engine::general_purpose::STANDARD.decode(&sig).unwrap());
        assert!(verify("sss_secret", ts, body, &hexsig));
        assert!(!verify("sss_other", ts, body, &sig), "wrong secret");
        assert!(!verify("sss_secret", "2026-11-28T10:00:01Z", body, &sig), "timestamp is signed");
        assert!(!verify("sss_secret", ts, b"{}", &sig), "body is signed");
        assert!(!verify("sss_secret", ts, body, ""));
    }

    #[test]
    fn timestamps() {
        assert_eq!(parse_ts("1764324000"), Some(1_764_324_000));
        assert_eq!(parse_ts("2026-11-28T10:00:00Z"), Some(1_795_860_000));
        assert_eq!(parse_ts("yesterday"), None);
        assert!(skew_ok(1000, 1300) && skew_ok(1300, 1000) && !skew_ok(1000, 1301));
    }

    #[test]
    fn issued_shapes() {
        let i = Issued::new();
        assert!(i.key.starts_with(KEY_PREFIX) && i.key.len() == 68);
        assert!(i.secret.starts_with(SECRET_PREFIX) && i.secret.len() == 68);
        assert_eq!(i.prefix().len(), 12);
        assert_ne!(Issued::new().key, i.key);
    }
}
