//! Newsletter tracking (FINANCE 60): `GET /api/e/o/:token` (1×1 open pixel) and `GET /api/e/c/:token?u=N`
//! (click → 302). Tokens are `<send id>.<HMAC-SHA256 prefix>` signed with `SESSION_SECRET`, so they
//! can't be guessed or forged. Clicks only ever redirect to link N stored on that campaign at send
//! time (no open redirect); anything else goes to the home page. No auth, no data in responses,
//! `X-Robots-Tag: noindex`, rate limited (global per-IP limiter + `limits.agent`).

use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::Sha256;
use uuid::Uuid;

use crate::{
    auth::{self, ClientInfo},
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/e/o/{token}", get(open)).route("/e/c/{token}", get(click))
}

fn mac(secret: &str, id: Uuid) -> String {
    let mut m = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac key");
    m.update(b"nl-send:");
    m.update(id.as_bytes());
    hex::encode(&m.finalize().into_bytes()[..16])
}

pub fn sign(secret: &str, send_id: Uuid) -> String {
    format!("{}.{}", send_id.simple(), mac(secret, send_id))
}

pub fn verify(secret: &str, token: &str) -> Option<Uuid> {
    let token = token.trim_end_matches(".gif");
    let (id, sig) = token.split_once('.')?;
    let id: Uuid = id.parse().ok()?;
    let want = mac(secret, id);
    (want.len() == sig.len() && want.bytes().zip(sig.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0).then_some(id)
}

/// Link scanners / security gateways that pre-fetch every URL.
pub fn is_scanner(ua: Option<&str>) -> bool {
    let Some(ua) = ua else { return true };
    let ua = ua.to_ascii_lowercase();
    const MARKS: [&str; 22] = [
        "bot", "spider", "crawl", "scan", "preview", "barracuda", "mimecast", "proofpoint", "fireeye", "trendmicro", "symantec",
        "cisco", "safelinks", "python", "curl", "wget", "go-http", "java/", "libwww", "headless", "okhttp", "microsoft office existence",
    ];
    MARKS.iter().any(|m| ua.contains(m))
}

/// Opens fetched by a mail provider's image proxy (Apple Mail Privacy Protection loads every pixel;
/// Gmail/Yahoo proxy them). Counted, but flagged so stats can show a human-ish open rate.
pub fn is_proxy_open(ua: Option<&str>) -> bool {
    let Some(ua) = ua else { return true };
    let l = ua.to_ascii_lowercase();
    ua.trim() == "Mozilla/5.0" || l.contains("googleimageproxy") || l.contains("yahoomailproxy") || l.contains("ggpht.com")
}

/// Distinct http(s) links in a campaign body, in order (unsubscribe/mailto excluded). Stored on the
/// campaign so clicks can only resolve to these.
pub fn extract_links(html: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut rest = html;
    while let Some(i) = rest.find("href=\"") {
        rest = &rest[i + 6..];
        let Some(j) = rest.find('"') else { break };
        let href = &rest[..j];
        if (href.starts_with("https://") || href.starts_with("http://")) && !href.contains("/api/unsubscribe") && !out.iter().any(|h| h == href) {
            out.push(href.to_string());
        }
        rest = &rest[j..];
    }
    out.truncate(200);
    out
}

/// Per-recipient body: every stored link → tracked URL; a 1×1 open pixel at the end.
pub fn rewrite(html: &str, links: &[String], site: &str, token: &str) -> String {
    let mut s = html.to_string();
    for (i, l) in links.iter().enumerate() {
        s = s.replace(&format!("href=\"{l}\""), &format!("href=\"{site}/api/e/c/{token}?u={i}\""));
    }
    let pixel = format!("<img src=\"{site}/api/e/o/{token}.gif\" width=\"1\" height=\"1\" alt=\"\" style=\"display:block;border:0;width:1px;height:1px\">");
    match s.rfind("</body>") {
        Some(i) => format!("{}{pixel}{}", &s[..i], &s[i..]),
        None => s + &pixel,
    }
}

/// Our own pages get newsletter UTMs (attribution → channel `newsletter`); other sites are left alone.
fn with_utm(url: &str, site: &str, campaign: Uuid) -> String {
    let url = url.replace("&amp;", "&");
    let Ok(mut u) = url::Url::parse(&url) else { return site.to_string() };
    let ours = url::Url::parse(site).ok().and_then(|s| s.host_str().map(str::to_string));
    if u.host_str().map(str::to_string) == ours && !u.query_pairs().any(|(k, _)| k == "utm_source") {
        u.query_pairs_mut()
            .append_pair("utm_source", "newsletter")
            .append_pair("utm_medium", "email")
            .append_pair("utm_campaign", &campaign.simple().to_string()[..8]);
    }
    u.to_string()
}

const GIF: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x21, 0xf9, 0x04, 0x01,
    0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
];

