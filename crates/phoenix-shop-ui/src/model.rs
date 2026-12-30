use std::cell::RefCell;

use gpui::{FontWeight, SharedString};
use phoenix_api::rest::collectibles::LookSku;
use phoenix_backend::types::collectibles::Kind;
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq)]
pub struct ShopCard {
    pub sku: u64,
    pub name: SharedString,
    pub items: usize,
    pub preview: Option<SharedString>,
    pub bundle_art: Option<(SharedString, SharedString)>,
    pub base: Option<(i64, u32, String)>,
    pub nitro: Option<(i64, u32, String)>,
    pub sale: Option<(i64, u32, String)>,
    pub orbs: Option<u64>,
    pub product: Value,
    pub pdp_bg: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub asset: SharedString,
    pub category: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountdownStyle {
    Dark,
    Light,
    GradientV1,
    Transparent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CollectionSale {
    pub collection_name: SharedString,
    pub category: Option<u64>,
    pub percent_off: u32,
    pub ends_at: i64,
    pub style: CountdownStyle,
    pub show_cta: bool,
    pub align_left: bool,
    pub daily: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Hero { banner: Option<SharedString>, logo: Option<SharedString>, backdrop: Option<(u32, u32)>, skus: Vec<u64>, sale: Option<CollectionSale>, daily: Option<crate::daily::Daily> },
    Wide { title: SharedString, body: SharedString, banner: SharedString, logo: Option<SharedString> },
    Marketing(Vec<Tile>),
    Shelf { name: SharedString, skus: Vec<u64>, button: Option<SharedString>, category: Option<u64> },
    Picks(Vec<u64>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Home {
    pub blocks: Vec<Block>,
    pub cards: std::collections::HashMap<u64, ShopCard>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Fiat { price: (i64, u32, String), former: Option<(i64, u32, String)>, nitro: bool },
    Orbs(u64),
}

thread_local! {
    pub static SALES: RefCell<std::collections::HashMap<u64, (i64, u32, String)>> = RefCell::new(std::collections::HashMap::new());
}

pub const WISH_PULSE_MS: u64 = 1250;
pub const WISH_CLICK_MS: u64 = 400;
pub const WISH_PINK: u32 = 0xec1060;

pub fn keyframes(keys: &[(f32, f32)], ease: impl Fn(f32) -> f32, t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    for w in keys.windows(2) {
        let ((t0, v0), (t1, v1)) = (w[0], w[1]);
        if t <= t1 {
            let u = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1. };
            return v0 + (v1 - v0) * ease(u);
        }
    }
    keys.last().map_or(1., |k| k.1)
}

pub fn wish_pulse_scale(t: f32) -> f32 {
    keyframes(&[(0., 1.), (0.2, 1.1), (0.6, 0.9), (0.8, 1.), (1., 1.)], phoenix_ui_kit::hover::cubic_bezier(0.23, 0., 0.58, 1.), t)
}

pub fn wish_click_scale(t: f32) -> f32 {
    keyframes(&[(0., 0.), (0.625, 1.35), (1., 1.)], phoenix_ui_kit::hover::cubic_bezier(0.67, 0., 0.26, 1.), t)
}

pub fn wish_click_pink(t: f32) -> f32 {
    keyframes(&[(0., 0.), (0.2, 0.), (0.7, 1.), (1., 1.)], phoenix_ui_kit::hover::cubic_bezier(0.67, 0., 0.26, 1.), t)
}

pub const TIER_DEFAULT: &str = "0";
pub const PRICING_CHUNK: usize = 50;
pub const TIER_SALE: &str = "2";
pub const TIER_PREMIUM_2: &str = "4";
pub const ORB_CURRENCY: &str = "discord_orb";

pub fn tier_prices<'a>(p: &'a Value, tier: &str) -> impl Iterator<Item = &'a Value> {
    p.get("prices").and_then(|x| x.get(tier)).and_then(|x| x.get("country_prices")).and_then(|x| x.get("prices")).and_then(Value::as_array).into_iter().flatten()
}

pub fn price(p: &Value, tier: &str) -> Option<(i64, u32, String)> {
    let x = tier_prices(p, tier).find(|x| x.get("currency").and_then(Value::as_str) != Some(ORB_CURRENCY))?;
    Some((x.get("amount")?.as_i64()?, x.get("exponent").and_then(Value::as_u64).unwrap_or(2) as u32, x.get("currency")?.as_str()?.to_owned()))
}

pub fn orb_price(p: &Value) -> Option<u64> {
    tier_prices(p, TIER_DEFAULT).find(|x| x.get("currency").and_then(Value::as_str) == Some(ORB_CURRENCY))?.get("amount")?.as_u64()
}

pub fn card_of(p: &Value) -> Option<ShopCard> {
    let sku = p.get("sku_id").and_then(Value::as_str).and_then(|s| s.parse().ok())?;
    let bundle = p.get("type").and_then(Value::as_u64) == Some(1000);
    let art = p.get("preview_assets").and_then(|a| Some((SharedString::from(a.get("bg_static")?.as_str()?.to_owned()), SharedString::from(a.get("fg_static")?.as_str()?.to_owned()))));
    Some(ShopCard {
        sku,
        name: p.get("name").and_then(Value::as_str).unwrap_or_default().to_owned().into(),
        items: if bundle { p.get("items").and_then(Value::as_array).map_or(0, Vec::len) } else { 0 },
        preview: phoenix_backend::types::collectibles::product_preview(p),
        bundle_art: art.filter(|_| bundle),
        base: price(p, TIER_DEFAULT),
        nitro: price(p, TIER_PREMIUM_2),
        sale: price(p, TIER_SALE),
        orbs: orb_price(p),
        product: p.clone(),
        pdp_bg: None,
    })
}

pub fn parse(v: &Value) -> Vec<ShopCard> {
    let mut seen = std::collections::HashSet::new();
    phoenix_api::rest::collectibles::products(v).filter_map(card_of).filter(|k| seen.insert(k.sku)).collect()
}

pub fn skus(v: &Value, key: &str) -> Vec<u64> {
    v.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(|s| s.as_str()?.parse().ok()).collect()
}

pub fn url(v: &Value, key: &str) -> Option<SharedString> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()).map(|s| SharedString::from(s.to_owned()))
}

