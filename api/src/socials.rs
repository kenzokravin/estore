//! Affiliate socials (FINANCE 30): normalise handles/URLs to canonical https links on a per-platform
//! host allowlist. Stored shape: `{instagram?, tiktok?, youtube?, facebook?, x?, website?, followers?: {platform: n}}`.

use serde_json::{json, Map, Value};

use crate::error::{AppError, AppResult};

pub const PLATFORMS: [&str; 6] = ["instagram", "tiktok", "youtube", "facebook", "x", "website"];

fn bad(field: &str, why: &str) -> AppError {
    AppError::Unprocessable("invalid_social", format!("{}: {why}", label(field)))
}

fn label(p: &str) -> &'static str {
    match p {
        "instagram" => "Instagram",
        "tiktok" => "TikTok",
        "youtube" => "YouTube",
        "facebook" => "Facebook",
        "x" => "X",
        "website" => "Website",
        _ => "Socials",
    }
}

/// Hosts accepted per platform (with or without `www.` / `m.`).
fn hosts(p: &str) -> &'static [&'static str] {
    match p {
        "instagram" => &["instagram.com"],
        "tiktok" => &["tiktok.com"],
        "youtube" => &["youtube.com"],
        "facebook" => &["facebook.com", "fb.com"],
        "x" => &["x.com", "twitter.com"],
        _ => &[],
    }
}

fn handle_ok(p: &str, h: &str) -> bool {
    let (min, max, extra): (usize, usize, &str) = match p {
        "instagram" => (1, 30, "._"),
        "tiktok" => (2, 24, "._"),
        "youtube" => (3, 30, "._-"),
        "facebook" => (5, 50, "."),
        "x" => (1, 15, "_"),
        _ => return false,
    };
    (min..=max).contains(&h.len()) && h.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

fn canonical(p: &str, h: &str) -> String {
    match p {
        "instagram" => format!("https://instagram.com/{h}"),
        "tiktok" => format!("https://tiktok.com/@{h}"),
        "youtube" => format!("https://youtube.com/@{h}"),
        "facebook" => format!("https://facebook.com/{h}"),
        _ => format!("https://x.com/{h}"),
    }
}

/// One platform value → canonical URL. Accepts `@handle`, `handle`, or an https URL on the
/// platform's host (http is upgraded; any other scheme, userinfo, ports or foreign hosts are refused).
pub fn normalize_one(p: &str, raw: &str) -> AppResult<String> {
    let raw = raw.trim();
    if raw.len() > 300 || raw.chars().any(char::is_control) {
        return Err(bad(p, "too long"));
    }
    if p == "website" {
        let with_scheme = if raw.contains("://") { raw.to_string() } else { format!("https://{raw}") };
        let u = url::Url::parse(&with_scheme).map_err(|_| bad(p, "enter a full web address"))?;
        if u.scheme() != "https" {
            return Err(bad(p, "must start with https://"));
        }
        let host = u.host_str().unwrap_or_default().to_ascii_lowercase();
        let ip = host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[');
        if !u.username().is_empty() || u.password().is_some() || u.port().is_some() || ip || !host.contains('.') || host == "localhost" || host.ends_with(".local") {
            return Err(bad(p, "enter a public https web address"));
        }
        let mut s = u.to_string();
        if u.path() == "/" && u.query().is_none() && u.fragment().is_none() {
            s.pop();
        }
        return Ok(s);
    }
    let lower = raw.to_ascii_lowercase();
    let looks_like_url = raw.contains(':') || raw.contains('/') || hosts(p).iter().any(|h| lower.contains(h));
    let h = if looks_like_url {
        let with_scheme = if raw.contains("://") { raw.to_string() } else { format!("https://{raw}") };
        let u = url::Url::parse(&with_scheme).map_err(|_| bad(p, "enter a handle or profile link"))?;
        if !matches!(u.scheme(), "https" | "http") || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
            return Err(bad(p, "enter a handle or https profile link"));
        }
        let host = u.host_str().unwrap_or_default().to_ascii_lowercase();
        let host = host.trim_start_matches("www.").trim_start_matches("m.");
        if !hosts(p).contains(&host) {
            return Err(bad(p, &format!("link must be on {}", hosts(p).join(" or "))));
        }
        let mut seg = u.path_segments().into_iter().flatten().filter(|s| !s.is_empty());
        let first = seg.next().unwrap_or_default();
        // youtube.com/channel/<id>, /c/<name>, /user/<name>
        let first = if p == "youtube" && matches!(first, "channel" | "c" | "user") {
            let rest = seg.next().unwrap_or_default();
            if first == "channel" {
                if rest.len() < 10 || !rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                    return Err(bad(p, "that channel link doesn't look right"));
                }
                return Ok(format!("https://youtube.com/channel/{rest}"));
            }
            rest
        } else {
            first
        };
        first.trim_start_matches('@').to_string()
    } else {
        raw.trim_start_matches('@').to_string()
    };
    if !handle_ok(p, &h) {
        return Err(bad(p, "that handle doesn't look right"));
    }
    Ok(canonical(p, &h))
}

