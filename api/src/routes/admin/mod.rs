//! Admin API. Hidden: noindex/no-store on every response, unauthenticated → 404,
//! login rate-limited, every mutation audited in-transaction.

mod agents;
pub mod banners;
mod catalog;
mod commerce;
mod content;
mod marketing;
pub mod sales;
mod customers;
mod finance;
mod inventory;
mod partners;
mod system;
mod todo;
mod data;
pub(crate) mod users;
mod sessions;
mod newsletter_stats;

pub use customers::{RFM_CTE, SEGMENTS};
pub use finance::roll_recurring;

pub use marketing::deliver as deliver_campaign;

use axum::{
    extract::{Query, State},
    http::{header, HeaderValue},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::CookieJar;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, QueryBuilder};
use tower_http::set_header::SetResponseHeaderLayer;
use uuid::Uuid;

use crate::{
    audit::{self, AuditCtx},
    auth::{self, AdminUser, ClientInfo, ADMIN_COOKIE},
    error::{AppError, AppResult},
    state::AppState,
};

pub fn router(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .route("/totp/setup", post(totp_setup))
        .route("/totp/verify", post(totp_verify))
        .route("/step-up", post(step_up))
        .route("/audit", get(audit_list))
        .route("/audit.csv", get(audit_csv))
        .merge(catalog::router())
        .merge(banners::router())
        .merge(content::router())
        .merge(commerce::router())
        .merge(marketing::router())
        .merge(sales::router())
        .merge(inventory::router())
        .merge(finance::router())
        .merge(customers::router())
        .merge(partners::router())
        .merge(system::router())
        .merge(todo::router())
        .merge(data::router())
        .merge(users::router())
        .merge(sessions::router())
        .merge(newsletter_stats::router())
        .merge(agents::router())
        .merge(crate::routes::payment_methods::admin_router())
        .method_not_allowed_fallback(|| async { axum::http::StatusCode::NOT_FOUND })
        .layer(axum::middleware::from_fn_with_state(state, crate::guard::invalidate_on_write))
        .layer(SetResponseHeaderLayer::overriding(
            header::HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow"),
        ))
        .layer(SetResponseHeaderLayer::overriding(header::CACHE_CONTROL, HeaderValue::from_static("no-store")))
}

/// Pagination query used across admin lists.
#[derive(Deserialize, Default)]
pub struct PageQ {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub q: Option<String>,
    pub status: Option<String>,
}

impl PageQ {
    pub fn limit(&self) -> i64 {
        self.per_page.unwrap_or(50).clamp(1, 100)
    }
    pub fn offset(&self) -> i64 {
        (self.page.unwrap_or(1).max(1) - 1) * self.limit()
    }
    pub fn like(&self) -> Option<String> {
        self.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("%{}%", s.replace('%', "")))
    }
}

pub fn ok() -> Json<Value> {
    Json(json!({ "ok": true }))
}

