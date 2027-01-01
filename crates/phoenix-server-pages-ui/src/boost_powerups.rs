use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Instant;

use gpui::{AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*, rgb, rgba};
use serde_json::Value;

use phoenix_backend::backend::Backend as _;
use phoenix_backend::rest::discovery::{BOOST_VIDEO_URL, boost_captions_url, boost_catalog_path, boost_unlocked_path};
use phoenix_chat_ui::captions;
use phoenix_chat_ui::video_player::{self, Spring};
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::a11y::A11yExt as _;
use phoenix_ui_kit::controls::{BtnKind, button, button_icon, button_sm};
use phoenix_ui_kit::tag::Tag as _;

use crate::boost_layer::{BoostHost, VIDEO_THUMB};

const HELP_ARTICLE: &str = "360028038352";
pub(crate) const SERVER_TAG_SKU: &str = "1351706802684952639";
pub(crate) const ROLE_STYLES_SKU: &str = "1354906318279807056";
const BETA_SKU: &str = "1479204648718958665";
const HIDDEN_SKUS: [&str; 6] = ["1395150519886024775", "1395150923734581339", "1466209416922667288", "1466209416931055898", "1387197800336330924", "1493634428604252161"];
const TIER_OVERRIDE_SKUS: [&str; 9] = [
    "1341586379779604621",
    "1341586379779604622",
    "1341586379779604623",
    "1351706802684952639",
    "1354906318279807056",
    "1395150519886024775",
    "1395150923734581339",
    "1466209416922667288",
    "1466209416931055898",
];
const ADMINISTRATOR: u64 = 1 << 3;
const MAX_CARDS: usize = 6;
const VIDEO_KEY: &str = "boost-video";
const MAX_CAPTIONS_BYTES: u64 = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Powerup {
    pub sku: String,
    pub title: String,
    pub description: String,
    pub cost: u64,
    pub image: String,
    pub animated: Option<String>,
    pub cooldown: Option<u64>,
}

#[derive(Clone)]
enum Load {
    Pending,
    Ready(Value),
    Failed,
}

thread_local! {
    static DATA: RefCell<HashMap<String, Load>> = RefCell::new(HashMap::new());
    static HOVER: Cell<Option<usize>> = const { Cell::new(None) };
    static LIFT: RefCell<[Spring; MAX_CARDS]> = const { RefCell::new([Spring::new(0., 400., 30.).unclamped(); MAX_CARDS]) };
    static RISE: Cell<Spring> = const { Cell::new(Spring::new(0., 120., 12.).unclamped()) };
    static VIDEO: Cell<bool> = const { Cell::new(false) };
    static BAR: Cell<bool> = const { Cell::new(false) };
}

pub fn reset() {
    DATA.with(|d| d.borrow_mut().retain(|_, l| matches!(l, Load::Pending)));
    HOVER.with(|h| h.set(None));
    LIFT.with(|l| *l.borrow_mut() = [Spring::new(0., 400., 30.).unclamped(); MAX_CARDS]);
    RISE.with(|r| r.set(Spring::new(0., 120., 12.).unclamped()));
    crate::boost_perk_modal::close();
    VIDEO.with(|v| v.set(false));
    BAR.with(|b| b.set(false));
}

fn claim(path: &str) -> Option<Option<Value>> {
    DATA.with(|d| {
        let mut d = d.borrow_mut();
        match d.get(path) {
            Some(Load::Ready(v)) => Some(Some(v.clone())),
            Some(_) => Some(None),
            None => {
                d.insert(path.to_owned(), Load::Pending);
                None
            }
        }
    })
}

fn settle(path: String, reply: Option<Value>) {
    DATA.with(|d| d.borrow_mut().insert(path, reply.map_or(Load::Failed, Load::Ready)));
}

