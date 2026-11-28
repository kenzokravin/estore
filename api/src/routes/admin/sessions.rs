//! Force sign-out (SECURITY.md S22, superadmin): session overview, Sign Out All Customers, Sign Out
//! All Admins (except me), per-user session lists and sign-out. Delete + per-account `session_epoch`
//! bump, typed confirmation for the global actions, fresh 2FA (S21 step-up), audited.

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    audit,
    auth::{self, AdminUser},
    error::{AppError, AppResult},
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/sessions", get(overview))
        .route("/sessions/revoke-customers", post(revoke_customers))
        .route("/sessions/revoke-admins", post(revoke_admins))
        .route("/admins/{id}/sessions", get(admin_sessions))
        .route("/admins/{id}/sign-out", post(admin_sign_out))
        .route("/customers/{id}/sessions", get(customer_sessions))
        .route("/customers/{id}/sign-out", post(customer_sign_out))
}

pub const CONFIRM_CUSTOMERS: &str = "SIGN OUT ALL CUSTOMERS";
pub const CONFIRM_ADMINS: &str = "SIGN OUT ALL ADMINS";

/// Session rows as JSON (device, /24 network, last seen). Capped (S19).
const ADMIN_ROWS: &str = "SELECT jsonb_build_object('id', left(s.token_hash, 12), 'admin_id', s.admin_id, 'email', a.email, 'created_at', s.created_at,
        'last_seen_at', s.last_seen_at, 'expires_at', s.expires_at, 'user_agent', s.user_agent, 'ip_net', s.ip_net::text,
        'mfa_at', s.mfa_at, 'current', s.token_hash = $1)
    FROM admin_sessions s JOIN admins a ON a.id = s.admin_id
    WHERE s.expires_at > now() AND s.epoch = a.session_epoch AND a.status = 'active'";

async fn overview(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_super()?;
    let (admins, customers, customer_accounts): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM admin_sessions s JOIN admins a ON a.id = s.admin_id
                  WHERE s.expires_at > now() AND s.epoch = a.session_epoch AND a.status = 'active'),
                (SELECT count(*) FROM customer_sessions WHERE expires_at > now()),
                (SELECT count(DISTINCT customer_id) FROM customer_sessions WHERE expires_at > now())",
    )
    .fetch_one(&st.db)
    .await?;
    let rows: Vec<(Value,)> = sqlx::query_as(&format!("{ADMIN_ROWS} ORDER BY s.last_seen_at DESC LIMIT 100"))
        .bind(&a.session)
        .fetch_all(&st.db)
        .await?;
    let policy = crate::settings::sessions(&st.db).await?;
    Ok(Json(json!({
        "admin_sessions": admins, "customer_sessions": customers, "customers_signed_in": customer_accounts,
        "admins": rows.into_iter().map(|r| r.0).collect::<Vec<_>>(),
        "policy": { "admin_session_days": policy.admin_session_days, "admin_idle_minutes": policy.admin_idle_minutes,
                    "customer_session_days": auth::CUSTOMER_SESSION_DAYS, "step_up_hours": auth::STEP_UP_HOURS, "reauth_minutes": auth::REAUTH_MINUTES },
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirm {
    confirm: String,
}

async fn revoke_customers(State(st): State<AppState>, a: AdminUser, Json(b): Json<Confirm>) -> AppResult<Json<Value>> {
    a.require_super()?;
    if b.confirm.trim() != CONFIRM_CUSTOMERS {
        return Err(AppError::unprocessable("confirm_mismatch", format!("Type {CONFIRM_CUSTOMERS} to confirm")));
    }
    a.require_step_up()?;
    let mut tx = st.db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '30s'").execute(&mut *tx).await?;
    let (sessions, accounts): (i64, i64) = sqlx::query_as(
        "WITH d AS (DELETE FROM customer_sessions RETURNING customer_id),
              u AS (UPDATE customers SET session_epoch = session_epoch + 1 WHERE id IN (SELECT DISTINCT customer_id FROM d) RETURNING id)
         SELECT (SELECT count(*) FROM d), (SELECT count(*) FROM u)",
    )
    .fetch_one(&mut *tx)
    .await?;
    audit::record(&mut tx, &a.ctx(), "sessions.revoke_all_customers", "session", None, None,
        Some(json!({"sessions": sessions, "accounts": accounts}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "sessions": sessions, "accounts": accounts })))
}

async fn revoke_admins(State(st): State<AppState>, a: AdminUser, Json(b): Json<Confirm>) -> AppResult<Json<Value>> {
    a.require_super()?;
    if b.confirm.trim() != CONFIRM_ADMINS {
        return Err(AppError::unprocessable("confirm_mismatch", format!("Type {CONFIRM_ADMINS} to confirm")));
    }
    a.require_step_up()?;
    let mut tx = st.db.begin().await?;
    let (sessions, accounts): (i64, i64) = sqlx::query_as(
        "WITH d AS (DELETE FROM admin_sessions WHERE admin_id <> $1 RETURNING admin_id),
              u AS (UPDATE admins SET session_epoch = session_epoch + 1 WHERE id <> $1 RETURNING id)
         SELECT (SELECT count(*) FROM d), (SELECT count(*) FROM u)",
    )
    .bind(a.id)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(&mut tx, &a.ctx(), "sessions.revoke_all_admins", "session", None, None,
        Some(json!({"sessions": sessions, "accounts": accounts, "kept": a.email}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "sessions": sessions, "accounts": accounts })))
}

async fn admin_sessions(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let rows: Vec<(Value,)> = sqlx::query_as(&format!("{ADMIN_ROWS} AND s.admin_id = $2 ORDER BY s.last_seen_at DESC LIMIT 50"))
        .bind(&a.session)
        .bind(id)
        .fetch_all(&st.db)
        .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn admin_sign_out(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    if id == a.id {
        return Err(AppError::unprocessable("self_change", "Use Sign Out to end your own session"));
    }
    a.require_step_up()?;
    let mut tx = st.db.begin().await?;
    let (email,): (String,) = sqlx::query_as("SELECT email FROM admins WHERE id = $1").bind(id).fetch_optional(&mut *tx).await?.ok_or(AppError::NotFound)?;
    let n = auth::revoke_admin(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "admin.sign_out", "admin", Some(id.to_string()), None, Some(json!({"email": email, "sessions": n}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "sessions": n })))
}

async fn customer_sessions(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    let rows: Vec<(Value,)> = sqlx::query_as(
        "SELECT jsonb_build_object('id', left(s.token_hash, 12), 'created_at', s.created_at, 'last_seen_at', s.last_seen_at,
                'expires_at', s.expires_at, 'last_auth_at', s.last_auth_at, 'user_agent', s.user_agent, 'ip_net', s.ip_net::text)
         FROM customer_sessions s JOIN customers c ON c.id = s.customer_id
         WHERE s.customer_id = $1 AND s.expires_at > now() AND s.epoch = c.session_epoch
         ORDER BY s.last_seen_at DESC LIMIT 50",
    )
    .bind(id)
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>() })))
}

async fn customer_sign_out(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    let mut tx = st.db.begin().await?;
    let (email,): (String,) = sqlx::query_as("SELECT email FROM customers WHERE id = $1").bind(id).fetch_optional(&mut *tx).await?.ok_or(AppError::NotFound)?;
    let n = auth::revoke_customer(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "customer.sign_out", "customer", Some(id.to_string()), None, Some(json!({"email": email, "sessions": n}))).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true, "sessions": n })))
}
