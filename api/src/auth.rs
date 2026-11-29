//! Passwords, session tokens, and request extractors for admins/customers.

use std::net::{IpAddr, SocketAddr};

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{header, request::Parts},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use rand::RngCore;
use uuid::Uuid;

use crate::{
    audit::AuditCtx,
    error::{AppError, AppResult},
    state::AppState,
};

pub const ADMIN_COOKIE: &str = "ss_admin";
/// PLAN 19a: exactly two admin roles.
pub const SUPERADMIN: &str = "superadmin";
pub const ADMIN: &str = "admin";
pub const ROLES: [&str; 2] = [SUPERADMIN, ADMIN];
pub const CUSTOMER_COOKIE: &str = "ss_sid";
pub const CART_COOKIE: &str = "ss_cart";
pub const VISIT_COOKIE: &str = "ss_vid";
pub const FIRST_VISIT_COOKIE: &str = "ss_fvid";
pub const REF_COOKIE: &str = "ss_ref";

/// argon2id, m=19 MiB, t=2, p=1 (OWASP baseline; also argon2's defaults, pinned here explicitly).
fn argon() -> Argon2<'static> {
    Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon2::Params::new(19 * 1024, 2, 1, None).expect("argon2 params"),
    )
}

pub fn hash_password(pw: &str) -> anyhow::Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    argon()
        .hash_password(pw.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| anyhow::anyhow!("hash: {e}"))
}

pub fn verify_password(pw: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|h| argon().verify_password(pw.as_bytes(), &h).is_ok())
        .unwrap_or(false)
}

/// Burn the same time as a real verify when the account doesn't exist (no user enumeration by timing).
pub fn dummy_verify(pw: &str) {
    static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let h = DUMMY.get_or_init(|| hash_password("dummy-password-for-timing").unwrap_or_default());
    let _ = verify_password(pw, h);
}

/// DB stores only SHA-256 of session/magic tokens (S5): a DB leak can't be replayed as cookies.
pub fn hash_token(token: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Canonical email for per-customer limits: lowercase, strip `+tag`, drop dots for Gmail.
pub fn normalize_email(email: &str) -> String {
    let e = email.trim().to_ascii_lowercase();
    let Some((local, domain)) = e.split_once('@') else { return e };
    let local = local.split('+').next().unwrap_or(local);
    let domain = if domain == "googlemail.com" { "gmail.com" } else { domain };
    let local = if domain == "gmail.com" { local.replace('.', "") } else { local.to_string() };
    format!("{local}@{domain}")
}

pub fn random_token() -> String {
    let mut b = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}

pub fn cookie(state: &AppState, name: &'static str, value: String, days: i64) -> Cookie<'static> {
    Cookie::build((name, value))
        .path("/")
        .http_only(true)
        .secure(state.cfg.secure_cookies)
        .same_site(SameSite::Lax)
        .max_age(time_days(days))
        .build()
}

pub fn removal(name: &'static str) -> Cookie<'static> {
    Cookie::build((name, "")).path("/").max_age(time_days(0)).build()
}

fn time_days(days: i64) -> time::Duration {
    time::Duration::days(days)
}

// ── client info ────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct ClientInfo {
    pub ip: Option<IpAddr>,
    pub user_agent: Option<String>,
}

impl<S: Send + Sync> FromRequestParts<S> for ClientInfo {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(client_info(parts))
    }
}

/// Loopback / RFC 1918 / link-local / IPv6 unique-local: Caddy and the web container on the compose
/// network (or localhost in dev). Only these peers may tell us the client's IP.
fn trusted_proxy(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_loopback() || v.is_private() || v.is_link_local(),
        IpAddr::V6(v) => {
            v.is_loopback()
                || (v.segments()[0] & 0xfe00) == 0xfc00
                || v.to_ipv4_mapped().is_some_and(|m| m.is_loopback() || m.is_private())
        }
    }
}

