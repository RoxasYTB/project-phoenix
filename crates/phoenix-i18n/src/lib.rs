pub mod intl;
pub mod languages;
pub mod messages;
pub mod remote;
pub mod stamps;

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::SharedString;

const LOCAL_EN: &str = include_str!("../../phoenix-app/locales/en.yml");
const LOCAL_FR: &str = include_str!("../../phoenix-app/locales/fr.yml");
const LOCAL_AR: &str = include_str!("../../phoenix-app/locales/ar.yml");
const LOCAL_PHOENIX: &str = include_str!("../../phoenix-app/locales/phoenix.yml");
const LOCAL_LOCALE_FILE: &str = "locale_local";

static CURRENT: OnceLock<AtomicUsize> = OnceLock::new();

type Table = HashMap<&'static str, &'static str>;

fn local_tables() -> &'static (Table, Table) {
    static T: OnceLock<(Table, Table)> = OnceLock::new();
    T.get_or_init(|| (parse_yml(LOCAL_EN), parse_yml(LOCAL_FR)))
}

fn arabic_table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| parse_yml(LOCAL_AR))
}

fn phoenix_table() -> &'static HashMap<(&'static str, &'static str), &'static str> {
    static T: OnceLock<HashMap<(&'static str, &'static str), &'static str>> = OnceLock::new();
    T.get_or_init(|| parse_yml(LOCAL_PHOENIX).into_iter().filter_map(|(k, v)| k.split_once('/').map(|(code, key)| ((code, key), v))).collect())
}

fn parse_yml(src: &'static str) -> Table {
    let mut m = HashMap::new();
    for line in src.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = v.trim();
        let v = match v.rfind("\" # ") {
            Some(i) if v.starts_with('"') => &v[..=i],
            _ => v,
        };
        let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v);
        m.insert(k.trim(), v);
    }
    m
}

pub fn set_locale(code: &str) {
    let forced = env_locale().or_else(local_locale);
    let target = forced.as_deref().unwrap_or(code);
    let idx = languages::index_of(target);
    current().store(idx, Ordering::Relaxed);
    let norm = languages::LANGUAGES[idx].code;
    if forced.is_some() {
        let _ = remote::load_blocking(norm);
    } else {
        remote::ensure_loaded(norm);
    }
}

static TESTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn use_test_defaults() {
    TESTING.store(true, Ordering::Relaxed);
}

fn testing() -> bool {
    cfg!(test) || TESTING.load(Ordering::Relaxed)
}

fn env_locale() -> Option<String> {
    if testing() {
        return None;
    }
    std::env::var("PHOENIX_LOCALE").ok().filter(|s| !s.is_empty())
}

pub fn local_locale() -> Option<String> {
    if testing() {
        return None;
    }
    let path = phoenix_base::paths::config_file(LOCAL_LOCALE_FILE)?;
    let code = std::fs::read_to_string(path).ok()?;
    let code = code.trim();
    languages::supported_code(code).filter(|c| languages::is_local_only(c)).map(str::to_owned)
}

pub fn set_local_locale(code: Option<&str>) {
    let Some(path) = phoenix_base::paths::config_file(LOCAL_LOCALE_FILE) else { return };
    match code {
        Some(code) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, code);
            set_locale(code);
        }
        None => {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn current() -> &'static AtomicUsize {
    CURRENT.get_or_init(|| {
        let forced = env_locale().or_else(local_locale);
        let code = match forced.as_deref() {
            Some(code) => languages::normalize(code),
            None if testing() => "en-US",
            None => sys_locale::get_locales()
                .find_map(|code| languages::supported_code(&code))
                .unwrap_or("en-US"),
        };
        if forced.is_some() {
            let _ = remote::load_blocking(code);
        } else if code != "fr" {
            remote::ensure_loaded(code);
        }
        AtomicUsize::new(languages::index_of(code))
    })
}

pub fn locale() -> &'static str {
    languages::LANGUAGES[current().load(Ordering::Relaxed)].code
}

pub fn week_starts_sunday(code: &str) -> bool {
    matches!(code, "en-US" | "hi" | "ja" | "ko" | "pt-BR" | "th")
}

