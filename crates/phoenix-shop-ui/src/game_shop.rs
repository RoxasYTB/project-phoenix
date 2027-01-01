use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*};
use serde_json::Value;

use phoenix_backend::backend::Backend as _;
use phoenix_theme::{generated::idx, z};

use crate::host::ShopHost;
use crate::model::{GameShop, ORB_CURRENCY, format_price};
use crate::page::tk;
use phoenix_ui_kit::tag::Tag as _;

pub const CONTENT_MAX_W: f32 = 1056.;
pub const CONTENT_PAD: f32 = 24.;
const GUTTER: f32 = 8.;
pub const GRID_GAP: f32 = 24.;
pub const CARD_MIN_W: f32 = 246.;
pub const MEDIUM_MAX_W: f32 = 516.;
pub const SMALL_H: f32 = 246.;
pub const MEDIUM_H: f32 = 270.;
pub const SECTION_TITLE_TOP: f32 = 48.;
pub const TITLE_GRID_TOP: f32 = 12.;
pub const BG_MAX_H: f32 = 550.;
pub const BG_FADE: f32 = 485.;
pub const HEADER_GAP: f32 = 24.;
pub const FULL_RATIO: f32 = 516. / 1056.;
pub const HERO_H: f32 = 350.;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub sku: u64,
    pub name: SharedString,
    pub price: Option<(i64, u32, String)>,
    pub card_image: Option<u64>,
    pub card_background: Option<u64>,
    pub icon: Option<u64>,
    pub exclusive: bool,
    pub orbs: Option<OrbPrice>,
    pub description: SharedString,
    pub slug: SharedString,
    pub media: Vec<Media>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub asset: u64,
    pub video: bool,
    pub thumbnail: Option<u64>,
    pub background: Option<u64>,
    pub label: SharedString,
    pub label_icon: Option<u64>,
    pub title: SharedString,
    pub description: SharedString,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Banner {
    pub text: SharedString,
    pub nitro: bool,
    pub ends_at: Option<i64>,
    pub earned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrbPrice {
    pub amount: u64,
    pub earned: bool,
}

impl OrbPrice {
    pub fn can_redeem(self, balance: Option<u64>) -> bool {
        self.earned && balance.is_some_and(|b| b >= self.amount)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub title: SharedString,
    pub skus: Vec<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub title: SharedString,
    pub skus: Vec<u64>,
    pub background: Option<u64>,
    pub leaderboard: bool,
    pub sections: Vec<Section>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Storefront {
    pub app: u64,
    pub name: SharedString,
    pub icon: Option<SharedString>,
    pub pages: Vec<Page>,
    pub items: HashMap<u64, Item>,
    pub logo: Option<u64>,
    pub banner: Option<Banner>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Small,
    Medium,
    Full,
}

thread_local! {
    static OPEN: Cell<Option<(u64, usize)>> = const { Cell::new(None) };
    static FRONTS: RefCell<HashMap<u64, Option<Rc<Storefront>>>> = RefCell::new(HashMap::new());
    static MENU: Cell<bool> = const { Cell::new(false) };
    static TRIGGER: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static WIDE: Cell<Option<bool>> = const { Cell::new(None) };
    static HOVER_TICKET: Cell<u64> = const { Cell::new(0) };
    static CLOSING: Cell<bool> = const { Cell::new(false) };
    static ARMED: Cell<bool> = const { Cell::new(true) };
    static BALANCE: Cell<Option<u64>> = const { Cell::new(None) };
    static HOVERED: RefCell<Option<SharedString>> = const { RefCell::new(None) };
    static TWEENS: RefCell<HashMap<String, Tween>> = RefCell::new(HashMap::new());
    static MOVING: Cell<bool> = const { Cell::new(false) };
    static TICKING: Cell<bool> = const { Cell::new(false) };
}

pub const CARD_MS: u64 = 500;
pub const GLOW_MS: u64 = 300;
const CSS_EASE: gpui::CubicBezier = gpui::CubicBezier(0.25, 0.1, 0.25, 1.0);

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
}

impl Tween {
    pub fn rest(now: Instant) -> Self {
        Self { from: 0., to: 0., start: now }
    }

    pub fn value(&self, now: Instant, ms: u64, curve: gpui::CubicBezier) -> f32 {
        let t = (now.saturating_duration_since(self.start).as_secs_f32() / (ms as f32 / 1000.)).min(1.);
        if t >= 1. { self.to } else { self.from + (self.to - self.from) * curve.at(t) }
    }

    pub fn aim(&mut self, to: f32, now: Instant, ms: u64, curve: gpui::CubicBezier) {
        if self.to != to {
            *self = Self { from: self.value(now, ms, curve), to, start: now };
        }
    }
}

fn tween(key: String, on: bool, ms: u64, curve: gpui::CubicBezier) -> f32 {
    let to = if on { 1. } else { 0. };
    if phoenix_base::prefs::reduced_motion() {
        return to;
    }
    let now = Instant::now();
    TWEENS.with(|t| {
        let mut t = t.borrow_mut();
        let w = t.entry(key).or_insert_with(|| Tween::rest(now));
        w.aim(to, now, ms, curve);
        let v = w.value(now, ms, curve);
        if v != to {
            MOVING.with(|m| m.set(true));
        }
        v
    })
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub const HOVER_DELAY_MS: u64 = 100;
pub const HELP_ARTICLE: &str = "40102783004311";
const PROFILE_WISHLIST_TAB: u8 = 4;

fn bump() -> u64 {
    HOVER_TICKET.with(|t| {
        t.set(t.get() + 1);
        t.get()
    })
}

fn set_menu(open: bool) {
    MENU.with(|m| m.set(open));
    CLOSING.with(|c| c.set(false));
}

fn watch_leave(window: &mut Window) {
    window.on_mouse_event(move |e: &gpui::MouseMoveEvent, phase, w, cx| {
        if phase != gpui::DispatchPhase::Bubble || !MENU.with(Cell::get) {
            return;
        }
        let k = f32::from(z(1.)).max(0.01);
        let (x, y) = (f32::from(e.position.x) / k, f32::from(e.position.y) / k);
        let on_trigger = TRIGGER.with(Cell::get).is_some_and(|b| b.contains(&e.position));
        let on_menu = phoenix_ui_kit::context_menu::root_bounds().is_some_and(|r| x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]);
        if on_trigger || on_menu {
            if CLOSING.with(|c| c.replace(false)) {
                bump();
            }
            return;
        }
        if CLOSING.with(|c| c.replace(true)) {
            return;
        }
        let ticket = bump();
        w.spawn(cx, async move |cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(HOVER_DELAY_MS)).await;
            let _ = cx.update(|w, _| {
                if HOVER_TICKET.with(Cell::get) == ticket {
                    set_menu(false);
                    w.refresh();
                }
            });
        })
        .detach();
    });
}

fn id_of(v: &Value) -> Option<u64> {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_u64())
}

fn ids(v: Option<&Value>) -> Vec<u64> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(id_of).collect()).unwrap_or_default()
}

