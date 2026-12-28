use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::{Context, SharedString};

use phoenix_backend::backend::Backend as _;
use phoenix_host::AppHost;
pub use phoenix_backend::types::game_mention::{GameHit};
pub use phoenix_backend::types::game_mention::{FILTER_GROUP, path, icon_url, parse};

pub const SETTING: &str = "ac-games";
pub const SENTINEL: &str = "@game";
pub const MAX_QUERY: usize = 100;
pub const DEBOUNCE_MS: u64 = 200;
pub const MAX_WAIT_MS: u64 = 500;

pub const EXCLUDED: [u64; 77] = [
    484425151631589378, 1124351896166076496, 1124351975702679583, 1124353289857810612, 1124353460880556183,
    1124353599590379552, 1124354036020297778, 1124354174310699169, 1124354219374297238, 1124354724301393940,
    1124355292591829002, 1124355334593593364, 1124355447323906128, 1124355979383943238, 1124356108509786252,
    1124356199043846164, 1124357045823488140, 1124357133526384761, 1124357256008450188, 1124357277042888804,
    1124357563014725652, 1124357621219086427, 1124357688621551638, 1124358061314818138, 1124358311232426086,
    1124358369315139704, 1124358585397293186, 1124358634739093554, 1124358645010935888, 1124358853446873148,
    1124359047932555324, 1124359276488573050, 1124359293873963008, 1124359312932884551, 1124359434689335407,
    1124359758556708915, 1124360177634791564, 1124360363962552450, 1124360393519804557, 1124360545580093551,
    1124360662131425361, 1124360678858309652, 1129504691517136927, 1129504937424986152, 1129505486010589265,
    1130001171172561006, 1131042996108927056, 1132690430694264872, 1138683327470108773, 1185733153193725952,
    1201723489271431208, 1202901407431266324, 1216022702519746742, 1222062501890625598, 1251038428578189345,
    1262015762298830888, 1264748775877120030, 1294962893057429605, 1297635514555306004, 1328800843922804786,
    1340125468736618546, 1345440503465906216, 1366277825207861270, 1370943538572824626, 1373812493151113266,
    1381135699486445642, 1384291534962430072, 1428188279433597048, 1429242833394729142, 1441988763529117706,
    1445221962757701702, 1445976787174686730, 1447467809293733930, 1447664345839571158, 1455772568979116103,
    1458671686131122269, 1459562537145077832,
];

#[derive(Default)]
struct Cache {
    results: HashMap<String, Vec<GameHit>>,
    fetching: HashSet<String>,
    names: HashMap<u64, SharedString>,
    debounce: Debounce,
    pending: Option<String>,
}

