

pub const FEATURED_LIMIT: u32 = 30;

pub fn featured_path(category: Option<u32>, offset: u32) -> String {
    match category {
        Some(c) => format!("/discoverable-guilds?categories={c}"),
        None => format!("/discoverable-guilds?offset={offset}&limit={FEATURED_LIMIT}"),
    }
}

pub fn encode(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn lurk_path(guild: u64, session_id: &str) -> String {
    let mut p = format!("/guilds/{guild}/members/@me?lurker=true");
    if !session_id.is_empty() {
        p.push_str(&format!("&session_id={}", encode(session_id)));
    }
    p
}

pub const BOOST_VIDEO_URL: &str = "https://cdn.discordapp.com/assets/content/f0b9a61f96ee69dc341c22c04fe6458660d9317caae3d381c05cf8348fca5b95.mp4";

pub fn boost_captions_url(locale: &str) -> Option<String> {
    let safe = !locale.is_empty() && locale.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    (safe && !locale.starts_with("en")).then(|| format!("https://cdn.discordapp.com/assets/boosting/marketing/captions/boosting_marketing_video_captions_{locale}.vtt"))
}

pub fn boost_catalog_path(guild: u64) -> String {
    format!("/store/published-listings/skus?application_id=1340102344645283891&guild_id={guild}")
}

pub fn boost_unlocked_path(guild: u64) -> String {
    format!("/guilds/{guild}/powerups?include_ends_at=true")
}

pub fn directory_path_allowed(path: &str) -> bool {
    let p = path.split('?').next().unwrap_or("");
    let seg: Vec<&str> = p.trim_start_matches('/').split('/').collect();
    let id = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match seg.as_slice() {
        ["discoverable-guilds"] | ["discoverable-guilds", "search"] | ["discovery", "categories"] => true,
        ["application-directory-static", "collections"] | ["application-directory-static", "categories"] | ["application-directory-static", "search"] => true,
        ["application-directory-static", "applications", a] | ["application-directory-static", "applications", a, "similar"] => id(a),
        ["applications", a, "public"] | ["applications", a, "application-command-index"] | ["oauth2", "applications", a, "assets"] => id(a),
        ["quests", "@me", "claimed"] | ["oauth2", "authorize"] => true,
        ["applications", a, "store-layout"] => id(a),
        ["users", "@me", "guilds", "integration-application-ids"] => true,
        ["users", u, "sessions", session, "activities", a, "metadata"] => id(u) && id(a) && !session.is_empty() && session.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        ["store", "published-listings", "skus"] => true,
        ["store", "published-listings", "skus", sku, "subscription-plans"] => id(sku),
        ["users", "@me", "applications", a, "entitlements"] => id(a),
        ["users", "@me", "billing", "subscriptions"] => true,
        ["guilds", g, "powerups"] => id(g),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boost_video_captions_exist_for_non_english_locales_only() {
        assert!(boost_captions_url("fr").is_some_and(|u| u.ends_with("boosting_marketing_video_captions_fr.vtt")));
        assert_eq!(boost_captions_url("en-US"), None);
        assert_eq!(boost_captions_url("../x"), None);
    }
}