pub fn parse_item(v: &Value) -> Option<Item> {
    let sku = v.get("sku").unwrap_or(v);
    let id = sku.get("id").and_then(id_of)?;
    let meta = sku.pointer("/tenant_metadata/social_layer");
    let price = sku.get("price").and_then(|p| {
        Some((p.get("amount")?.as_i64()?, p.get("currency_exponent").and_then(Value::as_u64).unwrap_or(2) as u32, p.get("currency")?.as_str()?.to_owned()))
    });
    let card_image = meta.and_then(|m| m.get("card_image_asset_id")).and_then(id_of).or_else(|| v.get("thumbnail_asset_id").and_then(id_of)).or_else(|| sku.get("thumbnail_asset_id").and_then(id_of));
    Some(Item {
        sku: id,
        name: sku.get("name").and_then(Value::as_str).unwrap_or_default().to_owned().into(),
        price,
        card_image,
        card_background: meta.and_then(|m| m.get("card_background_image_asset_id")).and_then(id_of),
        icon: meta.and_then(|m| m.pointer("/carousel_items/0/label_icon_asset_id")).and_then(id_of),
        exclusive: sku.get("exclusive").and_then(Value::as_bool).unwrap_or(false),
        orbs: None,
        description: text_of(sku, "description"),
        slug: text_of(sku, "slug"),
        media: meta.and_then(|m| m.get("carousel_items")).and_then(Value::as_array).into_iter().flatten().filter_map(parse_media).collect(),
    })
}

fn text_of(v: &Value, key: &str) -> SharedString {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned().into()
}

fn parse_media(v: &Value) -> Option<Media> {
    let asset = |key| v.get(key).and_then(id_of);
    Some(Media {
        asset: asset("asset_id")?,
        video: false,
        thumbnail: asset("thumbnail_asset_id"),
        background: asset("background_asset_id"),
        label: text_of(v, "label"),
        label_icon: asset("label_icon_asset_id"),
        title: text_of(v, "title"),
        description: text_of(v, "description"),
    })
}

const NITRO_PROMOTION: &str = "1560319795629527231";

