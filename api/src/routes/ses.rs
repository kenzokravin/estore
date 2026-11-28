//! SES feedback via SNS (SECURITY.md S4/S17): `POST /api/ses/events`.
//!
//! Every message is signature-checked (SignatureVersion 1 = SHA1withRSA, 2 = SHA256withRSA) against
//! the signing certificate, which is fetched only from `https://sns.<region>.amazonaws.com/*.pem`
//! (host allowlist, S12) and cached. `SubscriptionConfirmation` is confirmed by GETting its
//! `SubscribeURL` only when that URL passes the same host check. Bounce (permanent) / Complaint
//! notifications suppress the address: subscriber → bounced/unsubscribed, customer → suppressed.
//! Idempotent via `webhook_events` (`provider = 'ses'`, event id = SNS MessageId).

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use axum::{body::Bytes, extract::State, http::StatusCode, routing::post, Router};
use base64::Engine;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    audit::{self, AuditCtx},
    error::AppResult,
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/ses/events", post(events))
}

/// `https://sns.<region>.amazonaws.com/<path>` with no userinfo/port; `pem` also requires a `.pem` path.
pub fn allowed_sns_url(raw: &str, pem: bool) -> Option<url::Url> {
    let u = url::Url::parse(raw).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let host = u.host_str()?;
    let region = host.strip_prefix("sns.")?.strip_suffix(".amazonaws.com")?;
    if region.is_empty() || !region.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return None;
    }
    if pem && !u.path().ends_with(".pem") {
        return None;
    }
    Some(u)
}

/// Canonical string SNS signs (keys in this order, `Subject` only when present).
pub fn string_to_sign(m: &Value) -> Option<String> {
    let keys: &[&str] = match m["Type"].as_str()? {
        "Notification" => &["Message", "MessageId", "Subject", "Timestamp", "TopicArn", "Type"],
        "SubscriptionConfirmation" | "UnsubscribeConfirmation" => {
            &["Message", "MessageId", "SubscribeURL", "Timestamp", "Token", "TopicArn", "Type"]
        }
        _ => return None,
    };
    let mut out = String::new();
    for k in keys {
        match m[*k].as_str() {
            Some(v) => {
                out.push_str(k);
                out.push('\n');
                out.push_str(v);
                out.push('\n');
            }
            None if *k == "Subject" => {}
            None => return None,
        }
    }
    Some(out)
}

/// Minimal DER walk: (tag, contents, rest).
fn tlv(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let tag = *b.first()?;
    let l0 = *b.get(1)? as usize;
    let (len, hdr) = if l0 < 0x80 {
        (l0, 2)
    } else {
        let n = l0 & 0x7f;
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | *b.get(2 + i)? as usize;
        }
        (len, 2 + n)
    };
    let body = b.get(hdr..hdr.checked_add(len)?)?;
    Some((tag, body, &b[hdr + len..]))
}

/// X.509 certificate (DER) → PKCS#1 RSAPublicKey bytes (what `ring` verifies with).
pub fn rsa_key_from_cert(der: &[u8]) -> Option<Vec<u8>> {
    let (0x30, cert, _) = tlv(der)? else { return None };
    let (0x30, tbs, _) = tlv(cert)? else { return None };
    let mut rest = tbs;
    let (tag, _, r) = tlv(rest)?;
    if tag == 0xa0 {
        rest = r; // explicit version
    }
    // serial, signature alg, issuer, validity, subject
    for _ in 0..5 {
        rest = tlv(rest)?.2;
    }
    let (0x30, spki, _) = tlv(rest)? else { return None };
    let (0x30, _alg, r) = tlv(spki)? else { return None };
    let (0x03, bits, _) = tlv(r)? else { return None };
    let (0, key) = bits.split_first()? else { return None };
    Some(key.to_vec())
}

pub fn pem_to_der(pem: &str) -> Option<Vec<u8>> {
    let start = pem.find("-----BEGIN CERTIFICATE-----")? + "-----BEGIN CERTIFICATE-----".len();
    let end = pem[start..].find("-----END CERTIFICATE-----")? + start;
    let b64: String = pem[start..end].chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD.decode(b64).ok()
}

