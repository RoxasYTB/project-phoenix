use gpui::SharedString;
use serde_json::Value;

pub use phoenix_backend::rest::discovery::{FEATURED_LIMIT, featured_path, encode, lurk_path, directory_path_allowed};

pub const HEADER_H: f32 = 49.;
pub const HERO_H: f32 = 348.;
pub const CARD_MIN_W: f32 = 280.;
pub const CARD_H: f32 = 322.;
pub const GRID_GAP: f32 = 16.;
pub const GRID_PAD_X: f32 = 20.;
pub const SCROLLBAR_W: f32 = 8.;
pub const GRID_GAP_Y: f32 = 14.;
pub const BANNER_H: f32 = 146.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Apps,
    Servers,
}

pub const TABS: [Tab; 2] = [Tab::Apps, Tab::Servers];

#[derive(Clone, Debug, PartialEq)]
pub struct DiscoverableGuild {
    pub id: u64,
    pub name: SharedString,
    pub description: SharedString,
    pub icon: Option<SharedString>,
    pub banner: Option<SharedString>,
    pub online: u64,
    pub members: u64,
    pub verified: bool,
    pub partnered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Home,
    Id(u32),
    Apps(u32),
    Hubs,
}

pub const CATEGORIES: [Category; 7] = [Category::Home, Category::Id(1), Category::Id(2), Category::Id(3), Category::Id(5), Category::Id(6), Category::Hubs];

pub struct CategoryText {
    pub tab: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub section: Option<&'static str>,
}

pub fn category_text(c: Category) -> CategoryText {
    let (tab, title, desc, section) = match c {
        Category::Home => ("discovery.cat.home", "discovery.hero_title", "discovery.hero_desc", Some("discovery.popular")),
        Category::Id(1) => ("discovery.cat.gaming", "discovery.cat.gaming", "discovery.cat_desc.gaming", Some("discovery.cat_popular.gaming")),
        Category::Id(2) => ("discovery.cat.music", "discovery.cat.music", "discovery.cat_desc.music", Some("discovery.cat_popular.music")),
        Category::Id(3) => ("discovery.cat.entertainment", "discovery.cat.entertainment", "discovery.cat_desc.entertainment", Some("discovery.cat_popular.entertainment")),
        Category::Id(5) => ("discovery.cat.science", "discovery.cat.science", "discovery.cat_desc.science", Some("discovery.cat_popular.science")),
        Category::Id(6) => ("discovery.cat.education", "discovery.cat.education", "discovery.cat_desc.education", Some("discovery.cat_popular.education")),
        _ => ("discovery.cat.hubs", "discovery.hub.title", "discovery.cat_desc.hubs", None),
    };
    CategoryText { tab, title, desc, section }
}

pub fn is_hub(features: &[String]) -> bool {
    features.iter().any(|f| f == "HUB")
}

pub const HUB_SPLASH: &str = "https://discord.com/assets/c47298d5d6eac3b2.svg";

pub fn hub_card(id: u64, name: SharedString, description: String, icon: Option<SharedString>, splash: Option<String>, features: &[String]) -> DiscoverableGuild {
    DiscoverableGuild {
        id,
        name,
        description: description.into(),
        icon,
        banner: Some(splash.map_or_else(|| SharedString::new_static(HUB_SPLASH), |h| cdn(format!("discovery-splashes/{id}/{h}.jpg?size=600")))),
        online: 0,
        members: 0,
        verified: features.iter().any(|f| f == "VERIFIED"),
        partnered: features.iter().any(|f| f == "PARTNERED"),
    }
}

pub fn popout_origin(button: gpui::Point<gpui::Pixels>, popout_w: gpui::Pixels, spacing: gpui::Pixels) -> gpui::Point<gpui::Pixels> {
    gpui::point(button.x - popout_w - spacing, button.y)
}

pub fn parse_app_categories(v: &Value) -> Vec<(u32, SharedString)> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| Some((u32::try_from(c.get("id")?.as_u64()?).ok()?, c.get("name")?.as_str()?.to_owned().into())))
        .collect()
}

pub fn app_category_desc(id: u32) -> Option<&'static str> {
    match id {
        4 => Some("discovery.apps_cat_desc.4"),
        6 => Some("discovery.apps_cat_desc.6"),
        8 => Some("discovery.apps_cat_desc.8"),
        9 => Some("discovery.apps_cat_desc.9"),
        10 => Some("discovery.apps_cat_desc.10"),
        _ => None,
    }
}

pub enum Fetch<T> {
    Pending,
    Done(T),
    Failed,
}

pub struct Fetches<K, T>(std::collections::HashMap<K, Fetch<T>>);