pub fn backdrop(style: &str) -> Option<(u32, u32)> {
    let hex: Vec<u32> = style.split('#').skip(1).filter_map(|h| u32::from_str_radix(h.get(..6)?, 16).ok()).collect();
    match hex.as_slice() {
        [a, .., b] => Some((*a, *b)),
        _ => None,
    }
}

pub fn categories(v: &Value) -> impl Iterator<Item = &Value> {
    v.get("categories").and_then(Value::as_array).into_iter().flatten()
}

pub fn rfc3339(v: Option<&Value>) -> Option<i64> {
    v?.as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|dt| dt.timestamp())
}

pub fn promotion_sale(promos: &Value, b: &Value, now: i64) -> Option<CollectionSale> {
    let category = b.get("category_sku_id")?.as_str()?;
    promos.get("promotions").and_then(Value::as_array).into_iter().flatten().find_map(|p| {
        let meta = p.get("tenant_metadata")?.get("collectibles")?;
        if meta.get("type")?.as_str()? != "COLLECTION_SALE" || meta.get("collection_id")?.as_str()? != category {
            return None;
        }
        let discount = p.get("reward_config")?.get("discount")?;
        if discount.get("type")?.as_u64()? != DISCOUNT_PERCENT || discount.get("fiat_enabled")?.as_bool() != Some(true) {
            return None;
        }
        let percent_off = u32::try_from(discount.get("amount")?.as_u64()?).ok().filter(|&n| n > 0)?;
        let ends_at = rfc3339(p.get("ends_at"))?;
        if rfc3339(p.get("starts_at")).is_some_and(|s| s > now) || ends_at <= now {
            return None;
        }
        let style = match meta.get("countdown_style").and_then(Value::as_str) {
            Some("LIGHT") => CountdownStyle::Light,
            Some("GRADIENT_V1") => CountdownStyle::GradientV1,
            Some("TRANSPARENT") => CountdownStyle::Transparent,
            _ => CountdownStyle::Dark,
        };
        Some(CollectionSale {
            collection_name: b.get("name").and_then(Value::as_str).unwrap_or_default().to_owned().into(),
            category: category.parse().ok(),
            percent_off,
            ends_at,
            style,
            show_cta: meta.get("show_countdown_cta").and_then(Value::as_bool).unwrap_or(true),
            align_left: meta.get("countdown_position").and_then(Value::as_str) == Some("LEFT"),
            daily: false,
        })
    })
}