/// Client IP + user agent. `X-Forwarded-For` (first hop, set by Caddy or by the web server for SSR
/// calls) is believed only when the TCP peer is a trusted proxy; otherwise a direct caller could
/// spoof it to dodge per-IP rate limits (S6). No peer info (unit tests) → header as before.
pub fn client_info(parts: &Parts) -> ClientInfo {
    let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    let fwd = parts
        .headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .and_then(|v| v.trim().parse::<IpAddr>().ok());
    let ip = match peer {
        Some(p) if trusted_proxy(p) => fwd.or(Some(p)),
        Some(p) => Some(p),
        None => fwd,
    };
    let user_agent = parts
        .headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.chars().take(400).collect());
    ClientInfo { ip, user_agent }
}

// ── admin ──────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct AdminUser {
    pub id: Uuid,
    pub email: String,
    pub role: String,
    pub client: ClientInfo,
    /// SHA-256 of this request's session cookie.
    pub session: String,
    /// When this session last verified a TOTP code (sign-in, enrolment or step-up).
    pub mfa_at: Option<chrono::DateTime<chrono::Utc>>,
    pub has_totp: bool,
}

/// S21 step-up window: sensitive actions need a TOTP code verified on this session within 12 h.
pub const STEP_UP_HOURS: i64 = 12;

impl AdminUser {
    pub fn ctx(&self) -> AuditCtx {
        AuditCtx::admin(self.id, &self.email, &self.client)
    }

    pub fn is_super(&self) -> bool {
        self.role == SUPERADMIN
    }

    /// S21: refunds over the threshold, payouts, admin user/role changes, settings and forced sign-outs
    /// need a TOTP code verified on this session in the last 12 h → 403 `step_up_required` (the UI asks
    /// for a code, calls `POST /step-up`, then retries). Accounts without TOTP only exist with
    /// `TOTP_ENFORCE=0` (dev) and pass.
    pub fn require_step_up(&self) -> AppResult<()> {
        if !self.has_totp {
            return Ok(());
        }
        let fresh = self.mfa_at.is_some_and(|t| chrono::Utc::now() - t < chrono::Duration::hours(STEP_UP_HOURS));
        if fresh {
            Ok(())
        } else {
            Err(AppError::ForbiddenCode("step_up_required", "Enter a code from your authenticator to continue".into()))
        }
    }

    /// PLAN 19a superadmin-only areas: finance, data, audit, settings, admin users, webhooks, logins,
    /// refund approval over the threshold.
    pub fn require_super(&self) -> AppResult<()> {
        if self.is_super() { Ok(()) } else { Err(AppError::Forbidden) }
    }

    /// Areas open to both roles (catalogue, content, sales, orders, inventory, customers, partners).
    /// Every signed-in admin passes; kept explicit so each handler states its access level.
    pub fn require_admin(&self) -> AppResult<()> {
        if ROLES.contains(&self.role.as_str()) { Ok(()) } else { Err(AppError::Forbidden) }
    }
}

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = AppError;

    /// Missing/invalid session → 404 so the admin API does not advertise itself.
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar.get(ADMIN_COOKIE).map(|c| c.value().to_string()).ok_or(AppError::NotFound)?;
        // S21: rolling expiry (`admin_session_days`, default 30) + optional idle timeout; the session's
        // epoch must match the account's (S22 force sign-out).
        let policy = crate::settings::sessions(&state.db).await?;
        let token_hash = hash_token(&token);
        let row: Option<(Uuid, String, String, bool, Option<chrono::DateTime<chrono::Utc>>, bool)> = sqlx::query_as(
            "UPDATE admin_sessions s SET last_seen_at = now(),
               expires_at = GREATEST(s.expires_at, now() + make_interval(days => $2::int))
             FROM admins a
             WHERE a.id = s.admin_id AND s.token_hash = $1 AND s.expires_at > now() AND a.status = 'active'
               AND s.epoch = a.session_epoch
               AND ($3::int IS NULL OR s.last_seen_at > now() - make_interval(mins => $3::int))
             RETURNING a.id, a.email, a.role, s.mfa_ok, s.mfa_at, a.totp_secret IS NOT NULL",
        )
        .bind(&token_hash)
        .bind(policy.admin_session_days)
        .bind(policy.admin_idle_minutes)
        .fetch_optional(&state.db)
        .await?;
        let (id, email, role, mfa_ok, mfa_at, has_totp) = row.ok_or(AppError::NotFound)?;
        // Signed in but TOTP enrolment pending: only /me, /logout and /totp/* are reachable.
        let path = parts.uri.path();
        // Exact match (path is relative to the /api/admin nest): `ends_with` let `/pages/me` etc. through.
        let enrol_paths = ["/me", "/logout", "/totp/setup", "/totp/verify"];
        let path = path.strip_prefix("/api/admin").unwrap_or(path);
        if !mfa_ok && !enrol_paths.contains(&path) {
            return Err(AppError::ForbiddenCode("totp_enrollment_required", "Set up two-factor authentication to continue".into()));
        }
        Ok(Self { id, email, role, client: client_info(parts), session: token_hash, mfa_at, has_totp })
    }
}