pub fn parse_banner(promotions: &Value) -> Option<Banner> {
    let p = match promotions {
        Value::Array(a) => a.first(),
        Value::Object(o) => o.values().next(),
        _ => None,
    }?;
    let text: SharedString = p.pointer("/storefront/header_text").and_then(Value::as_str).filter(|t| !t.is_empty())?.to_owned().into();
    let flavor = p.get("flavor").and_then(Value::as_str);
    Some(Banner {
        text,
        nitro: flavor.map_or_else(|| p.get("id").and_then(Value::as_str) == Some(NITRO_PROMOTION), |f| f == "nitro"),
        ends_at: p.get("ends_at").and_then(Value::as_str).and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.timestamp()),
        earned: p.get("reward_status").and_then(Value::as_u64) == Some(REWARD_EARNED),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Countdown {
    None,
    Days(i64),
    Clock(i64, i64, i64),
}

pub fn banner_countdown(b: &Banner, now: i64) -> Option<Countdown> {
    let Some(end) = b.ends_at else { return Some(Countdown::None) };
    let left = end - now;
    if left <= 0 {
        return b.earned.then_some(Countdown::None);
    }
    Some(match left / 86_400 {
        0 => Countdown::Clock(left / 3600, left % 3600 / 60, left % 60),
        d => Countdown::Days(d),
    })
}

const ORB_REDEMPTION: u64 = 1;
const REWARD_EARNED: u64 = 1;

pub fn orb_offer(pricing: &Value, sku: u64) -> Option<OrbPrice> {
    let entry = pricing.get("sku_price_map")?.get(sku.to_string())?;
    let result = entry.get("pricing_result_id")?.as_str()?;
    let amount = pricing
        .get("pricing_result_id_map")?
        .get(result)?
        .get("0")?
        .get("user_price")?
        .as_array()?
        .iter()
        .find(|p| p.get("currency").and_then(Value::as_str) == Some(ORB_CURRENCY))?
        .get("amount")?
        .as_u64()
        .filter(|a| *a > 0)?;
    let offers = pricing.get("offer_result_id_map")?;
    let offer = entry.get("offer_result_ids")?.as_array()?.iter().filter_map(|i| offers.get(i.as_str()?)).find(|o| {
        o.get("type").and_then(Value::as_u64) == Some(ORB_REDEMPTION) && o.get("purchase_types").and_then(Value::as_array).is_some_and(|t| t.iter().any(|t| t.as_u64() == Some(0)))
    })?;
    Some(OrbPrice { amount, earned: offer.get("reward_status").and_then(Value::as_u64) == Some(REWARD_EARNED) })
}

fn video_assets(assets: Option<&Value>) -> std::collections::HashSet<u64> {
    assets
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|a| a.get("mime_type").and_then(Value::as_str).is_some_and(|m| m.starts_with("video/")))
        .filter_map(|a| a.get("id").and_then(id_of))
        .collect()
}

pub fn parse_storefront(v: &Value) -> Option<Storefront> {
    let app = v.get("application_id").and_then(id_of)?;
    let a = v.get("application");
    let pages = v
        .get("pages")
        .and_then(Value::as_array)
        .map(|ps| {
            ps.iter()
                .map(|p| Page {
                    title: p.get("title").and_then(Value::as_str).unwrap_or_default().to_owned().into(),
                    skus: ids(p.get("sku_ids")),
                    background: p.pointer("/leaderboard/background_image_asset_id").and_then(id_of),
                    leaderboard: p.get("leaderboard").is_some_and(|l| !l.is_null()),
                    sections: p
                        .get("sections")
                        .and_then(Value::as_array)
                        .map(|ss| ss.iter().map(|s| Section { title: s.get("title").and_then(Value::as_str).unwrap_or_default().to_owned().into(), skus: ids(s.get("sku_ids")) }).collect())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    let pricing = v.get("storefront_pricing");
    let videos = video_assets(v.get("assets"));
    let items = v
        .get("store_listings")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(parse_item)
                .map(|mut i| {
                    i.media.iter_mut().for_each(|m| m.video = videos.contains(&m.asset));
                    (i.sku, Item { orbs: pricing.and_then(|p| orb_offer(p, i.sku)), ..i })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Storefront {
        app,
        name: a.and_then(|a| a.get("name")).and_then(Value::as_str).unwrap_or_default().to_owned().into(),
        icon: a.and_then(|a| a.get("icon")).and_then(Value::as_str).map(|h| format!("https://cdn.discordapp.com/app-icons/{app}/{h}.webp?size=32").into()),
        pages,
        items,
        logo: v.get("logo_asset_id").and_then(id_of),
        banner: v.get("promotions").and_then(parse_banner),
    })
}

fn top_cover(url: SharedString, width: f32, height: f32) -> gpui::Img {
    img(url).absolute().top_0().left_0().w(z(width)).min_h(z(height)).object_fit(gpui::ObjectFit::Cover)
}

pub fn store_asset(app: u64, asset: u64, size: u32) -> SharedString {
    format!("https://cdn.discordapp.com/app-assets/{app}/store/{asset}.webp?size={size}").into()
}

pub fn store_video(app: u64, asset: u64) -> SharedString {
    format!("https://cdn.discordapp.com/app-assets/{app}/store/{asset}.mp4?size=1024").into()
}

const KEPT_WORDS: [&str; 4] = ["DLC", "XP", "VIP", "V-Bucks"];

fn kept_word(w: &str) -> Option<&'static str> {
    let l = w.to_lowercase();
    KEPT_WORDS.iter().copied().find(|k| k.to_lowercase() == l || k.replace('-', "").to_lowercase() == l)
}

fn title_word(w: &str) -> String {
    let mut c = w.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect(),
        None => String::new(),
    }
}

pub fn page_title(t: &str) -> String {
    let upper = t == t.to_uppercase();
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        if let Some(k) = kept_word(word) {
            out.push_str(k);
        } else {
            let parts: Vec<String> = word.split('-').map(|p| kept_word(p).map(str::to_owned).unwrap_or_else(|| if upper { title_word(p) } else { p.to_owned() })).collect();
            out.push_str(&parts.join("-"));
        }
        word.clear();
    };
    for ch in t.chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '-' || ch == '\'' || ch == '\u{2019}' {
            word.push(ch);
        } else {
            flush(&mut word, &mut out);
            out.push(ch);
        }
    }
    flush(&mut word, &mut out);
    out
}

pub fn split_featured(skus: &[u64], width: f32, leaderboard: bool) -> (Vec<u64>, Vec<u64>) {
    let w = width.round();
    if skus.is_empty() {
        return (Vec::new(), Vec::new());
    }
    if !leaderboard || w < 564. {
        return (Vec::new(), skus.to_vec());
    }
    if w < 1104. {
        if skus.len() >= 2 {
            return (Vec::new(), skus.to_vec());
        }
        return (skus[..1].to_vec(), skus[1..].to_vec());
    }
    let n = skus.len().min(2);
    (skus[..n].to_vec(), skus[n..].to_vec())
}

pub fn small_columns(inner: f32) -> (usize, f32) {
    let cols = (((inner + GRID_GAP) / (CARD_MIN_W + GRID_GAP)).floor() as usize).max(1);
    (cols, (inner - GRID_GAP * (cols as f32 - 1.)) / cols as f32)
}

pub fn medium_columns(inner: f32, n: usize) -> (usize, f32) {
    let fit = (((inner + GRID_GAP) / (CARD_MIN_W + GRID_GAP)).floor() as usize).max(1);
    let cols = fit.min(n.max(1));
    (cols, ((inner - GRID_GAP * (cols as f32 - 1.)) / cols as f32).min(MEDIUM_MAX_W))
}

fn clear_hover() {
    HOVERED.with(|h| h.borrow_mut().take());
    TWEENS.with(|t| t.borrow_mut().clear());
}

pub fn open_game_shop(app: u64) {
    clear_hover();
    OPEN.with(|o| o.set(Some((app, 0))));
    set_menu(false);
}

pub fn close_game_shop() {
    clear_hover();
    OPEN.with(|o| o.set(None));
    set_menu(false);
}

pub fn open() -> Option<(u64, usize)> {
    OPEN.with(Cell::get)
}

fn select_page(i: usize) {
    clear_hover();
    OPEN.with(|o| o.set(o.get().map(|(a, _)| (a, i))));
}

fn ensure<H: ShopHost>(app: &H, id: u64, cx: &mut Context<H>) -> Option<Rc<Storefront>> {
    if let Some(v) = FRONTS.with(|f| f.borrow().get(&id).cloned()) {
        return v;
    }
    FRONTS.with(|f| f.borrow_mut().insert(id, None));
    let fut = app.backend().game_storefront(id);
    let exps = WIDE.with(Cell::get).is_none().then(|| app.backend().user_experiments());
    cx.spawn(async move |this, cx| {
        if let Some(exps) = exps {
            let on = exps.await.is_ok_and(|l| phoenix_api::rest::experiments::bucket(&l, phoenix_api::rest::experiments::SINGLE_SKU_WIDE_HEADER) == 1);
            WIDE.with(|w| w.set(Some(on)));
        }
        let v = fut.await.ok().and_then(|v| parse_storefront(&v)).map(Rc::new);
        FRONTS.with(|f| f.borrow_mut().insert(id, v));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
    None
}

fn glyph(name: &str, size: f32, color: gpui::Hsla) -> gpui::Svg {
    gpui::svg().path(phoenix_theme::icons::path(name)).size(z(size)).flex_none().text_color(color)
}

fn icon_button(id: &'static str, icon: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .size(z(32.))
        .rounded(z(8.))
        .border_1()
        .node("button", move || id.into())
        .border_color(tk(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
        .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
        .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
        .active(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(glyph(icon, 16., tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
}

fn shop_items(shops: &[GameShop], current: Option<u64>) -> Vec<phoenix_ui_kit::context_menu::MenuItem> {
    use phoenix_ui_kit::context_menu::{Handler, MenuItem};
    shops
        .iter()
        .map(|g| {
            let id = g.id;
            let on_click: Handler = Rc::new(move |_: &gpui::ClickEvent, w: &mut Window, _: &mut gpui::App| {
                open_game_shop(id);
                w.refresh();
            });
            let leading = match &g.icon {
                Some(u) => img(u.clone()).size(z(20.)).rounded(z(4.)).flex_none().into_any_element(),
                None => div().size(z(20.)).flex_none().into_any_element(),
            };
            let label: SharedString = g.name.clone();
            MenuItem::Leading { label, leading, subtext: None, trailing: (current == Some(id)).then(|| phoenix_theme::icons::path("check-small")), on_click: Some(on_click) }
        })
        .collect()
}

fn header<H: ShopHost>(front: &Storefront, page: usize, window_w: f32, shops: &[GameShop], orbs: Option<u64>, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    let open_menu = MENU.with(Cell::get);
    let underline = |d: gpui::Stateful<gpui::Div>, on: bool| {
        d.h_full().flex().items_center().border_b_1().pt(z(1.)).border_color(if on { tk(idx::ICON_STRONG) } else { gpui::transparent_black() }).hover(|s| s.border_color(tk(idx::BRAND_500)))
    };
    let trigger = underline(div().id("game-shop-dropdown").node("button", || "game-shop-dropdown".into()).flex_none().gap(z(8.)).cursor_pointer(), false)
        .ml(z(HEADER_GAP))
        .when(window_w > 948., |d| d.children(front.icon.clone().map(|u| img(u).size(z(24.)).min_w(z(24.)).rounded(z(4.)).flex_none())))
        .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_DEFAULT)).whitespace_nowrap().child(front.name.clone()))
        .child(glyph(if open_menu { "chevron-up" } else { "chevron" }, 16., tk(idx::TEXT_DEFAULT)))
        .child(gpui::canvas(|b, _, _| TRIGGER.with(|t| t.set(Some(b))), move |_, _, w, _| if open_menu { watch_leave(w) }).absolute().size_full())
        .relative()
        .on_hover(cx.listener(|_, hovered: &bool, _, cx| {
            let ticket = bump();
            if !*hovered {
                ARMED.with(|a| a.set(true));
                return;
            }
            if MENU.with(Cell::get) || !ARMED.with(Cell::get) {
                return;
            }
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(HOVER_DELAY_MS)).await;
                if HOVER_TICKET.with(Cell::get) == ticket {
                    set_menu(true);
                    let _ = this.update(cx, |_, cx| cx.notify());
                }
            })
            .detach();
        }))
        .a11y_button(|| front.name.clone())
        .on_click(cx.listener(|_, _, _, cx| {
            bump();
            set_menu(!MENU.with(Cell::get));
            cx.notify();
        }));
    let titles = (front.pages.len() > 1).then(|| {
        div().h_full().flex().items_center().gap(z(HEADER_GAP)).ml(z(HEADER_GAP)).children(front.pages.iter().enumerate().map(|(i, p)| {
            underline(div().id(SharedString::from(format!("game-shop-page-{i}"))).node("tab", move || format!("game-shop-page-{i}")).flex_none().mr(z(8.)).cursor_pointer(), i == page)
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_DEFAULT))
                .child(page_title(&p.title))
                .a11y_button(|| p.title.clone())
                .on_click(cx.listener(move |_, _, _, cx| {
                    select_page(i);
                    phoenix_ui_kit::scrollbar::handle("game-shop-scroll").set_offset(gpui::point(gpui::px(0.), gpui::px(0.)));
                    cx.notify();
                }))
        }))
    });
    let menu = open_menu.then(|| TRIGGER.with(Cell::get)).flatten().map(|b| {
        use phoenix_ui_kit::context_menu::Dismiss;
        let items = shop_items(shops, open().map(|o| o.0));
        let dismiss: Dismiss = Rc::new(|w: &mut Window, _: &mut gpui::App| {
            bump();
            let on_trigger = TRIGGER.with(Cell::get).is_some_and(|b| b.contains(&w.mouse_position()));
            ARMED.with(|a| a.set(!on_trigger));
            set_menu(false);
            w.refresh();
        });
        phoenix_ui_kit::context_menu::render_anchored(gpui::point(b.left(), b.bottom()), gpui::Anchor::TopLeft, items, dismiss)
    });
    div()
        .node("header", || "game-shop-header".into())
        .flex_none()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .h(z(49.))
        .pl(z(phoenix_theme::space::md()))
        .pr(z(12.))
        .border_b_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .flex()
        .items_center()
        .child(
            div()
                .id("game-shop-home")
                .node("button", || "game-shop-home".into())
                .flex_none()
                .cursor_pointer()
                .child(glyph("shop", 24., tk(idx::TEXT_DEFAULT)))
                .a11y_button(|| phoenix_i18n::t!("a11y.shop_home"))
                .on_click(cx.listener(|_, _, _, cx| {
                    close_game_shop();
                    cx.notify();
                })),
        )
        .child(div().flex_none().ml(z(HEADER_GAP)).w(z(1.)).h(z(32.)).bg(tk(idx::BORDER_STRONG)))
        .child(trigger)
        .children(titles)
        .child(
            div()
                .ml_auto()
                .pl(z(8.))
                .flex()
                .flex_none()
                .items_center()
                .gap(z(8.))
                .child(icon_button("game-shop-wishlist", "heart").a11y_button(|| phoenix_i18n::t!("a11y.wishlist")).on_click(cx.listener(|a, _, _, cx| {
                    let me = a.me().id;
                    a.open_profile_modal_at(me, PROFILE_WISHLIST_TAB, cx);
                })))
                .child(
                    div()
                        .id("game-shop-orbs")
                        .relative()
                        .node("button", || "game-shop-orbs".into())
                        .cursor_pointer()
                        .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_NORMAL)))
                        .a11y_button(|| phoenix_i18n::t!("a11y.orbs_balance"))
                        .on_click(cx.listener(|_, _, _, cx| {
                            crate::balance::toggle();
                            cx.notify();
                        }))
                        .child(crate::balance::anchor())
                        .flex_none()
                        .h(z(32.))
                        .px(z(12.))
                        .gap(z(2.))
                        .rounded(z(8.))
                        .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
                        .flex()
                        .items_center()
                        .child(glyph("orbs", 20., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
                        .children(orbs.map(|b| div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(b.to_string()))),
                )
                .child(icon_button("game-shop-info", "info").a11y_button(|| phoenix_i18n::t!("a11y.help")).on_click(|_, _, cx| {
                    cx.open_url(&format!("https://support.discord.com/hc/{}/articles/{HELP_ARTICLE}", phoenix_i18n::locale().to_lowercase()))
                })),
        )
        .children(menu)
        .children(crate::balance::popover(orbs, window, cx))
        .into_any_element()
}

