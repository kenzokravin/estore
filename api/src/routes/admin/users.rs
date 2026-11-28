//! Admin users (PLAN 19a, superadmin only): list, invite by email (one-time 48 h set-password link),
//! change role, deactivate / reactivate (kills sessions), reset 2FA. The last active superadmin can't
//! be demoted or deactivated (409 `last_superadmin`). Invite acceptance is public but token-gated.

use axum::{
    extract::{Path, State},
    routing::{get, post, put},
    Json, Router,
};
use axum_extra::extract::CookieJar;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    audit::{self, AuditCtx},
    auth::{self, AdminUser, ClientInfo, ROLES, SUPERADMIN},
    email::{self, Email},
    error::{AppError, AppResult},
    orders::html_escape,
    state::AppState,
};

const INVITE_HOURS: i64 = 48;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admins", get(list).post(invite))
        .route("/admins/{id}", put(update))
        .route("/admins/{id}/deactivate", post(deactivate))
        .route("/admins/{id}/reactivate", post(reactivate))
        .route("/admins/{id}/reset-2fa", post(reset_2fa))
        .route("/admins/{id}/resend-invite", post(resend_invite))
        .route("/invite/{token}", get(invite_info).post(accept_invite))
}

const ADMIN_JSON: &str = "
    SELECT jsonb_build_object('id', a.id, 'email', a.email, 'name', a.name, 'role', a.role, 'status', a.status,
        'totp_enabled', a.totp_secret IS NOT NULL, 'last_login_at', a.last_login_at, 'created_at', a.created_at,
        'deactivated_at', a.deactivated_at, 'last_active_at', s.last_seen, 'sessions', COALESCE(s.n, 0),
        'invite_expires_at', i.expires_at, 'invited_by', ib.email)
    FROM admins a
    LEFT JOIN LATERAL (SELECT max(last_seen_at) AS last_seen, count(*) FILTER (WHERE expires_at > now()) AS n
                       FROM admin_sessions WHERE admin_id = a.id) s ON true
    LEFT JOIN LATERAL (SELECT expires_at FROM admin_invites
                       WHERE admin_id = a.id AND used_at IS NULL ORDER BY created_at DESC LIMIT 1) i ON a.status = 'invited'
    LEFT JOIN admins ib ON ib.id = a.invited_by";

async fn admin_json(conn: &mut sqlx::PgConnection, id: Uuid) -> AppResult<Value> {
    let (v,): (Value,) = sqlx::query_as(&format!("{ADMIN_JSON} WHERE a.id = $1")).bind(id).fetch_optional(conn).await?.ok_or(AppError::NotFound)?;
    Ok(v)
}

async fn list(State(st): State<AppState>, a: AdminUser) -> AppResult<Json<Value>> {
    a.require_super()?;
    // Admin teams are small; cap defensively (S19) rather than paginate.
    let rows: Vec<(Value,)> = sqlx::query_as(&format!(
        "{ADMIN_JSON} ORDER BY (a.status = 'deactivated'), (a.role = 'superadmin') DESC, a.created_at LIMIT 200"
    ))
    .fetch_all(&st.db)
    .await?;
    Ok(Json(json!({ "items": rows.into_iter().map(|r| r.0).collect::<Vec<_>>(), "me": a.id })))
}

fn valid_role(r: &str) -> AppResult<()> {
    if ROLES.contains(&r) { Ok(()) } else { Err(AppError::unprocessable("invalid_role", "Role must be superadmin or admin")) }
}

fn clean_name(n: Option<&str>) -> AppResult<Option<String>> {
    let n = n.map(str::trim).filter(|s| !s.is_empty());
    if n.is_some_and(|s| s.chars().count() > 80 || s.contains(['\r', '\n', '<', '>'])) {
        return Err(AppError::unprocessable("invalid_name", "Names are up to 80 characters"));
    }
    Ok(n.map(str::to_string))
}

/// Lock the active superadmins (id order) and refuse if `target` is the only one left.
pub(crate) async fn guard_last_superadmin(conn: &mut sqlx::PgConnection, target: Uuid) -> AppResult<()> {
    let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM admins WHERE role = 'superadmin' AND status = 'active' ORDER BY id FOR UPDATE")
        .fetch_all(conn)
        .await?;
    if ids.len() <= 1 && ids.iter().any(|r| r.0 == target) {
        return Err(AppError::Conflict("last_superadmin", "There must always be at least one active superadmin".into()));
    }
    Ok(())
}