pub fn month_first(code: &str) -> bool {
    code == "en-US"
}

pub fn month_day(code: &str, month: &str, day: &str) -> String {
    if month_first(code) { format!("{month} {day}") } else { format!("{day} {month}") }
}

pub fn short_month_day(date: chrono::NaiveDate) -> String {
    short_month_day_in(locale(), date)
}

fn short_month_day_in(code: &str, date: chrono::NaiveDate) -> String {
    use chrono::Datelike as _;
    let month = intl::data(code).months.get(intl::months_for("ll")).and_then(|m| m.get(date.month0() as usize)).copied().unwrap_or("");
    month_day(code, month, &date.day().to_string())
}

pub fn is_rtl() -> bool {
    intl::data(locale()).rtl
}

pub fn number(n: i64) -> String {
    intl::number(locale(), n)
}

pub fn decimal(n: f64, frac: usize) -> String {
    intl::decimal(locale(), n, frac)
}

fn local_lookup(code: &str, key: &str) -> Option<&'static str> {
    let (en, fr) = local_tables();
    if let Some(s) = phoenix_table().get(&(code, key)) {
        return Some(s);
    }
    if code == "ar" {
        arabic_table().get(key).or_else(|| en.get(key)).copied()
    } else if code == "fr" {
        fr.get(key).or_else(|| en.get(key)).copied()
    } else {
        en.get(key).copied()
    }
}