const BANNER_PAD_X: f32 = 24.;

fn clock(h: i64, m: i64, s: i64) -> gpui::Div {
    let digits = |n: i64, fixed: bool| {
        format!("{n:02}").chars().map(move |c| {
            div()
                .flex()
                .justify_center()
                .rounded(z(4.))
                .py(z(4.))
                .map(|d| if fixed { d.w(z(16.)) } else { d.px(z(4.)) })
                .bg(tk(idx::BACKGROUND_BASE_LOWEST))
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_STRONG))
                .child(c.to_string())
        })
        .collect::<Vec<_>>()
    };
    let colon = || div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::BACKGROUND_BASE_LOWEST)).child(":");
    div().flex().items_center().gap(z(2.)).children(digits(h, false)).child(colon()).children(digits(m, false)).child(colon()).children(digits(s, true))
}

fn banner_view(b: &Banner, left: Countdown) -> gpui::Div {
    let white = gpui::white();
    let wash = div().absolute().inset_0();
    let wash = if b.nitro {
        wash.bg(gpui::linear_gradient(90., gpui::linear_color_stop(tk(idx::EXPRESSIVE_GRADIENT_NITRO_PINK_START), 0.), gpui::linear_color_stop(tk(idx::EXPRESSIVE_GRADIENT_NITRO_PINK_END), 1.)))
    } else {
        wash.bg(gpui::linear_gradient(90., gpui::linear_color_stop(gpui::black().opacity(0.6), 0.), gpui::linear_color_stop(gpui::black().opacity(0.), 0.8)))
    };
    let end = match left {
        Countdown::None => None,
        Countdown::Days(n) => Some(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(glyph("inbox/clock", 16., white))
                .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).child(phoenix_i18n::t!("game_shop.days_left", days = n.to_string()))),
        ),
        Countdown::Clock(h, m, s) => Some(clock(h, m, s)),
    };
    div()
        .relative()
        .flex_none()
        .w_full()
        .min_h(z(32.))
        .px(z(BANNER_PAD_X))
        .py(z(10.))
        .flex()
        .items_center()
        .justify_between()
        .gap(z(10.))
        .bg(if b.nitro { tk(idx::BACKGROUND_SURFACE_HIGHEST) } else { tk(idx::BRAND_500) })
        .text_color(white)
        .child(wash)
        .child(
            div()
                .relative()
                .min_w_0()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(glyph(if b.nitro { "nitro" } else { "tag" }, 16., white))
                .child(div().min_w_0().text_size(z(14.)).line_height(z(18.)).child(b.text.clone())),
        )
        .children(end.map(|e| div().relative().flex_none().child(e)))
        .node("banner", || "game-shop-banner".into())
}

