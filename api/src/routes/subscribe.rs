//! Newsletter: double opt-in subscribe, confirm (→ welcome code), one-click unsubscribe.

use axum::{
    extract::{Query, State},
    response::Redirect,
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::{random_token, ClientInfo},
    email::{self, Email},
    error::{AppError, AppResult},
    settings,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/subscribe", post(subscribe))
        .route("/subscribe/confirm", get(confirm))
        .route("/unsubscribe", get(unsubscribe_get).post(unsubscribe_post))
}

/// Honeypot filled or form submitted implausibly fast → treat as bot (caller returns a silent 200).
pub fn is_bot(hp: &str, t: Option<i64>) -> bool {
    !hp.trim().is_empty() || t.is_some_and(|t| t < 3000)
}

pub fn valid_email(e: &str) -> bool {
    let e = e.trim();
    e.len() <= 254 && e.split_once('@').is_some_and(|(l, d)| !l.is_empty() && d.contains('.') && !d.ends_with('.'))
        && !e.contains(char::is_whitespace)
}

#[derive(Deserialize)]
struct SubBody {
    email: String,
    source: Option<String>,
    /// Honeypot (S13): bots fill it.
    #[serde(default)]
    hp: String,
    /// Milliseconds spent filling the form; humans take > 3 s.
    t: Option<i64>,
}

