//! Daily FX refresh (AUD base). Primary source `FX_API_URL` (Frankfurter/ECB); currencies it doesn't
//! publish (TWD) come from `FX_FALLBACK_URL` (open.er-api.com). Missing either way → keep the last rate.

use std::{collections::HashMap, time::Duration};

use serde::Deserialize;

use crate::{money::SUPPORTED, state::AppState};

#[derive(Deserialize)]
struct Resp {
    rates: HashMap<String, f64>,
}

const FALLBACK_URL: &str = "https://open.er-api.com/v6/latest/AUD";

async fn fetch(state: &AppState, url: &str) -> anyhow::Result<HashMap<String, f64>> {
    let r: Resp = state.http.get(url).send().await?.error_for_status()?.json().await?;
    Ok(r.rates)
}

/// Supported non-AUD currencies the response lacks.
fn missing(rates: &HashMap<String, f64>) -> Vec<&'static str> {
    SUPPORTED.iter().copied().filter(|c| *c != "AUD" && !rates.get(*c).is_some_and(|r| *r > 0.0)).collect()
}

pub async fn refresh(state: &AppState) -> anyhow::Result<usize> {
    let mut rates = fetch(state, &state.cfg.fx_api_url).await.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "primary fx source failed");
        HashMap::new()
    });
    let gaps = missing(&rates);
    if !gaps.is_empty() {
        let url = std::env::var("FX_FALLBACK_URL").ok().filter(|u| !u.trim().is_empty()).unwrap_or_else(|| FALLBACK_URL.into());
        match fetch(state, &url).await {
            Ok(extra) => {
                for c in &gaps {
                    if let Some(r) = extra.get(*c).filter(|r| **r > 0.0) {
                        rates.insert(c.to_string(), *r);
                    }
                }
            }
            Err(e) => tracing::warn!(error = %e, ?gaps, "fallback fx source failed"),
        }
    }
    let mut n = 0;
    for (cur, rate) in rates {
        if SUPPORTED.contains(&cur.as_str()) && cur != "AUD" && rate > 0.0 {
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
    if n == 0 {
        anyhow::bail!("no fx rates from any source");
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

#[cfg(test)]
mod tests {
    #[test]
    fn finds_gaps() {
        let rates = [("USD", 0.65), ("THB", 23.0)].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let gaps = super::missing(&rates);
        assert!(gaps.contains(&"TWD") && gaps.contains(&"IDR") && !gaps.contains(&"USD") && !gaps.contains(&"AUD"));
    }
}