fn tick<H: ShopHost>(cx: &mut Context<H>) {
    if TICKING.with(|t| t.replace(true)) {
        return;
    }
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
        TICKING.with(|t| t.set(false));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn band(top: f32, h: f32, from: f32, to: f32) -> gpui::Div {
    let black = gpui::black();
    div().absolute().left_0().right_0().top(gpui::relative(top)).h(gpui::relative(h)).bg(gpui::linear_gradient(0., gpui::linear_color_stop(black.opacity(from), 0.), gpui::linear_color_stop(black.opacity(to), 1.)))
}

fn card_gradient(variant: Variant) -> gpui::Div {
    let shade = div().absolute().inset_0();
    match variant {
        Variant::Full => shade.child(band(0.9, 0.1, 0.9, 0.9)).child(band(0.6, 0.3, 0.9, 0.6)).child(band(0.1, 0.5, 0.6, 0.)),
        _ => shade.bg(gpui::linear_gradient(0., gpui::linear_color_stop(gpui::black().opacity(0.9), 0.3), gpui::linear_color_stop(gpui::black().opacity(0.), 0.8))),
    }
}

fn shaded(full: bool, d: gpui::Div) -> gpui::Div {
    d.when(full, |d| d.bg(tk(idx::OPACITY_BLACK_28)).rounded(z(4.)))
}

pub(crate) fn redeem_label(amount: u64) -> gpui::Div {
    let text = phoenix_i18n::t!("game_shop.redeem_orbs", orbs = "\u{1}", price = amount.to_string()).replace("orbIcon", "\u{1}");
    let (before, after) = text.split_once('\u{1}').unwrap_or((text.as_str(), ""));
    div()
        .flex()
        .items_center()
        .gap(z(4.))
        .child(before.trim().to_owned())
        .child(glyph("orbs", 18., gpui::white()))
        .children((!after.trim().is_empty()).then(|| after.trim().to_owned()))
}

fn price_line(fiat: String, orbs: Option<OrbPrice>, k: f32, tag: impl Fn() -> String + 'static) -> gpui::Div {
    let strong = move |t: String| div().text_size(z(16. * k)).line_height(z(20. * k)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_OVERLAY_LIGHT)).whitespace_nowrap().child(t);
    let line = div().flex().items_center().min_w_0().overflow_hidden();
    match orbs {
        Some(o) => line.child(
            div()
                .node("text", tag)
                .flex()
                .items_center()
                .gap(z(4.))
                .child(glyph("orbs", 16., tk(idx::TEXT_OVERLAY_LIGHT)))
                .child(strong(o.amount.to_string()))
                .child(div().text_size(z(16. * k)).line_height(z(20. * k)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_MUTED)).child(phoenix_i18n::t!("game_shop.or").trim().to_owned()))
                .child(strong(fiat)),
        ),
        None => line.child(strong(fiat).node("text", tag)),
    }
}

pub const HOVER_SCALE: f32 = 1.05;

fn hovered(group: &SharedString) -> bool {
    HOVERED.with(|h| h.borrow().as_ref() == Some(group))
}

fn set_hovered(group: &SharedString, on: bool) {
    HOVERED.with(|h| {
        let mut h = h.borrow_mut();
        if on {
            *h = Some(group.clone());
        } else if h.as_ref() == Some(group) {
            *h = None;
        }
    });
}

fn slot(card: AnyElement, glow: Option<f32>, w: f32, h: f32) -> AnyElement {
    let spread = crate::flair::SPREAD;
    div()
        .relative()
        .flex_none()
        .w(z(w))
        .h(z(h))
        .children(glow.map(|opacity| {
            div()
                .absolute()
                .left(z(-spread))
                .top(z(-spread))
                .w(z(w + 2. * spread))
                .h(z(h + 2. * spread))
                .opacity(0.9 * opacity)
                .child(img(crate::flair::image(w, h)).size_full().object_fit(gpui::ObjectFit::Fill))
        }))
        .child(card)
        .into_any_element()
}