impl<K, T> Default for Fetches<K, T> {
    fn default() -> Self {
        Self(Default::default())
    }
}

impl<K: std::hash::Hash + Eq, T> Fetches<K, T> {
    pub fn begin(&mut self, key: K) -> bool {
        let fresh = !self.0.contains_key(&key);
        if fresh {
            self.0.insert(key, Fetch::Pending);
        }
        fresh
    }

    pub fn finish(&mut self, key: K, value: Option<T>) {
        self.0.insert(key, value.map_or(Fetch::Failed, Fetch::Done));
    }

    pub fn retry(&mut self, key: &K) {
        if matches!(self.0.get(key), Some(Fetch::Failed)) {
            self.0.remove(key);
        }
    }

    pub fn pending(&self, key: &K) -> bool {
        matches!(self.0.get(key), Some(Fetch::Pending))
    }

    pub fn get(&self, key: &K) -> Option<&T> {
        match self.0.get(key) {
            Some(Fetch::Done(v)) => Some(v),
            _ => None,
        }
    }
}

pub const SEARCH_LIMIT: u32 = 12;

pub fn search_path(query: &str, offset: u32, category: Option<i64>, language: Option<&str>, with_counts: bool) -> String {
    let mut p = format!("/discoverable-guilds/search?query={}", encode(query));
    if let Some(c) = category.filter(|c| *c >= 0) {
        p.push_str(&format!("&category_id={c}"));
    }
    p.push_str(&format!("&offset={offset}&limit={SEARCH_LIMIT}"));
    if let Some(l) = language {
        p.push_str(&format!("&language_code={}", encode(l)));
    }
    p.push_str(&format!("&with_counts={with_counts}"));
    p
}

pub const EXCLUDED_LANGUAGES: &[&str] = &["en-GB"];

pub fn search_languages() -> Vec<&'static phoenix_i18n::languages::Language> {
    phoenix_i18n::languages::LANGUAGES.iter().filter(|l| !EXCLUDED_LANGUAGES.contains(&l.code)).collect()
}

pub fn default_search_language(locale: &str) -> &'static str {
    let list = search_languages();
    list.iter().find(|l| l.code == locale).or(list.first()).map_or("en-US", |l| l.code)
}

pub fn language_name(code: &str) -> SharedString {
    if code == "en-US" {
        return phoenix_i18n::t!("discovery.lang_en_us");
    }
    phoenix_i18n::languages::LANGUAGES.iter().find(|l| l.code == code).map_or_else(|| SharedString::from(code.to_owned()), |l| l.native.into())
}

pub const APP_SEARCH_PAGE_SIZE: u32 = 48;
pub const APP_MAX_PAGES: u32 = 4800 / APP_SEARCH_PAGE_SIZE;

pub fn app_search_path(query: &str, category: u32, page: u32, locale: &str) -> String {
    let category = if category == 0 { String::new() } else { format!("&category_id={category}") };
    format!("/application-directory-static/search?query={}&page={page}&page_size={APP_SEARCH_PAGE_SIZE}{category}&locale={}&source=0", encode(query), encode(locale))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchResults {
    pub guilds: Vec<DiscoverableGuild>,
    pub total: u64,
    pub counts: Vec<(i64, u64)>,
}

pub fn parse_search(v: &Value) -> SearchResults {
    let counts = v["categories"]
        .as_array()
        .map(|a| a.iter().filter_map(|c| Some((c["id"].as_str()?.parse().ok()?, c["count"].as_u64().unwrap_or(0)))).collect())
        .unwrap_or_default();
    SearchResults { guilds: parse_guilds(v), total: v["total_count"].as_u64().unwrap_or(0), counts }
}

pub const SEARCH_SIDEBAR_ROWS: usize = 8;

pub fn parse_category_names(v: &Value, locale: &str) -> std::collections::HashMap<i64, SharedString> {
    let list = v.as_array().or_else(|| v.get("categories").and_then(Value::as_array)).cloned().unwrap_or_default();
    list.iter()
        .filter_map(|c| {
            let id = c["id"].as_i64().or_else(|| c["id"].as_str()?.parse().ok())?;
            let n = &c["name"];
            let name = n
                .as_str()
                .or_else(|| n["localizations"][locale].as_str())
                .or_else(|| n["localizations"][locale.split('-').next().unwrap_or(locale)].as_str())
                .or_else(|| n["default"].as_str())?;
            Some((id, SharedString::from(name.to_owned())))
        })
        .collect()
}

pub fn cdn(path: String) -> SharedString {
    format!("https://cdn.discordapp.com/{path}").into()
}

pub fn parse_guilds(v: &Value) -> Vec<DiscoverableGuild> {
    let list = v.get("guilds").and_then(Value::as_array).or_else(|| v.as_array()).cloned().unwrap_or_default();
    list.iter()
        .filter_map(|g| {
            let id = g["id"].as_str()?.parse().ok()?;
            let s = |k: &str| g[k].as_str().filter(|x| !x.is_empty()).map(str::to_owned);
            let features: Vec<&str> = g["features"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            let ext = |h: &str| if h.starts_with("a_") { "gif" } else { "webp" };
            Some(DiscoverableGuild {
                id,
                name: s("name").unwrap_or_default().into(),
                description: s("description").unwrap_or_default().into(),
                icon: s("icon").map(|h| cdn(format!("icons/{id}/{h}.{}?size=128", ext(&h)))),
                banner: s("discovery_splash").or_else(|| s("splash")).map(|h| cdn(format!("discovery-splashes/{id}/{h}.jpg?size=600"))),
                online: g["approximate_presence_count"].as_u64().unwrap_or(0),
                members: g["approximate_member_count"].as_u64().unwrap_or(0),
                verified: features.contains(&"VERIFIED"),
                partnered: features.contains(&"PARTNERED"),
            })
        })
        .collect()
}

pub fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(ch);
    }
    out
}

