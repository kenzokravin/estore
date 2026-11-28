//! Thin Stripe REST client (form-encoded). Only what we use.

use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::Sha256;

use crate::{
    error::{AppError, AppResult},
    state::AppState,
};

const API: &str = "https://api.stripe.com/v1";

pub type Form = Vec<(String, String)>;

pub fn kv(form: &mut Form, k: impl Into<String>, v: impl ToString) {
    form.push((k.into(), v.to_string()));
}

fn key(state: &AppState) -> AppResult<&str> {
    state
        .cfg
        .stripe_secret
        .as_deref()
        .ok_or_else(|| AppError::unprocessable("payments_unavailable", "Payments aren't configured yet"))
}

pub async fn post(state: &AppState, path: &str, form: &Form, idempotency: Option<&str>) -> AppResult<Value> {
    let mut req = state.http.post(format!("{API}{path}")).bearer_auth(key(state)?).form(form);
    if let Some(k) = idempotency {
        req = req.header("Idempotency-Key", k);
    }
    handle(req.send().await.map_err(anyhow::Error::from)?).await
}

pub async fn get(state: &AppState, path: &str) -> AppResult<Value> {
    let req = state.http.get(format!("{API}{path}")).bearer_auth(key(state)?);
    handle(req.send().await.map_err(anyhow::Error::from)?).await
}

async fn handle(res: reqwest::Response) -> AppResult<Value> {
    let status = res.status();
    let body: Value = res.json().await.map_err(anyhow::Error::from)?;
    if !status.is_success() {
        let msg = body["error"]["message"].as_str().unwrap_or("Stripe error").to_string();
        tracing::warn!(%status, %msg, "stripe error");
        return Err(AppError::unprocessable("payment_error", msg));
    }
    Ok(body)
}

/// Verify `Stripe-Signature` header (v1 scheme, 5 min tolerance).
pub fn verify_webhook(secret: &str, header: &str, payload: &[u8]) -> bool {
    let mut ts = None;
    let mut sigs = vec![];
    for part in header.split(',') {
        if let Some((k, v)) = part.split_once('=') {
            match k {
                "t" => ts = Some(v),
                "v1" => sigs.push(v),
                _ => {}
            }
        }
    }
    let Some(ts) = ts else { return false };
    if let Ok(t) = ts.parse::<i64>() {
        if (chrono::Utc::now().timestamp() - t).abs() > 300 {
            return false;
        }
    } else {
        return false;
    }
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else { return false };
    mac.update(ts.as_bytes());
    mac.update(b".");
    mac.update(payload);
    let expected = hex::encode(mac.finalize().into_bytes());
    sigs.iter().any(|s| constant_eq(s.as_bytes(), expected.as_bytes()))
}

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_signature() {
        let secret = "whsec_test";
        let payload = br#"{"id":"evt_1"}"#;
        let ts = chrono::Utc::now().timestamp().to_string();
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(ts.as_bytes());
        mac.update(b".");
        mac.update(payload);
        let sig = hex::encode(mac.finalize().into_bytes());
        assert!(verify_webhook(secret, &format!("t={ts},v1={sig}"), payload));
        assert!(!verify_webhook(secret, &format!("t={ts},v1=deadbeef"), payload));
    }
}