fn card<H: ShopHost>(front: &Storefront, sku: u64, variant: Variant, w: f32, n: usize, cx: &mut Context<H>) -> Option<AnyElement> {
    let it = front.items.get(&sku)?;
    let full = variant == Variant::Full;
    let h = match variant {
        Variant::Small => SMALL_H,
        Variant::Medium => MEDIUM_H,
        Variant::Full => (w * FULL_RATIO).max(SMALL_H),
    };
    let group: SharedString = format!("game-shop-card-{n}-{sku}").into();
    let on = hovered(&group);
    let t = tween(group.to_string(), on, CARD_MS, CSS_EASE);
    let glow_t = tween(format!("{group}-glow"), on, GLOW_MS, gpui::CubicBezier::EASE_IN_OUT);
    let scale = if phoenix_base::prefs::reduced_motion() { 1. } else { lerp(1., if full { 1.01 } else { HOVER_SCALE }, t) };
    let (rest_w, rest_h) = (w, h);
    let (w, h) = (w * scale, h * scale);
    let (iw, ih) = (w - 4., h - 4.);
    let (bg_size, fg_size) = if full { (2048, 2048) } else { (1024, 512) };
    let price = it.price.as_ref().map(|p| format_price(p.0, p.1, &p.2));
    let buy: SharedString = match &price {
        Some(p) => phoenix_i18n::t!("shop.buy_for", price = p.clone()),
        None => phoenix_i18n::t!("shop.buy"),
    };
    let redeem = it.orbs.filter(|o| o.can_redeem(BALANCE.with(Cell::get)));
    let orbs = it.orbs;
    let glow = it.exclusive.then_some(glow_t);
    let product = crate::game_pdp::Product { app: front.app, logo: front.logo, item: it.clone() };
    let (heart_sku, heart) = (sku, crate::page::wished(sku));
    let hover = group.clone();
    let hair = phoenix_ui_kit::viewport::hairline_css();
    let btn_h = 38. + hair * 2.;
    let (pad, grown_h) = (18. * scale - 2., btn_h * scale);
    let dark = !phoenix_theme::is_light();
    let wished = crate::page::wished(sku).is_some();
    let tag = move |part: &'static str| move || format!("game-shop-card-{n}{part}");
    let text = |t: SharedString, weight: FontWeight| div().min_w_0().truncate().text_size(z(16. * scale)).line_height(z(20. * scale)).font_weight(weight).text_color(tk(idx::TEXT_OVERLAY_LIGHT)).child(t);
    let body = div()
            .id(group.clone())
            .group(group.clone())
            .w(z(w))
            .h(z(h))
            .absolute()
            .left(z((rest_w - w) / 2.))
            .top(z((rest_h - h) / 2.))
            .on_hover(move |on, window, _| {
                set_hovered(&hover, *on);
                window.refresh();
            })
            .overflow_hidden()
            .rounded(z(8.))
            .border_2()
            .node("card", tag(""))
            .border_color(tk(idx::BORDER_SUBTLE))
            .bg(tk(if dark { idx::BACKGROUND_SURFACE_HIGH } else { idx::BACKGROUND_BASE_LOW }))
            .when(dark && t > 0., |d| {
                let color = tk(idx::PRIMARY_700);
                d.shadow(vec![gpui::BoxShadow { color: color.opacity(color.a * t), offset: gpui::point(z(0.), z(0.)), blur_radius: z(15.), spread_radius: z(1.), inset: false }])
            })
            .a11y_button({
                let name = it.name.clone();
                move || name.clone()
            })
            .on_click(cx.listener(move |a, _, _, cx| a.open_game_product(product.clone(), cx)))
            .cursor_pointer()
            .flex()
            .flex_col()
            .justify_end()
            .children(it.card_background.map(|a| {
                div()
                    .absolute()
                    .left(z(lerp(-0.05, 0., t) * iw))
                    .top(z(lerp(-0.05, 0., t) * ih))
                    .w(z(lerp(1.1, 1., t) * iw))
                    .h(z(lerp(1.1, 1., t) * ih))
                    .child(img(store_asset(front.app, a, bg_size)).size_full().object_fit(gpui::ObjectFit::Cover))
            }))
            .children(it.card_image.map(|a| {
                div()
                    .absolute()
                    .left(z(-0.025 * t * iw))
                    .top(z(-0.025 * t * ih))
                    .w(z(lerp(1., 1.05, t) * iw))
                    .h(z(lerp(1., 1.05, t) * ih))
                    .child(img(store_asset(front.app, a, fg_size)).size_full().object_fit(gpui::ObjectFit::Cover))
            }))
            .child(
                card_gradient(variant)
                    .top(z(lerp(0.25, 0.1, t) * ih))
                    .bottom(z(lerp(-0.25, -0.1, t) * ih)),
            )
            .child(
                div()
                    .absolute()
                    .top(z(8.))
                    .right(z(8.))
                    .child(
                        div()
                            .id(SharedString::from(format!("game-shop-wish-{n}-{sku}")))
                            .size(z(40.))
                            .rounded(z(8.))
                            .border(z(hair))
                            .node("button", tag("-wishlist"))
                            .border_color(tk(idx::BORDER_MUTED))
                            .bg(tk(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT))
                            .hover(|s| s.bg(tk(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_HOVER)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!wished, |d| d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.)))
                            .a11y_button(|| phoenix_i18n::t!("a11y.wishlist"))
                            .on_click(cx.listener(move |a, _, _, cx| {
                                cx.stop_propagation();
                                a.write_wish(heart_sku, heart.as_ref(), cx);
                            }))
                            .child(if wished { glyph("heart", 20., gpui::rgb(crate::model::WISH_PINK).into()) } else { glyph("heart-outline", 20., tk(idx::ICON_STRONG)) }),
                    ),
            )
            .child(
                div()
                    .relative()
                    .node("group", tag("-details"))
                    .p(z(16.))
                    .flex()
                    .flex_col()
                    .gap(z(4.))
                    .when(full, |d| d.pb(z(lerp(16., 68., t))).gap(z(lerp(4., 0., t))))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .gap(z(4.))
                            .when(!full, |d| d.top(z(-20. * t)))
                            .child(
                                div().absolute().left_0().bottom(gpui::relative(1.)).pb(z(4.)).child(
                                    shaded(full, div().node("label", tag("-label")).flex().items_center().gap(z(4.)))
                                        .text_size(z(14. * scale))
                                        .line_height(z(18. * scale))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(tk(idx::TEXT_OVERLAY_LIGHT))
                                        .whitespace_nowrap()
                                        .child(phoenix_i18n::t!("game_shop.in_game_item")),
                                ),
                            )
                            .children(it.icon.map(|a| img(store_asset(front.app, a, 512)).size(z(20.)).flex_none().object_fit(gpui::ObjectFit::Contain)))
                            .child(shaded(full, text(it.name.clone(), FontWeight::MEDIUM).node("text", tag("-name")))),
                    )
                    .children(price.map(|p| {
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .gap(z(4.))
                            .h(z(if full { lerp(20., 0., t) } else { 20. * scale }))
                            .opacity(1. - t)
                            .when(!full, |d| d.top(z(10. * t)))
                            .child(price_line(p, orbs, scale, tag("-price")))
                    })),
            )
            .child(
                div()
                    .absolute()
                    .left(z(pad))
                    .when(!full, |d| d.right(z(pad)))
                    .bottom(z(lerp(16. - 1.5 * btn_h, pad, t)))
                    .node("group", tag("-buttons"))
                    .flex()
                    .gap(z(8. * scale))
                    .when(full, |d| d.min_w(z(210.)).max_w(z(480.)))
                    .child(
                        phoenix_ui_kit::controls::button(SharedString::from(format!("game-shop-buy-{n}-{sku}")), if redeem.is_some() { SharedString::default() } else { buy }, phoenix_ui_kit::controls::BtnKind::Primary)
                            .children(redeem.map(|o| redeem_label(o.amount)))
                            .when_some(redeem, |b, o| b.a11y_button(move || phoenix_i18n::t!("game_shop.redeem_orbs_label", price = o.amount.to_string())))
                            .min_w(z(0.))
                            .h(z(grown_h))
                            .text_size(z(16. * scale))
                            .when(!full, |d| d.flex_1())
                            .on_click(cx.listener(|a, _, _, cx| {
                                cx.stop_propagation();
                                crate::game_pdp::unavailable(a, cx);
                            })),
                    )
                    .child(
                        phoenix_ui_kit::controls::button(SharedString::from(format!("game-shop-gift-{n}-{sku}")), SharedString::default(), phoenix_ui_kit::controls::BtnKind::Primary)
                            .a11y_button(|| phoenix_i18n::t!("nitro.gift"))
                            .min_w(z(0.))
                            .px(z(0.))
                            .w(z(grown_h))
                            .h(z(grown_h))
                            .child(glyph("gift", 20. * scale, gpui::white()))
                            .on_click(cx.listener(|a, _, _, cx| {
                                cx.stop_propagation();
                                crate::game_pdp::unavailable(a, cx);
                            })),
                    ),
            )
            .into_any_element();
    Some(slot(body, glow, rest_w, rest_h))
}