pub fn allowed(hit: &GameHit) -> bool {
    !EXCLUDED.contains(&hit.id)
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

pub fn normalize(q: &str) -> Option<String> {
    let t: String = q.trim().to_lowercase().replace('_', " ").chars().take(MAX_QUERY).collect();
    (!t.is_empty()).then_some(t)
}

pub fn token(id: u64) -> String {
    format!("<@${id}>")
}

pub fn name(id: u64) -> Option<SharedString> {
    CACHE.with_borrow(|c| c.names.get(&id).cloned()).or_else(|| phoenix_model::game_names::get(id).map(SharedString::from))
}

pub fn store(q: &str, hits: Vec<GameHit>) {
    CACHE.with_borrow_mut(|c| {
        c.fetching.remove(q);
        for h in &hits {
            c.names.insert(h.id, h.name.clone());
            phoenix_model::game_names::remember(h.id, &h.name);
        }
        c.results.insert(q.to_owned(), hits);
    });
}

pub fn closest(q: &str) -> Option<(String, Vec<GameHit>)> {
    let q = normalize(q)?;
    CACHE.with_borrow(|c| {
        let mut ends: Vec<usize> = q.char_indices().map(|(i, _)| i).skip(1).collect();
        ends.push(q.len());
        ends.into_iter().rev().find_map(|e| c.results.get(&q[..e]).map(|r| (q[..e].to_owned(), r.clone())))
    })
}

pub fn suppressed(q: &str) -> bool {
    CACHE.with_borrow(|c| {
        if c.results.contains_key(q) || c.fetching.contains(q) {
            return false;
        }
        let ends: Vec<usize> = q.char_indices().map(|(i, _)| i).skip(1).collect();
        for (n, e) in ends.iter().enumerate().rev() {
            if let Some(r) = c.results.get(&q[..*e]) {
                return r.is_empty() && n + 1 >= 7;
            }
        }
        false
    })
}

pub fn query_at(text: &str, cursor: usize) -> Option<(String, usize)> {
    let cursor = cursor.min(text.len());
    if !text.is_char_boundary(cursor) {
        return None;
    }
    let before = &text[..cursor];
    let line = before.rfind('\n').map_or(0, |i| i + 1);
    let mut from = line;
    let mut found = None;
    while let Some(i) = before[from..].find(SENTINEL) {
        let start = from + i;
        let ok = start == 0 || before[..start].ends_with(char::is_whitespace);
        if ok && before[start + SENTINEL.len()..].starts_with(' ') {
            found = Some(start);
        }
        from = start + SENTINEL.len();
    }
    let start = found?;
    let q = &before[start + SENTINEL.len() + 1..];
    (!q.contains(['<', '>']) && q.chars().count() <= MAX_QUERY).then(|| (q.to_owned(), start))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Debounce {
    last_call: Option<Instant>,
    last_invoke: Option<Instant>,
    waiting: bool,
}

impl Debounce {
    pub fn call(&mut self, now: Instant) -> (bool, Option<Duration>) {
        self.last_call = Some(now);
        if !self.waiting {
            self.waiting = true;
            self.last_invoke = Some(now);
            return (true, Some(Duration::from_millis(DEBOUNCE_MS)));
        }
        if self.last_invoke.is_some_and(|l| now.duration_since(l) >= Duration::from_millis(MAX_WAIT_MS)) {
            self.last_invoke = Some(now);
            return (true, None);
        }
        (false, None)
    }

    pub fn fire(&mut self, now: Instant, pending: bool) -> (bool, Option<Duration>) {
        let quiet = Duration::from_millis(DEBOUNCE_MS);
        let since_call = self.last_call.map_or(quiet, |l| now.duration_since(l));
        if since_call >= quiet {
            self.waiting = false;
            if pending {
                self.last_invoke = Some(now);
            }
            return (pending, None);
        }
        let since_invoke = self.last_invoke.map_or(Duration::ZERO, |l| now.duration_since(l));
        let max = Duration::from_millis(MAX_WAIT_MS);
        if pending && since_invoke >= max {
            self.last_invoke = Some(now);
            return (true, Some(quiet - since_call));
        }
        let wait = (quiet - since_call).min(if pending { max - since_invoke } else { quiet });
        (false, Some(wait.max(Duration::from_millis(1))))
    }
}

fn fetch<H: AppHost>(host: &H, n: String, arrived: fn(&mut H, &mut Context<H>), cx: &mut Context<H>) {
    let skip = CACHE.with_borrow(|c| c.results.contains_key(&n) || c.fetching.contains(&n));
    if skip {
        return;
    }
    if suppressed(&n) {
        store(&n, Vec::new());
        return;
    }
    CACHE.with_borrow_mut(|c| c.fetching.insert(n.clone()));
    let fut = host.backend().games_autocomplete(n.clone());
    cx.spawn(async move |this, cx| {
        let hits = fut.await;
        let _ = this.update(cx, |app, cx| {
            match hits {
                Ok(h) => store(&n, h),
                Err(_) => {
                    CACHE.with_borrow_mut(|c| c.fetching.remove(&n));
                }
            }
            arrived(app, cx);
        });
    })
    .detach();
}

fn schedule<H: AppHost>(delay: Duration, arrived: fn(&mut H, &mut Context<H>), cx: &mut Context<H>) {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(delay).await;
        let _ = this.update(cx, |app, cx| {
            let (go, next, q) = CACHE.with_borrow_mut(|c| {
                let pending = c.pending.is_some();
                let (go, next) = c.debounce.fire(Instant::now(), pending);
                (go, next, if go { c.pending.take() } else { None })
            });
            if go && let Some(q) = q {
                fetch(app, q, arrived, cx);
            }
            if let Some(d) = next {
                schedule(d, arrived, cx);
            }
        });
    })
    .detach();
}

