use gpui::SharedString;

pub const ORB_MULTIPLIER_ART: &str = "https://cdn.discordapp.com/assets/content/6a45cf480a4894d29a155fbc23df4dca701a69e7f09227ef964a61bdb6e5833a.png";

pub const UPLOADS_ART: &str = "https://cdn.discordapp.com/assets/content/804d87fc1c1330e6413159eaacc359de89bdfbec7b4602532b1bd074868783c8.svg";

pub const NAME_STYLES_ART: &str = "https://cdn.discordapp.com/assets/content/cd580e29aa6ad4aa731dba64c23331d6bc556ad2e236ec1b5781206f6e71cb50.svg";

pub const THEMES_ART: &str = "https://cdn.discordapp.com/assets/content/c0c412ad58e2520901e2cb967308eb432d0b349b3b5f54b14f141e12b80f7d42.svg";

pub const LASTING_REWARDS_ART: &str = "https://cdn.discordapp.com/assets/content/ef081d5f86c6c1d63f7f026517c0226c59bba2618b3d65a7ce91dc10019b35ad.svg";

pub const APP_ICONS_ART: &str = "https://cdn.discordapp.com/assets/content/7bb191dd09571f8910a367c7cf35b500ea7b64dde29309c7c74831cc16b1dc1d.png";

pub const CARD_W: f32 = 330.;

pub const CARD_H: f32 = 380.;

pub const MAX_CARDS: usize = 6;

pub const SCROLL_GUTTER: f32 = 16.;

pub const HERO_GRADIENT_H: f32 = 984.;

pub const PAGE_GRADIENT: &str = "https://discord.com/assets/3ebfa123a3805f56.svg";

pub const TENURE: [(u32, &str, &str); 8] = [
    (1, "nitro.tier_bronze", "https://cdn.discordapp.com/assets/content/d8df65e0c94fd9d1f5028b4b252710fede2f4059d419d32b6f70f253f0c27999.png"),
    (3, "nitro.tier_silver", "https://cdn.discordapp.com/assets/content/d0e033cda164abbfc02c39e70afcccb410954ceb63544178608eff0323092ccd.png"),
    (6, "nitro.tier_gold", "https://cdn.discordapp.com/assets/content/a67846bf44a97eeaf00209a31f30146f2c3685abb207ec89f1aa97404efb7883.png"),
    (12, "nitro.tier_platinum", "https://cdn.discordapp.com/assets/content/10b3c17fdd7d4f454e9c2335a94e48f05a1ed9c23e5f48101e5b9895f8055bb7.png"),
    (24, "nitro.tier_diamond", "https://cdn.discordapp.com/assets/content/1468c2db0e265bed25bdcae7f6fe586a66493cd7c8cf0ca9228dc8b899e22d1b.png"),
    (36, "nitro.tier_emerald", "https://cdn.discordapp.com/assets/content/5d4f18789f059f49d6bb2519692c96e36479ddac46af90030e6bb0473199f0ed.png"),
    (60, "nitro.tier_ruby", "https://cdn.discordapp.com/assets/content/ecfc2da5e1ee0563dc487d35e1aad74f083dd2f18e5798028ffbc96f255d6840.png"),
    (72, "nitro.tier_opal", "https://cdn.discordapp.com/assets/content/7fbfa17e5011425252d9ff6c1f286f41560c8acc58cb543b3c895031ffda5289.png"),
];

pub fn months_since(since: chrono::DateTime<chrono::Utc>, now: chrono::DateTime<chrono::Utc>) -> u32 {
    let mut m = 0;
    while since.checked_add_months(chrono::Months::new(m + 1)).is_some_and(|d| d <= now) {
        m += 1;
    }
    m
}

pub fn tenure(since: i64, now: i64) -> Option<(usize, Option<(usize, i64)>)> {
    let (since, now) = (chrono::DateTime::from_timestamp(since, 0)?, chrono::DateTime::from_timestamp(now, 0)?);
    let months = months_since(since, now);
    let tier = TENURE.iter().rposition(|t| t.0 <= months)?;
    let next = TENURE.get(tier + 1).and_then(|n| {
        let at = since.checked_add_months(chrono::Months::new(n.0))?;
        Some((tier + 1, ((at - now).num_seconds() + 86_399) / 86_400))
    });
    Some((tier, next))
}

pub fn tenure_perk(since: i64, now: i64) -> Option<(Perk, SharedString)> {
    let (tier, next) = tenure(since, now)?;
    let (_, name, art) = TENURE[tier];
    let description = next.map_or_else(SharedString::default, |(n, days)| {
        let next_name = phoenix_i18n::t!(TENURE[n].1);
        if days <= 30 {
            phoenix_i18n::t!("nitro.tenure_next_days", n = days, next = next_name)
        } else {
            phoenix_i18n::t!("nitro.tenure_next_months", n = (days as f64 / 30.4375).ceil() as i64, next = next_name)
        }
    });
    let date = chrono::DateTime::from_timestamp(since, 0)?.with_timezone(&chrono::Local);
    let date = tenure_date(phoenix_i18n::locale(), date.date_naive());
    Some((Perk { id: TENURE_ID, title: phoenix_i18n::t!(name), description, art, art_max_w: Some(276.), cta: None }, phoenix_i18n::t!("nitro.tenure_since", date = date)))
}

