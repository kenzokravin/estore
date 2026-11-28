//! Channel classifier for visits (PLAN row 14).

/// Human label for a channel key (admin UI shows these).
pub fn label(key: &str) -> &'static str {
    match key {
        "tiktok" => "TikTok",
        "instagram" => "Instagram",
        "youtube" => "YouTube",
        "facebook" => "Facebook",
        "ai_assistant" => "AI Assistant",
        "agentic" => "Agentic",
        "organic_search" => "Organic Search",
        "affiliate" => "Affiliate",
        "newsletter" => "Newsletter",
        _ => "Direct",
    }
}

fn host_of(referrer: &str) -> Option<String> {
    url::Url::parse(referrer).ok()?.host_str().map(|h| h.trim_start_matches("www.").to_ascii_lowercase())
}

fn ends(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

/// Map a raw source string (host or utm_source) to (channel, source).
fn classify_source(s: &str) -> Option<(&'static str, String)> {
    let s = s.to_ascii_lowercase();
    let ai: [(&str, &str); 7] = [
        ("chatgpt.com", "chatgpt"),
        ("chat.openai.com", "chatgpt"),
        ("perplexity.ai", "perplexity"),
        ("claude.ai", "claude"),
        ("gemini.google.com", "gemini"),
        ("copilot.microsoft.com", "copilot"),
        ("you.com", "you"),
    ];
    for (d, name) in ai {
        if ends(&s, d) || s == name {
            return Some(("ai_assistant", name.into()));
        }
    }
    let social: [(&str, &str); 7] = [
        ("tiktok.com", "tiktok"),
        ("tiktok", "tiktok"),
        ("instagram.com", "instagram"),
        ("instagram", "instagram"),
        ("youtube.com", "youtube"),
        ("youtu.be", "youtube"),
        ("youtube", "youtube"),
    ];
    for (d, ch) in social {
        if ends(&s, d) || s == d {
            let ch: &'static str = match ch {
                "tiktok" => "tiktok",
                "instagram" => "instagram",
                _ => "youtube",
            };
            return Some((ch, s));
        }
    }
    if ends(&s, "facebook.com") || ends(&s, "fb.com") || s == "facebook" || s == "fb" || s == "l.facebook.com" {
        return Some(("facebook", s));
    }
    let engines = ["google.", "bing.com", "duckduckgo.com", "search.yahoo.com", "ecosia.org", "search.brave.com"];
    if engines.iter().any(|e| s.contains(e)) {
        return Some(("organic_search", s));
    }
    None
}

/// Returns (channel, source).
pub fn classify(
    referrer: Option<&str>,
    utm_source: Option<&str>,
    utm_medium: Option<&str>,
    ref_code: Option<&str>,
    own_host: &str,
) -> (&'static str, Option<String>) {
    if let Some(r) = ref_code.filter(|r| !r.is_empty()) {
        return ("affiliate", Some(r.to_ascii_uppercase()));
    }
    let medium = utm_medium.unwrap_or_default().to_ascii_lowercase();
    if medium == "email" || medium == "newsletter" {
        return ("newsletter", utm_source.map(str::to_string));
    }
    if medium == "agent" || medium == "acp" {
        return ("agentic", utm_source.map(str::to_string));
    }
    if let Some(src) = utm_source.filter(|s| !s.is_empty()) {
        if let Some((ch, s)) = classify_source(src) {
            return (ch, Some(s));
        }
    }
    if let Some(host) = referrer.and_then(host_of) {
        if host == own_host.trim_start_matches("www.") {
            return ("direct", None);
        }
        if let Some((ch, s)) = classify_source(&host) {
            return (ch, Some(s));
        }
        return ("direct", Some(host));
    }
    ("direct", utm_source.map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies() {
        let c = |r, s, m, rf| classify(r, s, m, rf, "southstar.com.au");
        assert_eq!(c(None, Some("chatgpt.com"), None, None).0, "ai_assistant");
        assert_eq!(c(Some("https://www.perplexity.ai/search"), None, None, None).0, "ai_assistant");
        assert_eq!(c(Some("https://vm.tiktok.com/x"), None, None, None).0, "tiktok");
        assert_eq!(c(Some("https://l.instagram.com/"), None, None, None).0, "instagram");
        assert_eq!(c(Some("https://www.google.com/"), None, None, None).0, "organic_search");
        assert_eq!(c(None, Some("southstar"), Some("email"), None).0, "newsletter");
        assert_eq!(c(None, None, None, Some("reefjack")), ("affiliate", Some("REEFJACK".into())));
        assert_eq!(c(None, None, None, None).0, "direct");
    }
}