/// Verify an SNS message against a PEM signing certificate.
pub fn verify_with_cert(m: &Value, cert_pem: &str) -> bool {
    let alg: &dyn ring::signature::VerificationAlgorithm = match m["SignatureVersion"].as_str() {
        Some("1") => &ring::signature::RSA_PKCS1_2048_8192_SHA1_FOR_LEGACY_USE_ONLY,
        Some("2") => &ring::signature::RSA_PKCS1_2048_8192_SHA256,
        _ => return false,
    };
    let (Some(msg), Some(sig)) = (
        string_to_sign(m),
        m["Signature"].as_str().and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok()),
    ) else {
        return false;
    };
    let Some(key) = pem_to_der(cert_pem).and_then(|d| rsa_key_from_cert(&d)) else { return false };
    ring::signature::UnparsedPublicKey::new(alg, key).verify(msg.as_bytes(), &sig).is_ok()
}

type CertCache = Mutex<HashMap<String, (Instant, String)>>;

fn cert_cache() -> &'static CertCache {
    static C: OnceLock<CertCache> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

async fn signing_cert(st: &AppState, url: &url::Url) -> anyhow::Result<String> {
    let key = url.to_string();
    if let Some((at, pem)) = cert_cache().lock().expect("cert cache").get(&key) {
        if at.elapsed() < Duration::from_secs(24 * 3600) {
            return Ok(pem.clone());
        }
    }
    let pem = st.http.get(url.clone()).send().await?.error_for_status()?.text().await?;
    anyhow::ensure!(pem.len() < 16 * 1024 && pem.contains("BEGIN CERTIFICATE"), "not a certificate");
    let mut c = cert_cache().lock().expect("cert cache");
    if c.len() > 64 {
        c.clear();
    }
    c.insert(key, (Instant::now(), pem.clone()));
    Ok(pem)
}

/// SNS message → 200 (handled / ignored) or 400 (bad signature / not SNS).
async fn events(State(st): State<AppState>, body: Bytes) -> AppResult<StatusCode> {
    let Ok(m) = serde_json::from_slice::<Value>(&body) else { return Ok(StatusCode::BAD_REQUEST) };
    let Some(cert_url) = m["SigningCertURL"].as_str().and_then(|u| allowed_sns_url(u, true)) else {
        return Ok(StatusCode::BAD_REQUEST);
    };
    // Optional topic pin: only our SES feedback topic(s).
    let topic = m["TopicArn"].as_str().unwrap_or_default();
    if !st.cfg.sns_topic_arns.is_empty() && !st.cfg.sns_topic_arns.iter().any(|t| t == topic) {
        return Ok(StatusCode::BAD_REQUEST);
    }
    // Cert must come from the same region as the topic.
    let topic_region = topic.split(':').nth(3).unwrap_or_default();
    if cert_url.host_str() != Some(&format!("sns.{topic_region}.amazonaws.com")) {
        return Ok(StatusCode::BAD_REQUEST);
    }
    let pem = match signing_cert(&st, &cert_url).await {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "sns signing cert fetch failed");
            return Ok(StatusCode::SERVICE_UNAVAILABLE); // SNS retries
        }
    };
    if !verify_with_cert(&m, &pem) {
        tracing::warn!(topic, "sns signature rejected");
        return Ok(StatusCode::BAD_REQUEST);
    }
    // Replay window: SNS timestamps are fresh; refuse anything over an hour old.
    let fresh = m["Timestamp"].as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok())
        .is_some_and(|t| (Utc::now() - t.with_timezone(&Utc)).num_minutes().abs() < 60);
    if !fresh {
        return Ok(StatusCode::BAD_REQUEST);
    }

    let eid = format!("sns:{}", m["MessageId"].as_str().unwrap_or_default());
    let kind = m["Type"].as_str().unwrap_or_default().to_string();
    let (row_id, processed): (Uuid, Option<DateTime<Utc>>) = sqlx::query_as(
        "INSERT INTO webhook_events (event_id, type, provider, payload) VALUES ($1,$2,'ses',$3)
         ON CONFLICT (event_id) DO UPDATE SET payload = EXCLUDED.payload RETURNING id, processed_at",
    )
    .bind(&eid)
    .bind(&kind)
    .bind(&m)
    .fetch_one(&st.db)
    .await?;
    if processed.is_some() {
        return Ok(StatusCode::OK);
    }
    let result = handle(&st, &m).await;
    sqlx::query("UPDATE webhook_events SET processed_at = CASE WHEN $2::text IS NULL THEN now() END, error = $2 WHERE id = $1")
        .bind(row_id)
        .bind(result.as_ref().err().map(|e| format!("{e}")))
        .execute(&st.db)
        .await?;
    result.map(|_| StatusCode::OK)
}