pub fn columns(width: f32) -> usize {
    fit_columns(width - SCROLLBAR_W - 2. * GRID_PAD_X, CARD_MIN_W)
}

pub const STATIC_SPLASH_DARK: &str = "https://discord.com/assets/b00e3f0a7090b61f.svg";
pub const STATIC_SPLASH_LIGHT: &str = "https://discord.com/assets/90bd7fcad4aab8ed.svg";
pub const STATIC_CARD_W: f32 = 200.;
pub const STATIC_CARD_H: f32 = 258.;
const ACRONYM_SIZES: [f32; 7] = [16., 16., 14., 14., 12., 10., 8.];

pub struct StaticCard {
    pub guild: DiscoverableGuild,
    pub online: Option<u64>,
    pub members: Option<u64>,
    pub local_splash: Option<std::path::PathBuf>,
}

pub fn acronym_size(acronym: &str) -> f32 {
    ACRONYM_SIZES.get(acronym.chars().count()).copied().unwrap_or(ACRONYM_SIZES[ACRONYM_SIZES.len() - 1])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchBar {
    #[default]
    Default,
    Collapsed,
    Floating,
}

pub const TAB_MEASURE_GAP: f32 = 20.;
pub const SEARCH_BAR_W: f32 = 240.;
pub const SEARCH_ICON_W: f32 = 24.;

pub fn next_search_bar(state: SearchBar, available: f32, empty: bool) -> SearchBar {
    let i = available.round();
    match state {
        SearchBar::Default if i < 20. => {
            if empty {
                SearchBar::Collapsed
            } else {
                SearchBar::Floating
            }
        }
        SearchBar::Collapsed if i > 236. => SearchBar::Default,
        SearchBar::Floating if i > 284. => SearchBar::Default,
        s => s,
    }
}

pub fn tabs_container_width(bar_w: f32, state: SearchBar) -> f32 {
    let search = match state {
        SearchBar::Default => SEARCH_BAR_W + 20.,
        SearchBar::Collapsed => SEARCH_ICON_W + 20.,
        SearchBar::Floating => 0.,
    };
    bar_w - 32. - 24. - 20. - search
}

pub fn measured_sum(widths: &[f32]) -> f32 {
    widths.iter().enumerate().map(|(n, w)| w + if n == 0 { 0. } else { TAB_MEASURE_GAP }).sum()
}

pub fn settle_search_bar(state: SearchBar, bar_w: f32, widths: &[f32], empty: bool) -> SearchBar {
    let sum = measured_sum(widths);
    let mut s = state;
    for _ in 0..3 {
        let n = next_search_bar(s, tabs_container_width(bar_w, s) - sum, empty);
        if n == s {
            break;
        }
        s = n;
    }
    s
}

pub fn last_visible(widths: &[f32], container: f32, overflow: f32) -> usize {
    let (mut used, mut last) = (0., 0);
    for (e, d) in widths.iter().copied().enumerate() {
        if d.is_nan() || d > container {
            continue;
        }
        let tail = if e + 1 == widths.len() { 0. } else { overflow + TAB_MEASURE_GAP };
        if (used + d + tail).round() >= container.round() {
            break;
        }
        last = e;
        used += d + TAB_MEASURE_GAP;
    }
    last
}

pub const HERO_STOPS: [(f32, [f32; 4]); 3] = [(0., [47., 114., 193., 1.]), (0.3573, [37., 34., 154., 0.8]), (1., [25., 23., 92., 0.])];
pub const HERO_OPACITY: f32 = 0.7;

pub fn hero_pixel(x: f32, y: f32) -> [u8; 3] {
    let dx = (x + 0.0395) / 1.3066;
    let dy = y / 3.2498;
    let t = (dx * dx + dy * dy).sqrt().clamp(0., 1.);
    let (mut a, mut b) = (HERO_STOPS[0], HERO_STOPS[1]);
    for w in HERO_STOPS.windows(2) {
        if t >= w[0].0 && t <= w[1].0 {
            (a, b) = (w[0], w[1]);
        }
    }
    let f = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 0. };
    let ch = |i: usize| a.1[i] + (b.1[i] - a.1[i]) * f;
    let alpha = ch(3) * HERO_OPACITY;
    let px = |i: usize| (ch(i) * alpha).round().clamp(0., 255.) as u8;
    [px(0), px(1), px(2)]
}

