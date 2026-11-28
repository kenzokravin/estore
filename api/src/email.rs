//! Outbound email via SES v2 (SigV4). Logs instead of sending when SES isn't configured.

use serde_json::json;

use crate::{config::SesConfig, sigv4};

pub struct Mailer {
    ses: Option<SesConfig>,
    from: String,
    http: reqwest::Client,
}

pub struct Email<'a> {
    pub to: &'a str,
    pub subject: &'a str,
    pub html: &'a str,
    pub text: &'a str,
    /// One-click unsubscribe URL → `List-Unsubscribe` + `List-Unsubscribe-Post` headers.
    pub unsubscribe: Option<&'a str>,
}

impl Mailer {
    pub fn new(ses: Option<SesConfig>, from: String, http: reqwest::Client) -> Self {
        Self { ses, from, http }
    }

    pub async fn send(&self, e: Email<'_>) -> anyhow::Result<()> {
        // S17: no CR/LF in header values.
        if [e.to, e.subject, e.unsubscribe.unwrap_or_default()].iter().any(|v| v.contains(['\r', '\n'])) {
            anyhow::bail!("refusing email with CR/LF in a header value");
        }
        let Some(ses) = &self.ses else {
            tracing::info!(to = e.to, subject = e.subject, "email (dev, not sent):\n{}", e.text);
            return Ok(());
        };
        let mut headers = vec![];
        if let Some(u) = e.unsubscribe {
            headers.push(json!({"Name": "List-Unsubscribe", "Value": format!("<{u}>")}));
            headers.push(json!({"Name": "List-Unsubscribe-Post", "Value": "List-Unsubscribe=One-Click"}));
        }
        let mut simple = json!({
            "Subject": {"Data": e.subject, "Charset": "UTF-8"},
            "Body": {
                "Html": {"Data": e.html, "Charset": "UTF-8"},
                "Text": {"Data": e.text, "Charset": "UTF-8"}
            }
        });
        if !headers.is_empty() {
            simple["Headers"] = json!(headers);
        }
        let body = serde_json::to_vec(&json!({
            "FromEmailAddress": self.from,
            "Destination": {"ToAddresses": [e.to]},
            "Content": {"Simple": simple},
            "ConfigurationSetName": "southstar"
        }))?;
        let url: url::Url =
            format!("https://email.{}.amazonaws.com/v2/email/outbound-emails", ses.region).parse()?;
        let signed = sigv4::sign(
            "POST",
            &url,
            &ses.region,
            "ses",
            &body,
            &[("content-type", "application/json")],
            &ses.access_key,
            &ses.secret_key,
        );
        let mut req = self.http.post(url).body(body).header("content-type", "application/json");
        for (k, v) in signed.headers {
            req = req.header(k, v);
        }
        let res = req.send().await?;
        if !res.status().is_success() {
            let s = res.status();
            let t = res.text().await.unwrap_or_default();
            anyhow::bail!("ses {s}: {t}");
        }
        Ok(())
    }
}

/// Wrap body HTML in the brand email shell (white, ink, mono labels).
pub fn layout(title: &str, inner: &str, footer_extra: &str) -> String {
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>{title}</title></head>
<body style="margin:0;background:#ffffff;color:#0a0a0a;font-family:Inter,Helvetica,Arial,sans-serif">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0"><tr><td align="center" style="padding:32px 16px">
<table role="presentation" width="560" cellpadding="0" cellspacing="0" style="max-width:560px;width:100%">
<tr><td style="font-family:'Inter Tight',Helvetica,Arial,sans-serif;font-weight:700;letter-spacing:.2em;font-size:14px;padding-bottom:24px">SOUTHSTAR <span style="color:#FF4F1F">&#10022;</span></td></tr>
<tr><td style="font-size:15px;line-height:1.6">{inner}</td></tr>
<tr><td style="padding-top:32px;border-top:1px solid #F4F4F2;font-family:'JetBrains Mono',monospace;font-size:11px;color:#8A8A86">Southstar · Australia{footer_extra}</td></tr>
</table></td></tr></table></body></html>"#
    )
}
