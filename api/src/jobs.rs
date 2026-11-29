//! Background work.
//! - every 30 s: sale lifecycle (scheduled → live → ended)
//! - every 60 s: commissions maturing, scheduled campaigns, session/cart cleanup
//! - daily (first tick after UTC midnight): low-stock email, recurring expenses, Stripe balance sync, IP truncation (S20)

use std::time::Duration;

use chrono::Utc;
use serde_json::json;
use uuid::Uuid;

use crate::{
    email::{self, Email},
    orders::html_escape,
    routes::{
        admin::{deliver_campaign, roll_recurring, sales},
        agent, stripe_webhook,
    },
    settings,
    state::AppState,
};

pub fn spawn(state: AppState) {
    let st = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(30));
        loop {
            tick.tick().await;
            if let Err(e) = sales::tick(&st).await {
                tracing::warn!(error = %e, "sales tick failed");
            }
        }
    });
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        loop {
            tick.tick().await;
            if let Err(e) = run(&state).await {
                tracing::warn!(error = %e, "background job failed");
            }
            if let Err(e) = daily(&state).await {
                tracing::warn!(error = %e, "daily job failed");
            }
        }
    });
}

async fn run(st: &AppState) -> anyhow::Result<()> {
    sqlx::query("UPDATE affiliate_commissions SET status = 'payable' WHERE status = 'held' AND payable_at <= now()")
        .execute(&st.db)
        .await?;
    sqlx::query("DELETE FROM admin_sessions WHERE expires_at < now()").execute(&st.db).await?;
    sqlx::query("DELETE FROM customer_sessions WHERE expires_at < now()").execute(&st.db).await?;
    sqlx::query("DELETE FROM magic_links WHERE expires_at < now() - interval '1 day'").execute(&st.db).await?;
    sqlx::query("DELETE FROM carts WHERE updated_at < now() - interval '30 days'").execute(&st.db).await?;
    sqlx::query("DELETE FROM webhook_events WHERE received_at < now() - interval '90 days'").execute(&st.db).await?;
    sqlx::query("DELETE FROM checkouts WHERE created_at < now() - interval '7 days'").execute(&st.db).await?;
    if let Err(e) = agent::release_stale(st).await {
        tracing::warn!(error = %e, "acp stale-session release failed");
    }
    // Agentic commerce: traffic counters → daily table; 24 h idempotency window; 90 d failure log.
    if let Err(e) = agent::traffic::flush(&st.db).await {
        tracing::warn!(error = %e, "agent traffic flush failed");
    }
    sqlx::query("DELETE FROM agent_idempotency WHERE created_at < now() - interval '24 hours'").execute(&st.db).await?;
    sqlx::query("DELETE FROM agent_failures WHERE at < now() - interval '90 days'").execute(&st.db).await?;
    sqlx::query("DELETE FROM search_terms_daily WHERE day < current_date - 90").execute(&st.db).await?;
    if let Err(e) = crate::reorder::expire_stale(st).await {
        tracing::warn!(error = %e, "stale reorder expiry failed");
    }

    let due: Vec<(Uuid,)> = sqlx::query_as(
        "UPDATE campaigns SET status = 'sending' WHERE status = 'scheduled' AND scheduled_at <= now() RETURNING id",
    )
    .fetch_all(&st.db)
    .await?;
    for (id,) in due {
        let st = st.clone();
        tokio::spawn(async move {
            if let Err(e) = deliver_campaign(&st, id).await {
                tracing::error!(error = %e, %id, "scheduled campaign failed");
            }
        });
    }
    Ok(())
}

/// Runs once per UTC day; the date is claimed atomically in `settings` so only one instance does it.
async fn daily(st: &AppState) -> anyhow::Result<()> {
    let today = Utc::now().date_naive().to_string();
    let claimed = sqlx::query(
        "INSERT INTO settings (key, value) VALUES ('jobs_daily', $1)
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now() WHERE settings.value <> EXCLUDED.value",
    )
    .bind(json!(today))
    .execute(&st.db)
    .await?
    .rows_affected();
    if claimed == 0 {
        return Ok(());
    }
    if let Err(e) = low_stock_email(st).await {
        tracing::warn!(error = %e, "low stock email failed");
    }
    if let Err(e) = roll_recurring(st).await {
        tracing::warn!(error = %e, "recurring expenses failed");
    }
    if let Err(e) = stripe_webhook::nightly_sync(st).await {
        tracing::warn!(error = %e, "stripe balance sync failed");
    }
    truncate_ips(st).await?;
    Ok(())
}

/// S20: IPs older than 30 days are truncated to /24 (IPv4) or /48 (IPv6) in every table that stores
/// them. `visits`, `contact_messages` and the session tables never store an IP. `audit_log` keeps
/// full IPs: it is append-only by design (DB trigger rejects UPDATE) — see SECURITY.md S20.
pub const IP_TABLES: &[(&str, &str, &str)] = &[
    ("login_events", "ip", "at"),
    ("orders", "ip", "created_at"),
    ("affiliates", "apply_ip", "created_at"),
];

pub async fn truncate_ips(st: &AppState) -> anyhow::Result<u64> {
    let mut n = 0;
    for (table, col, at) in IP_TABLES {
        // Static identifiers from the const above (S8: no user input in SQL text).
        n += sqlx::query(&format!(
            "UPDATE {table} SET {col} = network(set_masklen({col}, CASE WHEN family({col}) = 4 THEN 24 ELSE 48 END))::inet
             WHERE {at} < now() - interval '30 days' AND {col} IS NOT NULL AND masklen({col}) IN (32, 128)"
        ))
        .execute(&st.db)
        .await?
        .rows_affected();
    }
    Ok(n)
}

async fn low_stock_email(st: &AppState) -> anyhow::Result<()> {
    let rows: Vec<(String, String, i32, i32)> = sqlx::query_as(
        "SELECT p.title, v.sku, v.stock, v.low_stock_threshold FROM variants v JOIN products p ON p.id = v.product_id
         WHERE p.status = 'active' AND v.stock <= v.low_stock_threshold ORDER BY v.stock, p.title",
    )
    .fetch_all(&st.db)
    .await?;
    if rows.is_empty() {
        return Ok(());
    }
    let to = settings::finance(&st.db).await?.low_stock_email.filter(|e| !e.is_empty()).unwrap_or_else(|| st.cfg.contact_inbox.clone());
    let list: String = rows
        .iter()
        .map(|r| format!("<tr><td>{}</td><td style=\"font-family:monospace\">{}</td><td align=\"right\">{} / {}</td></tr>",
            html_escape(&r.0), html_escape(&r.1), r.2, r.3))
        .collect();
    let inner = format!(
        "<h1 style=\"font-family:'Inter Tight',Arial;text-transform:uppercase;font-size:22px\">Low Stock: {} Variants</h1>
         <table width=\"100%\">{list}</table><p><a href=\"{}/admin/inventory?low=true\" style=\"color:#0a0a0a\">Open inventory →</a></p>",
        rows.len(),
        st.cfg.site_url
    );
    st.mailer
        .send(Email {
            to: &to,
            subject: &format!("Low stock: {} variants", rows.len()),
            html: &email::layout("Low stock", &inner, ""),
            text: &format!("{} variants at or below threshold.", rows.len()),
            unsubscribe: None,
        })
        .await
}