/// New one-time link for `admin_id`; earlier unused links stop working.
async fn issue_invite(conn: &mut sqlx::PgConnection, admin_id: Uuid, by: Uuid) -> AppResult<(String, DateTime<Utc>)> {
    sqlx::query("UPDATE admin_invites SET expires_at = LEAST(expires_at, now()) WHERE admin_id = $1 AND used_at IS NULL")
        .bind(admin_id)
        .execute(&mut *conn)
        .await?;
    let token = auth::random_token();
    let (exp,): (DateTime<Utc>,) = sqlx::query_as(
        "INSERT INTO admin_invites (token_hash, admin_id, created_by, expires_at) VALUES ($1,$2,$3, now() + make_interval(hours => $4::int))
         RETURNING expires_at",
    )
    .bind(auth::hash_token(&token))
    .bind(admin_id)
    .bind(by)
    .bind(INVITE_HOURS as i32)
    .fetch_one(&mut *conn)
    .await?;
    Ok((token, exp))
}

/// Email the link after commit (dev without SES: the mailer logs the text body, link included).
fn send_invite(st: &AppState, to: String, name: Option<String>, role: String, inviter: String, token: String) {
    let st = st.clone();
    tokio::spawn(async move {
        let link = format!("{}/admin/invite/{token}", st.cfg.site_url);
        let hi = name.as_deref().map(|n| format!("Hi {},", html_escape(n))).unwrap_or_else(|| "Hi,".into());
        let inner = format!(
            "<h1 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;font-size:22px\">You're Invited</h1>
             <p>{hi}</p><p>{} has invited you to the Southstar admin as <strong>{}</strong>.</p>
             <p><a href=\"{link}\" style=\"display:inline-block;background:#0a0a0a;color:#ffffff;padding:12px 18px;text-decoration:none;font-weight:600\">Set Your Password</a></p>
             <p style=\"color:#8A8A86;font-size:13px\">This link works once and expires in {INVITE_HOURS} hours. You'll set up two-factor authentication straight after.</p>",
            html_escape(&inviter),
            if role == SUPERADMIN { "Superadmin" } else { "Admin" },
        );
        let text = format!("You've been invited to the Southstar admin. Set your password (link works once, expires in {INVITE_HOURS} h): {link}");
        let r = st
            .mailer
            .send(Email { to: &to, subject: "Your Southstar admin invite", html: &email::layout("Admin invite", &inner, ""), text: &text, unsubscribe: None })
            .await;
        if let Err(e) = r {
            tracing::warn!(error = %e, "admin invite email failed");
        }
    });
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InviteIn {
    email: String,
    name: Option<String>,
    role: String,
}

async fn invite(State(st): State<AppState>, a: AdminUser, Json(b): Json<InviteIn>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    valid_role(&b.role)?;
    let email = b.email.trim().to_ascii_lowercase();
    if !crate::routes::subscribe::valid_email(&email) {
        return Err(AppError::unprocessable("invalid_email", "Enter a valid email address"));
    }
    let name = clean_name(b.name.as_deref())?;
    let mut tx = st.db.begin().await?;
    let exists: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM admins WHERE email = $1").bind(&email).fetch_optional(&mut *tx).await?;
    if exists.is_some() {
        return Err(AppError::Conflict("admin_exists", "That email already has an admin account".into()));
    }
    let (id,): (Uuid,) = sqlx::query_as(
        "INSERT INTO admins (email, name, role, status, invited_by) VALUES ($1,$2,$3,'invited',$4) RETURNING id",
    )
    .bind(&email)
    .bind(&name)
    .bind(&b.role)
    .bind(a.id)
    .fetch_one(&mut *tx)
    .await?;
    let (token, exp) = issue_invite(&mut tx, id, a.id).await?;
    let after = admin_json(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "admin.invite", "admin", Some(id.to_string()), None, Some(after.clone())).await?;
    tx.commit().await?;
    send_invite(&st, email, name, b.role, a.email.clone(), token);
    Ok(Json(json!({ "ok": true, "id": id, "invite_expires_at": exp, "admin": after })))
}

async fn resend_invite(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    let mut tx = st.db.begin().await?;
    let row: Option<(String, Option<String>, String, String)> =
        sqlx::query_as("SELECT email, name, role, status FROM admins WHERE id = $1 FOR UPDATE").bind(id).fetch_optional(&mut *tx).await?;
    let (email, name, role, status) = row.ok_or(AppError::NotFound)?;
    if status != "invited" {
        return Err(AppError::Conflict("not_invited", "Only pending invites can be re-sent".into()));
    }
    let (token, exp) = issue_invite(&mut tx, id, a.id).await?;
    audit::record(&mut tx, &a.ctx(), "admin.invite_resent", "admin", Some(id.to_string()), None, Some(json!({"expires_at": exp}))).await?;
    tx.commit().await?;
    send_invite(&st, email, name, role, a.email.clone(), token);
    Ok(Json(json!({ "ok": true, "invite_expires_at": exp })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateIn {
    role: Option<String>,
    name: Option<String>,
}

async fn update(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>, Json(b): Json<UpdateIn>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    if let Some(r) = &b.role {
        valid_role(r)?;
    }
    let name = clean_name(b.name.as_deref())?;
    let mut tx = st.db.begin().await?;
    let before = admin_json(&mut tx, id).await?;
    let role_change = b.role.as_deref().filter(|r| Some(*r) != before["role"].as_str());
    if role_change.is_some() {
        // Last-superadmin first (409), so the sole superadmin gets the real reason.
        if before["role"] == SUPERADMIN {
            guard_last_superadmin(&mut tx, id).await?;
        }
        if id == a.id {
            return Err(AppError::unprocessable("self_change", "Ask another superadmin to change your own role"));
        }
    }
    sqlx::query("UPDATE admins SET role = COALESCE($2, role), name = CASE WHEN $3 THEN $4 ELSE name END WHERE id = $1")
        .bind(id)
        .bind(role_change)
        .bind(b.name.is_some())
        .bind(&name)
        .execute(&mut *tx)
        .await?;
    // S5: privilege change → every session for that admin ends (they sign in again with the new role).
    if role_change.is_some() {
        auth::revoke_admin(&mut tx, id).await?;
    }
    let after = admin_json(&mut tx, id).await?;
    let action = if role_change.is_some() { "admin.role_change" } else { "admin.update" };
    audit::record(&mut tx, &a.ctx(), action, "admin", Some(id.to_string()), Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    Ok(Json(after))
}

async fn deactivate(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    let mut tx = st.db.begin().await?;
    let before = admin_json(&mut tx, id).await?;
    if before["status"] == "deactivated" {
        return Ok(Json(before));
    }
    if before["role"] == SUPERADMIN {
        guard_last_superadmin(&mut tx, id).await?;
    }
    if id == a.id {
        return Err(AppError::unprocessable("self_change", "You can't deactivate yourself"));
    }
    sqlx::query("UPDATE admins SET status = 'deactivated', deactivated_at = now() WHERE id = $1").bind(id).execute(&mut *tx).await?;
    auth::revoke_admin(&mut tx, id).await?;
    sqlx::query("UPDATE admin_invites SET expires_at = LEAST(expires_at, now()) WHERE admin_id = $1 AND used_at IS NULL")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let after = admin_json(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "admin.deactivate", "admin", Some(id.to_string()), Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    Ok(Json(after))
}

/// Back to active (or to invited, if they never set a password — re-send the invite).
async fn reactivate(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    let mut tx = st.db.begin().await?;
    let before = admin_json(&mut tx, id).await?;
    if before["status"] != "deactivated" {
        return Ok(Json(before));
    }
    sqlx::query(
        "UPDATE admins SET status = CASE WHEN password_hash IS NULL THEN 'invited' ELSE 'active' END, deactivated_at = NULL WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let after = admin_json(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "admin.reactivate", "admin", Some(id.to_string()), Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    Ok(Json(after))
}

/// Clears the authenticator; the admin must enrol again at next sign-in (2FA is mandatory).
async fn reset_2fa(State(st): State<AppState>, a: AdminUser, Path(id): Path<Uuid>) -> AppResult<Json<Value>> {
    a.require_super()?;
    a.require_step_up()?;
    if id == a.id {
        return Err(AppError::unprocessable("self_change", "Re-enrol your own authenticator from Security"));
    }
    let mut tx = st.db.begin().await?;
    let before = admin_json(&mut tx, id).await?;
    // totp_last_step is kept so codes from the old device can never be replayed.
    sqlx::query("UPDATE admins SET totp_secret = NULL, totp_pending = NULL WHERE id = $1").bind(id).execute(&mut *tx).await?;
    auth::revoke_admin(&mut tx, id).await?;
    let after = admin_json(&mut tx, id).await?;
    audit::record(&mut tx, &a.ctx(), "admin.totp_reset", "admin", Some(id.to_string()), Some(before), Some(after.clone())).await?;
    tx.commit().await?;
    Ok(Json(after))
}

// ── invite acceptance (public, token-gated) ─────────────────────

async fn invite_row(conn: &mut sqlx::PgConnection, token: &str, lock: bool) -> AppResult<(Uuid, String, Option<String>, String)> {
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::NotFound);
    }
    let sql = format!(
        "SELECT a.id, a.email, a.name, a.role FROM admin_invites i JOIN admins a ON a.id = i.admin_id
         WHERE i.token_hash = $1 AND i.used_at IS NULL AND i.expires_at > now() AND a.status = 'invited'{}",
        if lock { " FOR UPDATE OF i, a" } else { "" }
    );
    sqlx::query_as(&sql).bind(auth::hash_token(token)).fetch_optional(conn).await?.ok_or(AppError::NotFound)
}

async fn invite_info(State(st): State<AppState>, client: ClientInfo, Path(token): Path<String>) -> AppResult<Json<Value>> {
    st.limits.forms.ip(client.ip)?;
    let mut c = st.db.acquire().await?;
    let (_, email, name, role) = invite_row(&mut c, &token, false).await?;
    Ok(Json(json!({ "email": email, "name": name, "role": role })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AcceptIn {
    password: String,
    name: Option<String>,
}

/// Sets the password, activates the account and signs the browser in. The new session is limited
/// to TOTP enrolment until a code is verified (2FA mandatory, S5).
async fn accept_invite(
    State(st): State<AppState>,
    client: ClientInfo,
    jar: CookieJar,
    Path(token): Path<String>,
    Json(b): Json<AcceptIn>,
) -> AppResult<(CookieJar, Json<Value>)> {
    st.limits.login_ip.ip(client.ip)?;
    if b.password.chars().count() < 12 || b.password.len() > 256 {
        return Err(AppError::unprocessable("weak_password", "Use at least 12 characters"));
    }
    let name = clean_name(b.name.as_deref())?;
    let hash = auth::hash_password(&b.password)?;
    let mut tx = st.db.begin().await?;
    let (id, email, _, role) = invite_row(&mut tx, &token, true).await?;
    sqlx::query("UPDATE admin_invites SET used_at = now() WHERE token_hash = $1").bind(auth::hash_token(&token)).execute(&mut *tx).await?;
    sqlx::query(
        "UPDATE admins SET password_hash = $2, status = 'active', name = COALESCE($3, name), totp_secret = NULL, totp_pending = NULL,
           last_login_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(&hash)
    .bind(&name)
    .execute(&mut *tx)
    .await?;
    let mfa_ok = !st.cfg.totp_enforce;
    let session = auth::random_token();
    auth::insert_admin_session(&mut tx, &st, &session, id, mfa_ok, false, &client).await?;
    audit::record(&mut tx, &AuditCtx::admin(id, &email, &client), "admin.invite_accepted", "admin", Some(id.to_string()), None,
        Some(json!({"role": role}))).await?;
    tx.commit().await?;
    auth::login_event(&st.db, "admin", Some(id), &email, &client, true).await;
    Ok((jar.add(auth::admin_cookie(&st, session)), Json(json!({ "ok": true, "id": id, "email": email, "role": role, "totp_enabled": false, "totp_required": !mfa_ok }))))
}
