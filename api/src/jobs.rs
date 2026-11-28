//! Periodic background work: commission maturation, scheduled campaigns, session cleanup.

use std::time::Duration;

use uuid::Uuid;

use crate::{routes::admin::deliver_campaign, state::AppState};

pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        loop {
            tick.tick().await;
            if let Err(e) = run(&state).await {
                tracing::warn!(error = %e, "background job failed");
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