// ── customer ───────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Customer {
    pub id: Uuid,
    pub email: String,
    pub name: Option<String>,
    pub org_id: Option<Uuid>,
    pub client: ClientInfo,
    /// SHA-256 of the current session token (after any rotation).
    pub session: String,
    /// Last password / magic-link proof on this session (S21 re-auth).
    pub last_auth_at: chrono::DateTime<chrono::Utc>,
}

/// S21: customer sessions roll for 180 days; the token is rotated at most daily.
pub const CUSTOMER_SESSION_DAYS: i64 = 180;
pub const REAUTH_MINUTES: i64 = 15;

/// Request-scoped slot the customer extractor fills with a rotated token; `guard::session_cookie`
/// turns it into a Set-Cookie on the response.
#[derive(Clone, Default)]
pub struct RotatedToken(pub std::sync::Arc<std::sync::Mutex<Option<String>>>);

/// Admin session row at the account's current epoch (S21/S22). `mfa_at` = now when TOTP was just used.
pub async fn insert_admin_session(
    conn: &mut sqlx::PgConnection,
    st: &AppState,
    token: &str,
    admin_id: Uuid,
    mfa_ok: bool,
    totp_used: bool,
    c: &ClientInfo,
) -> AppResult<()> {
    let policy = crate::settings::sessions(&st.db).await?;
    sqlx::query(
        "INSERT INTO admin_sessions (token_hash, admin_id, expires_at, mfa_ok, mfa_at, epoch, user_agent, ip_net)
         SELECT $1, $2, now() + make_interval(days => $3::int), $4, CASE WHEN $5 THEN now() END, session_epoch, $6, $7::cidr
         FROM admins WHERE id = $2",
    )
    .bind(hash_token(token))
    .bind(admin_id)
    .bind(policy.admin_session_days)
    .bind(mfa_ok)
    .bind(totp_used)
    .bind(&c.user_agent)
    .bind(ip_net(c.ip))
    .execute(conn)
    .await?;
    Ok(())
}

/// Admin cookie: SameSite=Strict; long max-age — the server-side session decides expiry (rolling).
pub fn admin_cookie(st: &AppState, token: String) -> Cookie<'static> {
    let mut c = cookie(st, ADMIN_COOKIE, token, 400);
    c.set_same_site(SameSite::Strict);
    c
}

/// S22: end every session for an admin (sign-out, role change, 2FA reset, deactivate).
pub async fn revoke_admin(conn: &mut sqlx::PgConnection, admin_id: Uuid) -> AppResult<u64> {
    sqlx::query("UPDATE admins SET session_epoch = session_epoch + 1 WHERE id = $1").bind(admin_id).execute(&mut *conn).await?;
    Ok(sqlx::query("DELETE FROM admin_sessions WHERE admin_id = $1").bind(admin_id).execute(&mut *conn).await?.rows_affected())
}

