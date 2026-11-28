use axum::{extract::State, routing::post, Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    email::{self, Email},
    error::{AppError, AppResult},
    orders::html_escape,
    auth::ClientInfo,
    routes::subscribe::{is_bot, valid_email},
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/contact", post(contact))
}

#[derive(Deserialize)]
struct Body {
    name: String,
    email: String,
    topic: Option<String>,
    message: String,
    /// Honeypot — real users leave it empty.
    #[serde(default)]
    website: String,
    /// Honeypot (S13): bots fill it.
    #[serde(default)]
    hp: String,
    /// Milliseconds spent filling the form; humans take > 3 s.
    t: Option<i64>,
}

async fn contact(State(st): State<AppState>, client: ClientInfo, Json(b): Json<Body>) -> AppResult<Json<Value>> {
    if !b.website.is_empty() || is_bot(&b.hp, b.t) {
        return Ok(Json(json!({ "ok": true })));
    }
    st.limits.forms.ip(client.ip)?;
    // Strip control chars: name/topic end up in an email subject (S17).
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
    let name = &clean(b.name.trim());
    let message = b.message.trim();
    if name.is_empty() || name.len() > 120 || message.is_empty() || message.len() > 5000 || !valid_email(&b.email) {
        return Err(AppError::bad("invalid_input", "Please fill in your name, a valid email and a message"));
    }
    let topic = b.topic.as_deref().map(|t| clean(t).chars().take(60).collect::<String>());
    sqlx::query("INSERT INTO contact_messages (name, email, topic, message) VALUES ($1,$2,$3,$4)")
        .bind(name)
        .bind(b.email.trim())
        .bind(&topic)
        .bind(message)
        .execute(&st.db)
        .await?;
    let topic_s = topic.unwrap_or_else(|| "General".into());
    let inner = format!(
        "<p><b>{}</b> &lt;{}&gt; — {}</p><p style=\"white-space:pre-wrap\">{}</p>",
        html_escape(name),
        html_escape(b.email.trim()),
        html_escape(&topic_s),
        html_escape(message)
    );
    let html = email::layout("New contact message", &inner, "");
    let text = format!("{name} <{}> — {topic_s}\n\n{message}", b.email.trim());
    if let Err(e) = st
        .mailer
        .send(Email {
            to: &st.cfg.contact_inbox,
            subject: &format!("[Contact] {topic_s} — {name}"),
            html: &html,
            text: &text,
            unsubscribe: None,
        })
        .await
    {
        tracing::warn!(error = %e, "contact email failed");
    }
    Ok(Json(json!({ "ok": true })))
}