pub const DISCOUNT_PERCENT: u64 = 2;

pub fn promotion_tab(promos: &Value) -> Option<(SharedString, u64)> {
    promos.get("promotions").and_then(Value::as_array).into_iter().flatten().find_map(|p| {
        let meta = p.get("tenant_metadata")?.get("collectibles")?;
        let nav = meta.get("shared").and_then(|s| s.get("navigation")).or_else(|| meta.get("navigation"))?;
        let title = nav.get("tab")?.get("title")?.as_str().filter(|t| !t.is_empty())?;
        let id = meta.get("collection_id")?.as_str()?.parse().ok()?;
        Some((SharedString::from(title.to_owned()), id))
    })
}

pub const CARD_AVATAR: &str = "https://discord.com/assets/d11a9f2f62494f22.png";

pub fn is_decoration(product: &Value) -> bool {
    product.get("items").and_then(Value::as_array).is_some_and(|i| i.len() == 1 && i[0].get("type").and_then(Value::as_u64) == Some(0))
}

pub fn countdown_parts(remaining_secs: u64) -> Vec<(u8, u8)> {
    let d = (remaining_secs / 86_400).min(99);
    let h = (remaining_secs % 86_400) / 3_600;
    let m = (remaining_secs % 3_600) / 60;
    let s = remaining_secs % 60;
    let pair = |n: u64| ((n / 10) as u8, (n % 10) as u8);
    let all = [pair(d), pair(h), pair(m), pair(s)];
    all[usize::from(d == 0)..].to_vec()
}

pub fn parse_home(home: &Value, catalog: &Value) -> Home {
    parse_home_with(home, catalog, &Value::Null, 0)
}

pub fn parse_home_with(home: &Value, catalog: &Value, promos: &Value, now: i64) -> Home {
    parse_home_full(home, catalog, promos, &Value::Null, now)
}

pub fn parse_home_full(home: &Value, catalog: &Value, promos: &Value, offers: &Value, now: i64) -> Home {
    let mut cards = std::collections::HashMap::new();
    for c in categories(catalog).chain(categories(home)) {
        let bg = url(c, "pdp_bg_url");
        for p in c.get("products").and_then(Value::as_array).into_iter().flatten() {
            if let Some(mut k) = card_of(p) {
                k.pdp_bg = bg.clone();
                cards.insert(k.sku, k);
            }
        }
    }
    let mut blocks = Vec::new();
    for b in home.get("shop_blocks").and_then(Value::as_array).into_iter().flatten() {
        match b.get("type").and_then(Value::as_u64) {
            Some(0) => blocks.push(Block::Hero {
                banner: url(b, "hero_banner_url"),
                logo: url(b, "hero_logo_url"),
                backdrop: b.get("banner_display_config").and_then(|c| c.get("background_style")).and_then(Value::as_str).and_then(backdrop),
                skus: skus(b, "ranked_sku_ids"),
                sale: promotion_sale(promos, b, now).or_else(|| crate::daily::sequenced_sale(promos, b, now)),
                daily: crate::daily::parse_daily(offers, promos, home, catalog, b, now),
            }),
            Some(1) => blocks.push(Block::Marketing(
                b.get("subblocks")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|t| Some(Tile { asset: url(t, "asset_url")?, category: t.get("category_sku_id")?.as_str()?.parse().ok()? }))
                    .collect(),
            )),
            Some(3) => {
                if let Some(banner) = url(b, "wide_banner_url") {
                    blocks.push(Block::Wide {
                        title: b.get("title").and_then(Value::as_str).unwrap_or_default().to_owned().into(),
                        body: b.get("body").and_then(Value::as_str).unwrap_or_default().to_owned().into(),
                        banner,
                        logo: url(b, "logo_url"),
                    });
                }
            }
            Some(4) => blocks.push(Block::Shelf {
                name: b.get("name").and_then(Value::as_str).unwrap_or_default().to_owned().into(),
                skus: skus(b, "ranked_sku_ids"),
                button: b.get("show_button").and_then(Value::as_bool).unwrap_or(false).then(|| url(b, "button_text")).flatten(),
                category: b.get("category_sku_id").and_then(Value::as_str).and_then(|s| s.parse().ok()),
            }),
            Some(2) => {
                let sorted = b.get("sorted_sku_ids").map(|s| skus(s, "recommended")).filter(|v| !v.is_empty());
                blocks.push(Block::Picks(sorted.unwrap_or_else(|| skus(b, "ranked_sku_ids"))));
            }
            _ => {}
        }
    }
    for blk in &mut blocks {
        match blk {
            Block::Hero { skus, .. } | Block::Shelf { skus, .. } | Block::Picks(skus) => skus.retain(|s| cards.contains_key(s)),
            Block::Marketing(_) | Block::Wide { .. } => {}
        }
    }
    Home { blocks, cards }
}