fn grid<H: ShopHost>(front: &Storefront, skus: &[u64], variant: Variant, inner: f32, top: f32, base: usize, cx: &mut Context<H>) -> AnyElement {
    let (cols, w) = match variant {
        Variant::Small => small_columns(inner),
        Variant::Medium => medium_columns(inner, skus.len()),
        Variant::Full => (1, inner),
    };
    let shown: Vec<u64> = skus.iter().copied().filter(|s| front.items.contains_key(s)).collect();
    let mut col = div().w_full().mt(z(top)).flex().flex_col().items_center().gap(z(GRID_GAP));
    for (r, row) in shown.chunks(cols).enumerate() {
        let mut line = div().w_full().flex().gap(z(GRID_GAP)).when(variant == Variant::Medium, |d| d.justify_center());
        for (k, s) in row.iter().enumerate() {
            line = line.children(card(front, *s, variant, w, base + r * cols + k, cx));
        }
        col = col.child(line);
    }
    col.into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn section<H: ShopHost>(front: &Storefront, title: &SharedString, skus: &[u64], variant: Variant, inner: f32, base: usize, top_margin: bool, cx: &mut Context<H>) -> Option<AnyElement> {
    if skus.is_empty() {
        return None;
    }
    let titled = !title.is_empty();
    Some(
        div()
            .w_full()
            .when(titled, |d| {
                d.child(
                    div()
                        .mt(z(SECTION_TITLE_TOP))
                        .truncate()
                        .text_size(z(20.))
                        .line_height(z(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tk(idx::TEXT_STRONG))
                        .child(title.clone()),
                )
            })
            .child(grid(front, skus, variant, inner, if titled { TITLE_GRID_TOP } else if top_margin { GRID_GAP } else { 0. }, base, cx))
            .into_any_element(),
    )
}

pub fn render<H: ShopHost>(app: &mut H, shops: &[GameShop], orbs: Option<u64>, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    let (id, page) = open()?;
    BALANCE.with(|b| b.set(orbs));
    window.use_keyed_state("game-shop-hover", cx, |_, _| clear_hover());
    crate::flair::prune(cx);
    let zoom = phoenix_theme::zoom();
    let window_w = f32::from(window.viewport_size().width) / zoom;
    let handle = phoenix_ui_kit::scrollbar::handle("game-shop-scroll");
    let measured = f32::from(handle.bounds().size.width) / zoom;
    let width = if measured > 0. { measured - GUTTER } else { window_w - H::sidebar_width() - 88. };
    let Some(front) = ensure(app, id, cx) else {
        return Some(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(tk(idx::BACKGROUND_BASE_LOWEST))
                .child(phoenix_ui_kit::spinner::spinner())
                .into_any_element(),
        );
    };
    let page = page.min(front.pages.len().saturating_sub(1));
    let head = header(&front, page, window_w, shops, orbs, window, cx);
    let Some(p) = front.pages.get(page) else {
        return Some(div().size_full().flex().flex_col().bg(tk(idx::BACKGROUND_BASE_LOWEST)).child(head).into_any_element());
    };
    let content_w = width.min(CONTENT_MAX_W);
    let inner = content_w - 2. * CONTENT_PAD;
    let wide = WIDE.with(Cell::get).unwrap_or(false) && p.skus.len() == 1;
    let mut body = div().relative().mx_auto().w(z(content_w)).p(z(CONTENT_PAD)).flex().flex_col();
    let empty = SharedString::default();
    let mut base = 0;
    if wide {
        body = body.children(section(&front, &empty, &p.skus, Variant::Full, inner, base, false, cx));
        base += p.skus.len();
    } else {
        let (featured, rest) = split_featured(&p.skus, content_w, p.leaderboard);
        body = body.children(section(&front, &empty, &featured, Variant::Medium, inner, base, true, cx));
        base += featured.len();
        body = body.children(section(&front, &empty, &rest, Variant::Small, inner, base, true, cx));
        base += rest.len();
    }
    for s in &p.sections {
        body = body.children(section(&front, &s.title, &s.skus, Variant::Small, inner, base, true, cx));
        base += s.skus.len();
    }
    let banner = front.banner.as_ref().and_then(|b| {
        let left = banner_countdown(b, chrono::Utc::now().timestamp())?;
        if left != Countdown::None {
            tick(cx);
        }
        Some(banner_view(b, left))
    });
    if MOVING.with(|m| m.replace(false)) {
        window.request_animation_frame();
    }
    let bg_color = tk(idx::BACKGROUND_BASE_LOWEST);
    let hero = wide.then_some(p.background).flatten().map(|a| {
        let fade = |top: f32, h: f32, from: f32, to: f32| {
            div().absolute().left_0().right_0().top(z(top * HERO_H)).h(z(h * HERO_H)).bg(gpui::linear_gradient(180., gpui::linear_color_stop(bg_color.opacity(from), 0.), gpui::linear_color_stop(bg_color.opacity(to), 1.)))
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .right(z(GUTTER))
            .h(z(HERO_H))
            .overflow_hidden()
            .node("image", || "game-shop-background".into())
            .child(top_cover(store_asset(front.app, a, 2048), width, HERO_H))
            .child(fade(0., 0.6, 0.4, 0.4))
            .child(fade(0.6, 0.2, 0.4, 0.6))
            .child(fade(0.8, 0.2, 0.6, 1.))
    });
    let background = hero.or_else(|| (!wide).then_some(p.background).flatten().map(|a| {
        div()
            .absolute()
            .top_0()
            .left_0()
            .right(z(GUTTER))
            .h(z(BG_MAX_H))
            .overflow_hidden()
            .child(top_cover(store_asset(front.app, a, 2048), width, BG_MAX_H).opacity(0.5))
            .child(div().absolute().top_0().left_0().right_0().h(z(BG_FADE)).bg(gpui::linear_gradient(180., gpui::linear_color_stop(bg_color.opacity(0.), 0.), gpui::linear_color_stop(bg_color, 1.))))
            .child(div().absolute().top(z(BG_FADE)).left_0().right_0().bottom_0().bg(bg_color))
    }));
    Some(
        div()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(bg_color)
            .child(head)
            .children(banner)
            .child(
                phoenix_ui_kit::scrollbar::host(phoenix_ui_kit::scrollbar::Bar::Thin)
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("game-shop-scroll")
                            .node("scroller", || "game-shop-scroll".into())
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .overflow_y_scroll()
                            .track_scroll(&handle)
                            .child(div().relative().w_full().min_h_full().pr(z(GUTTER)).children(background).child(body)),
                    )
                    .children(phoenix_ui_kit::scrollbar::bar_for("game-shop-scroll", phoenix_ui_kit::scrollbar::Bar::Thin)),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn front() -> Value {
        json!({
            "application_id": "10",
            "application": {"id": "10", "name": "Game", "icon": "ab"},
            "pages": [
                {"title": "NEW", "leaderboard": {"background_image_asset_id": "7"}, "sku_ids": ["1"], "sections": [{"title": "", "sku_ids": ["2", "3"]}]},
                {"title": "HOT", "leaderboard": null, "sku_ids": [], "sections": [{"title": "Bundles", "sku_ids": ["3"]}]}
            ],
            "store_listings": [
                {"sku": {"id": "1", "name": "One", "price": {"amount": 1870, "currency": "eur", "currency_exponent": 2},
                  "tenant_metadata": {"social_layer": {"card_image_asset_id": "11", "card_background_image_asset_id": "12"}}}},
                {"thumbnail_asset_id": "21", "sku": {"id": "2", "name": "Two", "exclusive": true}},
                {"sku": {"id": "3", "name": "Three"}}
            ]
        })
    }

    #[test]
    fn the_dropdown_checks_the_current_shop() {
        use phoenix_ui_kit::context_menu::MenuItem;
        let shop = |id: u64| GameShop { id, name: format!("shop {id}").into(), icon: None };
        let marks = |current| {
            shop_items(&[shop(1), shop(2)], current)
                .into_iter()
                .map(|i| matches!(i, MenuItem::Leading { trailing: Some(t), .. } if t == phoenix_theme::icons::path("check-small")))
                .collect::<Vec<_>>()
        };
        assert_eq!(marks(Some(2)), vec![false, true]);
        assert_eq!(marks(None), vec![false, false]);
    }

    #[test]
    fn storefront_parses_like_the_client() {
        let f = parse_storefront(&front()).unwrap();
        assert_eq!(f.app, 10);
        assert_eq!(f.name.as_ref(), "Game");
        assert_eq!(f.icon.as_deref(), Some("https://cdn.discordapp.com/app-icons/10/ab.webp?size=32"));
        assert_eq!(f.pages.len(), 2);
        assert_eq!(f.pages[0].skus, vec![1]);
        assert_eq!(f.pages[0].background, Some(7));
        assert!(f.pages[0].leaderboard);
        assert!(!f.pages[1].leaderboard);
        assert_eq!(f.pages[1].sections[0].title.as_ref(), "Bundles");
        let one = &f.items[&1];
        assert_eq!(one.price, Some((1870, 2, "eur".into())));
        assert_eq!((one.card_image, one.card_background), (Some(11), Some(12)));
        assert_eq!(f.items[&2].card_image, Some(21));
        assert!(f.items[&2].exclusive);
        assert!(parse_storefront(&Value::Null).is_none());
    }

    #[test]
    fn orbs_need_a_price_and_a_redemption_offer() {
        let pricing = json!({
            "sku_price_map": {"1": {"pricing_result_id": "p", "offer_result_ids": ["o"]}, "2": {"pricing_result_id": "p", "offer_result_ids": []}},
            "pricing_result_id_map": {"p": {"0": {"user_price": [{"currency": "eur", "amount": 1870}, {"currency": "discord_orb", "amount": 4200}]}}},
            "offer_result_id_map": {"o": {"type": 1, "reward_status": 1, "purchase_types": [0, 1]}}
        });
        let one = orb_offer(&pricing, 1).unwrap();
        assert_eq!(one, OrbPrice { amount: 4200, earned: true });
        assert!(one.can_redeem(Some(4200)));
        assert!(!one.can_redeem(Some(4199)));
        assert!(!OrbPrice { earned: false, ..one }.can_redeem(Some(9000)));
        assert_eq!(orb_offer(&pricing, 2), None);
        let mut v = front();
        v["storefront_pricing"] = pricing;
        let f = parse_storefront(&v).unwrap();
        assert_eq!(f.items[&1].orbs, Some(one));
        assert_eq!(f.items[&3].orbs, None);
    }

    #[test]
    fn featured_split_follows_the_page_width() {
        assert_eq!(split_featured(&[1, 2, 3], 1104., true), (vec![1, 2], vec![3]));
        assert_eq!(split_featured(&[1, 2, 3], 1056., true), (vec![], vec![1, 2, 3]));
        assert_eq!(split_featured(&[1], 1056., true), (vec![1], vec![]));
        assert_eq!(split_featured(&[1, 2], 563., true), (vec![], vec![1, 2]));
        assert_eq!(split_featured(&[1, 2], 1200., false), (vec![], vec![1, 2]));
    }

    #[test]
    fn grids_follow_the_css_tracks() {
        assert_eq!(small_columns(1008.), (3, 320.));
        assert_eq!(small_columns(1007.), (3, 1007. / 3. - 16.));
        assert_eq!(small_columns(300.).0, 1);
        assert_eq!(medium_columns(1008., 1), (1, 516.));
        assert_eq!(medium_columns(1008., 2), (2, 492.));
    }

    #[test]
    fn product_media_and_logo_come_from_the_storefront() {
        let mut v = front();
        v["logo_asset_id"] = json!("77");
        v["store_listings"][0]["sku"]["description"] = json!("About");
        v["store_listings"][0]["sku"]["tenant_metadata"]["social_layer"]["carousel_items"] = json!([{"asset_id": "31", "thumbnail_asset_id": "32", "label": "Skin", "title": "Cape"}, {"label": "no asset"}]);
        let f = parse_storefront(&v).unwrap();
        assert_eq!(f.logo, Some(77));
        let one = &f.items[&1];
        assert_eq!(one.description.as_ref(), "About");
        assert_eq!(one.media.len(), 1);
        assert_eq!((one.media[0].asset, one.media[0].thumbnail, one.media[0].title.as_ref()), (31, Some(32), "Cape"));
    }

    #[test]
    fn carousel_videos_follow_the_asset_mime_type() {
        let mut v = front();
        v["assets"] = json!([{"id": "31", "mime_type": "video/mp4"}, {"id": "33", "mime_type": "image/png"}]);
        v["store_listings"][0]["sku"]["slug"] = json!("one-pack");
        v["store_listings"][0]["sku"]["tenant_metadata"]["social_layer"]["carousel_items"] = json!([{"asset_id": "31"}, {"asset_id": "33"}]);
        let f = parse_storefront(&v).unwrap();
        let one = &f.items[&1];
        assert_eq!(one.media.iter().map(|m| m.video).collect::<Vec<_>>(), [true, false]);
        assert_eq!(one.slug.as_ref(), "one-pack");
        assert_eq!(store_video(10, 31).as_ref(), "https://cdn.discordapp.com/app-assets/10/store/31.mp4?size=1024");
    }

    #[test]
    fn the_promotion_banner_counts_down_and_leaves_when_over() {
        let mut v = front();
        v["promotions"] = json!({"9": {"id": "9", "ends_at": "2026-01-03T00:00:00Z", "storefront": {"header_text": "Sale"}}});
        let b = parse_storefront(&v).unwrap().banner.unwrap();
        assert_eq!((b.text.as_ref(), b.nitro, b.earned), ("Sale", false, false));
        let end = b.ends_at.unwrap();
        assert_eq!(banner_countdown(&b, end - 2 * 86_400 - 5), Some(Countdown::Days(2)));
        assert_eq!(banner_countdown(&b, end - 3_723), Some(Countdown::Clock(1, 2, 3)));
        assert_eq!(banner_countdown(&b, end), None);
        assert_eq!(banner_countdown(&Banner { earned: true, ..b.clone() }, end), Some(Countdown::None));
        assert!(parse_banner(&json!([{"id": "9", "storefront": null}])).is_none());
        assert!(parse_banner(&json!([{"id": NITRO_PROMOTION, "storefront": {"header_text": "x"}}])).unwrap().nitro);
        assert!(parse_banner(&json!({})).is_none());
    }

    #[test]
    fn card_hover_eases_over_half_a_second() {
        let start = Instant::now();
        let mut t = Tween::rest(start);
        t.aim(1., start, CARD_MS, CSS_EASE);
        assert_eq!(t.value(start, CARD_MS, CSS_EASE), 0.);
        let mid = t.value(start + std::time::Duration::from_millis(250), CARD_MS, CSS_EASE);
        assert!(mid > 0.5 && mid < 1.);
        assert_eq!(t.value(start + std::time::Duration::from_millis(500), CARD_MS, CSS_EASE), 1.);
        t.aim(0., start + std::time::Duration::from_millis(250), CARD_MS, CSS_EASE);
        assert_eq!(t.value(start + std::time::Duration::from_millis(250), CARD_MS, CSS_EASE), mid);
    }

    #[test]
    fn asset_urls_and_titles_follow_the_client() {
        assert_eq!(store_asset(10, 7, 2048).as_ref(), "https://cdn.discordapp.com/app-assets/10/store/7.webp?size=2048");
        assert_eq!(page_title("NEW"), "New");
        assert_eq!(page_title(""), "");
        assert_eq!(page_title("BUY XP DLC"), "Buy XP DLC");
        assert_eq!(page_title("Mixed Case"), "Mixed Case");
        assert_eq!(page_title("NEW-HOT"), "New-Hot");
    }
}