fn tenure_date(code: &str, date: chrono::NaiveDate) -> String {
    date.format(if phoenix_i18n::month_first(code) { "%-m/%-d/%y" } else { "%d/%m/%y" }).to_string()
}

pub fn grid_columns(page_w: f32) -> (usize, Option<f32>) {
    if page_w <= 0. {
        return (3, None);
    }
    let cols = if page_w >= 960. { 3 } else if page_w >= 720. { 2 } else { 1 };
    (cols, Some((page_w - 64.).min(1200.)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cta {
    Quests,
    Profiles,
    Themes,
    AppIcons,
    VoiceVideo,
    Shop,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Perk {
    pub id: &'static str,
    pub title: SharedString,
    pub description: SharedString,
    pub art: &'static str,
    pub art_max_w: Option<f32>,
    pub cta: Option<Cta>,
}

pub fn perks(multiplier: Option<f64>) -> Vec<Perk> {
    let mut out = Vec::new();
    if let Some(m) = multiplier {
        let m = format!("{m:.1}");
        let m = if phoenix_i18n::locale().starts_with("fr") { m.replace('.', ",") } else { m };
        out.push(Perk {
            id: "quest-orb-multiplier",
            title: phoenix_i18n::t!("nitro.c_orbs"),
            description: phoenix_i18n::t!("nitro.c_orbs_d", n = m),
            art: ORB_MULTIPLIER_ART,
            art_max_w: Some(280.),
            cta: Some(Cta::Quests),
        });
    }
    out.push(Perk { id: "file-upload", title: phoenix_i18n::t!("nitro.p_upload"), description: phoenix_i18n::t!("nitro.p_upload_d"), art: UPLOADS_ART, art_max_w: None, cta: None });
    out.push(Perk { id: "display-name-styles", title: phoenix_i18n::t!("nitro.p_name_styles"), description: phoenix_i18n::t!("nitro.p_name_styles_d"), art: NAME_STYLES_ART, art_max_w: None, cta: Some(Cta::Profiles) });
    out.push(Perk { id: "client-themes", title: phoenix_i18n::t!("nitro.p_themes"), description: phoenix_i18n::t!("nitro.c_themes_d"), art: THEMES_ART, art_max_w: None, cta: Some(Cta::Themes) });
    out.push(Perk { id: "permadecos", title: phoenix_i18n::t!("nitro.c_lasting"), description: phoenix_i18n::t!("nitro.c_lasting_d"), art: LASTING_REWARDS_ART, art_max_w: None, cta: Some(Cta::Profiles) });
    out.push(Perk { id: "custom-app-icons", title: phoenix_i18n::t!("nitro.c_app_icons"), description: phoenix_i18n::t!("nitro.c_app_icons_d"), art: APP_ICONS_ART, art_max_w: None, cta: Some(Cta::AppIcons) });
    out.truncate(MAX_CARDS);
    out
}

pub const TENURE_ID: &str = "tenure-badge";

pub const WISHLISTED: gpui::Rgba = gpui::Rgba { r: 236. / 255., g: 16. / 255., b: 96. / 255., a: 1. };

pub const ART_W: f32 = 340.31;

pub const WUMPUS: &str = "https://cdn.discordapp.com/assets/content/a3e8e17987398023e2afd61ec5078a9bce18b2832f2f1775a1ba3c033ce13270.webm";

pub const TRINKETS: [(&str, f32, f32, f32, f32); 4] = [
    ("https://cdn.discordapp.com/assets/content/0b1a59149e615fc048010a3c7f109f8695c8b2004712e99417fcb0dec43fcb44.png", 90., -10., 43.05, 46.72),
    ("https://cdn.discordapp.com/assets/content/b39a5f2755e6da320fce10c8a4a10bdebef9926b671256b1681976198c5656d4.png", 291.59, 25., 23.96, 24.68),
    ("https://cdn.discordapp.com/assets/content/7c23a220a6f31150648930e2ebb435aa7cc89ad57895275bed6f1900869f4de0.png", 58.65, 113.57, 41.44, 38.21),
    ("https://cdn.discordapp.com/assets/content/ae5638c61a572593c6b03b92e80d3846e0cfe7a9e893f3faf05aecd670a4017d.png", 311.81, 158.83, 29.31, 41.22),
];

pub fn greeting(hour: u32) -> SharedString {
    match hour {
        5..12 => phoenix_i18n::t!("nitro.hello_morning"),
        12..17 => phoenix_i18n::t!("nitro.hello_afternoon"),
        _ => phoenix_i18n::t!("nitro.hello_evening"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tenure_date_follows_the_english_region() {
        let d = chrono::NaiveDate::from_ymd_opt(2026, 11, 5).unwrap();
        assert_eq!(tenure_date("en-US", d), "11/5/26");
        assert_eq!(tenure_date("en-GB", d), "05/11/26");
    }
}
