use std::path::PathBuf;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

use super::net::header::{HeaderMap, SET_COOKIE};

const MAX_COOKIES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub host_only: bool,
    pub path: String,
    pub expires: Option<u64>,
    pub secure: bool,
}

impl Cookie {
    fn matches(&self, host: &str, path: &str, now: u64) -> bool {
        let domain_ok = if self.host_only { host == self.domain } else { domain_match(host, &self.domain) };
        domain_ok && path_match(path, &self.path) && self.expires.is_none_or(|e| e > now)
    }

    fn same_slot(&self, other: &Cookie) -> bool {
        self.name == other.name && self.domain == other.domain && self.host_only == other.host_only && self.path == other.path
    }
}

fn domain_match(host: &str, domain: &str) -> bool {
    host == domain || host.strip_suffix(domain).is_some_and(|rest| rest.ends_with('.'))
}

fn path_match(request: &str, cookie: &str) -> bool {
    request == cookie
        || request.strip_prefix(cookie).is_some_and(|rest| cookie.ends_with('/') || rest.starts_with('/'))
}

fn default_path(request: &str) -> String {
    let p = request.split(['?', '#']).next().unwrap_or("");
    if !p.starts_with('/') {
        return "/".into();
    }
    match p.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => p[..i].to_owned(),
    }
}

fn valid_token(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?={}".contains(&b))
}

fn valid_value(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_graphic() && b != b';' && b != b',' && b != b'"' && b != b'\\')
}

fn month(m: &str) -> Option<u64> {
    let names = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    names.iter().position(|n| m.len() >= 3 && m[..3].eq_ignore_ascii_case(n)).map(|i| i as u64 + 1)
}