fn fill(s: &str, args: &[(&str, &str)]) -> String {
    let mut out = s.replace("\\n", "\n").replace("\\\"", "\"");
    for (k, v) in args {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

pub fn t(key: &str, args: &[(&str, &str)]) -> SharedString {
    t_in(locale(), key, args)
}

pub fn t_in(code: &str, key: &str, args: &[(&str, &str)]) -> SharedString {
    if code != "en-US"
        && !languages::is_local_only(code)
        && let Some(mapping) = messages::mappings().get(key)
        && let Some(table) = remote::get(code)
        && let Some(ast) = table.get(mapping.hash)
    {
        return messages::render(code, ast, args, mapping).into();
    }
    match local_lookup(code, key) {
        Some(s) if args.is_empty() && !s.contains('\\') => SharedString::new_static(s),
        Some(s) => fill(s, args).into(),
        None => SharedString::from(key.to_owned()),
    }
}

#[macro_export]
macro_rules! t {
    ($key:expr) => { $crate::t($key, &[]) };
    ($key:expr, $($name:ident = $val:expr),+ $(,)?) => {
        $crate::t($key, &[$((stringify!($name), &$val.to_string())),+])
    };
}

pub fn calendar(dt: chrono::DateTime<chrono::Local>, now: chrono::DateTime<chrono::Local>) -> SharedString {
    let time = clock(dt);
    let days = (now.date_naive() - dt.date_naive()).num_days();
    match days {
        0 => time.into(),
        1 => t!("time.yesterday_at", time = time),
        _ => intl::format(locale(), "L LT", &intl::Parts::of(&dt), phoenix_base::prefs::hour24()).into(),
    }
}

pub fn clock<Tz: chrono::TimeZone>(dt: chrono::DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    intl::format(locale(), "LT", &intl::Parts::of(&dt), phoenix_base::prefs::hour24())
}

pub fn short_date<Tz: chrono::TimeZone>(dt: chrono::DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    intl::format(locale(), "L", &intl::Parts::of(&dt), None)
}

pub fn long_date(date: chrono::NaiveDate) -> String {
    let dt = date.and_hms_opt(0, 0, 0).unwrap_or_default();
    intl::format(locale(), "LL", &intl::Parts::of(&dt), None)
}

pub fn medium_date(date: chrono::NaiveDate) -> String {
    let dt = date.and_hms_opt(0, 0, 0).unwrap_or_default();
    intl::format(locale(), "ll", &intl::Parts::of(&dt), None)
}

pub fn full_datetime(dt: chrono::DateTime<chrono::Local>) -> String {
    intl::format(locale(), "LLLL", &intl::Parts::of(&dt), phoenix_base::prefs::hour24())
}

pub fn relative_long(delta: i64) -> String {
    let a = delta.unsigned_abs();
    let (n, unit) = match a {
        0..60 => (a, "second"),
        60..3600 => (a / 60, "minute"),
        3600..86400 => (a / 3600, "hour"),
        86400..2_592_000 => (a / 86400, "day"),
        2_592_000..31_536_000 => (a / 2_592_000, "month"),
        _ => (a / 31_536_000, "year"),
    };
    let what = if n == 1 && unit != "second" {
        t(&format!("unit.{unit}_a"), &[]).to_string()
    } else {
        let u = t(&format!("unit.{unit}_{}", if n == 1 { "one" } else { "many" }), &[]);
        format!("{} {u}", number(n as i64))
    };
    t(if delta >= 0 { "time.in" } else { "time.ago" }, &[("what", &what)]).to_string()
}

pub fn ago_short(secs: i64) -> SharedString {
    let s = secs.max(0);
    match s {
        0..60 => t!("time.now"),
        60..3600 => t!("time.minutes_ago_short", n = s / 60),
        3600..86_400 => t!("time.hours_ago_short", n = s / 3600),
        86_400..2_592_000 => t!("time.days_ago_short", n = s / 86_400),
        _ => t!("time.months_ago_short", n = s / 2_592_000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_start_like_the_client_date_locales() {
        for code in ["en-US", "hi", "ja", "ko", "pt-BR", "th"] {
            assert!(super::week_starts_sunday(code), "{code}");
        }
        for code in ["en-GB", "fr", "de", "es-ES", "zh-CN", "zh-TW", "ru", "en"] {
            assert!(!super::week_starts_sunday(code), "{code}");
        }
    }

    #[test]
    fn only_american_english_puts_the_month_first() {
        assert_eq!(super::month_day("en-US", "Nov", "05"), "Nov 05");
        assert_eq!(super::month_day("en-GB", "Nov", "05"), "05 Nov");
        assert_eq!(super::month_day("fr", "nov.", "5"), "5 nov.");
        assert_eq!(super::short_month_day_in("fr", chrono::NaiveDate::from_ymd_opt(2030, 1, 12).unwrap()), "12 janv.");
    }

    #[test]
    fn every_english_key_exists_in_french() {
        let (en, fr) = local_tables();
        let missing: Vec<_> = en.keys().filter(|k| !fr.contains_key(*k)).collect();
        assert!(missing.is_empty(), "fr.yml is missing keys: {missing:?}");
        let extra: Vec<_> = fr.keys().filter(|k| !en.contains_key(*k)).collect();
        assert!(extra.is_empty(), "fr.yml has keys not in en.yml: {extra:?}");
    }

    #[test]
    fn every_discord_mapped_key_has_an_english_fallback() {
        let (en, _) = local_tables();
        let mut missing: Vec<_> = messages::mappings()
            .keys()
            .filter(|k| !en.contains_key(*k) && !phoenix_table().contains_key(&("en-US", **k)))
            .collect();
        missing.sort();
        assert!(missing.is_empty(), "en.yml is missing keys mapped in discord.yml: {missing:?}");
    }

    #[test]
    fn placeholders_match_between_locales() {
        let holes = |s: &str| {
            let mut v: Vec<String> = s
                .split('{')
                .skip(1)
                .filter_map(|p| p.split_once('}').map(|x| x.0.to_owned()))
                .collect();
            v.sort();
            v
        };
        let (en, fr) = local_tables();
        for (k, ev) in en {
            if let Some(fv) = fr.get(k) {
                assert_eq!(holes(ev), holes(fv), "placeholder mismatch for {k} in fr");
            }
        }
    }

    #[test]
    fn paragraphs_and_line_breaks_in_local_tables() {
        let fr = t_in("fr", "gs.access.hd_retention_desc", &[]);
        let (first, second) = fr.split_once('\n').expect("two paragraphs");
        assert!(first.ends_with("semaine."));
        assert!(second.starts_with("Observe ton serveur"));
        let en = t_in("en-US", "gs.access.hd_retention_desc", &[]);
        assert_eq!(en.lines().count(), 2);
        assert!(!t_in("fr", "gs.eng.afk_desc", &[]).contains('\n'));
        assert_eq!(t_in("en-US", "cs.change_avatar", &[]).as_ref(), "Change\nAvatar");
        let glued = regex::Regex::new(r"[a-z][.?!][A-Z]").expect("regex");
        let (en, fr) = local_tables();
        for (k, v) in en.iter().chain(fr.iter()) {
            assert!(!glued.is_match(v) || v.contains("://") || v.contains('`'), "glued sentences in {k}: {v}");
        }
    }

    #[test]
    fn phoenix_only_strings_exist_in_every_language() {
        let (en, _) = local_tables();
        for key in ["sp.dv.mcp", "sp.dv.mcp_d"] {
            let base = en.get(key).copied().unwrap_or_else(|| panic!("en.yml is missing {key}"));
            for lang in languages::LANGUAGES {
                let s = local_lookup(lang.code, key).unwrap_or_else(|| panic!("{key} missing for {}", lang.code));
                if !lang.code.starts_with("en") {
                    assert_ne!(s, base, "{key} falls back to English in {}", lang.code);
                }
                if key.ends_with("_d") {
                    let open = s.matches('[').count();
                    assert!(open == 1 && s.matches(']').count() == 1 && s.find('[') < s.find(']'), "{key} has no documentation link in {}", lang.code);
                }
            }
        }
        for (code, key) in phoenix_table().keys() {
            assert!(languages::supported_code(code).is_some(), "phoenix.yml has an unknown language: {code}");
            assert!(en.contains_key(key), "phoenix.yml has a key not in en.yml: {key}");
        }
    }

    #[test]
    fn lookup_and_fallback() {
        assert_eq!(t_in("fr", "status.online", &[]).as_ref(), "En ligne");
        assert_eq!(t_in("fr", "chat.typing_one", &[("a", "Bob")]).as_ref(), "Bob est en train d'écrire…");
        assert_eq!(t_in("en-US", "no.such.key", &[]).as_ref(), "no.such.key");
        assert_eq!(t_in("de", "status.online", &[]).as_ref(), "Online");
    }

    fn holes(s: &str) -> Vec<String> {
        let mut v: Vec<String> = s.split('{').skip(1).filter_map(|p| p.split_once('}').map(|x| x.0.to_owned())).collect();
        v.sort();
        v
    }

    #[test]
    fn arabic_keys_exist_and_keep_placeholders() {
        let (en, _) = local_tables();
        let ar = arabic_table();
        assert!(ar.len() >= 500, "first Arabic batch has {} keys", ar.len());
        for (k, av) in ar {
            let ev = en.get(k).unwrap_or_else(|| panic!("ar.yml has a key not in en.yml: {k}"));
            assert_eq!(holes(ev), holes(av), "placeholder mismatch for {k} in ar");
            assert!(!av.contains("# review"), "review marker kept in the value of {k}");
        }
    }

    #[test]
    fn arabic_has_no_duplicate_keys() {
        let mut seen = std::collections::HashSet::new();
        for line in LOCAL_AR.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let key = line.split_once(':').map(|(k, _)| k.trim()).unwrap_or(line);
            assert!(seen.insert(key), "duplicate key in ar.yml: {key}");
        }
    }

    #[test]
    fn arabic_lookup_falls_back_to_english() {
        assert_eq!(t_in("ar", "status.online", &[]).as_ref(), "متصل");
        assert_eq!(t_in("ar", "chat.typing_one", &[("a", "Bob")]).as_ref(), "Bob يكتب...");
        assert_eq!(t_in("ar", "settings.theme.ash", &[]).as_ref(), "رمادي");
        let en_only = local_tables().0.keys().find(|k| !arabic_table().contains_key(*k)).expect("untranslated key");
        assert_eq!(t_in("ar", en_only, &[]), t_in("en-US", en_only, &[]));
        assert!(intl::data("ar").rtl);
        assert_eq!(intl::plural("ar", 0.0), "zero");
        assert_eq!(intl::plural("ar", 2.0), "two");
        assert_eq!(intl::plural("ar", 5.0), "few");
        assert_eq!(intl::plural("ar", 11.0), "many");
        assert_eq!(intl::plural("ar", 102.0), "other");
        assert_eq!(intl::number("ar", 1234), "1,234");
    }
}
