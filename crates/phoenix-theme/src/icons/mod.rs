pub mod art;
pub mod clan_badges;
pub use phoenix_base::discord_cache as cache;
pub use phoenix_base::discord_cache::discord_caches;
pub mod emoji_sprite;
mod extract;
pub mod lottie_icons;
mod names;

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use gpui::SharedString;
use parking_lot::RwLock;
use phoenix_base::web_client;

pub use names::MAP as NAMES;

thread_local! {
    static PATHS: std::cell::RefCell<HashMap<Box<str>, SharedString>> = std::cell::RefCell::new(HashMap::new());
}

pub fn path(name: &str) -> SharedString {
    PATHS.with(|m| {
        if let Some(p) = m.borrow().get(name) {
            return p.clone();
        }
        let p: SharedString = format!("icons/{name}.svg").into();
        m.borrow_mut().insert(name.into(), p.clone());
        p
    })
}

fn store() -> &'static RwLock<HashMap<String, Arc<[u8]>>> {
    static S: OnceLock<RwLock<HashMap<String, Arc<[u8]>>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

pub fn lookup(asset_path: &str) -> Option<Arc<[u8]>> {
    let name = asset_path.strip_prefix("icons/")?.strip_suffix(".svg")?;
    store().read().get(name).cloned()
}

pub fn extracted_names() -> Vec<String> {
    store().read().keys().cloned().collect()
}

pub fn out_dir() -> Option<PathBuf> {
    Some(phoenix_base::paths::cache_dir()?.join("icons"))
}

fn load_dir(dir: &Path) {
    let mut map = HashMap::new();
    for (name, _) in NAMES {
        if let Ok(b) = std::fs::read(dir.join(format!("{name}.svg"))) {
            map.insert((*name).to_owned(), Arc::from(b));
        }
    }
    *store().write() = map;
}

pub fn init() {
    let Some(dir) = out_dir() else { return };
    load_dir(&dir);
    std::thread::Builder::new()
        .name("icon-extract".into())
        .spawn(move || {
            if refresh(&dir) {
                load_dir(&dir);
            }
            let native = web_client::native_has_web();
            if !native && !web_client::installed() {
                update_from_web_client(&dir);
            }
            art::init(&dir);
            lottie_icons::init(&dir);
            emoji_sprite::init(&dir);
            clan_badges::init(&dir);
            if !native {
                update_from_web_client(&dir);
            }
        })
        .ok();
}

const EXTRA_CHUNKS: [u64; 1] = [213848];

fn web_names() -> Vec<&'static str> {
    NAMES.iter().flat_map(|(_, candidates)| candidates.iter().copied()).collect()
}

fn update_from_web_client(dir: &Path) {
    if web_client::install(&web_names(), &EXTRA_CHUNKS, web_client::http) && refresh(dir) {
        load_dir(dir);
    }
}

pub fn refresh(dir: &Path) -> bool {
    let caches = discord_caches();
    let entries: Vec<_> = caches.iter().flat_map(|c| cache::js_entries(c)).collect();
    if entries.is_empty() {
        return false;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    entries.iter().for_each(|(k, _)| k.hash(&mut h));
    NAMES.hash(&mut h);
    5u8.hash(&mut h);
    let stamp = format!("{:016x}", h.finish());
    let stamp_file = dir.join(".build");
    if std::fs::read_to_string(&stamp_file).is_ok_and(|s| s.trim() == stamp) {
        return false;
    }
    let found = extract_all(&entries);
    let _ = std::fs::create_dir_all(dir);
    for (name, svg) in &found {
        let p = dir.join(format!("{name}.svg"));
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(p, svg);
    }
    let _ = std::fs::write(stamp_file, stamp);
    true
}

type Found = ((usize, usize), String);

fn extract_all(entries: &[(String, PathBuf)]) -> HashMap<&'static str, String> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let found: Mutex<HashMap<&'static str, Found>> = Mutex::new(HashMap::new());
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4);
    std::thread::scope(|sc| {
        for _ in 0..workers {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((_, p)) = entries.get(i) else { break };
                let todo: Vec<_> = {
                    let f = found.lock().unwrap_or_else(|e| e.into_inner());
                    NAMES.iter().filter(|(n, _)| f.get(n).is_none_or(|(r, _)| *r > (0, i))).collect()
                };
                if todo.is_empty() {
                    break;
                }
                let Some(js) = cache::read_body(p) else { continue };
                let exports = js.contains("Icon:function(");
                if !exports && !js.contains("(\"svg\",{") {
                    continue;
                }
                for (name, candidates) in todo {
                    let usable = |c: &&str| exports || c.starts_with("path:");
                    if let Some((rank, svg)) = candidates.iter().enumerate().filter(|(_, c)| usable(c)).find_map(|(ci, c)| extract::icon_svg(&js, c).map(|s| ((ci, i), s))) {
                        let mut f = found.lock().unwrap_or_else(|e| e.into_inner());
                        if f.get(name).is_none_or(|(r, _)| *r > rank) {
                            f.insert(*name, (rank, svg));
                        }
                    }
                }
            });
        }
    });
    found.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().map(|(k, (_, v))| (k, v)).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn icons_come_from_the_web_client_without_discord() {
        let fetch = |url: &str, _: std::time::Duration, _: usize| -> Option<Vec<u8>> {
            let body = match url.strip_prefix("https://discord.com/")? {
                "app" => r#"<script defer src="/assets/web.0123.js"></script>"#,
                "assets/web.0123.js" => r#"x={"./WebhookIcon.web.tsx":["1",[77]]};p.u=e=>{return""+({77:"abcd"})[e]+".js"}"#,
                "assets/abcd.js" => r#"n.d(e,{},{WebhookIcon:function(t){return(0,i.jsx)("svg",{viewBox:"0 0 24 24",children:(0,i.jsx)("path",{d:"M1 1h2v2z"})})}})"#,
                _ => return None,
            };
            Some(body.as_bytes().to_vec())
        };
        phoenix_base::paths::sandbox();
        assert!(crate::icons::discord_caches().is_empty());
        assert!(super::web_client::fill(&super::web_names(), &super::EXTRA_CHUNKS, fetch));
        let dir = super::out_dir().unwrap();
        assert!(super::refresh(&dir));
        let svg = std::fs::read_to_string(dir.join("settings/webhook.svg")).unwrap();
        assert!(svg.contains(r#"d="M1 1h2v2z""#), "{svg}");
    }

    #[test]
    #[ignore]
    fn extract_local() {
        let dir = super::out_dir().unwrap();
        let _ = std::fs::remove_file(dir.join(".build"));
        let t = std::time::Instant::now();
        assert!(super::refresh(&dir));
        super::load_dir(&dir);
        let mut got = super::extracted_names();
        got.sort();
        let missing: Vec<_> = super::NAMES.iter().map(|(n, _)| *n).filter(|n| !got.iter().any(|g| g == n)).collect();
        eprintln!("{} icons in {:?}; missing: {missing:?}", got.len(), t.elapsed());
    }
}