/// Normalise a whole socials object. Empty strings drop the platform; unknown keys are refused.
pub fn normalize(v: &Value) -> AppResult<Value> {
    let obj = v.as_object().ok_or_else(|| bad("", "expected an object"))?;
    let mut out = Map::new();
    let mut followers = Map::new();
    for (k, val) in obj {
        if k == "followers" {
            let Some(f) = val.as_object() else {
                if val.is_null() { continue; }
                return Err(bad("", "followers must be an object"));
            };
            for (fk, fv) in f {
                if !PLATFORMS.contains(&fk.as_str()) || fk == "website" {
                    return Err(bad("", "followers are per platform"));
                }
                match fv {
                    Value::Null => {}
                    Value::String(s) if s.trim().is_empty() => {}
                    _ => {
                        let n = fv.as_i64().or_else(|| fv.as_str().and_then(|s| s.trim().replace([',', '_'], "").parse().ok()));
                        match n {
                            Some(n) if (0..=2_000_000_000).contains(&n) => {
                                followers.insert(fk.clone(), json!(n));
                            }
                            _ => return Err(bad(fk, "follower count must be a whole number")),
                        }
                    }
                }
            }
            continue;
        }
        if !PLATFORMS.contains(&k.as_str()) {
            return Err(bad("", &format!("unknown platform `{k}`")));
        }
        match val {
            Value::Null => {}
            Value::String(s) if s.trim().is_empty() => {}
            Value::String(s) => {
                out.insert(k.clone(), json!(normalize_one(k, s)?));
            }
            _ => return Err(bad(k, "expected text")),
        }
    }
    followers.retain(|k, _| out.contains_key(k));
    if !followers.is_empty() {
        out.insert("followers".into(), Value::Object(followers));
    }
    Ok(Value::Object(out))
}

pub fn has_link(v: &Value) -> bool {
    PLATFORMS.iter().any(|p| v.get(*p).and_then(Value::as_str).is_some_and(|s| !s.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_and_urls_normalise() {
        assert_eq!(normalize_one("instagram", "@reefjack").unwrap(), "https://instagram.com/reefjack");
        assert_eq!(normalize_one("instagram", "https://www.instagram.com/reefjack/?hl=en").unwrap(), "https://instagram.com/reefjack");
        assert_eq!(normalize_one("instagram", "instagram.com/reef.jack").unwrap(), "https://instagram.com/reef.jack");
        assert_eq!(normalize_one("tiktok", "https://www.tiktok.com/@reef_jack").unwrap(), "https://tiktok.com/@reef_jack");
        assert_eq!(normalize_one("x", "https://twitter.com/reefjack").unwrap(), "https://x.com/reefjack");
        assert_eq!(normalize_one("youtube", "https://youtube.com/channel/UC1234567890abc").unwrap(), "https://youtube.com/channel/UC1234567890abc");
        assert_eq!(normalize_one("youtube", "@ReefJack").unwrap(), "https://youtube.com/@ReefJack");
        assert_eq!(normalize_one("website", "reefjack.com.au").unwrap(), "https://reefjack.com.au");
        assert_eq!(normalize_one("website", "https://reefjack.com.au/about").unwrap(), "https://reefjack.com.au/about");
    }

    #[test]
    fn rejects_bad_input() {
        assert!(normalize_one("instagram", "https://evil.com/reefjack").is_err());
        assert!(normalize_one("instagram", "https://instagram.com.evil.com/x").is_err());
        assert!(normalize_one("instagram", "javascript:alert(1)").is_err());
        assert!(normalize_one("x", "waytoolonghandle_123").is_err());
        assert!(normalize_one("website", "http://reefjack.com").is_err());
        assert!(normalize_one("website", "https://127.0.0.1/").is_err());
        assert!(normalize_one("website", "https://user:pw@site.com").is_err());
        assert!(normalize_one("website", "javascript:alert(1)").is_err());
        assert!(normalize(&json!({"myspace": "x"})).is_err());
    }

    #[test]
    fn object_normalises() {
        let v = normalize(&json!({"instagram": "@reefjack", "tiktok": "", "followers": {"instagram": "12,400", "tiktok": 5}})).unwrap();
        assert_eq!(v, json!({"instagram": "https://instagram.com/reefjack", "followers": {"instagram": 12400}}));
        assert!(has_link(&v));
        assert!(!has_link(&json!({})));
    }
}