fn hidden(mut r: Response) -> Response {
    let h = r.headers_mut();
    h.insert(header::HeaderName::from_static("x-robots-tag"), HeaderValue::from_static("noindex, nofollow"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store, private"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    r
}

fn pixel() -> Response {
    hidden(([(header::CONTENT_TYPE, "image/gif")], GIF).into_response())
}

async fn open(State(st): State<AppState>, client: ClientInfo, Path(token): Path<String>) -> Response {
    if st.limits.agent.ip(client.ip).is_err() {
        return pixel();
    }
    if let Some(id) = verify(&st.cfg.secret, &token) {
        let proxy = is_proxy_open(client.user_agent.as_deref());
        let r = sqlx::query(
            "UPDATE campaign_sends SET open_count = open_count + 1, opened_at = COALESCE(opened_at, now()),
               open_proxy = COALESCE(open_proxy, $2) WHERE id = $1",
        )
        .bind(id)
        .bind(proxy)
        .execute(&st.db)
        .await;
        if let Err(e) = r {
            tracing::warn!(error = %e, "open not recorded");
        }
    }
    pixel()
}

#[derive(Deserialize)]
struct ClickQ {
    u: Option<usize>,
}

async fn click(State(st): State<AppState>, client: ClientInfo, Path(token): Path<String>, Query(q): Query<ClickQ>) -> Response {
    let home = st.cfg.site_url.clone();
    let go = |to: String| hidden((StatusCode::FOUND, [(header::LOCATION, to)]).into_response());
    if st.limits.agent.ip(client.ip).is_err() {
        return go(home);
    }
    let Some(id) = verify(&st.cfg.secret, &token) else { return go(home) };
    let row: Result<Option<(DateTime<Utc>, Vec<String>, Uuid)>, _> = sqlx::query_as(
        "SELECT s.sent_at, c.links, c.id FROM campaign_sends s JOIN campaigns c ON c.id = s.campaign_id WHERE s.id = $1",
    )
    .bind(id)
    .fetch_optional(&st.db)
    .await;
    let Ok(Some((sent_at, links, campaign))) = row else { return go(home) };
    let Some((idx, link)) = q.u.and_then(|u| links.get(u).map(|l| (u, l.clone()))) else { return go(home) };
    let ua = client.user_agent.as_deref();
    let bot = is_scanner(ua) || Utc::now() - sent_at < chrono::Duration::seconds(2);
    let r = async {
        let mut tx = st.db.begin().await?;
        sqlx::query("INSERT INTO campaign_clicks (send_id, link, ip_net, user_agent, bot) VALUES ($1,$2,$3::cidr,$4,$5)")
            .bind(id)
            .bind(idx as i32)
            .bind(auth::ip_net(client.ip))
            .bind(ua)
            .bind(bot)
            .execute(&mut *tx)
            .await?;
        if !bot {
            // A click proves the email was opened, whatever the pixel did.
            sqlx::query(
                "UPDATE campaign_sends SET click_count = click_count + 1, clicked_at = COALESCE(clicked_at, now()),
                   opened_at = COALESCE(opened_at, now()), open_proxy = COALESCE(open_proxy, false) WHERE id = $1",
            )
            .bind(id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await
    }
    .await;
    if let Err(e) = r {
        tracing::warn!(error = %e, "click not recorded");
    }
    go(with_utm(&link, &st.cfg.site_url, campaign))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_sign_and_verify() {
        let id = Uuid::new_v4();
        let t = sign("k1-k1-k1-k1-k1-k1", id);
        assert_eq!(verify("k1-k1-k1-k1-k1-k1", &t), Some(id));
        assert_eq!(verify("k1-k1-k1-k1-k1-k1", &format!("{t}.gif")), Some(id));
        assert_eq!(verify("other-key-other-key", &t), None);
        let forged = format!("{}.{}", Uuid::new_v4().simple(), t.split_once('.').unwrap().1);
        assert_eq!(verify("k1-k1-k1-k1-k1-k1", &forged), None);
    }

    #[test]
    fn links_and_rewrite() {
        let html = r#"<a href="https://southstar.com.au/shop?a=1&amp;b=2">Shop</a> <a href="mailto:x@y">m</a> <a href="https://southstar.com.au/shop?a=1&amp;b=2">again</a> <a href="https://x.com/s">x</a> <a href="https://southstar.com.au/api/unsubscribe?token=t">u</a></body>"#;
        let l = extract_links(html);
        assert_eq!(l, vec!["https://southstar.com.au/shop?a=1&amp;b=2".to_string(), "https://x.com/s".to_string()]);
        let out = rewrite(html, &l, "https://southstar.com.au", "TOK");
        assert!(out.contains("href=\"https://southstar.com.au/api/e/c/TOK?u=0\""));
        assert!(out.contains("href=\"https://southstar.com.au/api/e/c/TOK?u=1\""));
        assert!(out.contains("/api/unsubscribe?token=t"));
        assert!(out.contains("/api/e/o/TOK.gif"));
        let c = Uuid::new_v4();
        let u = with_utm("https://southstar.com.au/shop?a=1&amp;b=2", "https://southstar.com.au", c);
        assert!(u.contains("a=1&b=2") && u.contains("utm_source=newsletter"));
        assert!(!with_utm("https://x.com/s", "https://southstar.com.au", c).contains("utm_"));
    }

    #[test]
    fn bots_and_proxies() {
        assert!(is_scanner(Some("Mozilla/5.0 (compatible; Barracuda Sentinel)")));
        assert!(is_scanner(None));
        assert!(!is_scanner(Some("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148")));
        assert!(is_proxy_open(Some("Mozilla/5.0")));
        assert!(is_proxy_open(Some("Mozilla/5.0 (Windows NT 5.1; rv:11.0) Gecko Firefox/11.0 (via ggpht.com GoogleImageProxy)")));
        assert!(!is_proxy_open(Some("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)")));
    }
}