async fn handle(st: &AppState, m: &Value) -> AppResult<()> {
    match m["Type"].as_str().unwrap_or_default() {
        "SubscriptionConfirmation" => {
            let Some(u) = m["SubscribeURL"].as_str().and_then(|u| allowed_sns_url(u, false)) else {
                tracing::warn!("sns SubscribeURL host not allowed; not confirming");
                return Ok(());
            };
            st.http.get(u).send().await.map_err(anyhow::Error::from)?.error_for_status().map_err(anyhow::Error::from)?;
            tracing::info!(topic = %m["TopicArn"], "sns subscription confirmed");
        }
        "Notification" => {
            let msg: Value = m["Message"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
            for (email, reason) in suppressions(&msg) {
                suppress(st, &email, reason).await?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// (address, reason) pairs to suppress from an SES notification / event-publishing message.
pub fn suppressions(msg: &Value) -> Vec<(String, &'static str)> {
    let kind = msg["notificationType"].as_str().or(msg["eventType"].as_str()).unwrap_or_default();
    let (list, reason) = match kind {
        // Transient bounces (mailbox full, etc.) aren't suppressed.
        "Bounce" if msg["bounce"]["bounceType"] == "Permanent" => (&msg["bounce"]["bouncedRecipients"], "bounce"),
        "Complaint" => (&msg["complaint"]["complainedRecipients"], "complaint"),
        _ => return vec![],
    };
    list.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| r["emailAddress"].as_str())
                // `Name <addr>` → addr
                .map(|e| e.rsplit_once('<').map(|(_, a)| a.trim_end_matches('>')).unwrap_or(e).trim().to_ascii_lowercase())
                .filter(|e| e.contains('@') && e.len() <= 320)
                .map(|e| (e, reason))
                .collect()
        })
        .unwrap_or_default()
}

async fn suppress(st: &AppState, email: &str, reason: &'static str) -> AppResult<()> {
    let mut tx = st.db.begin().await?;
    let status = if reason == "bounce" { "bounced" } else { "unsubscribed" };
    let subs = sqlx::query(
        "UPDATE subscribers SET status = $2, unsubscribed_at = COALESCE(unsubscribed_at, now())
         WHERE lower(email) = $1 AND status NOT IN ('bounced', $2)",
    )
    .bind(email)
    .bind(status)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    // FINANCE 60: attribute the bounce/complaint to the latest campaign send in the last 7 days.
    sqlx::query(&format!(
        "UPDATE campaign_sends SET {col} = COALESCE({col}, now()) WHERE id = (
            SELECT s.id FROM campaign_sends s JOIN subscribers sb ON sb.id = s.subscriber_id
            WHERE lower(sb.email) = $1 AND s.sent_at > now() - interval '7 days' ORDER BY s.sent_at DESC LIMIT 1)",
        col = if reason == "bounce" { "bounced_at" } else { "complained_at" }
    ))
    .bind(email)
    .execute(&mut *tx)
    .await?;
    let custs = sqlx::query(
        "UPDATE customers SET email_suppressed_at = now(), email_suppressed_reason = $2 WHERE email = $1 AND email_suppressed_at IS NULL",
    )
    .bind(email)
    .bind(reason)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if subs + custs > 0 {
        audit::record(&mut tx, &AuditCtx::system(), "email.suppressed", "email", Some(email.to_string()), None,
            Some(json!({"reason": reason, "subscribers": subs, "customers": custs}))).await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sns_url_allowlist() {
        assert!(allowed_sns_url("https://sns.ap-southeast-2.amazonaws.com/SimpleNotificationService-abc.pem", true).is_some());
        assert!(allowed_sns_url("http://sns.ap-southeast-2.amazonaws.com/x.pem", true).is_none());
        assert!(allowed_sns_url("https://sns.ap-southeast-2.amazonaws.com.evil.com/x.pem", true).is_none());
        assert!(allowed_sns_url("https://evil.com/sns.ap-southeast-2.amazonaws.com/x.pem", true).is_none());
        assert!(allowed_sns_url("https://user@sns.us-east-1.amazonaws.com/x.pem", true).is_none());
        assert!(allowed_sns_url("https://sns.us-east-1.amazonaws.com:8443/x.pem", true).is_none());
        assert!(allowed_sns_url("https://sns.us-east-1.amazonaws.com/x.txt", true).is_none());
        assert!(allowed_sns_url("https://sns.us-east-1.amazonaws.com/?Action=ConfirmSubscription&Token=x", false).is_some());
        assert!(allowed_sns_url("https://s3.us-east-1.amazonaws.com/x.pem", true).is_none());
    }

    #[test]
    fn string_to_sign_order() {
        let m = json!({"Type": "Notification", "MessageId": "m1", "TopicArn": "arn:aws:sns:ap-southeast-2:1:t",
            "Message": "hi", "Timestamp": "2026-01-01T00:00:00.000Z"});
        assert_eq!(string_to_sign(&m).unwrap(),
            "Message\nhi\nMessageId\nm1\nTimestamp\n2026-01-01T00:00:00.000Z\nTopicArn\narn:aws:sns:ap-southeast-2:1:t\nType\nNotification\n");
        assert!(string_to_sign(&json!({"Type": "Other"})).is_none());
    }

    #[test]
    fn suppression_targets() {
        let b = json!({"notificationType": "Bounce", "bounce": {"bounceType": "Permanent",
            "bouncedRecipients": [{"emailAddress": "A@x.com"}, {"emailAddress": "Bob <b@y.com>"}]}});
        assert_eq!(suppressions(&b), vec![("a@x.com".into(), "bounce"), ("b@y.com".into(), "bounce")]);
        let t = json!({"notificationType": "Bounce", "bounce": {"bounceType": "Transient", "bouncedRecipients": [{"emailAddress": "a@x.com"}]}});
        assert!(suppressions(&t).is_empty());
        let c = json!({"eventType": "Complaint", "complaint": {"complainedRecipients": [{"emailAddress": "c@z.com"}]}});
        assert_eq!(suppressions(&c), vec![("c@z.com".into(), "complaint")]);
    }

    /// Real RSA signatures (SHA1 = v1, SHA256 = v2) made with a throwaway self-signed cert
    /// (`tests/fixtures/sns_*`, generated by openssl).
    #[test]
    fn verifies_sns_signatures() {
        let pem = include_str!("../../tests/fixtures/sns_cert.pem");
        let m: Value = serde_json::from_str(include_str!("../../tests/fixtures/sns_msg.json")).unwrap();
        let v1 = include_str!("../../tests/fixtures/sns_sig_v1.b64").trim();
        let v2 = include_str!("../../tests/fixtures/sns_sig_v2.b64").trim();
        let mut a = m.clone();
        a["SignatureVersion"] = json!("1");
        a["Signature"] = json!(v1);
        assert!(verify_with_cert(&a, pem));
        let mut b = m.clone();
        b["SignatureVersion"] = json!("2");
        b["Signature"] = json!(v2);
        assert!(verify_with_cert(&b, pem));
        // Wrong version for the signature, tampered message.
        let mut c = a.clone();
        c["SignatureVersion"] = json!("2");
        assert!(!verify_with_cert(&c, pem));
        let mut d = b.clone();
        d["Message"] = json!("tampered");
        assert!(!verify_with_cert(&d, pem));
    }
}