async fn subscribe(State(st): State<AppState>, client: ClientInfo, Json(b): Json<SubBody>) -> AppResult<Json<Value>> {
    if is_bot(&b.hp, b.t) {
        return Ok(Json(json!({ "ok": true })));
    }
    st.limits.forms.ip(client.ip)?;
    let email = b.email.trim().to_ascii_lowercase();
    if !valid_email(&email) {
        return Err(AppError::bad("invalid_email", "Enter a valid email"));
    }
    let token = random_token();
    let row: (String, String) = sqlx::query_as(
        "INSERT INTO subscribers (email, source, token) VALUES ($1,$2,$3)
         ON CONFLICT (email) DO UPDATE SET
           status = CASE WHEN subscribers.status IN ('unsubscribed') THEN 'pending' ELSE subscribers.status END,
           source = COALESCE(subscribers.source, EXCLUDED.source)
         RETURNING status, token",
    )
    .bind(&email)
    .bind(b.source.as_deref().map(|s| s.chars().take(40).collect::<String>()))
    .bind(&token)
    .fetch_one(&st.db)
    .await?;
    if row.0 == "pending" {
        let link = format!("{}/api/subscribe/confirm?token={}", st.cfg.site_url, row.1);
        let inner = format!(
            "<h1 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;font-size:24px\">Confirm Your Spot</h1>
             <p>One tap and you're in the Southstar community — new drops, field notes from the coast, and 10% off your first order.</p>
             <p><a href=\"{link}\" style=\"display:inline-block;background:#0a0a0a;color:#fff;padding:14px 22px;text-decoration:none;font-family:'Inter Tight',Arial;text-transform:uppercase;letter-spacing:.08em;font-size:13px\">Confirm Subscription</a></p>
             <p style=\"color:#8a8a86;font-size:13px\">Didn't sign up? Ignore this email.</p>"
        );
        let html = email::layout("Confirm your subscription", &inner, "");
        let text = format!("Confirm your Southstar subscription: {link}");
        if let Err(e) = st
            .mailer
            .send(Email { to: &email, subject: "Confirm your Southstar subscription", html: &html, text: &text, unsubscribe: None })
            .await
        {
            tracing::warn!(error = %e, "confirm email failed");
        }
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct TokenQ {
    token: String,
    /// Signed campaign send token (FINANCE 60): attributes the unsubscribe to that campaign.
    s: Option<String>,
}

async fn confirm(State(st): State<AppState>, Query(q): Query<TokenQ>) -> AppResult<Redirect> {
    let row: Option<(String, String)> = sqlx::query_as(
        "UPDATE subscribers SET status = 'confirmed', confirmed_at = COALESCE(confirmed_at, now())
         WHERE token = $1 AND status IN ('pending','confirmed') RETURNING email, token",
    )
    .bind(&q.token)
    .fetch_optional(&st.db)
    .await?;
    let Some((email, token)) = row else { return Ok(Redirect::to("/community/invalid")) };
    let code = settings::get(&st.db, "welcome_code").await?.and_then(|v| v.as_str().map(str::to_string));
    // Claim the welcome atomically: two concurrent confirm clicks both pass the confirm UPDATE above,
    // but only one can flip welcome_code from NULL, so the welcome email goes out once.
    let claimed: Option<(String,)> = match &code {
        Some(code) => sqlx::query_as("UPDATE subscribers SET welcome_code = $2 WHERE token = $1 AND welcome_code IS NULL RETURNING email")
            .bind(&token)
            .bind(code)
            .fetch_optional(&st.db)
            .await?,
        None => None,
    };
    if let (Some(code), Some(_)) = (code, claimed) {
        let unsub = format!("{}/api/unsubscribe?token={token}", st.cfg.site_url);
        let inner = format!(
            "<h1 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;font-size:24px\">Welcome Aboard</h1>
             <p>You're in. Here's 10% off your first order:</p>
             <p style=\"font-family:'JetBrains Mono',monospace;font-size:22px;letter-spacing:.12em;border:1px solid #0a0a0a;display:inline-block;padding:12px 18px\">{code}</p>
             <p><a href=\"{}/shop?utm_source=southstar&utm_medium=email&utm_campaign=welcome\" style=\"color:#0a0a0a\">Shop now →</a></p>",
            st.cfg.site_url
        );
        let html = email::layout("Welcome to Southstar", &inner, &format!(" · <a href=\"{unsub}\" style=\"color:#8a8a86\">Unsubscribe</a>"));
        let text = format!("Welcome to Southstar. Your 10% first-order code: {code}");
        if let Err(e) = st
            .mailer
            .send(Email { to: &email, subject: "Welcome — here's 10% off", html: &html, text: &text, unsubscribe: Some(&unsub) })
            .await
        {
            tracing::warn!(error = %e, "welcome email failed");
        }
    }
    Ok(Redirect::to("/community/confirmed"))
}

async fn do_unsub(st: &AppState, token: &str, send: Option<&str>) -> AppResult<bool> {
    let send_id = send.and_then(|s| crate::routes::email_track::verify(&st.cfg.secret, s));
    let mut tx = st.db.begin().await?;
    let sub: Option<(uuid::Uuid,)> = sqlx::query_as(
        "UPDATE subscribers SET status = 'unsubscribed', unsubscribed_at = now() WHERE token = $1 AND status <> 'unsubscribed' RETURNING id",
    )
    .bind(token)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((sid,)) = sub {
        // The signed send if it belongs to this subscriber; else their latest send in the last 30 days.
        let hit: Option<(uuid::Uuid, uuid::Uuid)> = sqlx::query_as(
            "UPDATE campaign_sends SET unsubscribed_at = now() WHERE id = (
                SELECT id FROM campaign_sends WHERE subscriber_id = $1 AND (id = $2 OR ($2 IS NULL AND sent_at > now() - interval '30 days'))
                ORDER BY sent_at DESC LIMIT 1) RETURNING id, campaign_id",
        )
        .bind(sid)
        .bind(send_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((_, cid)) = hit {
            sqlx::query("UPDATE subscribers SET unsubscribed_campaign_id = $2 WHERE id = $1").bind(sid).bind(cid).execute(&mut *tx).await?;
        }
    }
    tx.commit().await?;
    Ok(sub.is_some())
}

async fn unsubscribe_get(State(st): State<AppState>, Query(q): Query<TokenQ>) -> AppResult<Redirect> {
    do_unsub(&st, &q.token, q.s.as_deref()).await?;
    Ok(Redirect::to("/community/unsubscribed"))
}

/// RFC 8058 one-click (`List-Unsubscribe-Post`).
async fn unsubscribe_post(State(st): State<AppState>, Query(q): Query<TokenQ>) -> AppResult<Json<Value>> {
    do_unsub(&st, &q.token, q.s.as_deref()).await?;
    Ok(Json(json!({ "ok": true })))
}
