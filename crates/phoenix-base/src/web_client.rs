use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use regex::Regex;

use crate::discord_cache::{entry_bytes, inflate, js_entries, native_caches};

const APP_URL: &str = "https://discord.com/app";
const ASSETS_URL: &str = "https://discord.com/assets/";
const MB: usize = 1024 * 1024;
const APP_MAX: usize = 2 * MB;
const WEB_MAX: usize = 8 * MB;
const WEB_TEXT_MAX: usize = 32 * MB;
const CHUNK_MAX: usize = MB;
const TOTAL_MAX: usize = 16 * MB;
const SHORT: Duration = Duration::from_secs(20);
const LONG: Duration = Duration::from_secs(60);
const TOTAL_TIME: Duration = Duration::from_secs(90);
const RECHECK: Duration = Duration::from_secs(7 * 24 * 3600);
const RETRY: Duration = Duration::from_secs(3600);
const WORKERS: usize = 4;

static ALLOWED: AtomicBool = AtomicBool::new(false);

pub fn allow() {
    ALLOWED.store(true, Ordering::SeqCst);
}

fn online() -> bool {
    !phoenix_api::offline::active()
}

fn root() -> Option<PathBuf> {
    Some(crate::paths::cache_dir()?.join("web-client"))
}

pub fn cache_path() -> Option<PathBuf> {
    Some(root()?.join("Cache_Data"))
}

fn has_web(cache: &Path) -> bool {
    js_entries(cache).iter().any(|(n, _)| n.starts_with("web."))
}

pub fn native_has_web() -> bool {
    native_caches().iter().any(|c| has_web(c))
}

pub fn installed() -> bool {
    cache_path().is_some_and(|c| has_web(&c))
}

pub fn http(url: &str, timeout: Duration, max: usize) -> Option<Vec<u8>> {
    crate::net::block_on(crate::net::fetch_limited(url, timeout, max))
}

fn number(s: &str) -> Option<u64> {
    match s.split_once('e') {
        Some((m, e)) => m.parse::<u64>().ok()?.checked_mul(10u64.checked_pow(e.parse().ok()?)?),
        None => s.parse().ok(),
    }
}

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

pub fn parse_app(html: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    Some(regex(&RE, r"/assets/(web\.[0-9a-f]+\.js)").captures(html)?[1].to_owned())
}

pub fn icon_chunks(web_js: &str, names: &[&str]) -> Vec<u64> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let wanted: std::collections::HashSet<&str> = names.iter().map(|n| n.split_once('#').map_or(*n, |(n, _)| n)).collect();
    let mut out: Vec<u64> = regex(&RE, r#""\./([A-Za-z0-9_$]+)\.web\.tsx":\["[0-9e]+",\[([0-9e,]*)\]\]"#)
        .captures_iter(web_js)
        .filter(|c| wanted.contains(&c[1]))
        .flat_map(|c| c.get(2).map_or("", |m| m.as_str()).split(',').filter_map(number).collect::<Vec<_>>())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn loader_block(web_js: &str) -> Option<(&str, &str)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let head = regex(&RE, r"\.u=([A-Za-z_$][A-Za-z0-9_$]*)=>\{").captures(web_js)?;
    let from = head.get(0)?.end();
    let len = web_js[from..].find(r#"+".js"}"#)?;
    Some((head.get(1)?.as_str(), &web_js[from..from + len]))
}

pub fn chunk_files(web_js: &str, ids: &[u64]) -> Vec<String> {
    static IF_RE: OnceLock<Regex> = OnceLock::new();
    static MAP_RE: OnceLock<Regex> = OnceLock::new();
    let Some((var, block)) = loader_block(web_js) else { return Vec::new() };
    let mut names: HashMap<u64, String> = HashMap::new();
    for c in regex(&MAP_RE, r#"[{,]([0-9]+(?:e[0-9]+)?):"([0-9a-f]+)""#).captures_iter(block) {
        if let Some(id) = number(&c[1]) {
            names.insert(id, format!("{}.js", &c[2]));
        }
    }
    for c in regex(&IF_RE, r"\b([0-9]+(?:e[0-9]+)?)===([A-Za-z_$][A-Za-z0-9_$]*)").captures_iter(block) {
        let Some(id) = number(&c[1]).filter(|_| &c[2] == var) else { continue };
        let rest = &block[c.get(0).map_or(0, |m| m.end())..];
        let Some(end) = rest.find(r#".js""#) else { continue };
        let Some(start) = rest[..end].rfind('"') else { continue };
        let literal = &rest[start + 1..end + 3];
        if !literal.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) {
            continue;
        }
        let name = if literal.starts_with('.') { format!("{id}{literal}") } else { literal.to_owned() };
        names.insert(id, name);
    }
    ids.iter().filter_map(|id| names.get(id).cloned()).collect()
}

fn recent(stamp: &Path, age: Duration) -> bool {
    std::fs::metadata(stamp).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < age)
}

