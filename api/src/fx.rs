//! Daily FX refresh (AUD base).

use std::time::Duration;

use serde::Deserialize;

use crate::{money::SUPPORTED, state::AppState};

#[derive(Deserialize)]
struct Resp {
    rates: std::collections::HashMap<String, f64>,
}

pub async fn refresh(state: &AppState) -> anyhow::Result<usize> {
    let resp: Resp = state.http.get(&state.cfg.fx_api_url).send().await?.error_for_status()?.json().await?;
    let mut n = 0;
    for (cur, rate) in resp.rates {
        if SUPPORTED.contains(&cur.as_str()) && rate > 0.0 {
            sqlx::query(
                "INSERT INTO fx_rates (currency, rate, updated_at) VALUES ($1, $2, now())
                 ON CONFLICT (currency) DO UPDATE SET rate = EXCLUDED.rate, updated_at = now()",
            )
            .bind(&cur)
            .bind(rate)
            .execute(&state.db)
            .await?;
            n += 1;
        }
    }
    Ok(n)
}

pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        loop {
            match refresh(&state).await {
                Ok(n) => tracing::info!(n, "fx rates refreshed"),
                Err(e) => tracing::warn!(error = %e, "fx refresh failed (keeping previous rates)"),
            }
            tokio::time::sleep(Duration::from_secs(24 * 3600)).await;
        }
    });
}