fn fetch<H: BoostHost>(app: &H, path: String, cx: &mut Context<H>) -> Option<Value> {
    if let Some(known) = claim(&path) {
        return known;
    }
    let fut = app.backend().directory_get(path.clone());
    cx.spawn(async move |this, cx| {
        let reply = fut.await.ok();
        settle(path, reply);
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
    None
}

fn string(v: &Value) -> Option<&str> {
    v.as_str().or_else(|| v["default"].as_str())
}

pub fn perks(listings: &Value) -> Vec<Powerup> {
    let mut out: Vec<Powerup> = listings
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| {
            let meta = &l["sku"]["powerup_metadata"];
            if l["powerup_metadata"]["category_type"].as_str() != Some("perk") || !meta.is_object() {
                return None;
            }
            let sku = l["sku"]["id"].as_str()?;
            if HIDDEN_SKUS.contains(&sku) {
                return None;
            }
            let art = |k: &str| l["powerup_metadata"][k].as_str().or_else(|| meta[k].as_str()).filter(|u| !u.is_empty()).map(str::to_owned);
            Some(Powerup {
                sku: sku.to_owned(),
                title: string(&l["summary"])?.to_owned(),
                description: string(&l["description"]).unwrap_or_default().to_owned(),
                cost: meta["boost_price"].as_u64()?,
                image: art("static_image_url").unwrap_or_default(),
                animated: art("animated_image_url"),
                cooldown: l["powerup_metadata"]["deactivation_cooldown_period_days"].as_u64().filter(|d| *d > 0),
            })
        })
        .collect();
    out.sort_by(|a, b| b.sku.cmp(&a.sku));
    out.truncate(MAX_CARDS);
    out
}

pub fn unlocked(entitlements: &Value) -> Vec<String> {
    entitlements
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| !e["sku"]["powerup_metadata"].is_null() || !e["sku"]["tenant_metadata"]["guild_monetization"]["powerup"].is_null())
        .filter_map(|e| e["sku_id"].as_str().map(str::to_owned))
        .collect()
}

pub fn active(sku: &str, unlocked: &[String], tier_override: bool) -> bool {
    (tier_override && TIER_OVERRIDE_SKUS.contains(&sku)) || unlocked.iter().any(|s| s == sku)
}

fn tk(i: usize) -> gpui::Hsla {
    c(tok(i))
}

fn text(size: f32, line: f32, weight: FontWeight, color: gpui::Hsla, s: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(color).child(s.into())
}

fn pill() -> gpui::Div {
    div().px(z(12.)).py(z(6.)).rounded(z(8.)).bg(gpui::hsla(240. / 360., 0.04, 0.61, 0.08)).border_1().border_color(gpui::hsla(240. / 360., 0.04, 0.61, 0.04)).flex().items_center().justify_center().gap(z(4.))
}

fn gated(b: gpui::Stateful<gpui::Div>, group_member: bool, on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static) -> gpui::Stateful<gpui::Div> {
    if group_member { b.opacity(0.5).cursor_not_allowed() } else { b.on_click(on_click) }
}

fn step(mut spring: Spring, target: f32, now: Instant) -> (Spring, f32, bool) {
    spring.set(target, now, phoenix_base::prefs::reduced_motion());
    (spring, spring.value(now), spring.moving(now))
}