pub fn install(names: &[&str], chunks: &[u64], fetch: impl Fn(&str, Duration, usize) -> Option<Vec<u8>> + Sync) -> bool {
    ALLOWED.load(Ordering::SeqCst) && fill(names, chunks, fetch)
}

pub fn fill(names: &[&str], chunks: &[u64], fetch: impl Fn(&str, Duration, usize) -> Option<Vec<u8>> + Sync) -> bool {
    if !online() {
        return false;
    }
    let Some(root) = root() else { return false };
    let checked = root.join("checked");
    let failed = root.join("failed");
    if (recent(&checked, RECHECK) && has_web(&root.join("Cache_Data"))) || recent(&failed, RETRY) {
        return false;
    }
    if std::fs::create_dir_all(&root).is_err() {
        return false;
    }
    match download(&root, names, chunks, &fetch) {
        Some(changed) => {
            let _ = std::fs::write(checked, b"");
            let _ = std::fs::remove_file(failed);
            changed
        }
        None => {
            let _ = std::fs::remove_dir_all(root.join("Cache_Data.part"));
            if online() {
                let _ = std::fs::write(failed, b"");
            }
            false
        }
    }
}

fn download(root: &Path, names: &[&str], extra: &[u64], fetch: &(impl Fn(&str, Duration, usize) -> Option<Vec<u8>> + Sync)) -> Option<bool> {
    let deadline = Instant::now() + TOTAL_TIME;
    let total = AtomicUsize::new(0);
    let get = |url: &str, timeout: Duration, max: usize| -> Option<Vec<u8>> {
        let left = deadline.checked_duration_since(Instant::now())?;
        let max = max.min(TOTAL_MAX.saturating_sub(total.load(Ordering::Relaxed)));
        if !online() || max == 0 {
            return None;
        }
        let body = fetch(url, timeout.min(left), max).filter(|b| b.len() <= max)?;
        total.fetch_add(body.len(), Ordering::Relaxed);
        Some(body)
    };

    let app = inflate(&get(APP_URL, SHORT, APP_MAX)?, WEB_MAX)?;
    let web = parse_app(&app)?;
    let cache = root.join("Cache_Data");
    if cache.join(format!("{web}_0")).is_file() {
        return Some(false);
    }
    let web_body = get(&format!("{ASSETS_URL}{web}"), LONG, WEB_MAX)?;
    let js = inflate(&web_body, WEB_TEXT_MAX)?;
    let mut ids = icon_chunks(&js, names);
    ids.extend_from_slice(extra);
    let files = chunk_files(&js, &ids);
    drop(js);

    let part = root.join("Cache_Data.part");
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).ok()?;
    let save = |name: &str, body: &[u8]| std::fs::write(part.join(format!("{name}_0")), entry_bytes(name, body)).is_ok();
    if !save(&web, &web_body) {
        return None;
    }
    let queue = Mutex::new(files.iter());
    let failures = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..WORKERS.min(files.len()) {
            sc.spawn(|| loop {
                let Some(name) = queue.lock().unwrap_or_else(|e| e.into_inner()).next() else { break };
                if !get(&format!("{ASSETS_URL}{name}"), SHORT, CHUNK_MAX).is_some_and(|b| save(name, &b)) {
                    failures.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    if !online() || failures.into_inner() * 4 > files.len() {
        return None;
    }

    let old = root.join("Cache_Data.old");
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::rename(&cache, &old);
    std::fs::rename(&part, &cache).ok()?;
    let _ = std::fs::remove_dir_all(old);
    Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discord_cache::{discord_caches, read_body};

    const WEB: &str = concat!(
        r#"m={"./OneIcon.web.tsx":["5",[11,12]],"./TwoIcon.web.tsx":["6",[]],"./ThreeIcon.web.tsx":["7",[13,2e3]],"./OtherIcon.web.tsx":["8",[99]]};"#,
        r#"p.k=e=>{if(11===e)return""+e+".cccc.css";return""+({12:"dddd"})[e]+".css"},"#,
        r#"p.u=e=>{if(11===e)return""+e+".aaaa.js";if(2e3===e)return""+e+".eeee.js";return""+({12:"bbbb",13:"ffff",99:"9999"})[e]+".js"},p.g=1"#
    );
    const NAMES: [&str; 3] = ["OneIcon#secondary", "TwoIcon", "ThreeIcon"];

    #[test]
    fn chunk_files_reads_both_forms_and_skips_the_css_map() {
        let ids = icon_chunks(WEB, &NAMES);
        assert_eq!(ids, [11, 12, 13, 2000]);
        assert_eq!(chunk_files(WEB, &ids), ["11.aaaa.js", "bbbb.js", "ffff.js", "2000.eeee.js"]);
        assert_eq!(parse_app(r#"<script src="/assets/web.0a1b.js">"#).as_deref(), Some("web.0a1b.js"));
        assert_eq!(parse_app("<html></html>"), None);
    }

    #[test]
    fn install_is_gated_bounded_and_keeps_the_old_cache_on_failure() {
        let calls = AtomicUsize::new(0);
        let serve = |web: &'static str, broken: usize, huge: bool| {
            let calls = &calls;
            move |url: &str, _: Duration, max: usize| -> Option<Vec<u8>> {
                calls.fetch_add(1, Ordering::SeqCst);
                if url == APP_URL {
                    return Some(format!(r#"<script src="/assets/{web}">"#).into_bytes());
                }
                if url.ends_with(web) {
                    return Some(if huge { vec![b' '; max + 1] } else { WEB.as_bytes().to_vec() });
                }
                let n = ["11.aaaa.js", "bbbb.js", "ffff.js", "2000.eeee.js"].iter().position(|f| url.ends_with(f))?;
                (n >= broken).then(|| b"chunk".to_vec())
            }
        };
        let root = root().unwrap();
        let cache = cache_path().unwrap();
        let expire = || {
            let _ = std::fs::remove_file(root.join("checked"));
            let _ = std::fs::remove_file(root.join("failed"));
        };

        assert!(!install(&NAMES, &[], serve("web.01.js", 0, false)));
        phoenix_api::offline::set(true);
        let offline = fill(&NAMES, &[], serve("web.01.js", 0, false));
        phoenix_api::offline::set(false);
        assert!(!offline);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(discord_caches().is_empty());

        assert!(!fill(&NAMES, &[], serve("web.01.js", 0, true)));
        assert!(!installed() && root.join("failed").is_file());
        let before = calls.load(Ordering::SeqCst);
        assert!(!fill(&NAMES, &[], serve("web.01.js", 0, false)));
        assert_eq!(calls.load(Ordering::SeqCst), before);

        expire();
        assert!(fill(&NAMES, &[], serve("web.01.js", 1, false)));
        assert_eq!(discord_caches(), std::slice::from_ref(&cache));
        assert_eq!(read_body(&cache.join("web.01.js_0")).as_deref(), Some(WEB));
        assert_eq!(read_body(&cache.join("bbbb.js_0")).as_deref(), Some("chunk"));

        expire();
        assert!(!fill(&NAMES, &[], serve("web.02.js", 2, false)));
        assert!(cache.join("web.01.js_0").is_file() && !cache.join("web.02.js_0").exists());
        assert!(!root.join("Cache_Data.part").exists());

        expire();
        let before = calls.load(Ordering::SeqCst);
        assert!(!fill(&NAMES, &[], serve("web.01.js", 0, false)));
        assert_eq!(calls.load(Ordering::SeqCst), before + 1);

        expire();
        assert!(fill(&NAMES, &[], serve("web.02.js", 0, false)));
        assert!(cache.join("web.02.js_0").is_file() && !cache.join("web.01.js_0").exists());
    }
}
