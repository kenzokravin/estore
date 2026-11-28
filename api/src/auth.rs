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

pub fn client_info(parts: &Parts) -> ClientInfo {
    let fwd = parts
        .headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .and_then(|v| v.trim().parse::<IpAddr>().ok());
    let ip = fwd.or_else(|| parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip()));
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
}

impl AdminUser {
    pub fn ctx(&self) -> AuditCtx {
        AuditCtx::admin(self.id, &self.email, &self.client)
    }

    /// Owner passes every check; otherwise role must be listed.
    pub fn require(&self, roles: &[&str]) -> AppResult<()> {
        if self.role == "owner" || roles.contains(&self.role.as_str()) {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

impl FromRequestParts<AppState> for AdminUser {
    type Rejection = AppError;

    /// Missing/invalid session → 404 so the admin API does not advertise itself.
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        let token = jar.get(ADMIN_COOKIE).map(|c| c.value().to_string()).ok_or(AppError::NotFound)?;
        // Absolute expiry (12 h) + idle timeout (30 min); touching last_seen extends idle only.
        let row: Option<(Uuid, String, String, bool)> = sqlx::query_as(
            "UPDATE admin_sessions s SET last_seen_at = now() FROM admins a
             WHERE a.id = s.admin_id AND s.token_hash = $1 AND s.expires_at > now()
               AND s.last_seen_at > now() - interval '30 minutes'
             RETURNING a.id, a.email, a.role, s.mfa_ok",
        )
        .bind(hash_token(&token))
        .fetch_optional(&state.db)
        .await?;
        let (id, email, role, mfa_ok) = row.ok_or(AppError::NotFound)?;
        // Signed in but TOTP enrolment pending: only /me, /logout and /totp/* are reachable.
        let path = parts.uri.path();
        // Exact match (path is relative to the /api/admin nest): `ends_with` let `/pages/me` etc. through.
        let enrol_paths = ["/me", "/logout", "/totp/setup", "/totp/verify"];
        let path = path.strip_prefix("/api/admin").unwrap_or(path);
        if !mfa_ok && !enrol_paths.contains(&path) {
            return Err(AppError::ForbiddenCode("totp_enrollment_required", "Set up two-factor authentication to continue".into()));
        }
        Ok(Self { id, email, role, client: client_info(parts) })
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
}

impl Customer {
    pub fn ctx(&self) -> AuditCtx {
        AuditCtx::customer(self.id, &self.email, &self.client)
    }
}

pub async fn customer_from_parts(state: &AppState, parts: &Parts) -> AppResult<Option<Customer>> {
    let jar = CookieJar::from_headers(&parts.headers);
    let Some(token) = jar.get(CUSTOMER_COOKIE).map(|c| c.value().to_string()) else {
        return Ok(None);
    };
    let row: Option<(Uuid, String, Option<String>, Option<Uuid>)> = sqlx::query_as(
        "SELECT c.id, c.email, c.name, c.org_id FROM customer_sessions s
         JOIN customers c ON c.id = s.customer_id
         WHERE s.token_hash = $1 AND s.expires_at > now()",
    )
    .bind(hash_token(&token))
    .fetch_optional(&state.db)
    .await?;
    Ok(row.map(|(id, email, name, org_id)| Customer { id, email, name, org_id, client: client_info(parts) }))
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