fn card<H: BoostHost>(i: usize, p: &Powerup, on: bool, admin: bool, group_member: bool, window: &mut Window, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let hover = HOVER.with(|h| h.get()) == Some(i);
    let subtle: gpui::Hsla = rgb(0xaaaab1).into();
    let art = match &p.animated {
        Some(a) if hover => a.clone(),
        _ => p.image.clone(),
    };
    let (t, moving) = LIFT.with(|l| {
        let mut l = l.borrow_mut();
        let (next, t, moving) = step(l[i], f32::from(u8::from(hover)), Instant::now());
        l[i] = next;
        (t, moving)
    });
    if moving {
        window.request_animation_frame();
    }
    let lift = -32. * t;
    let shrink = 1. - 0.15 * t;
    let art_box = div()
        .relative()
        .top(z(lift))
        .flex_none()
        .w(z(250.))
        .h(z(140.))
        .flex()
        .items_center()
        .justify_center()
        .when(!art.is_empty(), |d| d.child(img(SharedString::from(art)).w(z(250. * shrink)).h(z(140. * shrink)).object_fit(gpui::ObjectFit::Contain)));
    let mut badges = div().flex().items_center().gap(z(12.)).child(
        pill()
            .child(gpui::svg().path(phoenix_theme::icons::path("boost")).size(z(12.)).text_color(tk(idx::GUILD_BOOSTING_PINK_REFRESH)))
            .child(text(14., 18., FontWeight::SEMIBOLD, rgb(0x94959c).into(), cost_label(p.cost))),
    );
    if on {
        let green: gpui::Hsla = rgb(0x53ac66).into();
        badges = badges.child(
            pill()
                .tag(move || format!("boost-pw-enabled-{i}"))
                .child(gpui::svg().path(phoenix_theme::icons::path("check")).size(z(12.)).text_color(green))
                .child(text(14., 18., FontWeight::SEMIBOLD, green, phoenix_i18n::t!("boost.pw.enabled"))),
        );
    }
    let body = div()
        .relative()
        .top(z(lift))
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(z(24.))
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(z(4.))
                .text_center()
                .child(text(20., 24., FontWeight::SEMIBOLD, rgb(0xefeff0).into(), p.title.clone()))
                .child(text(16., 20., FontWeight::MEDIUM, subtle, p.description.clone())),
        )
        .child(badges);
    let buttons = div()
        .absolute()
        .bottom(z(24. - 16. * (1. - t)))
        .opacity(t.clamp(0., 1.))
        .left(z(24.))
        .right(z(24.))
        .flex()
        .gap(z(8.))
        .child(gated(
            button(("boost-pw-unlock", i), phoenix_i18n::t!("boost.pw.unlock"), BtnKind::Primary).flex_1(),
            group_member,
            cx.listener(|a, _, _, cx| a.stub(&phoenix_i18n::t!("boost.pw.unlock"), cx)),
        ))
        .when(admin, |d| {
            let sku = p.sku.clone();
            d.child(button(("boost-pw-details", i), phoenix_i18n::t!("boost.pw.details"), BtnKind::Secondary).tag(move || format!("boost-pw-details-{i}")).flex_1().on_click(cx.listener(move |_, _, _, cx| {
                crate::boost_perk_modal::open(&sku);
                cx.notify();
            })))
        });
    let face = div()
        .relative()
        .flex_1()
        .w_full()
        .p(z(24.))
        .rounded(z(16.))
        .border_1()
        .border_color(gpui::hsla(240. / 360., 0.04, 0.61, 0.12))
        .bg(gpui::hsla(240. / 360., 0.04, 0.61, 0.08))
        .shadow_sm()
        .when(hover, |d| d.shadow_lg().top(z(-4.)))
        .flex()
        .flex_col()
        .items_center()
        .gap(z(24.))
        .child(div().absolute().top_0().left_0().right_0().h(z(176.)).rounded_t(z(16.)).bg(gpui::linear_gradient(180., gpui::linear_color_stop(rgba(0x56168a80), 0.), gpui::linear_color_stop(rgba(0x56168a00), 1.))))
        .child(art_box)
        .child(body)
        .child(div().h(z(16.)))
        .when(hover || t > 0.01, |d| d.child(buttons))
        .when(p.sku == BETA_SKU, |d| {
            d.child(div().absolute().top(z(16.)).right(z(16.)).px(z(8.)).py(z(2.)).rounded_full().bg(tk(idx::CONTROL_PRIMARY_BACKGROUND_DEFAULT)).child(text(12., 16., FontWeight::BOLD, gpui::white(), phoenix_i18n::t!("sp.su.beta").to_uppercase())))
        });
    div()
        .id(("boost-pw", i))
        .tag(move || format!("boost-pw-card-{i}"))
        .relative()
        .min_w_0()
        .flex()
        .flex_col()
        .on_hover(move |over, w, _| {
            HOVER.with(|h| {
                if *over {
                    h.set(Some(i));
                } else if h.get() == Some(i) {
                    h.set(None);
                }
            });
            w.refresh();
        })
        .child(face)
}

pub(crate) fn lookup<H: BoostHost>(app: &H, guild: Id, sku: &str, cx: &mut Context<H>) -> Option<(Powerup, crate::boost_perk_modal::Status)> {
    use crate::boost_perk_modal::Status;
    let catalog = fetch(app, boost_catalog_path(guild.0), cx);
    let entitlements = fetch(app, boost_unlocked_path(guild.0), cx);
    let perk = perks(&catalog?).into_iter().find(|p| p.sku == sku)?;
    let owned = entitlements.as_ref().map(unlocked).unwrap_or_default();
    let tier_override = app.backend().guild_features(guild).iter().any(|f| f == "PREMIUM_TIER_3_OVERRIDE");
    let status = if active(sku, &[], tier_override) {
        Status::TierOverride
    } else if active(sku, &owned, false) {
        Status::Activated
    } else {
        Status::Inactive
    };
    Some((perk, status))
}