pub fn shown_price(k: &ShopCard, premium: bool, balance: Option<u64>) -> Option<Shown> {
    let fiat = if premium { k.nitro.clone().or_else(|| k.base.clone()) } else { k.base.clone() };
    if let Some(o) = k.orbs
        && (fiat.is_none() || balance.is_some_and(|b| b >= o))
    {
        return Some(Shown::Orbs(o));
    }
    let fiat = fiat?;
    let nitro = premium && matches!((&k.nitro, &k.base), (Some(n), Some(b)) if n.0 < b.0);
    let sale = k.sale.clone().or_else(|| SALES.with(|m| m.borrow().get(&k.sku).cloned()));
    Some(match sale {
        Some(s) if s.0 < fiat.0 => Shown::Fiat { price: s, former: Some(fiat), nitro },
        _ => Shown::Fiat { price: fiat, former: None, nitro },
    })
}

pub fn format_price(amount: i64, exponent: u32, currency: &str) -> String {
    price_in(phoenix_i18n::locale(), amount, exponent, currency)
}

fn price_in(locale: &str, amount: i64, exponent: u32, currency: &str) -> String {
    let div = 10i64.pow(exponent);
    let (whole, frac) = (amount / div, amount % div);
    let sym = match currency {
        "eur" => "€",
        "usd" if locale == "fr" => "$US",
        "usd" => "$",
        "gbp" => "£",
        other => other,
    };
    if exponent == 0 {
        return if locale == "fr" { format!("{whole}\u{a0}{sym}") } else { format!("{sym}{whole}") };
    }
    if locale == "fr" {
        format!("{whole},{frac:0w$}\u{a0}{sym}", w = exponent as usize)
    } else {
        format!("{sym}{whole}.{frac:0w$}", w = exponent as usize)
    }
}

pub fn home_skus(h: &Home) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    for b in &h.blocks {
        if let Block::Hero { skus, .. } | Block::Shelf { skus, .. } | Block::Picks(skus) = b {
            for s in skus {
                if !out.contains(s) {
                    out.push(*s);
                }
            }
        }
    }
    out.truncate(PRICING_CHUNK * 4);
    out
}