fn days_from_civil(y: i64, m: u64, d: u64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn parse_http_date(s: &str) -> Option<u64> {
    let mut day = None;
    let mut mon = None;
    let mut year = None;
    let mut time = None;
    for tok in s.split([' ', ',', '-', '\t']).filter(|t| !t.is_empty()) {
        if time.is_none() && tok.contains(':') {
            let mut it = tok.split(':').map(|p| p.parse::<u64>().ok());
            if let (Some(Some(h)), Some(Some(mi)), Some(Some(se))) = (it.next(), it.next(), it.next()) {
                time = Some(h * 3600 + mi * 60 + se);
                continue;
            }
        }
        if mon.is_none()
            && let Some(m) = month(tok)
        {
            mon = Some(m);
            continue;
        }
        if let Ok(n) = tok.parse::<u64>() {
            if day.is_none() && tok.len() <= 2 {
                day = Some(n);
            } else if year.is_none() {
                year = Some(match n {
                    0..=69 => n + 2000,
                    70..=99 => n + 1900,
                    _ => n,
                });
            }
        }
    }
    let (d, m, y, t) = (day?, mon?, year?, time?);
    if !(1..=31).contains(&d) || y < 1601 {
        return None;
    }
    let days = days_from_civil(y as i64, m, d);
    (days >= 0).then(|| days as u64 * 86_400 + t)
}

pub fn parse_set_cookie(line: &str, host: &str, request_path: &str, now: u64) -> Option<(Cookie, bool)> {
    let mut parts = line.split(';');
    let (name, value) = parts.next()?.split_once('=')?;
    let (name, value) = (name.trim(), value.trim());
    if !valid_token(name) || !valid_value(value) {
        return None;
    }
    let mut cookie = Cookie {
        name: name.to_owned(),
        value: value.to_owned(),
        domain: host.to_ascii_lowercase(),
        host_only: true,
        path: default_path(request_path),
        expires: None,
        secure: false,
    };
    let mut max_age: Option<i64> = None;
    let mut expires: Option<u64> = None;
    for attr in parts {
        let (k, v) = attr.split_once('=').map_or((attr.trim(), ""), |(k, v)| (k.trim(), v.trim()));
        match k.to_ascii_lowercase().as_str() {
            "domain" => {
                let d = v.trim_start_matches('.').to_ascii_lowercase();
                if d.is_empty() {
                    continue;
                }
                if !domain_match(&cookie.domain, &d) || !d.contains('.') {
                    return None;
                }
                cookie.domain = d;
                cookie.host_only = false;
            }
            "path" if v.starts_with('/') => cookie.path = v.to_owned(),
            "max-age" => max_age = v.parse().ok(),
            "expires" => expires = parse_http_date(v),
            "secure" => cookie.secure = true,
            _ => {}
        }
    }
    cookie.expires = match max_age {
        Some(a) if a <= 0 => Some(0),
        Some(a) => Some(now.saturating_add(a as u64)),
        None => expires,
    };
    let live = cookie.expires.is_none_or(|e| e > now);
    Some((cookie, live))
}

#[derive(Debug, Default)]
pub struct CookieJar {
    cookies: RwLock<Vec<Cookie>>,
    file: Option<PathBuf>,
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl CookieJar {
    pub fn persistent(file: PathBuf) -> Self {
        let now = now_secs();
        let mut cookies: Vec<Cookie> = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        cookies.retain(|c| c.expires.is_some_and(|e| e > now));
        cookies.truncate(MAX_COOKIES);
        Self { cookies: RwLock::new(cookies), file: Some(file) }
    }

    pub fn default_file() -> Option<PathBuf> {
        Some(crate::paths::config_dir()?.join("network").join("cookies.json"))
    }

    pub fn store(&self, host: &str, request_path: &str, headers: &HeaderMap) {
        self.store_at(host, request_path, headers, now_secs());
    }

    pub fn store_at(&self, host: &str, request_path: &str, headers: &HeaderMap, now: u64) {
        let found: Vec<_> = headers
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .filter_map(|l| parse_set_cookie(l, host, request_path, now))
            .collect();
        if found.is_empty() {
            return;
        }
        let mut persist = false;
        {
            let mut jar = self.cookies.write();
            for (c, live) in found {
                persist |= c.expires.is_some() || jar.iter().any(|o| o.same_slot(&c) && o.expires.is_some());
                match jar.iter().position(|o| o.same_slot(&c)) {
                    Some(i) if live => jar[i] = c,
                    Some(i) => {
                        jar.remove(i);
                    }
                    None if live && jar.len() < MAX_COOKIES => jar.push(c),
                    None => {}
                }
            }
            jar.retain(|c| c.expires.is_none_or(|e| e > now));
        }
        if persist {
            self.save();
        }
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        let kept: Vec<Cookie> = self.cookies.read().iter().filter(|c| c.expires.is_some()).cloned().collect();
        let Ok(bytes) = serde_json::to_vec(&kept) else { return };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = file.with_extension("tmp");
        if write_private(&tmp, &bytes).is_ok() {
            let _ = std::fs::rename(&tmp, file);
        }
    }

    pub fn crumbs(&self, host: &str, path: &str, secure: bool) -> Vec<String> {
        self.crumbs_at(host, path, secure, now_secs())
    }

    pub fn crumbs_at(&self, host: &str, path: &str, secure: bool, now: u64) -> Vec<String> {
        let path = path.split(['?', '#']).next().unwrap_or("/");
        let jar = self.cookies.read();
        let mut hits: Vec<(usize, &Cookie)> =
            jar.iter().enumerate().filter(|(_, c)| c.matches(host, path, now) && (secure || !c.secure)).collect();
        hits.sort_by(|a, b| b.1.path.len().cmp(&a.1.path.len()).then(a.0.cmp(&b.0)));
        hits.into_iter().map(|(_, c)| format!("{}={}", c.name, c.value)).collect()
    }

    pub fn names(&self) -> Vec<String> {
        self.cookies.read().iter().map(|c| c.name.clone()).collect()
    }

    pub fn set_session(&self, host: &str, name: &str, value: &str) {
        let host = host.to_ascii_lowercase();
        if host.is_empty() || !valid_token(name) || !valid_value(value) {
            return;
        }
        let cookie = Cookie {
            name: name.to_owned(),
            value: value.to_owned(),
            domain: host,
            host_only: true,
            path: "/".into(),
            expires: None,
            secure: false,
        };
        let mut jar = self.cookies.write();
        match jar.iter().position(|o| o.same_slot(&cookie)) {
            Some(i) => jar[i] = cookie,
            None if jar.len() < MAX_COOKIES => jar.push(cookie),
            None => {}
        }
    }

    pub fn has_discord_cookies(&self, host: &str, now: u64) -> bool {
        let host = host.to_ascii_lowercase();
        let jar = self.cookies.read();
        let has = |name: &str| jar.iter().any(|c| c.name == name && c.matches(&host, "/", now));
        has("__dcfduid") && has("__sdcfduid")
    }
}

#[cfg(unix)]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    f.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::super::net::header::HeaderValue;
    use super::*;

    const NOW: u64 = 1_764_633_600;

    fn headers(lines: &[&'static str]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for l in lines {
            h.append(SET_COOKIE, HeaderValue::from_static(l));
        }
        h
    }

    #[test]
    fn parses_cloudflare_and_discord_dates() {
        assert_eq!(parse_http_date("Wed, 01 Dec 2027 00:00:00 GMT"), Some(1_827_619_200));
        assert_eq!(parse_http_date("Wed, 01-Dec-2027 00:00:00 GMT"), Some(1_827_619_200));
        assert_eq!(parse_http_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(parse_http_date("garbage"), None);
    }

    #[test]
    fn keeps_every_cookie_the_browser_keeps() {
        let jar = CookieJar::default();
        jar.store_at(
            "discord.com",
            "/api/v9/experiments",
            &headers(&[
                "__dcfduid=d1; Expires=Wed, 01-Dec-2027 00:00:00 GMT; Max-Age=31536000; Secure; HttpOnly; Path=/; SameSite=Lax",
                "__sdcfduid=s1; Expires=Wed, 01-Dec-2027 00:00:00 GMT; Max-Age=31536000; Secure; HttpOnly; Path=/; SameSite=Lax",
                "__cfruid=r1; path=/; domain=.discord.com; HttpOnly; Secure; SameSite=None",
                "_cfuvid=u1; path=/; domain=.discord.com; HttpOnly; Secure; SameSite=None",
                "cf_clearance=c1; Path=/; Expires=Thu, 02 Dec 2027 00:00:00 GMT; Domain=.discord.com; HttpOnly; Secure; SameSite=None",
                "dbind=b1; Path=/; Max-Age=3600; Secure",
            ]),
            NOW,
        );
        assert_eq!(
            jar.crumbs_at("discord.com", "/api/v9/users/@me", true, NOW),
            ["__dcfduid=d1", "__sdcfduid=s1", "__cfruid=r1", "_cfuvid=u1", "cf_clearance=c1", "dbind=b1"]
        );
        assert!(jar.crumbs_at("gateway.discord.gg", "/", true, NOW).is_empty());
        assert!(jar.crumbs_at("discord.com", "/", false, NOW).is_empty());
        assert_eq!(jar.crumbs_at("status.discord.com", "/", true, NOW), ["__cfruid=r1", "_cfuvid=u1", "cf_clearance=c1"]);
        assert_eq!(jar.crumbs_at("discord.com", "/api", true, NOW + 7200).len(), 5);
    }

    #[test]
    fn overwrite_keeps_creation_order_and_max_age_zero_deletes() {
        let jar = CookieJar::default();
        jar.store_at("discord.com", "/api/v9/x", &headers(&["a=1; Path=/; Max-Age=100", "b=2; Path=/; Max-Age=100"]), NOW);
        jar.store_at("discord.com", "/api/v9/x", &headers(&["a=3; Path=/; Max-Age=100"]), NOW);
        assert_eq!(jar.crumbs_at("discord.com", "/api/v9/x", true, NOW), ["a=3", "b=2"]);
        jar.store_at("discord.com", "/api/v9/x", &headers(&["a=; Path=/; Max-Age=0"]), NOW);
        assert_eq!(jar.crumbs_at("discord.com", "/api/v9/x", true, NOW), ["b=2"]);
    }

    #[test]
    fn rejects_foreign_domains_and_orders_longer_paths_first() {
        let jar = CookieJar::default();
        jar.store_at(
            "discord.com",
            "/api/v9/x",
            &headers(&["evil=1; Domain=example.com", "tld=1; Domain=com", "root=1; Path=/", "api=1", "bad name=1"]),
            NOW,
        );
        assert_eq!(jar.crumbs_at("discord.com", "/api/v9/x", true, NOW), ["api=1", "root=1"]);
        assert_eq!(jar.crumbs_at("discord.com", "/assets/x.js", true, NOW), ["root=1"]);
        assert_eq!(default_path("/api/v9/x?y=/z"), "/api/v9");
        assert_eq!(default_path("/x"), "/");
    }

    #[test]
    fn persists_only_cookies_with_an_expiry() {
        let dir = std::env::temp_dir().join(format!("phx-cookies-{}", uuid::Uuid::new_v4()));
        let file = dir.join("cookies.json");
        let jar = CookieJar::persistent(file.clone());
        let far = now_secs() + 1000;
        let line: &'static str = Box::leak(format!("__dcfduid=d1; Max-Age={}; Path=/", far - now_secs()).into_boxed_str());
        jar.store("discord.com", "/api/v9/x", &headers(&[line, "__cfruid=r1; Path=/; Domain=.discord.com"]));
        assert_eq!(jar.names(), ["__dcfduid", "__cfruid"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let again = CookieJar::persistent(file);
        assert_eq!(again.names(), ["__dcfduid"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn session_cookie_and_bootstrap_detection() {
        let jar = CookieJar::default();
        assert!(!jar.has_discord_cookies("discord.com", NOW));
        jar.set_session("discord.com", "locale", "fr");
        assert_eq!(jar.crumbs_at("discord.com", "/api/v9/users/@me", true, NOW), ["locale=fr"]);
        jar.set_session("discord.com", "locale", "en-US");
        assert_eq!(jar.crumbs_at("discord.com", "/api/v9/users/@me", true, NOW), ["locale=en-US"]);
        assert!(!jar.has_discord_cookies("discord.com", NOW));
        jar.store_at(
            "discord.com",
            "/api/v9/experiments",
            &headers(&[
                "__dcfduid=d1; Max-Age=3600; Path=/; Secure",
                "__sdcfduid=s1; Max-Age=3600; Path=/; Secure",
            ]),
            NOW,
        );
        assert!(jar.has_discord_cookies("discord.com", NOW));
        assert!(!jar.has_discord_cookies("discord.com", NOW + 7200));
    }
}