// ── auth ───────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::csv_cell;

    #[test]
    fn totp_step_matches_window_only() {
        let secret = totp_rs::Secret::Raw(b"12345678901234567890".to_vec()).to_encoded().to_string();
        let t = totp_rs::TOTP::new(totp_rs::Algorithm::SHA1, 6, 1, 30, b"12345678901234567890".to_vec()).unwrap();
        let now = 1_700_000_000u64;
        let cur = (now / 30) as i64;
        assert_eq!(super::totp_step(&secret, &t.generate(now), now), Some(cur));
        assert_eq!(super::totp_step(&secret, &t.generate(now - 30), now), Some(cur - 1));
        assert_eq!(super::totp_step(&secret, &t.generate(now + 30), now), Some(cur + 1));
        assert_eq!(super::totp_step(&secret, &t.generate(now - 90), now), None);
        assert_eq!(super::totp_step(&secret, "12345", now), None);
    }

    #[test]
    fn csv_cells_neutralise_formulas() {
        assert_eq!(csv_cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(csv_cell("@SUM(A1)"), "\"'@SUM(A1)\"");
        assert_eq!(csv_cell("+61 400"), "\"'+61 400\"");
        assert_eq!(csv_cell("-1+cmd|' /C calc'!A0"), "\"'-1+cmd|' /C calc'!A0\"");
        assert_eq!(csv_cell("\tx"), "\"'\tx\"");
        assert_eq!(csv_cell("-12.50"), "\"-12.50\"");
        assert_eq!(csv_cell("-1e9"), "\"'-1e9\"");
        assert_eq!(csv_cell("plain"), "\"plain\"");
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoginBody {
    email: String,
    password: String,
    totp: Option<String>,
}

async fn login(
    State(st): State<AppState>,
    client: ClientInfo,
    jar: CookieJar,
    Json(b): Json<LoginBody>,
) -> AppResult<(CookieJar, Json<Value>)> {
    st.limits.login_ip.ip(client.ip)?;
    let email = b.email.trim().to_ascii_lowercase();
    if !st.limits.login_account.check(&format!("a:{email}")) {
        auth::lockout_notice(&st, "admin", &email);
        return Err(AppError::TooMany);
    }
    // Invited (no password yet) and deactivated admins can't sign in; they get the same answer as
    // an unknown email (S5: no enumeration).
    let row: Option<(Uuid, String, String, Option<String>)> =
        sqlx::query_as("SELECT id, password_hash, role, totp_secret FROM admins WHERE email = $1 AND status = 'active' AND password_hash IS NOT NULL")
            .bind(&email)
            .fetch_optional(&st.db)
            .await?;
    if row.is_none() {
        auth::dummy_verify(&b.password);
    }
    let verified = row.as_ref().filter(|r| auth::verify_password(&b.password, &r.1));
    let totp_ok = match verified {
        None => false,
        Some(r) => match (&r.3, b.totp.as_deref()) {
            (None, _) => true,
            (Some(secret), Some(code)) => accept_totp(&st.db, r.0, secret, code).await?,
            (Some(_), None) => false,
        },
    };
    auth::login_event(&st.db, "admin", row.as_ref().map(|r| r.0), &email, &client, totp_ok).await;
    let mut tx = st.db.begin().await?;
    if !totp_ok {
        audit::record(&mut tx, &AuditCtx::anon_admin(&email, &client), "admin.login_failed", "admin",
            row.as_ref().map(|r| r.0.to_string()), None,
            Some(json!({"reason": if verified.is_some() { "totp" } else { "password" }}))).await?;
        tx.commit().await?;
        let needs_totp = verified.is_some_and(|r| r.3.is_some()) && b.totp.is_none();
        return Err(if needs_totp {
            AppError::unprocessable("totp_required", "Enter your authenticator code")
        } else {
            AppError::unprocessable("invalid_credentials", "Email or password is incorrect")
        });
    }
    let (id, _, role, secret) = row.expect("verified");
    // S5 / PLAN 19a: 2FA is mandatory for both roles; without it the session can only enrol.
    let has_secret = secret.is_some();
    let mfa_ok = !(st.cfg.totp_enforce && !has_secret);
    // Rotate: drop the session this browser had, if any.
    if let Some(old) = jar.get(ADMIN_COOKIE) {
        sqlx::query("DELETE FROM admin_sessions WHERE token_hash = $1").bind(auth::hash_token(old.value())).execute(&mut *tx).await?;
    }
    let token = auth::random_token();
    // S21: rolling session (`admin_session_days`), at the account's epoch; a TOTP sign-in counts as the
    // step-up for the next 12 h.
    auth::insert_admin_session(&mut tx, &st, &token, id, mfa_ok, has_secret, &client).await?;
    sqlx::query("UPDATE admins SET last_login_at = now() WHERE id = $1").bind(id).execute(&mut *tx).await?;
    audit::record(&mut tx, &AuditCtx::admin(id, &email, &client), "admin.login", "admin", Some(id.to_string()), None, None).await?;
    tx.commit().await?;
    Ok((jar.add(auth::admin_cookie(&st, token)), Json(json!({ "id": id, "email": email, "role": role, "totp_enabled": has_secret, "totp_required": !mfa_ok }))))
}

/// 30 s time-step a 6-digit code matches (current ±1 step for clock skew), constant-time compare.
fn totp_step(secret_b32: &str, code: &str, now: u64) -> Option<i64> {
    let secret = totp_rs::Secret::Encoded(secret_b32.to_string()).to_bytes().ok()?;
    let t = totp_rs::TOTP::new(totp_rs::Algorithm::SHA1, 6, 1, 30, secret).ok()?;
    let code = code.trim();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let cur = now / 30;
    // Check every candidate (no early exit) so timing doesn't reveal which step matched.
    let mut hit = None;
    for step in [cur.saturating_sub(1), cur, cur + 1] {
        if ct_eq(t.generate(step * 30).as_bytes(), code.as_bytes()) {
            hit = Some(step as i64);
        }
    }
    hit
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// S5 replay protection: a valid code is accepted only if its time-step is newer than the last one
/// this admin used. The claim is a single conditional UPDATE, so two concurrent uses of the same code
/// can't both win.
async fn accept_totp<'e, E: sqlx::PgExecutor<'e>>(db: E, admin_id: Uuid, secret_b32: &str, code: &str) -> AppResult<bool> {
    let Some(step) = totp_step(secret_b32, code, now_secs()) else { return Ok(false) };
    let won: Option<(Uuid,)> = sqlx::query_as("UPDATE admins SET totp_last_step = $2 WHERE id = $1 AND totp_last_step < $2 RETURNING id")
        .bind(admin_id)
        .bind(step)
        .fetch_optional(db)
        .await?;
    Ok(won.is_some())
}

async fn logout(State(st): State<AppState>, a: AdminUser, jar: CookieJar) -> AppResult<(CookieJar, Json<Value>)> {
    let mut tx = st.db.begin().await?;
    if let Some(c) = jar.get(ADMIN_COOKIE) {
        sqlx::query("DELETE FROM admin_sessions WHERE token_hash = $1").bind(auth::hash_token(c.value())).execute(&mut *tx).await?;
    }
    audit::record(&mut tx, &a.ctx(), "admin.logout", "admin", Some(a.id.to_string()), None, None).await?;
    tx.commit().await?;
    Ok((jar.remove(auth::removal(ADMIN_COOKIE)), ok()))
}

async fn secret_present(st: &AppState, id: Uuid) -> AppResult<bool> {
    let (has,): (bool,) = sqlx::query_as("SELECT totp_secret IS NOT NULL FROM admins WHERE id = $1").bind(id).fetch_one(&st.db).await?;
    Ok(has)
}

async fn me(State(st): State<AppState>, a: AdminUser, jar: CookieJar) -> AppResult<Json<Value>> {
    let enabled = secret_present(&st, a.id).await?;
    let token = jar.get(ADMIN_COOKIE).map(|c| auth::hash_token(c.value())).unwrap_or_default();
    let (mfa_ok,): (bool,) = sqlx::query_as("SELECT mfa_ok FROM admin_sessions WHERE token_hash = $1").bind(token).fetch_one(&st.db).await?;
    let step_up_until = a.mfa_at.map(|t| t + chrono::Duration::hours(auth::STEP_UP_HOURS));
    Ok(Json(json!({ "id": a.id, "email": a.email, "role": a.role, "totp_enabled": enabled, "totp_required": !mfa_ok, "step_up_until": step_up_until })))
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct TotpSetup {
    /// Required when TOTP is already on (re-enrolment): a valid, unused code from the current device.
    current_code: Option<String>,
}

/// Start TOTP enrolment: returns a fresh secret + otpauth URL (QR). The secret is stored as
/// `totp_pending` and only replaces the active one when `/totp/verify` succeeds. Re-enrolling an
/// account that already has TOTP needs `current_code` (a stolen session alone can't swap the device).
async fn totp_setup(State(st): State<AppState>, a: AdminUser, body: Option<Json<TotpSetup>>) -> AppResult<Json<Value>> {
    let b = body.map(|b| b.0).unwrap_or_default();
    let (active,): (Option<String>,) = sqlx::query_as("SELECT totp_secret FROM admins WHERE id = $1").bind(a.id).fetch_one(&st.db).await?;
    if let Some(secret) = &active {
        st.limits.login_ip.ip(a.client.ip)?;
        if !st.limits.login_account.check(&format!("a:{}", a.email)) {
            return Err(AppError::TooMany);
        }
        let code = b.current_code.as_deref().filter(|c| !c.trim().is_empty()).ok_or_else(|| {
            AppError::unprocessable("current_code_required", "Enter a code from your current authenticator to re-enrol")
        })?;
        if !accept_totp(&st.db, a.id, secret, code).await? {
            let mut tx = st.db.begin().await?;
            audit::record(&mut tx, &a.ctx(), "admin.totp_setup_failed", "admin", Some(a.id.to_string()), None,
                Some(json!({"reason": "current_code"}))).await?;
            tx.commit().await?;
            return Err(AppError::unprocessable("invalid_code", "That code didn't match your current authenticator (codes work once)"));
        }
    }
    let mut raw = [0u8; 20];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut raw);
    let secret = totp_rs::Secret::Raw(raw.to_vec());
    let b32 = secret.to_encoded().to_string();
    let mut tx = st.db.begin().await?;
    sqlx::query("UPDATE admins SET totp_pending = $2 WHERE id = $1").bind(a.id).bind(&b32).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), "admin.totp_setup", "admin", Some(a.id.to_string()), None,
        Some(json!({"reenrol": active.is_some()}))).await?;
    tx.commit().await?;
    let url = format!(
        "otpauth://totp/Southstar:{}?secret={b32}&issuer=Southstar&algorithm=SHA1&digits=6&period=30",
        url::form_urlencoded::byte_serialize(a.email.as_bytes()).collect::<String>()
    );
    Ok(Json(json!({ "secret": b32, "otpauth_url": url })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TotpVerify {
    code: String,
}

async fn totp_verify(State(st): State<AppState>, a: AdminUser, jar: CookieJar, Json(b): Json<TotpVerify>) -> AppResult<Json<Value>> {
    st.limits.login_ip.ip(a.client.ip)?;
    let (pending, had): (Option<String>, bool) =
        sqlx::query_as("SELECT totp_pending, totp_secret IS NOT NULL FROM admins WHERE id = $1").bind(a.id).fetch_one(&st.db).await?;
    let pending = pending.ok_or_else(|| AppError::unprocessable("no_enrolment", "Start setup first"))?;
    let Some(step) = totp_step(&pending, &b.code, now_secs()) else {
        let mut tx = st.db.begin().await?;
        audit::record(&mut tx, &a.ctx(), "admin.totp_verify_failed", "admin", Some(a.id.to_string()), None, None).await?;
        tx.commit().await?;
        return Err(AppError::unprocessable("invalid_code", "That code didn't match — check your authenticator's clock"));
    };
    let mut tx = st.db.begin().await?;
    // Swap only the pending secret we just checked (a concurrent setup may have replaced it). The
    // verified step becomes the last used one, so this exact code can't then be replayed at sign-in.
    let swapped = sqlx::query(
        "UPDATE admins SET totp_secret = totp_pending, totp_pending = NULL, totp_last_step = GREATEST(totp_last_step, $3)
         WHERE id = $1 AND totp_pending = $2",
    )
    .bind(a.id)
    .bind(&pending)
    .bind(step)
    .execute(&mut *tx)
    .await?;
    if swapped.rows_affected() == 0 {
        return Err(AppError::Conflict("enrolment_changed", "Setup was restarted elsewhere — scan the new code".into()));
    }
    // Other sessions predate MFA: revoke them; this one becomes fully authorised.
    let token = jar.get(ADMIN_COOKIE).map(|c| auth::hash_token(c.value())).unwrap_or_default();
    sqlx::query("DELETE FROM admin_sessions WHERE admin_id = $1 AND token_hash <> $2").bind(a.id).bind(&token).execute(&mut *tx).await?;
    sqlx::query("UPDATE admin_sessions SET mfa_ok = true, mfa_at = now() WHERE token_hash = $1").bind(&token).execute(&mut *tx).await?;
    audit::record(&mut tx, &a.ctx(), if had { "admin.totp_reenrolled" } else { "admin.totp_enabled" }, "admin",
        Some(a.id.to_string()), None, None).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "totp_enabled": true })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StepUp {
    code: String,
}

/// S21 step-up: a fresh TOTP code re-arms this session for sensitive actions for 12 h.
async fn step_up(State(st): State<AppState>, a: AdminUser, Json(b): Json<StepUp>) -> AppResult<Json<Value>> {
    st.limits.login_ip.ip(a.client.ip)?;
    if !st.limits.login_account.check(&format!("a:{}", a.email)) {
        return Err(AppError::TooMany);
    }
    let (secret,): (Option<String>,) = sqlx::query_as("SELECT totp_secret FROM admins WHERE id = $1").bind(a.id).fetch_one(&st.db).await?;
    let Some(secret) = secret else {
        return Err(AppError::unprocessable("totp_not_enabled", "Set up two-factor authentication first"));
    };
    let ok = accept_totp(&st.db, a.id, &secret, &b.code).await?;
    let mut tx = st.db.begin().await?;
    if ok {
        sqlx::query("UPDATE admin_sessions SET mfa_at = now() WHERE token_hash = $1").bind(&a.session).execute(&mut *tx).await?;
    }
    audit::record(&mut tx, &a.ctx(), if ok { "admin.step_up" } else { "admin.step_up_failed" }, "admin", Some(a.id.to_string()), None, None).await?;
    tx.commit().await?;
    if !ok {
        return Err(AppError::unprocessable("invalid_code", "That code didn't match (codes work once)"));
    }
    Ok(Json(json!({ "ok": true, "valid_hours": auth::STEP_UP_HOURS })))
}

// ── audit ──────────────────────────────────────────────────────

#[derive(Deserialize)]
struct AuditQ {
    actor: Option<String>,
    entity_type: Option<String>,
    entity_id: Option<String>,
    action: Option<String>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    page: Option<i64>,
    per_page: Option<i64>,
    /// Keyset cursor from a previous page's `next_cursor` (preferred over `page` for deep pages).
    cursor: Option<String>,
}

/// `"<rfc3339>|<uuid>"` ↔ (at, id) for keyset pagination over (at DESC, id DESC).
pub fn parse_cursor(c: Option<&str>) -> Option<(DateTime<Utc>, Uuid)> {
    let (t, id) = c?.split_once('|')?;
    Some((DateTime::parse_from_rfc3339(t).ok()?.with_timezone(&Utc), id.parse().ok()?))
}

pub fn make_cursor(at: DateTime<Utc>, id: Uuid) -> String {
    format!("{}|{id}", at.to_rfc3339())
}

#[derive(Serialize, FromRow)]
struct AuditRow {
    id: Uuid,
    at: DateTime<Utc>,
    actor_type: String,
    actor_id: Option<Uuid>,
    actor_email: Option<String>,
    action: String,
    entity_type: String,
    entity_id: Option<String>,
    before: Option<Value>,
    after: Option<Value>,
    ip: Option<String>,
    user_agent: Option<String>,
}

fn audit_query<'a>(q: &'a AuditQ, select: &str) -> QueryBuilder<'a, sqlx::Postgres> {
    let mut qb = QueryBuilder::new(format!("SELECT {select} FROM audit_log WHERE true"));
    if let Some(a) = q.actor.as_deref().filter(|s| !s.is_empty()) {
        match a.parse::<Uuid>() {
            Ok(id) => qb.push(" AND actor_id = ").push_bind(id),
            Err(_) => qb.push(" AND (actor_email ILIKE ").push_bind(format!("%{a}%")).push(" OR actor_type = ").push_bind(a).push(")"),
        };
    }
    if let Some(v) = q.entity_type.as_deref().filter(|s| !s.is_empty()) {
        qb.push(" AND entity_type = ").push_bind(v);
    }
    if let Some(v) = q.entity_id.as_deref().filter(|s| !s.is_empty()) {
        qb.push(" AND entity_id = ").push_bind(v);
    }
    if let Some(v) = q.action.as_deref().filter(|s| !s.is_empty()) {
        qb.push(" AND action LIKE ").push_bind(format!("{}%", v.replace('%', "")));
    }
    if let Some(v) = q.from {
        qb.push(" AND at >= ").push_bind(v);
    }
    if let Some(v) = q.to {
        qb.push(" AND at < ").push_bind(v);
    }
    qb
}

const AUDIT_COLS: &str = "id, at, actor_type, actor_id, actor_email, action, entity_type, entity_id, before, after, host(ip) AS ip, user_agent";

async fn audit_list(State(st): State<AppState>, a: AdminUser, Query(q): Query<AuditQ>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let per = q.per_page.unwrap_or(50).clamp(1, 100);
    let page = q.page.unwrap_or(1).max(1);
    let (total,): (i64,) = audit_query(&q, "count(*)").build_query_as().fetch_one(&st.db).await?;
    let mut qb = audit_query(&q, AUDIT_COLS);
    match parse_cursor(q.cursor.as_deref()) {
        Some((at, id)) => {
            qb.push(" AND (at, id) < (").push_bind(at).push(", ").push_bind(id).push(")");
            qb.push(" ORDER BY at DESC, id DESC LIMIT ").push_bind(per);
        }
        None => {
            qb.push(" ORDER BY at DESC, id DESC LIMIT ").push_bind(per).push(" OFFSET ").push_bind((page - 1) * per);
        }
    }
    let items: Vec<AuditRow> = qb.build_query_as().fetch_all(&st.db).await?;
    let next = (items.len() as i64 == per).then(|| items.last().map(|r| make_cursor(r.at, r.id))).flatten();
    Ok(Json(json!({ "items": items, "total": total, "next_cursor": next })))
}

pub fn csv_cell(s: &str) -> String {
    // Quote + neutralise spreadsheet formula injection (= + - @ tab CR). Plain numbers ("-12.50")
    // can't be formulas and stay numeric for Xero/Excel.
    let numeric = s.parse::<f64>().is_ok_and(f64::is_finite) && !s.contains(['e', 'E', 'i', 'I', 'n', 'N']);
    let s = if !numeric && s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
    format!("\"{}\"", s.replace('"', "\"\""))
}

pub fn csv_response(filename: &str, body: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{filename}\"")),
        ],
        body,
    )
        .into_response()
}

async fn audit_csv(State(st): State<AppState>, a: AdminUser, Query(q): Query<AuditQ>) -> AppResult<Response> {
    a.require_super()?;
    let mut tx = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '30s'").execute(&mut *tx).await?;
    let mut qb = audit_query(&q, AUDIT_COLS);
    qb.push(" ORDER BY at DESC LIMIT 50000");
    let rows: Vec<AuditRow> = qb.build_query_as().fetch_all(&mut *tx).await?;
    tx.commit().await?;
    let mut out = String::from("at,actor_type,actor_email,action,entity_type,entity_id,ip,before,after\n");
    for r in rows {
        let cells = [
            r.at.to_rfc3339(),
            r.actor_type,
            r.actor_email.unwrap_or_default(),
            r.action,
            r.entity_type,
            r.entity_id.unwrap_or_default(),
            r.ip.unwrap_or_default(),
            r.before.map(|v| v.to_string()).unwrap_or_default(),
            r.after.map(|v| v.to_string()).unwrap_or_default(),
        ];
        out.push_str(&cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    Ok(csv_response("audit.csv", out))
}