pub(crate) fn cost_label(n: u64) -> SharedString {
    if n == 1 { phoenix_i18n::t!("boost.pw.cost_one", n = n) } else { phoenix_i18n::t!("boost.pw.cost", n = n) }
}

pub fn section<H: BoostHost>(app: &H, guild: Id, content_w: f32, stacked: bool, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    let catalog = fetch(app, boost_catalog_path(guild.0), cx);
    let entitlements = fetch(app, boost_unlocked_path(guild.0), cx);
    let list = perks(&catalog?);
    if list.is_empty() {
        return None;
    }
    let owned = entitlements.as_ref().map(unlocked).unwrap_or_default();
    let tier_override = app.backend().guild_features(guild).iter().any(|f| f == "PREMIUM_TIER_3_OVERRIDE");
    let admin = app.backend().guild_permissions(guild) & ADMINISTRATOR != 0;
    let group_member = app.backend().premium_group_member();
    let columns = if stacked { 1 } else { 3 };
    let fixed = (list.len() > columns).then_some((content_w - 24. * (columns as f32 - 1.)) / columns as f32);
    let mut rows = div().w_full().flex().flex_col().gap(z(24.));
    for (r, chunk) in list.chunks(columns).enumerate() {
        let mut row = div().w_full().flex().justify_center().gap(z(24.));
        for (n, p) in chunk.iter().enumerate() {
            let el = card(r * columns + n, p, active(&p.sku, &owned, tier_override), admin, group_member, window, cx);
            row = row.child(match fixed {
                Some(w) => el.w(z(w)).flex_none(),
                None => el.flex_1(),
            });
        }
        rows = rows.child(row);
    }
    let help = format!("https://support.discord.com/hc/{}/articles/{HELP_ARTICLE}", phoenix_i18n::locale().to_lowercase());
    let subtle: gpui::Hsla = rgb(0xaaaab1).into();
    Some(
        div()
            .w_full()
            .mt(z(80.))
            .flex()
            .flex_col()
            .items_center()
            .gap(z(32.))
            .tag(|| "boost-powerups".into())
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(z(4.))
                    .text_center()
                    .child(text(32., 40., FontWeight::SEMIBOLD, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!("boost.pw.heading")))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_center()
                            .gap(z(4.))
                            .child(text(16., 20., FontWeight::MEDIUM, subtle, phoenix_i18n::t!("boost.pw.sub")))
                            .child(
                                text(16., 20., FontWeight::MEDIUM, rgb(0x5197ed).into(), phoenix_i18n::t!("gs2.learn_more"))
                                    .id("boost-pw-help")
                                    .cursor_pointer()
                                    .a11y_button(|| phoenix_i18n::t!("gs2.learn_more"))
                                    .on_click(move |_, _, cx| cx.open_url(&help)),
                            ),
                    ),
            )
            .child(rows)
            .into_any_element(),
    )
}