/// S22: end every session for a customer.
pub async fn revoke_customer(conn: &mut sqlx::PgConnection, customer_id: Uuid) -> AppResult<u64> {
    sqlx::query("UPDATE customers SET session_epoch = session_epoch + 1 WHERE id = $1").bind(customer_id).execute(&mut *conn).await?;
    Ok(sqlx::query("DELETE FROM customer_sessions WHERE customer_id = $1").bind(customer_id).execute(&mut *conn).await?.rows_affected())
}

/// /24 (IPv4) or /48 (IPv6) network for session lists (S20: sessions never keep full IPs).
pub fn ip_net(ip: Option<IpAddr>) -> Option<String> {
    match ip? {
        IpAddr::V4(v) => {
            let o = v.octets();
            Some(format!("{}.{}.{}.0/24", o[0], o[1], o[2]))
        }
        IpAddr::V6(v) => {
            let s = v.segments();
            Some(format!("{:x}:{:x}:{:x}::/48", s[0], s[1], s[2]))
        }
    }
}

impl Customer {
    pub fn ctx(&self) -> AuditCtx {
        AuditCtx::customer(self.id, &self.email, &self.client)
    }

    /// S21: changes to addresses and returns need a password / magic-link proof in the last 15 min.
    pub fn require_recent_auth(&self) -> AppResult<()> {
        if chrono::Utc::now() - self.last_auth_at < chrono::Duration::minutes(REAUTH_MINUTES) {
            Ok(())
        } else {
            Err(AppError::ForbiddenCode("reauth_required", "Confirm it's you to continue".into()))
        }
    }
}

pub async fn customer_from_parts(state: &AppState, parts: &Parts) -> AppResult<Option<Customer>> {
    let jar = CookieJar::from_headers(&parts.headers);
    let Some(token) = jar.get(CUSTOMER_COOKIE).map(|c| c.value().to_string()) else {
        return Ok(None);
    };
    let hash = hash_token(&token);
    // Current token, or the previous one for 2 minutes after a rotation (parallel requests in flight).
    let row: Option<(Uuid, String, Option<String>, Option<Uuid>, String, bool, chrono::DateTime<chrono::Utc>, bool)> = sqlx::query_as(
        "SELECT c.id, c.email, c.name, c.org_id, s.token_hash, s.last_seen_at < now() - interval '1 hour',
                s.last_auth_at, s.token_hash = $1 AND s.rotated_at < now() - interval '1 day'
         FROM customer_sessions s JOIN customers c ON c.id = s.customer_id
         WHERE (s.token_hash = $1 OR (s.prev_token_hash = $1 AND s.prev_valid_until > now()))
           AND s.expires_at > now() AND s.epoch = c.session_epoch",
    )
    .bind(&hash)
    .fetch_optional(&state.db)
    .await?;
    let Some((id, email, name, org_id, mut current, stale, last_auth_at, rotate)) = row else { return Ok(None) };
    let slot = parts.extensions.get::<RotatedToken>();
    if rotate && slot.is_some() {
        let fresh = random_token();
        let fresh_hash = hash_token(&fresh);
        let r = sqlx::query(
            "UPDATE customer_sessions SET prev_token_hash = token_hash, prev_valid_until = now() + interval '2 minutes',
               token_hash = $2, rotated_at = now(), last_seen_at = now(), expires_at = now() + make_interval(days => $3::int)
             WHERE token_hash = $1",
        )
        .bind(&hash)
        .bind(&fresh_hash)
        .bind(CUSTOMER_SESSION_DAYS as i32)
        .execute(&state.db)
        .await?;
        if r.rows_affected() == 1 {
            current = fresh_hash;
            if let Some(s) = slot {
                *s.0.lock().expect("rotation slot") = Some(fresh);
            }
        }
    } else if stale {
        sqlx::query("UPDATE customer_sessions SET last_seen_at = now(), expires_at = now() + make_interval(days => $2::int) WHERE token_hash = $1")
            .bind(&current)
            .bind(CUSTOMER_SESSION_DAYS as i32)
            .execute(&state.db)
            .await?;
    }
    Ok(Some(Customer { id, email, name, org_id, client: client_info(parts), session: current, last_auth_at }))
}