pub const HERO_LIGHT_STOPS: [(f32, [f32; 3]); 3] = [(0., [239., 248., 255.]), (0.3028, [215., 220., 255.]), (1., [253., 253., 255.])];
pub const HERO_LIGHT_OPACITY: f32 = 0.8;

pub fn hero_pixel_light(x: f32, y: f32, under: [f32; 3]) -> [u8; 3] {
    let dx = (x + 0.0404) / 1.2223;
    let dy = y / 3.5184;
    let t = (dx * dx + dy * dy).sqrt().clamp(0., 1.);
    let (mut a, mut b) = (HERO_LIGHT_STOPS[0], HERO_LIGHT_STOPS[1]);
    for w in HERO_LIGHT_STOPS.windows(2) {
        if t >= w[0].0 && t <= w[1].0 {
            (a, b) = (w[0], w[1]);
        }
    }
    let f = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 0. };
    let px = |i: usize| ((a.1[i] + (b.1[i] - a.1[i]) * f) * HERO_LIGHT_OPACITY + under[i] * (1. - HERO_LIGHT_OPACITY)).round().clamp(0., 255.) as u8;
    [px(0), px(1), px(2)]
}

pub const SEARCH_WIDE: f32 = 1024.;

pub fn search_columns(width: f32) -> usize {
    let mut left = width - if width > SEARCH_WIDE { 450. } else { 0. } - 280.;
    let mut columns = 1;
    while left > 0. {
        left -= 264.;
        columns += 1;
    }
    columns
}

fn fit_columns(inner: f32, min: f32) -> usize {
    (((inner + GRID_GAP) / (min + GRID_GAP)).floor() as usize).max(1)
}

pub const SEARCH_SIDEBAR_W: f32 = 178.;