pub fn results<H: AppHost>(host: &H, enabled: bool, q: &str, arrived: fn(&mut H, &mut Context<H>), cx: &mut Context<H>) -> Vec<GameHit> {
    if !enabled {
        return Vec::new();
    }
    let Some(n) = normalize(q) else { return Vec::new() };
    let need = CACHE.with_borrow(|c| !c.results.contains_key(&n) && !c.fetching.contains(&n) && c.pending.as_deref() != Some(n.as_str()));
    if need {
        let (go, timer) = CACHE.with_borrow_mut(|c| {
            let (go, timer) = c.debounce.call(Instant::now());
            c.pending = if go { None } else { Some(n.clone()) };
            (go, timer)
        });
        if go {
            fetch(host, n, arrived, cx);
        }
        if let Some(d) = timer {
            schedule(d, arrived, cx);
        }
    }
    closest(q).map(|(_, r)| r.into_iter().filter(allowed).collect()).unwrap_or_default()
}

#[cfg(test)]
pub fn reset() {
    CACHE.with_borrow_mut(|c| *c = Cache::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_autocomplete_route_shape() {
        let v: serde_json::Value = serde_json::from_str(r#"[{"id":"1197827812623650866","name":"Palworld","icon":{"type":"hash","value":"f2039761488809de552d44ebc6739ffe"},"platform_availability":["console","desktop"]}]"#).unwrap();
        let hits = parse(&v);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, 1197827812623650866);
        assert_eq!(hits[0].name.as_ref(), "Palworld");
        assert_eq!(hits[0].icon.as_deref(), Some("https://cdn.discordapp.com/app-icons/1197827812623650866/f2039761488809de552d44ebc6739ffe.png?size=32"));
        assert_eq!(hits[0].platforms.len(), 2);
        assert_eq!(path("Sea of_Thieves"), "/games/autocomplete?q=Sea%20of_Thieves&filter_group=default");
        assert_eq!(token(42), "<@$42>");
    }

    #[test]
    fn query_follows_the_client_normalisation_and_closest_prefix() {
        reset();
        assert_eq!(normalize("  Sea_Of "), Some("sea of".into()));
        assert_eq!(normalize("   "), None);
        store("pal", vec![GameHit { id: 1, name: "Palworld".into(), icon: None, platforms: Vec::new() }]);
        assert_eq!(closest("Palw").map(|(q, r)| (q, r.len())), Some(("pal".into(), 1)));
        assert_eq!(name(1).as_deref(), Some("Palworld"));
        store("zzzzzz", Vec::new());
        assert!(!suppressed("zzzzzzz"));
        store("zzzzzzz", Vec::new());
        assert!(suppressed("zzzzzzzz"));
        reset();
    }

    #[test]
    fn fetches_are_debounced_like_lodash_leading_with_max_wait() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut d = Debounce::default();
        assert_eq!(d.call(t0), (true, Some(Duration::from_millis(200))));
        assert_eq!(d.call(ms(100)), (false, None));
        let (go, next) = d.fire(ms(200), true);
        assert!(!go);
        assert_eq!(next, Some(Duration::from_millis(100)));
        assert_eq!(d.fire(ms(300), true), (true, None));
        assert!(d.call(ms(400)).0);
        for i in 1..=5 {
            assert_eq!(d.call(ms(400 + i * 90)).0, i * 90 >= 500);
        }
    }

    #[test]
    fn excluded_games_never_show() {
        assert!(!allowed(&GameHit { id: EXCLUDED[0], name: "x".into(), icon: None, platforms: Vec::new() }));
        assert!(allowed(&GameHit { id: 1, name: "x".into(), icon: None, platforms: Vec::new() }));
    }

    #[test]
    fn game_query_starts_after_the_at_game_entry() {
        assert_eq!(query_at("hi @game pal", 12), Some(("pal".into(), 3)));
        assert_eq!(query_at("@game ", 6), Some((String::new(), 0)));
        assert_eq!(query_at("x@game pal", 10), None);
        assert_eq!(query_at("@game\npal", 9), None);
        assert_eq!(query_at("@gamer pal", 10), None);
    }
}
