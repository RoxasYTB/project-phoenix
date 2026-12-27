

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
        _ => false,
    }
}