#[derive(Clone, Debug, PartialEq)]
pub struct DirectoryApp {
    pub id: u64,
    pub name: SharedString,
    pub description: SharedString,
    pub icon: Option<SharedString>,
    pub banner: Option<SharedString>,
    pub category: Option<SharedString>,
    pub promoted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Collection {
    pub title: SharedString,
    pub apps: Vec<DirectoryApp>,
}

pub const PROMOTED_FLAG: u64 = 1 << 29;

fn parse_app(a: &Value) -> Option<DirectoryApp> {
    let id: u64 = a["id"].as_str()?.parse().ok()?;
    let s = |v: &Value| v.as_str().filter(|x| !x.is_empty()).map(str::to_owned);
    let bot = &a["bot"];
    let banner = match (s(&bot["id"]), s(&bot["banner"])) {
        (Some(b), Some(h)) => Some(cdn(format!("banners/{b}/{h}.png?size=600"))),
        _ => s(&a["cover_image"]).map(|h| cdn(format!("app-icons/{id}/{h}.png?size=600"))),
    };
    Some(DirectoryApp {
        id,
        name: s(&a["name"]).unwrap_or_default().into(),
        description: s(&a["description"]).unwrap_or_default().into(),
        icon: s(&a["icon"]).map(|h| cdn(format!("app-icons/{id}/{h}.png?size=64"))),
        banner,
        category: a["categories"].get(0).and_then(|c| s(&c["name"])).map(Into::into),
        promoted: a["flags"].as_u64().unwrap_or(0) & PROMOTED_FLAG != 0,
    })
}

pub fn parse_collections(v: &Value) -> Vec<Collection> {
    let mut list: Vec<&Value> = v.as_array().map(|a| a.iter().collect()).unwrap_or_default();
    list.sort_by_key(|c| c["position"].as_i64().unwrap_or(i64::MAX));
    list.into_iter()
        .filter_map(|c| {
            let mut items: Vec<&Value> = c["application_directory_collection_items"].as_array()?.iter().filter(|i| i["type"].as_u64() == Some(1)).collect();
            items.sort_by_key(|i| i["position"].as_i64().unwrap_or(i64::MAX));
            let apps: Vec<DirectoryApp> = items.into_iter().filter_map(|i| parse_app(&i["application"])).collect();
            (!apps.is_empty()).then(|| Collection { title: s_of(&c["title"]), apps })
        })
        .collect()
}

fn s_of(v: &Value) -> SharedString {
    v.as_str().unwrap_or_default().to_owned().into()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppSearchResults {
    pub apps: Vec<DirectoryApp>,
    pub num_pages: u32,
    pub total: u64,
    pub counts: Vec<(u32, u64)>,
}

pub fn parse_app_search(v: &Value) -> AppSearchResults {
    let apps = v["results"].as_array().map(|a| a.iter().filter(|r| r["type"].as_u64().unwrap_or(1) == 1).filter_map(|r| parse_app(&r["data"])).collect()).unwrap_or_default();
    let counts = v["counts_by_category"].as_object().map(|o| o.iter().filter_map(|(k, n)| Some((k.parse().ok()?, n.as_u64()?))).collect()).unwrap_or_default();
    let num_pages = v["num_pages"].as_u64().unwrap_or(0).min(u64::from(APP_MAX_PAGES)) as u32;
    AppSearchResults { apps, num_pages, total: v["result_count"].as_u64().unwrap_or(0), counts }
}

pub fn search_filter_rows(featured: SharedString, categories: &[(u32, SharedString)], total: u64, counts: &[(u32, u64)]) -> Vec<(u32, SharedString, u64)> {
    let count = |id: u32| counts.iter().find(|c| c.0 == id).map_or(0, |c| c.1);
    std::iter::once((0, featured, total)).chain(categories.iter().filter(|c| c.0 != 0 && count(c.0) != 0).map(|(id, name)| (*id, name.clone(), count(*id)))).collect()
}

pub const APP_SEARCH_WIDE: f32 = 1336.;
pub const APP_FILTER_W: f32 = 170.;
const APP_SEARCH_CARD_MIN_W: f32 = 254.;

pub const APP_PAD_X: f32 = 32.;
pub const APP_CARD_INFO_H: f32 = 136.;
pub const APP_CATEGORY_CARD_INFO_H: f32 = 134.;

pub fn app_search_right(wide: bool) -> f32 {
    if wide { APP_FILTER_W + APP_PAD_X } else { APP_PAD_X + SCROLLBAR_W }
}

pub fn app_search_columns(width: f32, wide: bool) -> usize {
    fit_columns(width - APP_PAD_X - app_search_right(wide), APP_SEARCH_CARD_MIN_W)
}

pub fn app_category_columns(width: f32) -> usize {
    fit_columns(width - SCROLLBAR_W - 2. * APP_PAD_X, APP_SEARCH_CARD_MIN_W)
}

pub fn app_banner_h(inner: f32, columns: usize) -> f32 {
    let card = (inner - GRID_GAP * (columns as f32 - 1.)) / columns as f32;
    ((card.floor() - 2.).max(0.) * 9. / 16.).floor()
}

pub fn app_columns(window_w: f32) -> usize {
    if window_w >= 1200. {
        4
    } else if window_w >= 800. {
        2
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_hub_card_uses_the_discovery_splash_or_the_hub_art() {
        let g = hub_card(5, "H".into(), "d".into(), None, Some("sp".into()), &["HUB".into(), "VERIFIED".into()]);
        assert_eq!(g.banner.as_deref(), Some("https://cdn.discordapp.com/discovery-splashes/5/sp.jpg?size=600"));
        assert!(g.verified && !g.partnered);
        assert_eq!(hub_card(5, "H".into(), String::new(), None, None, &[]).banner.as_deref(), Some(HUB_SPLASH));
    }

    #[test]
    fn app_categories_follow_the_client() {
        let v = serde_json::json!([{"id": 6, "name": "Games"}, {"name": "broken"}]);
        assert_eq!(parse_app_categories(&v), [(6, SharedString::from("Games"))]);
        assert_eq!(app_search_path("", 6, 1, "fr"), "/application-directory-static/search?query=&page=1&page_size=48&category_id=6&locale=fr&source=0");
        assert!(app_category_desc(10).is_some() && app_category_desc(5).is_none());
    }

    #[test]
    fn hubs_and_popout_follow_the_client() {
        assert!(is_hub(&["COMMUNITY".into(), "HUB".into()]));
        assert!(!is_hub(&["LINKED_TO_HUB".into()]));
        assert_eq!(popout_origin(gpui::point(gpui::px(600.), gpui::px(120.)), gpui::px(300.), gpui::px(8.)), gpui::point(gpui::px(292.), gpui::px(120.)));
        assert_eq!(category_text(Category::Hubs).title, "discovery.hub.title");
    }

    #[test]
    fn parses_discoverable_guilds() {
        let v = json!({"total": 2, "guilds": [
            {"id": "11", "name": "A", "description": "d", "icon": "ab", "discovery_splash": "sp", "splash": "x", "features": ["VERIFIED"], "approximate_presence_count": 941116, "approximate_member_count": 4625125},
            {"id": "12", "name": "B", "description": null, "icon": null, "splash": "s2", "features": ["PARTNERED"]}
        ]});
        let g = parse_guilds(&v);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].icon.as_deref(), Some("https://cdn.discordapp.com/icons/11/ab.webp?size=128"));
        assert_eq!(g[0].banner.as_deref(), Some("https://cdn.discordapp.com/discovery-splashes/11/sp.jpg?size=600"));
        assert!(g[0].verified && !g[0].partnered);
        assert_eq!(g[1].banner.as_deref(), Some("https://cdn.discordapp.com/discovery-splashes/12/s2.jpg?size=600"));
        assert!(g[1].partnered && g[1].icon.is_none());
        assert_eq!(group_digits(941116), "941\u{202f}116");
        assert_eq!(group_digits(18149845), "18\u{202f}149\u{202f}845");
        assert_eq!(group_digits(12), "12");
    }

    #[test]
    fn parses_app_directory_collections() {
        let v = json!([
            {"title": "Puzzle Games", "position": 2, "application_directory_collection_items": [
                {"type": 1, "position": 1, "application": {"id": "7", "name": "Wordle", "icon": "ic", "description": "d", "flags": 11665410, "categories": [{"id": 6, "name": "Jeux"}], "cover_image": "cv", "bot": {"id": "7", "banner": null}}}
            ]},
            {"title": "Promoted Games", "position": 1, "application_directory_collection_items": [
                {"type": 1, "position": 2, "application": {"id": "9", "name": "Werwulf", "flags": 537002498, "categories": [], "bot": {"id": "9", "banner": "bn"}}},
                {"type": 2, "position": 1, "application": {"id": "8", "name": "skip"}},
                {"type": 1, "position": 1, "application": {"id": "5", "name": "EXOPLANET", "flags": 537002498, "categories": [{"name": "Jeux"}]}}
            ]},
            {"title": "Empty", "position": 3, "application_directory_collection_items": []}
        ]);
        let c = parse_collections(&v);
        assert_eq!(c.iter().map(|x| x.title.as_ref()).collect::<Vec<_>>(), ["Promoted Games", "Puzzle Games"]);
        assert_eq!(c[0].apps.iter().map(|a| a.name.as_ref()).collect::<Vec<_>>(), ["EXOPLANET", "Werwulf"]);
        assert!(c[0].apps[1].promoted && c[0].apps[1].category.is_none());
        assert_eq!(c[0].apps[1].banner.as_deref(), Some("https://cdn.discordapp.com/banners/9/bn.png?size=600"));
        let w = &c[1].apps[0];
        assert!(!w.promoted);
        assert_eq!(w.category.as_deref(), Some("Jeux"));
        assert_eq!(w.banner.as_deref(), Some("https://cdn.discordapp.com/app-icons/7/cv.png?size=600"));
        assert_eq!(w.icon.as_deref(), Some("https://cdn.discordapp.com/app-icons/7/ic.png?size=64"));
        assert_eq!((app_columns(1536.), app_columns(1000.), app_columns(700.)), (4, 2, 1));
    }

    #[test]
    fn requests_match_the_client() {
        assert_eq!(featured_path(None, 0), "/discoverable-guilds?offset=0&limit=30");
        assert_eq!(featured_path(Some(1), 0), "/discoverable-guilds?categories=1");
        assert_eq!(search_path("minecraft", 0, None, None, true), "/discoverable-guilds/search?query=minecraft&offset=0&limit=12&with_counts=true");
        assert_eq!(search_path("a b", 12, Some(1), Some("fr"), false), "/discoverable-guilds/search?query=a%20b&category_id=1&offset=12&limit=12&language_code=fr&with_counts=false");
        assert_eq!(search_path("x", 0, Some(-1), None, true), "/discoverable-guilds/search?query=x&offset=0&limit=12&with_counts=true");
        assert_eq!(default_search_language("fr"), "fr");
        assert_eq!(default_search_language("en-GB"), "da");
        assert!(!search_languages().iter().any(|l| l.code == "en-GB"));
        assert_eq!(lurk_path(42, "abc"), "/guilds/42/members/@me?lurker=true&session_id=abc");
        assert_eq!(lurk_path(42, ""), "/guilds/42/members/@me?lurker=true");
        assert!(directory_path_allowed("/discoverable-guilds/search?query=x"));
        assert!(directory_path_allowed("/application-directory-static/search?query=x&page=1&page_size=24&locale=fr"));
        assert!(directory_path_allowed("/application-directory-static/applications/123/similar?locale=fr"));
        assert!(directory_path_allowed("/quests/@me/claimed"));
        assert!(directory_path_allowed(&phoenix_backend::rest::discovery::boost_catalog_path(5)));
        assert!(directory_path_allowed(&phoenix_backend::rest::discovery::boost_unlocked_path(5)));
        assert!(!directory_path_allowed("/guilds/abc/powerups"));
        assert!(!directory_path_allowed("/guilds/5/skus/6"));
        assert!(!directory_path_allowed("/store/published-listings/skus/6"));
        assert!(directory_path_allowed("/applications/123/store-layout"));
        assert!(directory_path_allowed("/users/@me/guilds/integration-application-ids"));
        assert!(directory_path_allowed("/application-directory-static/categories?locale=fr"));
        assert!(directory_path_allowed(&app_search_path("", 6, 3, "fr")));
        assert!(directory_path_allowed("/oauth2/applications/123/assets"));
        assert!(!directory_path_allowed("/applications/abc/store-layout"));
        assert!(!directory_path_allowed("/applications/123/store-layout/x"));
        assert!(!directory_path_allowed("/users/7/guilds/integration-application-ids"));
        assert!(!directory_path_allowed("/users/@me/guilds"));
        assert!(directory_path_allowed("/users/@me/billing/subscriptions"));
        assert!(!directory_path_allowed("/users/@me/billing/subscriptions/5"));
        assert!(!directory_path_allowed("/users/@me/billing/payment-sources"));
        assert!(!directory_path_allowed("/application-directory-static/applications/abc"));
        assert!(!directory_path_allowed("/users/@me/settings-proto/1"));
        assert!(!directory_path_allowed("/guilds/1/members/@me"));
        assert!(directory_path_allowed("/users/7/sessions/abc123/activities/0/metadata"));
        assert!(!directory_path_allowed("/users/@me/sessions/abc/activities/0/metadata"));
        assert_eq!(app_search_path("word game", 0, 2, "fr"), "/application-directory-static/search?query=word%20game&page=2&page_size=48&locale=fr&source=0");
        let v = serde_json::json!({"results": [], "num_pages": 500, "result_count": 7, "counts_by_category": {"6": 4, "9": 0}});
        let r = parse_app_search(&v);
        assert_eq!((r.num_pages, r.total), (APP_MAX_PAGES, 7));
        let cats = [(6, SharedString::from("Games")), (9, "Social".into()), (10, "Utilities".into())];
        let rows = search_filter_rows("All".into(), &cats, r.total, &r.counts);
        assert_eq!(rows.iter().map(|r| (r.0, r.2)).collect::<Vec<_>>(), [(0, 7), (6, 4)]);
        assert_eq!(CATEGORIES.len(), 7);
        assert_eq!(category_text(Category::Id(1)).section, Some("discovery.cat_popular.gaming"));
        assert!(category_text(Category::Hubs).section.is_none());
    }

    #[test]
    fn category_names_accept_plain_and_localized_forms() {
        let a = parse_category_names(&json!([{"id": 1, "name": "Gaming"}, {"id": "14", "name": {"default": "General Chatting", "localizations": {"fr": "Discussion générale"}}}]), "fr");
        assert_eq!(a.get(&1).map(|x| x.as_ref()), Some("Gaming"));
        assert_eq!(a.get(&14).map(|x| x.as_ref()), Some("Discussion générale"));
    }

    #[test]
    fn parses_app_directory_search() {
        let v = json!({"results": [
            {"type": 1, "data": {"id": "7", "name": "Wordle", "icon": "ic", "description": "d", "flags": 11665410, "categories": [{"id": 6, "name": "Games"}], "bot": {"id": "7", "banner": null}}},
            {"type": 2, "data": {"id": "8", "name": "skip"}},
            {"type": 1, "data": {"id": "9", "name": "Werwulf", "flags": 537002498, "categories": [], "bot": {"id": "9", "banner": "bn"}}}
        ], "num_pages": 3, "counts_by_category": [{"id": 6, "count": 2}]});
        let r = parse_app_search(&v);
        assert_eq!(r.apps.iter().map(|a| a.name.as_ref()).collect::<Vec<_>>(), ["Wordle", "Werwulf"]);
        assert_eq!(r.num_pages, 3);
        assert_eq!(r.apps[1].banner.as_deref(), Some("https://cdn.discordapp.com/banners/9/bn.png?size=600"));
        let empty = parse_app_search(&Value::Null);
        assert!(empty.apps.is_empty() && empty.num_pages == 0);
    }

    #[test]
    fn parses_search_counts() {
        let v = json!({"guilds": [{"id": "1", "name": "MINECRAFT"}], "total_count": 7796, "categories": [{"id": "-1", "count": 7796}, {"id": "1", "count": 7480}]});
        let r = parse_search(&v);
        assert_eq!((r.guilds.len(), r.total), (1, 7796));
        assert_eq!(r.counts, vec![(-1, 7796), (1, 7480)]);
    }

    #[test]
    fn hero_gradient_follows_the_css_stops() {
        let a = hero_pixel(0., 0.);
        assert!(a[2] > a[0] && a[2] > 120 && a[2] < 140);
        let far = hero_pixel(1., 1.);
        assert!(far.iter().all(|c| *c < 30));
        let mid = hero_pixel(0.45, 0.);
        assert!(mid[2] > mid[1] && mid[0] < 40);
    }

    #[test]
    fn light_hero_gradient_follows_the_light_theme_css() {
        let white = [255., 255., 255.];
        let a = hero_pixel_light(0., 0., white);
        assert!(a[2] == 255 && a[0] > 235);
        let far = hero_pixel_light(1., 1., white);
        assert!(far.iter().all(|c| *c > 245));
        let ring = hero_pixel_light(0.33, 0., white);
        assert!(ring[0] < 230 && ring[2] == 255);
    }

    #[test]
    fn three_columns_in_the_measured_width() {
        assert_eq!(columns(1111.), 3);
        assert_eq!(columns(760.), 2);
        assert_eq!(columns(300.), 1);
        assert_eq!((columns(905.), columns(1225.)), (2, 4));
    }

    #[test]
    fn search_and_app_grids_follow_the_client() {
        assert_eq!((search_columns(905.), search_columns(1225.), search_columns(280.)), (4, 3, 1));
        assert_eq!((app_category_columns(905.), app_search_columns(905., false), app_search_columns(1225., true)), (3, 3, 3));
        assert_eq!(app_banner_h(833., 4) + APP_CARD_INFO_H, 245.);
        assert_eq!(app_banner_h(833., 3) + APP_CATEGORY_CARD_INFO_H, 283.);
    }

    #[test]
    fn static_card_acronym_shrinks_like_the_client() {
        assert_eq!(acronym_size(""), 16.);
        assert_eq!(acronym_size("AS"), 14.);
        assert_eq!(acronym_size("ABCDE"), 10.);
        assert_eq!(acronym_size("ABCDEFGHIJ"), 8.);
    }

    #[test]
    fn search_bar_follows_the_tabs_available_width() {
        use SearchBar::*;
        assert_eq!(next_search_bar(Default, 19.4, true), Collapsed);
        assert_eq!(next_search_bar(Default, 19.4, false), Floating);
        assert_eq!(next_search_bar(Default, 20., true), Default);
        assert_eq!(next_search_bar(Collapsed, 236., true), Collapsed);
        assert_eq!(next_search_bar(Collapsed, 237., true), Default);
        assert_eq!(next_search_bar(Floating, 284., false), Floating);
        assert_eq!(next_search_bar(Floating, 285., false), Default);
        let w = [51., 53., 59., 104., 156., 70., 107.];
        assert_eq!(settle_search_bar(Default, 1600., &w, true), Default);
        assert_eq!(settle_search_bar(Default, 628., &w, true), Collapsed);
        assert_eq!(settle_search_bar(Collapsed, 1000., &w, true), Collapsed);
        assert_eq!(settle_search_bar(Collapsed, 1300., &w, true), Default);
    }

    #[test]
    fn overflowing_tabs_move_into_more() {
        let w = [51., 53., 59., 104., 156., 70., 107.];
        let all = measured_sum(&w);
        assert_eq!(last_visible(&w, all + 1., 47.), 6);
        assert_eq!(last_visible(&w, all, 47.), 5);
        assert_eq!(last_visible(&w, 400., 47.), 3);
        assert_eq!(last_visible(&w, 10., 47.), 0);
    }
}