/// Record a login attempt (FINANCE.md login_events).
pub async fn login_event(db: &sqlx::PgPool, subject_type: &str, subject_id: Option<Uuid>, email: &str, c: &ClientInfo, success: bool) {
    let r = sqlx::query("INSERT INTO login_events (subject_type, subject_id, email, ip, ua, success) VALUES ($1,$2,$3,$4::inet,$5,$6)")
        .bind(subject_type)
        .bind(subject_id)
        .bind(email)
        .bind(c.ip.map(|i| i.to_string()))
        .bind(&c.user_agent)
        .bind(success)
        .execute(db)
        .await;
    if let Err(e) = r {
        tracing::warn!(error = %e, "login event not recorded");
    }
}

/// S5: the per-account login limiter just locked `email` out. Email the account holder once per hour
/// (in the background, so the 429 is identical and equally fast whether or not the account exists).
pub fn lockout_notice(st: &AppState, subject_type: &'static str, email: &str) {
    let email = email.trim().to_ascii_lowercase();
    if !st.limits.lockout_notice.check(&format!("{subject_type}:{email}")) {
        return;
    }
    let st = st.clone();
    tokio::spawn(async move {
        let sql = if subject_type == "admin" {
            "SELECT email FROM admins WHERE email = $1"
        } else {
            "SELECT email FROM customers WHERE email = $1 AND password_hash IS NOT NULL"
        };
        let to: Option<(String,)> = match sqlx::query_as(sql).bind(&email).fetch_optional(&st.db).await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(error = %e, "lockout notice lookup failed");
                return;
            }
        };
        let Some((to,)) = to else { return };
        let reset = if subject_type == "admin" { String::new() } else {
            format!("<p>If this wasn't you, you can also sign in with an email link: <a href=\"{}/account/login\" style=\"color:#0a0a0a\">{}/account/login</a></p>", st.cfg.site_url, st.cfg.site_url)
        };
        let inner = format!(
            "<h1 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;font-size:22px\">Sign-In Paused</h1>
             <p>We saw several failed sign-in attempts on your Southstar account, so we've paused password sign-in for about 15 minutes.</p>
             <p>If that was you, wait a few minutes and try again. If it wasn't, someone may be guessing your password — choose a strong, unique one.</p>{reset}"
        );
        let r = st
            .mailer
            .send(crate::email::Email {
                to: &to,
                subject: "Failed sign-in attempts on your Southstar account",
                html: &crate::email::layout("Sign-in paused", &inner, ""),
                text: "Several failed sign-in attempts were made on your Southstar account; password sign-in is paused for about 15 minutes.",
                unsubscribe: None,
            })
            .await;
        if let Err(e) = r {
            tracing::warn!(error = %e, "lockout notice email failed");
        }
    });
}

/// Optional customer (guest allowed).
pub struct MaybeCustomer(pub Option<Customer>);

impl FromRequestParts<AppState> for MaybeCustomer {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        Ok(Self(customer_from_parts(state, parts).await?))
    }
}

impl FromRequestParts<AppState> for Customer {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        customer_from_parts(state, parts).await?.ok_or(AppError::Unauthorized)
    }
}

/// Org id if the customer belongs to an approved operator org.
pub async fn approved_org(db: &sqlx::PgPool, customer: Option<&Customer>) -> AppResult<Option<Uuid>> {
    let Some(org) = customer.and_then(|c| c.org_id) else { return Ok(None) };
    let ok: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM orgs WHERE id = $1 AND status = 'approved'")
        .bind(org)
        .fetch_optional(db)
        .await?;
    Ok(ok.map(|r| r.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_emails() {
        assert_eq!(normalize_email(" J.Doe+promo@GMail.com "), "jdoe@gmail.com");
        assert_eq!(normalize_email("a.b+x@googlemail.com"), "ab@gmail.com");
        assert_eq!(normalize_email("first.last+x@southstar.com.au"), "first.last@southstar.com.au");
    }

    #[test]
    fn hashes_tokens() {
        assert_eq!(hash_token("abc").len(), 64);
        assert_ne!(hash_token("abc"), hash_token("abd"));
    }
}
