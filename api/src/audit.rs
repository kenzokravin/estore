//! Append-only audit log. Call `record` inside the same transaction as the mutation.

use serde::Serialize;
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::auth::ClientInfo;

#[derive(Debug, Clone)]
pub struct AuditCtx {
    pub actor_type: &'static str,
    pub actor_id: Option<Uuid>,
    pub actor_email: Option<String>,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}

impl AuditCtx {
    fn with(actor_type: &'static str, id: Option<Uuid>, email: Option<&str>, c: Option<&ClientInfo>) -> Self {
        Self {
            actor_type,
            actor_id: id,
            actor_email: email.map(str::to_string),
            ip: c.and_then(|c| c.ip).map(|i| i.to_string()),
            user_agent: c.and_then(|c| c.user_agent.clone()),
        }
    }
    pub fn admin(id: Uuid, email: &str, c: &ClientInfo) -> Self {
        Self::with("admin", Some(id), Some(email), Some(c))
    }
    /// Failed login etc.: email claimed but not authenticated.
    pub fn anon_admin(email: &str, c: &ClientInfo) -> Self {
        Self::with("admin", None, Some(email), Some(c))
    }
    pub fn system() -> Self {
        Self::with("system", None, None, None)
    }
    pub fn agent(c: &ClientInfo) -> Self {
        Self::with("agent", None, None, Some(c))
    }
    pub fn customer(id: Uuid, email: &str, c: &ClientInfo) -> Self {
        Self::with("customer", Some(id), Some(email), Some(c))
    }
}

pub fn snap<T: Serialize>(v: &T) -> Option<Value> {
    serde_json::to_value(v).ok()
}

pub async fn record(
    conn: &mut PgConnection,
    ctx: &AuditCtx,
    action: &str,
    entity_type: &str,
    entity_id: Option<String>,
    before: Option<Value>,
    after: Option<Value>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO audit_log (actor_type, actor_id, actor_email, action, entity_type, entity_id, before, after, ip, user_agent)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9::inet,$10)",
    )
    .bind(ctx.actor_type)
    .bind(ctx.actor_id)
    .bind(&ctx.actor_email)
    .bind(action)
    .bind(entity_type)
    .bind(entity_id)
    .bind(before)
    .bind(after)
    .bind(&ctx.ip)
    .bind(&ctx.user_agent)
    .execute(conn)
    .await?;
    Ok(())
}