pub fn cta_probe(scroll: gpui::ScrollHandle) -> impl IntoElement {
    gpui::canvas(
        move |bounds, window, _| {
            let view = scroll.bounds();
            let hidden = view.size.height > gpui::px(0.) && (bounds.bottom() <= view.top() || bounds.top() >= view.bottom());
            if BAR.with(|b| b.replace(hidden)) != hidden {
                window.on_next_frame(|w, _| w.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

pub fn sticky_bar(guild_icon: AnyElement, name: SharedString, cta: gpui::Stateful<gpui::Div>, window: &mut Window) -> Option<AnyElement> {
    let shown = BAR.with(|b| b.get());
    let (next, p, moving) = step(RISE.with(Cell::get), f32::from(u8::from(shown)), Instant::now());
    RISE.with(|r| r.set(next));
    if moving {
        window.request_animation_frame();
    }
    (shown || moving).then(|| {
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(z(36. - (1. - p) * 100.))
            .flex()
            .justify_center()
            .child(
                div()
                    .id("boost-bar")
                    .occlude()
                    .tag(|| "boost-bar".into())
                    .relative()
                    .p(z(12.))
                    .rounded(z(16.))
                    .child(phoenix_ui_kit::backdrop::blur(z(16.), z(16.)))
                    .bg(gpui::hsla(0., 0., 1., 0.17))
                    .border_1()
                    .border_color(gpui::hsla(0., 0., 1., 0.16))
                    .shadow_lg()
                    .flex()
                    .items_center()
                    .gap(z(40.))
                    .child(div().flex().items_center().gap(z(8.)).child(guild_icon).child(text(16., 20., FontWeight::SEMIBOLD, gpui::white(), name).max_w(z(320.)).truncate()))
                    .child(cta),
            )
            .into_any_element()
    })
}

pub fn open_video(cx: &mut App) {
    if !video_player::supported() {
        cx.open_url(BOOST_VIDEO_URL);
        return;
    }
    VIDEO.with(|v| v.set(true));
    video_player::play_at(cx, &VIDEO_KEY.into(), &BOOST_VIDEO_URL.into(), 0.);
    load_captions(cx);
    cx.refresh_windows();
}

fn load_captions(cx: &mut App) {
    let Some(url) = boost_captions_url(phoenix_i18n::locale()) else {
        captions::set(cx, &VIDEO_KEY.into(), Vec::new());
        return;
    };
    let http = cx.http_client();
    cx.spawn(async move |cx| {
        use futures::AsyncReadExt as _;
        let mut bytes = Vec::new();
        let ok = match http.get(&url, Default::default(), true).await {
            Ok(mut r) if r.status().is_success() => r.body_mut().take(MAX_CAPTIONS_BYTES).read_to_end(&mut bytes).await.is_ok(),
            _ => false,
        };
        let cues = if ok { captions::parse_vtt(&String::from_utf8_lossy(&bytes)) } else { Vec::new() };
        cx.update(|cx| {
            captions::set(cx, &VIDEO_KEY.into(), cues);
            cx.refresh_windows();
        });
    })
    .detach();
}

pub fn video_open() -> bool {
    VIDEO.with(|v| v.get())
}

pub fn close_video(cx: &mut App) {
    VIDEO.with(|v| v.set(false));
    let key: SharedString = VIDEO_KEY.into();
    if video_player::playback(cx, &key).is_some_and(|p| p.state == video_player::State::Playing) {
        video_player::toggle(cx, &key);
    }
    cx.refresh_windows();
}

pub fn video_modal<H: BoostHost>(group_member: bool, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    if !video_open() {
        return None;
    }
    let viewport = window.viewport_size();
    let vw = f32::from(viewport.width) / phoenix_theme::zoom();
    let vh = f32::from(viewport.height) / phoenix_theme::zoom();
    let width = (vw - 128.).min((vh - 260.) * 16. / 9.).clamp(320., 960.);
    let player = video_player::attachment(
        video_player::Spec { key: VIDEO_KEY.into(), src: BOOST_VIDEO_URL.into(), poster: VIDEO_THUMB.into(), layout: video_player::Layout::Single, portrait: false, width, radius: 8., viewer: None },
        cx,
    );
    let close = div()
        .id("boost-video-close")
        .size(z(32.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .tag(|| "boost-video-close".into())
        .a11y_button(|| phoenix_i18n::t!("common.close"))
        .on_click(cx.listener(|_, _, _, cx| close_video(cx)))
        .child(gpui::svg().path(phoenix_theme::icons::path("close-small")).size(z(24.)).text_color(tk(idx::ICON_DEFAULT)));
    let action = gated(
        button_icon("boost-video-cta", "boost", phoenix_i18n::t!("boost.cta"), BtnKind::Expressive),
        group_member,
        cx.listener(|a, _, _, cx| {
            let key: SharedString = VIDEO_KEY.into();
            if video_player::playback(cx, &key).is_some_and(|p| p.state == video_player::State::Playing) {
                video_player::toggle(cx, &key);
            }
            a.stub(&phoenix_i18n::t!("boost.cta"), cx)
        }),
    );
    Some(
        div()
            .id("boost-video-scrim")
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x000000b3))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|_, _, _, cx| close_video(cx)))
            .child(
                div()
                    .id("boost-video-modal")
                    .occlude()
                    .tag(|| "boost-video-modal".into())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .p(z(16.))
                    .rounded(z(12.))
                    .bg(tk(idx::BACKGROUND_BASE_LOW))
                    .border_1()
                    .border_color(tk(idx::BORDER_SUBTLE))
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .gap(z(16.))
                    .child(div().flex().items_center().justify_between().child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("boost.video.title"))).child(close))
                    .child(div().w(z(width)).h(z(width * 9. / 16.)).child(player))
                    .child(div().flex().justify_end().child(action)),
            )
            .into_any_element(),
    )
}

pub fn bar_cta<H: BoostHost>(group_member: bool, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let b = button_sm("boost-bar-cta", phoenix_i18n::t!("boost.cta"), BtnKind::Expressive);
    if group_member {
        b.opacity(0.5).cursor_not_allowed()
    } else {
        b.on_click(cx.listener(|a, _, _, cx| a.stub(&phoenix_i18n::t!("boost.cta"), cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn listing(sku: &str, category: &str, price: u64) -> Value {
        json!({"summary": format!("title {sku}"), "description": "text", "powerup_metadata": {"category_type": category},
            "sku": {"id": sku, "powerup_metadata": {"boost_price": price, "static_image_url": "https://a/s.png", "animated_image_url": ""}}})
    }

    #[test]
    fn perk_cards_follow_the_client_selection() {
        let mut list = vec![listing("1351706802684952639", "perk", 3), listing("1341586379779604621", "level", 2), listing("1395150519886024775", "perk", 3), listing("1479204648718958665", "perk", 5)];
        list.push(json!({"summary": "no sku metadata", "powerup_metadata": {"category_type": "perk"}, "sku": {"id": "1"}}));
        let got = perks(&Value::Array(list));
        assert_eq!(got.iter().map(|p| (p.sku.as_str(), p.cost)).collect::<Vec<_>>(), [("1479204648718958665", 5), ("1351706802684952639", 3)]);
        assert_eq!((got[0].image.as_str(), got[0].animated.clone()), ("https://a/s.png", None));
        let many: Vec<Value> = (10..20).map(|n| listing(&n.to_string(), "perk", 1)).collect();
        assert_eq!(perks(&Value::Array(many)).iter().map(|p| p.sku.clone()).collect::<Vec<_>>(), ["19", "18", "17", "16", "15", "14"]);
        assert!(perks(&Value::Null).is_empty());
        let mut slow = listing("7", "perk", 1);
        slow["powerup_metadata"]["deactivation_cooldown_period_days"] = json!(7);
        assert_eq!(perks(&json!([slow, listing("6", "perk", 1)])).iter().map(|p| p.cooldown).collect::<Vec<_>>(), [Some(7), None]);
    }

    #[test]
    fn a_perk_is_active_through_an_entitlement_or_the_tier_override() {
        let owned = unlocked(&json!([
            {"sku_id": "5", "sku": {"powerup_metadata": {}}},
            {"sku_id": "6", "sku": {"tenant_metadata": {"guild_monetization": {"powerup": {}}}}},
            {"sku_id": "7", "sku": {"tenant_metadata": {"guild_monetization": {"game_server": {}}}}}
        ]));
        assert_eq!(owned, ["5", "6"]);
        assert!(active("5", &owned, false) && !active("7", &owned, false));
        assert!(active("1351706802684952639", &[], true) && !active("1351706802684952639", &[], false));
        assert!(!active("1479204648718958665", &[], true));
    }

    #[test]
    fn a_failed_read_is_not_retried_until_the_page_reopens() {
        let path = "/guilds/42/powerups";
        assert_eq!(claim(path), None);
        assert_eq!(claim(path), Some(None));
        settle(path.to_owned(), None);
        assert_eq!(claim(path), Some(None));
        reset();
        assert_eq!(claim(path), None);
        settle(path.to_owned(), Some(json!([])));
        assert_eq!(claim(path), Some(Some(json!([]))));
    }
}
