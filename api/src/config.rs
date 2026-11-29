use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub bind: String,
    pub site_url: String,
    pub stripe_secret: Option<String>,
    pub stripe_webhook_secret: Option<String>,
    pub s3: Option<S3Config>,
    pub media_base_url: Option<String>,
    pub ses: Option<SesConfig>,
    pub mail_from: String,
    pub contact_inbox: String,
    pub fx_api_url: String,
    pub seed: bool,
    pub upload_dir: String,
    pub secure_cookies: bool,
    /// HMAC key for signed tokens (newsletter tracking). `SESSION_SECRET`; a random per-process key
    /// (with a warning) when unset, so links from a previous run stop resolving.
    pub secret: String,
    /// Owner/finance must enrol TOTP before using the admin (S5). `TOTP_ENFORCE=0` disables (dev only).
    pub totp_enforce: bool,
    /// SES feedback SNS topic ARN(s) accepted by `/api/ses/events` (comma separated). Empty = any
    /// topic whose signature verifies.
    pub sns_topic_arns: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct S3Config {
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub access_key: String,
    pub secret_key: String,
}

#[derive(Clone, Debug)]
pub struct SesConfig {
    pub region: String,
    pub access_key: String,
    pub secret_key: String,
}

/// Env var, treating empty and `xxx` placeholder values as unset.
fn opt(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.trim().is_empty() && !v.contains("xxx"))
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let site_url = opt("PUBLIC_SITE_URL").unwrap_or_else(|| "http://localhost:5173".into());
        // Production (https) must not fall back to generated/derived keys (sessions, tracking links,
        // agent secrets at rest would silently break or be weaker).
        if site_url.starts_with("https://") {
            if opt("SESSION_SECRET").is_none_or(|s| s.len() < 16) {
                anyhow::bail!("SESSION_SECRET (16+ chars) is required when PUBLIC_SITE_URL is https");
            }
            if opt("AGENT_SECRET_KEY").is_none() {
                anyhow::bail!("AGENT_SECRET_KEY (64 hex chars) is required when PUBLIC_SITE_URL is https");
            }
        }
        let s3 = match (opt("S3_ENDPOINT"), opt("S3_ACCESS_KEY"), opt("S3_SECRET_KEY")) {
            (Some(endpoint), Some(access_key), Some(secret_key)) => Some(S3Config {
                endpoint,
                bucket: opt("S3_BUCKET").unwrap_or_else(|| "southstar-media".into()),
                region: opt("S3_REGION").unwrap_or_else(|| "ap-southeast-2".into()),
                access_key,
                secret_key,
            }),
            _ => None,
        };
        let ses = match (opt("SES_ACCESS_KEY"), opt("SES_SECRET_KEY")) {
            (Some(access_key), Some(secret_key)) => Some(SesConfig {
                region: opt("SES_REGION").unwrap_or_else(|| "ap-southeast-2".into()),
                access_key,
                secret_key,
            }),
            _ => None,
        };
        Ok(Self {
            database_url: env::var("DATABASE_URL").map_err(|_| anyhow::anyhow!("DATABASE_URL must be set"))?,
            bind: opt("BIND").unwrap_or_else(|| "0.0.0.0:8080".into()),
            secure_cookies: site_url.starts_with("https://"),
            site_url: site_url.trim_end_matches('/').to_string(),
            stripe_secret: opt("STRIPE_SECRET_KEY"),
            stripe_webhook_secret: opt("STRIPE_WEBHOOK_SECRET"),
            s3,
            media_base_url: opt("MEDIA_BASE_URL"),
            ses,
            mail_from: opt("MAIL_FROM").unwrap_or_else(|| "Southstar <hello@southstar.com.au>".into()),
            contact_inbox: opt("CONTACT_INBOX").unwrap_or_else(|| "hello@southstar.com.au".into()),
            fx_api_url: opt("FX_API_URL").unwrap_or_else(|| "https://api.frankfurter.app/latest?from=AUD".into()),
            seed: opt("SEED").as_deref() == Some("1"),
            upload_dir: opt("UPLOAD_DIR").unwrap_or_else(|| "./uploads".into()),
            secret: opt("SESSION_SECRET").filter(|s| s.len() >= 16).unwrap_or_else(|| {
                tracing::warn!("SESSION_SECRET unset or short: using a random key (tracking links won't survive a restart)");
                crate::auth::random_token()
            }),
            totp_enforce: opt("TOTP_ENFORCE").as_deref() != Some("0"),
            sns_topic_arns: opt("SES_SNS_TOPIC_ARN")
                .map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
                .unwrap_or_default(),
        })
    }
}