pub fn discount(base: i64, mine: i64) -> Option<u32> {
    (base > 0 && mine < base).then(|| ((base - mine) * 100 + base / 2) as u32 / base as u32).filter(|p| *p > 0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameShop {
    pub id: u64,
    pub name: SharedString,
    pub icon: Option<SharedString>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadMenu {
    GameShops,
    More,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HeadTab {
    Page(usize),
    Browse,
    GameShops,
    Promo(SharedString, u64),
}

pub const HEAD_TAB_GAP: f32 = 32.;

pub fn parse_game_shops(v: &Value) -> Vec<GameShop> {
    let apps = v.get("apps").and_then(Value::as_array).cloned().unwrap_or_default();
    v.get("ids")
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(|i| i.as_str()?.parse::<u64>().ok())
                .filter_map(|id| {
                    let a = apps.iter().find(|a| a.get("id").and_then(Value::as_str) == Some(&id.to_string()))?;
                    let name = a.get("name")?.as_str()?;
                    let icon = a.get("icon").and_then(Value::as_str).map(|h| SharedString::from(format!("https://cdn.discordapp.com/app-icons/{id}/{h}.webp?size=32")));
                    Some(GameShop { id, name: name.to_owned().into(), icon })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn head_tabs(game_shops: bool, promo: Option<(SharedString, u64)>) -> Vec<HeadTab> {
    let mut v = vec![HeadTab::Page(0), HeadTab::Browse, HeadTab::Page(ORBS_TAB)];
    if game_shops {
        v.push(HeadTab::GameShops);
    }
    if let Some((t, id)) = promo {
        v.push(HeadTab::Promo(t, id));
    }
    v
}

pub fn last_visible_tab(widths: &[f32], container: f32, more: f32, gap: f32) -> usize {
    let (mut used, mut last) = (0., 0);
    for (e, w) in widths.iter().copied().enumerate() {
        let tail = if e + 1 == widths.len() { 0. } else { more + gap };
        if used + w + tail > container {
            break;
        }
        last = e;
        used += w + gap;
    }
    last
}

pub fn orbs_only(h: &mut Home) {
    let cards = &h.cards;
    for b in &mut h.blocks {
        if let Block::Picks(skus) = b {
            skus.retain(|s| cards.get(s).is_some_and(|k| k.orbs.is_some()));
        }
    }
}

pub const SEARCH_PLACEHOLDER: &str = "shop.search";
pub const ORBS_TAB: usize = 2;

pub const NARROW_HEADER_W: f32 = 800.;

pub fn search_collapsed(header_w: f32, open: bool, query: &str) -> bool {
    header_w < NARROW_HEADER_W && !open && query.is_empty()
}

pub fn summary_of(p: &Value) -> String {
    let raw = p.get("summary").and_then(Value::as_str).unwrap_or_default().trim();
    if !raw.contains("{joinedItems}") {
        return raw.to_owned();
    }
    let names: Vec<&str> = p.get("bundled_products").and_then(Value::as_array).into_iter().flatten().filter_map(|b| b.get("name")?.as_str()).collect();
    let items: Vec<String> = p
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, it)| {
            let name = names.get(i).copied()?;
            Some(match it.get("type").and_then(Value::as_u64) {
                Some(0) => phoenix_i18n::t!("shop.item_deco", name = name).to_string(),
                Some(1) => phoenix_i18n::t!("shop.item_effect", name = name).to_string(),
                Some(2) => phoenix_i18n::t!("shop.item_nameplate", name = name).to_string(),
                Some(3) => phoenix_i18n::t!("shop.item_frame", name = name).to_string(),
                _ => name.to_owned(),
            })
        })
        .collect();
    if items.is_empty() {
        return String::new();
    }
    phoenix_i18n::t!("shop.bundle_includes", items = items.join(", ")).to_string()
}

pub fn look_of(k: &ShopCard) -> phoenix_api::rest::collectibles::LookSku {
    let p = &k.product;
    let first = |p: &Value| p.get("items").and_then(Value::as_array).and_then(|i| i.first()).cloned();
    let item = first(p)
        .or_else(|| p.get("variants").and_then(Value::as_array).and_then(|v| v.first()).and_then(first))
        .unwrap_or(Value::Null);
    let kind = item.get("type").and_then(Value::as_u64).or_else(|| p.get("type").and_then(Value::as_u64)).unwrap_or(u64::MAX);
    phoenix_api::rest::collectibles::LookSku {
        sku: k.sku,
        kind,
        name: k.name.to_string(),
        shoppable: k.base.is_some() || k.orbs.is_some(),
        item,
        summary: summary_of(p),
        background: k.pdp_bg.as_ref().map(|u| u.to_string()),
        prices: p.get("prices").cloned().unwrap_or(Value::Null),
    }
}

pub fn bundle_label(items: usize, name: &str) -> (String, usize) {
    if items == 0 {
        return (name.to_owned(), 0);
    }
    let count = phoenix_i18n::t!("shop.items", n = items).to_string();
    let bold = count.len();
    (format!("{count} {name}"), bold)
}

pub fn bundle_title(items: usize, name: &str) -> gpui::StyledText {
    let (text, bold) = bundle_label(items, name);
    let highlights = if bold > 0 { vec![(0..bold, gpui::HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() })] } else { Vec::new() };
    gpui::StyledText::new(text).with_highlights(highlights)
}

pub const CARD_SIZE: f32 = 246.;
pub const CARD_GAP: f32 = 30.;
pub const GRID_PAD: f32 = 32.;
pub const ROW_H: f32 = CARD_SIZE + CARD_GAP;

pub fn grid_columns(width: f32) -> usize {
    (((width - 2. * GRID_PAD + CARD_GAP) / ROW_H).floor() as usize).max(1)
}

pub fn rows_in_view(rows: usize, top: f32, offset: f32, view_h: f32) -> (usize, usize) {
    let first = (((offset - top) / ROW_H).floor().max(0.) as usize).saturating_sub(1).min(rows);
    let last = ((((offset + view_h - top) / ROW_H).ceil().max(0.) as usize) + 1).min(rows);
    (first, last.max(first))
}

pub fn visible_rows(rows: usize, offset: f32, view_h: f32) -> (usize, usize) {
    rows_in_view(rows, GRID_PAD, offset, view_h)
}

pub const FEED_PAD_X: f32 = 32.;
pub const FEED_GUTTER: f32 = 8.;
pub const BLOCK_PAD: f32 = 30.;
pub const HERO_HEADER: f32 = 258.;
pub const HERO_PAD_BOTTOM: f32 = 24.;
pub const HERO_H: f32 = HERO_HEADER + CARD_SIZE + HERO_PAD_BOTTOM;
pub const BANNER_H: f32 = 350.;
pub const MARKETING_H: f32 = 236.;
pub const SECTION_HEAD: f32 = 40. + 24.;

pub const WIDE_MAX_W: f32 = 1080.;
pub const WIDE_RATIO: f32 = 358. / 2120.;

pub fn wide_height(inner: f32) -> f32 {
    (inner.min(WIDE_MAX_W) * WIDE_RATIO).round()
}

pub fn fit(inner: f32) -> usize {
    (((inner + CARD_GAP) / ROW_H).floor() as usize).max(1)
}

pub fn pick_width(inner: f32, cols: usize) -> f32 {
    (inner - CARD_GAP * (cols as f32 - 1.)) / cols as f32
}

pub fn block_height(b: &Block, inner: f32) -> f32 {
    match b {
        Block::Hero { daily: Some(_), sale, .. } => crate::daily::hero_h(sale.as_ref(), crate::daily::copy_lines()),
        Block::Hero { .. } => HERO_H,
        Block::Marketing(_) => MARKETING_H + 2. * BLOCK_PAD,
        Block::Wide { .. } => wide_height(inner) + 2. * BLOCK_PAD,
        Block::Shelf { .. } => 2. * BLOCK_PAD + SECTION_HEAD + CARD_SIZE,
        Block::Picks(skus) => 2. * BLOCK_PAD + SECTION_HEAD + (skus.len().div_ceil(fit(inner)) as f32 * ROW_H - CARD_GAP).max(0.),
    }
}

pub fn carousel_start(first: usize, len: usize, fit: usize, step: isize) -> usize {
    let max = len.saturating_sub(fit);
    (first as isize + step * fit as isize).clamp(0, max as isize) as usize
}

pub fn kind(k: u64) -> Option<Kind> {
    Some(match k {
        0 => Kind::Decoration,
        1 => Kind::Effect,
        2 => Kind::Nameplate,
        3 => Kind::Frame,
        _ => return None,
    })
}

pub fn card_of_look(l: &LookSku) -> Option<ShopCard> {
    card_of(&json!({ "sku_id": l.sku.to_string(), "name": l.name, "prices": l.prices }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_exponent_prices_have_no_decimals() {
        let yen = format_price(500, 0, "jpy");
        assert!(yen.contains("500") && !yen.contains([',', '.']), "{yen}");
    }

    #[test]
    fn french_dollar_prices_name_the_country_like_the_client() {
        assert_eq!(price_in("fr", 699, 2, "usd"), "6,99\u{a0}$US");
        assert_eq!(price_in("fr", 1125, 2, "eur"), "11,25\u{a0}\u{20ac}");
        assert_eq!(price_in("en-US", 699, 2, "usd"), "$6.99");
    }
}
