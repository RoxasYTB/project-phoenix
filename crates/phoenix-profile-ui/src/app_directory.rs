use std::cell::RefCell;

use gpui::{AnyElement, Context, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*, rgb};
use serde_json::Value;

use phoenix_backend::backend::Backend as _;
use phoenix_home_ui::discovery::Fetches;
use phoenix_host::AppHost;
use phoenix_model::ImageRef;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::a11y::A11yExt as _;
use phoenix_ui_kit::tag::Tag as _;

use crate::store_front::{AppSubscription, Detail, Plan, Storefront, columns, parse_app_subscriptions, parse_owned, parse_plan, parse_storefront, price_items, store_standing};

pub trait AppProfileHost: AppHost {
    fn app_profile_stub(&mut self, what: &str, cx: &mut Context<Self>);
    fn app_profile_open_guild(&mut self, guild: u64, cx: &mut Context<Self>);
    fn app_profile_install(&mut self, app_id: u64, window: &mut Window, cx: &mut Context<Self>);
    fn app_profile_guilds(&self, ids: &[u64]) -> Vec<(SharedString, ImageRef)>;
    fn app_profile_width(&self, window: &Window) -> f32;
    fn app_profile_open_listing(&mut self, app: u64, sku: u64, window: &mut Window, cx: &mut Context<Self>);
    fn app_profile_close_listing(&mut self, cx: &mut Context<Self>);
}

pub const BANNER_RATIO: f32 = 4.51389;
pub const AVATAR: f32 = 104.;
pub const SIDE_W: f32 = 240.;
pub const COL_GAP: f32 = 48.;
pub const PAD_X: f32 = 32.;
pub const OVERVIEW_COLLAPSED_H: f32 = 380.;
pub const EMBEDDED_FLAG: u64 = 1 << 17;
pub const MESSAGE_CONTENT_FLAGS: u64 = (1 << 18) | (1 << 19);
pub const GUILD_MEMBERS_FLAGS: u64 = (1 << 14) | (1 << 15);

pub const PERMISSION_ORDER: [u32; 54] = [
    3, 5, 28, 4, 1, 2, 0, 27, 26, 30, 43, 29, 7, 10, 33, 44, 40, 19, 41, 50, 11, 38, 35, 36, 12, 13, 34, 14, 15, 16, 17, 6, 18, 37, 31, 46, 49, 51, 52, 53, 20, 21, 22, 23, 24, 25, 8, 32, 9, 39, 42, 45, 48, 47,
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Command {
    pub name: SharedString,
    pub description: SharedString,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Similar {
    pub id: u64,
    pub name: SharedString,
    pub icon: Option<SharedString>,
    pub category: Option<SharedString>,
    pub description: SharedString,
    pub guild_count: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SupportGuild {
    pub id: u64,
    pub name: SharedString,
    pub description: SharedString,
    pub icon: Option<SharedString>,
    pub splash: Option<SharedString>,
    pub members: u64,
    pub verified: bool,
    pub partnered: bool,
}

fn parse_support(g: &Value) -> Option<SupportGuild> {
    let id: u64 = g["id"].as_str()?.parse().ok()?;
    let has = |f: &str| g["features"].as_array().is_some_and(|l| l.iter().any(|x| x.as_str() == Some(f)));
    has("DISCOVERABLE").then(|| SupportGuild {
        id,
        name: s(&g["name"]).unwrap_or_default().into(),
        description: s(&g["description"]).unwrap_or_default().into(),
        icon: s(&g["icon"]).map(|h| cdn(format!("icons/{id}/{h}.png?size=128"))),
        splash: s(&g["discovery_splash"]).map(|h| cdn(format!("discovery-splashes/{id}/{h}.jpg?size=512"))),
        members: g["approximate_member_count"].as_u64().unwrap_or(0),
        verified: has("VERIFIED"),
        partnered: has("PARTNERED"),
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub id: u64,
    pub name: SharedString,
    pub icon: Option<SharedString>,
    pub banner: Option<SharedString>,
    pub overview: String,
    pub markdown: bool,
    pub categories: Vec<SharedString>,
    pub guild_count: Option<u64>,
    pub locales: Vec<String>,
    pub links: Vec<(SharedString, SharedString, &'static str)>,
    pub monetized: bool,
    pub launchable: bool,
    pub store: bool,
    pub images: Vec<SharedString>,
    pub commands: Vec<Command>,
    pub permissions: Vec<u32>,
    pub reads_messages: bool,
    pub reads_members: bool,
    pub privacy: Option<SharedString>,
    pub terms: Option<SharedString>,
    pub support: Option<SupportGuild>,
}

pub(crate) fn cdn(path: String) -> SharedString {
    format!("https://cdn.discordapp.com/{path}").into()
}

pub(crate) fn s(v: &Value) -> Option<String> {
    v.as_str().filter(|x| !x.is_empty()).map(str::to_owned)
}

fn flags(a: &Value) -> u64 {
    a["flags"].as_u64().or_else(|| a["flags_new"].as_str().and_then(|f| f.parse().ok())).unwrap_or(0)
}

pub fn permission_bits(perms: &str) -> Vec<u32> {
    let Ok(n) = perms.parse::<u128>() else { return Vec::new() };
    PERMISSION_ORDER.iter().copied().filter(|b| n & (1u128 << b) != 0).collect()
}

pub fn parse_profile(a: &Value) -> Option<Profile> {
    let id: u64 = a["id"].as_str()?.parse().ok()?;
    let de = &a["directory_entry"];
    let bot = &a["bot"];
    let banner = match (s(&bot["id"]), s(&bot["banner"])) {
        (Some(b), Some(h)) => Some(cdn(format!("banners/{b}/{h}.{}?size=1024", if h.starts_with("a_") { "gif" } else { "png" }))),
        _ => s(&a["cover_image"]).map(|h| cdn(format!("app-icons/{id}/{h}.png?size=1024"))),
    };
    let (overview, markdown) = match s(&de["detailed_description"]) {
        Some(d) => (d, true),
        None => (s(&de["short_description"]).or_else(|| s(&a["description"])).unwrap_or_default(), false),
    };
    let mut links: Vec<(SharedString, SharedString, &'static str)> = de["external_urls"]
        .as_array()
        .map(|l| l.iter().filter_map(|u| Some((SharedString::from(s(&u["name"])?), SharedString::from(s(&u["url"])?), "link"))).collect())
        .unwrap_or_default();
    if let Some(t) = s(&a["terms_of_service_url"]) {
        links.push((phoenix_i18n::t!("app_profile.terms"), t.into(), "file"));
    }
    if let Some(p) = s(&a["privacy_policy_url"]) {
        links.push((phoenix_i18n::t!("app_profile.privacy"), p.into(), "lock"));
    }
    let f = flags(a);
    Some(Profile {
        id,
        name: s(&a["name"]).unwrap_or_default().into(),
        icon: s(&a["icon"]).map(|h| cdn(format!("app-icons/{id}/{h}.png?size=256"))),
        banner,
        overview,
        markdown,
        categories: a["categories"].as_array().map(|c| c.iter().filter_map(|x| s(&x["name"]).map(Into::into)).collect()).unwrap_or_default(),
        guild_count: de["guild_count"].as_u64(),
        locales: de["supported_locales"].as_array().map(|l| l.iter().filter_map(s).collect()).unwrap_or_default(),
        links,
        monetized: a["is_monetized"].as_bool().unwrap_or(false),
        launchable: f & EMBEDDED_FLAG != 0 || !a["embedded_activity_config"].is_null(),
        store: a["storefront_available"].as_bool().unwrap_or(false),
        images: de["carousel_items"].as_array().map(|l| l.iter().filter_map(|i| s(&i["proxy_url"]).or_else(|| s(&i["url"])).map(Into::into)).collect()).unwrap_or_default(),
        commands: de["popular_application_command_ids"]
            .as_array()
            .map(|ids| {
                let all = de["popular_application_commands"].as_array().cloned().unwrap_or_default();
                ids.iter()
                    .filter_map(|i| all.iter().find(|c| c["id"] == *i))
                    .map(|c| Command { name: s(&c["name"]).unwrap_or_default().into(), description: s(&c["description"]).unwrap_or_default().into() })
                    .collect()
            })
            .unwrap_or_default(),
        permissions: a["install_params"]["permissions"].as_str().map(permission_bits).unwrap_or_default(),
        reads_messages: f & MESSAGE_CONTENT_FLAGS != 0,
        reads_members: f & GUILD_MEMBERS_FLAGS != 0,
        privacy: s(&a["privacy_policy_url"]).map(Into::into),
        terms: s(&a["terms_of_service_url"]).map(Into::into),
        support: parse_support(&a["guild"]),
    })
}

pub fn parse_similar(v: &Value) -> Vec<Similar> {
    v["applications"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|a| {
                    let id: u64 = a["id"].as_str()?.parse().ok()?;
                    let de = &a["directory_entry"];
                    Some(Similar {
                        id,
                        name: s(&a["name"]).unwrap_or_default().into(),
                        icon: s(&a["icon"]).map(|h| cdn(format!("app-icons/{id}/{h}.png?size=96"))),
                        category: a["categories"].get(0).and_then(|c| s(&c["name"])).map(Into::into),
                        description: s(&de["short_description"]).or_else(|| s(&a["description"])).unwrap_or_default().into(),
                        guild_count: de["guild_count"].as_u64(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn compact(n: u64) -> String {
    let fr = phoenix_i18n::locale().starts_with("fr");
    let one = |v: f64, unit: &str| {
        let r = (v * 10.).round() / 10.;
        let t = if r >= 10. || r.fract() == 0. { format!("{}", r.round() as u64) } else { format!("{r:.1}") };
        let t = if fr { t.replace('.', ",") } else { t };
        if fr { format!("{t}\u{a0}{unit}") } else { format!("{t}{unit}") }
    };
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => one(n as f64 / 1e3, if fr { "k" } else { "K" }),
        1_000_000..=999_999_999 => one(n as f64 / 1e6, "M"),
        _ => one(n as f64 / 1e9, if fr { "Md" } else { "B" }),
    }
}

pub fn server_count_label(total: u64, mutual: u64) -> Option<SharedString> {
    let others = total.saturating_sub(mutual);
    Some(match (mutual, others) {
        (0, _) if total == 0 => return None,
        (0, _) => phoenix_i18n::t!("app_profile.in_servers", n = compact(total)),
        (1, 0) => phoenix_i18n::t!("app_profile.mutual_one"),
        (n, 0) => phoenix_i18n::t!("app_profile.mutual_other", n = n),
        (1, o) => phoenix_i18n::t!("app_profile.mutual_more_one", others = compact(o)),
        (n, o) => phoenix_i18n::t!("app_profile.mutual_more_other", n = n, others = compact(o)),
    })
}

pub fn mutual_guilds(v: &Value, app: u64) -> Vec<u64> {
    let app = app.to_string();
    let mut ids: Vec<u64> = v
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, apps)| apps.as_array().is_some_and(|l| l.iter().any(|a| a.as_str() == Some(app.as_str()))))
        .filter_map(|(g, _)| g.parse().ok())
        .collect();
    ids.sort_unstable();
    ids
}

pub fn permission_label(bit: u32) -> SharedString {
    match bit {
        11 => phoenix_i18n::t!("perm.send_messages"),
        b => {
            let key = format!("gs.perm.p{b}");
            let t = phoenix_i18n::t!(&key);
            if t.as_ref() == key { phoenix_i18n::t!("perm.unknown", bit = b) } else { t }
        }
    }
}

#[derive(Default)]
struct State {
    open: Option<u64>,
    profiles: Fetches<u64, (Profile, Vec<Similar>)>,
    tab: usize,
    stores: Fetches<u64, Storefront>,
    listings: Fetches<u64, Value>,
    mutual: Fetches<(), Value>,
    plans: Fetches<u64, Plan>,
    owned: Fetches<u64, Vec<u64>>,
    subs: Fetches<(), Vec<AppSubscription>>,
    image: usize,
    expanded: bool,
    account: u64,
}

impl State {
    fn mutual_loaded<E>(&mut self, reply: Result<Value, E>) {
        self.mutual.finish((), reply.ok().filter(Value::is_object));
    }

    fn store_loaded<E>(&mut self, id: u64, reply: Result<Value, E>) {
        let store = reply.ok().filter(Value::is_object).map(|v| parse_storefront(id, &v));
        self.stores.finish(id, store);
    }

    fn listings_loaded<E>(&mut self, id: u64, reply: Result<Value, E>) {
        self.listings.finish(id, reply.ok().filter(Value::is_array));
    }

    fn forget_account(&mut self) {
        self.account += 1;
        self.mutual = Fetches::default();
        self.owned = Fetches::default();
        self.subs = Fetches::default();
    }

    fn store(&self, id: u64) -> Option<Storefront> {
        let mut store = self.stores.get(&id)?.clone();
        if let Some(listings) = self.listings.get(&id) {
            price_items(&mut store, listings);
        }
        Some(store)
    }

    fn retry(&mut self, id: u64) {
        self.mutual.retry(&());
        self.stores.retry(&id);
        self.listings.retry(&id);
        self.profiles.retry(&id);
        self.owned.retry(&id);
        self.subs.retry(&());
        if let Some(store) = self.stores.get(&id) {
            let skus: Vec<u64> = store.subscriptions.iter().map(|l| l.sku).collect();
            for sku in skus {
                self.plans.retry(&sku);
            }
        }
    }
}

pub fn drop_account_data() {
    STATE.with(|s| s.borrow_mut().forget_account());
}

fn account() -> u64 {
    STATE.with(|s| s.borrow().account)
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}

pub fn open(id: u64) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.open = Some(id);
        s.retry(id);
        s.tab = 0;
        s.image = 0;
        s.expanded = false;
    });
    SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
}

pub fn close() {
    STATE.with(|s| s.borrow_mut().open = None);
}

pub fn current() -> Option<u64> {
    STATE.with(|s| s.borrow().open)
}

fn ensure<H: AppProfileHost>(app: &H, id: u64, cx: &mut Context<H>) {
    if !STATE.with(|s| s.borrow_mut().profiles.begin(id)) {
        return;
    }
    let loc = phoenix_i18n::locale();
    let main = app.backend().directory_get(format!("/application-directory-static/applications/{id}?locale={loc}"));
    let similar = app.backend().directory_get(format!("/application-directory-static/applications/{id}/similar?locale={loc}"));
    cx.spawn(async move |this, cx| {
        let v = main.await.unwrap_or(Value::Null);
        let sim = similar.await.unwrap_or(Value::Null);
        let data = parse_profile(&v).map(|p| (p, parse_similar(&sim)));
        STATE.with(|s| s.borrow_mut().profiles.finish(id, data));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn ensure_store<H: AppProfileHost>(app: &H, id: u64, cx: &mut Context<H>) {
    if !STATE.with(|s| s.borrow_mut().stores.begin(id)) {
        return;
    }
    let fut = app.backend().directory_get(format!("/applications/{id}/store-layout"));
    cx.spawn(async move |this, cx| {
        let reply = fut.await;
        STATE.with(|s| s.borrow_mut().store_loaded(id, reply));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn ensure_listings<H: AppProfileHost>(app: &H, id: u64, cx: &mut Context<H>) {
    if !STATE.with(|s| s.borrow_mut().listings.begin(id)) {
        return;
    }
    let fut = app.backend().directory_get(format!("/store/published-listings/skus?application_id={id}"));
    cx.spawn(async move |this, cx| {
        let reply = fut.await;
        STATE.with(|s| s.borrow_mut().listings_loaded(id, reply));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn ensure_plan<H: AppProfileHost>(app: &H, sku: u64, cx: &mut Context<H>) {
    if !STATE.with(|s| s.borrow_mut().plans.begin(sku)) {
        return;
    }
    let fut = app.backend().directory_get(format!("/store/published-listings/skus/{sku}/subscription-plans"));
    cx.spawn(async move |this, cx| {
        let reply = fut.await;
        STATE.with(|s| s.borrow_mut().plans.finish(sku, reply.ok().as_ref().and_then(parse_plan)));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn ensure_owned<H: AppProfileHost>(app: &H, id: u64, cx: &mut Context<H>) {
    if !STATE.with(|s| s.borrow_mut().owned.begin(id)) {
        return;
    }
    let fut = app.backend().directory_get(format!("/users/@me/applications/{id}/entitlements?exclude_consumed=false"));
    let asked = account();
    cx.spawn(async move |this, cx| {
        let reply = fut.await;
        let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        if asked == account() {
            STATE.with(|s| s.borrow_mut().owned.finish(id, reply.ok().filter(Value::is_array).map(|v| parse_owned(&v, &now))));
        }
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn ensure_subs<H: AppProfileHost>(app: &H, cx: &mut Context<H>) {
    if !STATE.with(|s| s.borrow_mut().subs.begin(())) {
        return;
    }
    let fut = app.backend().directory_get("/users/@me/billing/subscriptions".to_owned());
    let asked = account();
    cx.spawn(async move |this, cx| {
        let reply = fut.await;
        if asked == account() {
            STATE.with(|s| s.borrow_mut().subs.finish((), reply.ok().filter(|v| !v.is_null()).map(|v| parse_app_subscriptions(&v))));
        }
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn plans_of(store: &Storefront) -> std::collections::HashMap<u64, Plan> {
    STATE.with(|s| store.subscriptions.iter().filter_map(|l| Some((l.sku, s.borrow().plans.get(&l.sku)?.clone()))).collect())
}

pub fn detail<H: AppProfileHost>(app_id: u64, sku: u64, cx: &mut Context<H>) -> AnyElement {
    let (data, store, plan, owned) = STATE.with(|s| {
        let s = s.borrow();
        (s.profiles.get(&app_id).map(|d| d.0.clone()), s.store(app_id), s.plans.get(&sku).cloned(), s.owned.get(&app_id).is_some_and(|o| o.contains(&sku)))
    });
    let (Some(profile), Some(store)) = (data, store) else { return div().into_any_element() };
    let subscription = store.subscriptions.iter().find(|l| l.sku == sku);
    let Some(listing) = subscription.or_else(|| store.items.iter().find(|l| l.sku == sku)) else { return div().into_any_element() };
    let subscription = subscription.map(|_| !store.server_subscriptions);
    let plans = plans_of(&store);
    let subs = STATE.with(|s| s.borrow().subs.get(&()).cloned().unwrap_or_default());
    let state = store_standing(&store, listing, plan.as_ref(), &|sku| plans.get(&sku).cloned(), &subs).state;
    crate::store_front::detail_card(Detail { profile: &profile, listing, subscription, plan, owned, state }, cx)
}

fn ensure_mutual<H: AppProfileHost>(app: &H, cx: &mut Context<H>) {
    if !STATE.with(|s| s.borrow_mut().mutual.begin(())) {
        return;
    }
    let fut = app.backend().directory_get("/users/@me/guilds/integration-application-ids".to_owned());
    let asked = account();
    cx.spawn(async move |this, cx| {
        let reply = fut.await;
        if asked == account() {
            STATE.with(|s| s.borrow_mut().mutual_loaded(reply));
        }
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn shared_servers<H: AppProfileHost>(app: &H, id: u64) -> Vec<(SharedString, ImageRef)> {
    let ids = STATE.with(|s| s.borrow().mutual.get(&()).map(|v| mutual_guilds(v, id)).unwrap_or_default());
    app.app_profile_guilds(&ids)
}

fn server_count(total: u64, shared: &[(SharedString, ImageRef)]) -> Option<gpui::Div> {
    let label = server_count_label(total, shared.len() as u64)?;
    let mut row = div().flex().items_center().gap(z(8.));
    if shared.is_empty() {
        row = row.child(icon("server/server", 16., tk(idx::INTERACTIVE_TEXT_DEFAULT)));
    } else {
        for (name, image) in shared.iter().take(3) {
            row = row.child(phoenix_ui_kit::guild_icon::guild_icon(Some(image), name, f32::from(z(16.))));
        }
    }
    Some(row.child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), label)))
}

pub(crate) fn tk(i: usize) -> Hsla {
    c(tok(i))
}

pub(crate) fn text(size: f32, line: f32, weight: FontWeight, color: Hsla, t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(color).child(t.into())
}

pub(crate) fn icon(path: &'static str, size: f32, color: Hsla) -> gpui::Svg {
    gpui::svg().path(phoenix_theme::icons::path(path)).flex_none().size(z(size)).text_color(color)
}

fn md_button<H: AppProfileHost>(id: impl Into<gpui::ElementId>, label: SharedString, primary: bool, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let kind = if primary { phoenix_ui_kit::controls::BtnKind::Primary } else { phoenix_ui_kit::controls::BtnKind::Secondary };
    let l = label.clone();
    phoenix_ui_kit::controls::button(id, label, kind).on_click(cx.listener(move |a, _, _, cx| a.app_profile_stub(&l, cx)))
}

fn icon_btn<H: AppProfileHost>(id: &'static str, path: &'static str, label: SharedString, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(z(40.))
        .flex_none()
        .rounded(z(8.))
        .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
        .border_1()
        .border_color(tk(idx::CONTROL_SECONDARY_BORDER_DEFAULT))
        .hover(|s| s.bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_HOVER)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_click(cx.listener(move |a, _, _, cx| a.app_profile_stub(&label, cx)))
        .child(icon(path, 20., tk(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
}

fn section_title(t: SharedString) -> gpui::Div {
    text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), t).mb(z(8.))
}

fn boxed() -> gpui::Div {
    div().p(z(16.)).rounded(z(8.)).border_1().border_color(tk(idx::BORDER_SUBTLE)).flex().flex_col()
}

fn side_title(t: SharedString) -> gpui::Div {
    text(14., 18., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), t).mb(z(12.))
}

fn carousel<H: AppProfileHost>(p: &Profile, cx: &mut Context<H>) -> Option<AnyElement> {
    let n = p.images.len();
    let url = p.images.get(STATE.with(|s| s.borrow().image).min(n.checked_sub(1)?))?.clone();
    let sel = STATE.with(|s| s.borrow().image).min(n - 1);
    let mut arrows = Vec::new();
    for (id, path, delta) in [("app-profile-prev", "nav/back", -1isize), ("app-profile-next", "nav/forward", 1)] {
        arrows.push(
            div()
                .id(id)
                .size(z(40.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
                .on_click(cx.listener(move |_, _, _, cx| {
                    STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        s.image = (s.image as isize + delta).rem_euclid(n as isize) as usize;
                    });
                    cx.notify();
                }))
                .child(icon(path, 20., rgb(0x96979e).into())),
        );
    }
    let next = arrows.pop();
    let prev = arrows.pop();
    let mut dots = div().flex().items_center().gap(z(8.));
    for i in 0..n {
        dots = dots.child(
            div()
                .id(("app-profile-dot", i))
                .size(z(8.))
                .rounded_full()
                .bg(gpui::white())
                .opacity(if i == sel { 1. } else { 0.3 })
                .cursor_pointer()
                .on_click(cx.listener(move |_, _, _, cx| {
                    STATE.with(|s| s.borrow_mut().image = i);
                    cx.notify();
                })),
        );
    }
    Some(
        div()
            .flex()
            .flex_col()
            .child(div().w_full().aspect_ratio(16. / 9.).rounded(z(5.)).overflow_hidden().bg(tk(idx::BACKGROUND_BASE_LOWER)).child(img(url).size_full().object_fit(gpui::ObjectFit::Cover)))
            .when(n > 1, |d| d.child(div().mt(z(12.)).px(z(12.)).flex().items_center().justify_between().children(prev).child(dots).children(next)))
            .into_any_element(),
    )
}

fn rule() -> gpui::Div {
    div().flex_1().h(z(1.)).bg(tk(idx::BORDER_STRONG))
}

fn overview<H: AppProfileHost>(p: &Profile, cx: &mut Context<H>) -> AnyElement {
    let expanded = STATE.with(|s| s.borrow().expanded);
    let long = p.overview.len() > 600 || p.overview.matches('\n').count() > 12;
    let style = gpui_component::text::TextViewStyle::default().paragraph_gap(gpui::rems(0.5)).heading_font_size(|level, _| match level {
        1 => z(16.),
        2 => z(16.),
        _ => z(16.),
    });
    let body: AnyElement = if p.markdown {
        gpui_component::text::TextView::markdown(("app-profile-overview", p.id as usize), p.overview.clone()).style(style).into_any_element()
    } else {
        div().child(SharedString::from(p.overview.clone())).into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .child(section_title(phoenix_i18n::t!("app_profile.overview")))
        .child(
            div()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(tk(idx::TEXT_DEFAULT))
                .when(long && !expanded, |d| d.max_h(z(OVERVIEW_COLLAPSED_H)).overflow_hidden())
                .child(body),
        )
        .when(long, |d| {
            d.child(
                div()
                    .id("app-profile-more")
                    .mt(z(12.))
                    .h(z(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(z(16.))
                    .cursor_pointer()
                    .on_click(cx.listener(|_, _, _, cx| {
                        STATE.with(|s| {
                            let mut s = s.borrow_mut();
                            s.expanded = !s.expanded;
                        });
                        cx.notify();
                    }))
                    .child(rule())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(z(8.))
                            .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::INTERACTIVE_TEXT_DEFAULT), if expanded { phoenix_i18n::t!("app_profile.show_less") } else { phoenix_i18n::t!("app_profile.show_more") }))
                            .child(icon("chevron", 18., tk(idx::TEXT_DEFAULT))),
                    )
                    .child(rule()),
            )
        })
        .into_any_element()
}

fn commands(p: &Profile) -> Option<AnyElement> {
    if p.commands.is_empty() {
        return None;
    }
    let mut b = boxed().gap(z(16.));
    for c in &p.commands {
        b = b.child(
            div()
                .flex()
                .items_center()
                .gap(z(16.))
                .child(
                    div()
                        .flex_none()
                        .px(z(4.))
                        .py(z(2.))
                        .rounded(z(4.))
                        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
                        .border_1()
                        .border_color(tk(idx::BORDER_SUBTLE))
                        .font_family(phoenix_text::fonts::mono_family())
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(tk(idx::TEXT_STRONG))
                        .child(format!("/{}", c.name)),
                )
                .child(text(16., 20., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), c.description.clone()).min_w_0()),
        );
    }
    Some(div().flex().flex_col().child(section_title(phoenix_i18n::t!("app_profile.commands"))).child(b).into_any_element())
}

fn permissions(p: &Profile) -> Option<AnyElement> {
    if p.permissions.is_empty() {
        return None;
    }
    let mut grid = div().grid().grid_cols(3).gap_x(z(16.)).gap_y(z(10.));
    for b in &p.permissions {
        grid = grid.child(
            div()
                .flex()
                .items_start()
                .gap(z(8.))
                .child(icon("check", 16., rgb(0x3d9e60).into()))
                .child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), permission_label(*b)).min_w_0()),
        );
    }
    Some(
        div()
            .flex()
            .flex_col()
            .child(section_title(phoenix_i18n::t!("app_profile.permissions")))
            .child(boxed().child(text(14., 18., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("app_profile.required_permissions")).mb(z(12.))).child(grid))
            .into_any_element(),
    )
}

fn data_access(p: &Profile) -> AnyElement {
    let mut b = boxed().gap(z(8.));
    if p.reads_messages || p.reads_members {
        let mut rows = div().flex().flex_col().gap(z(16.)).mb(z(16.));
        let row = |path: &'static str, title: SharedString, desc: SharedString| {
            div()
                .flex()
                .items_start()
                .gap(z(16.))
                .child(icon(path, 24., tk(idx::TEXT_DEFAULT)))
                .child(div().flex().flex_col().child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_DEFAULT), title)).child(text(16., 20., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), desc).mt(z(4.))))
        };
        if p.reads_messages {
            rows = rows.child(row("chat", phoenix_i18n::t!("app_profile.read_messages"), phoenix_i18n::t!("app_profile.read_messages_desc")));
        }
        if p.reads_members {
            rows = rows.child(row("members", phoenix_i18n::t!("app_profile.members"), phoenix_i18n::t!("app_profile.members_desc")));
        }
        b = b.child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!("app_profile.data_intro")).mb(z(16.))).child(rows);
    }
    let link = |t: SharedString| div().text_color(tk(idx::TEXT_LINK)).child(t);
    b = b.child(
        div()
            .flex()
            .flex_wrap()
            .text_size(z(16.))
            .line_height(z(20.))
            .text_color(tk(idx::TEXT_DEFAULT))
            .child(phoenix_i18n::t!("app_profile.baseline_lead"))
            .child(link(phoenix_i18n::t!("app_profile.help_center")))
            .child(phoenix_i18n::t!("app_profile.baseline_tail")),
    );
    if p.privacy.is_some() {
        b = b.child(
            div()
                .flex()
                .flex_wrap()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(tk(idx::TEXT_DEFAULT))
                .child(phoenix_i18n::t!("app_profile.privacy_lead"))
                .child(link(phoenix_i18n::t!("app_profile.privacy_link")))
                .child(phoenix_i18n::t!("app_profile.privacy_tail")),
        );
    }
    div().flex().flex_col().child(section_title(phoenix_i18n::t!("app_profile.data_access"))).child(b).into_any_element()
}

fn similar_card<H: AppProfileHost>(a: &Similar, cx: &mut Context<H>) -> AnyElement {
    let id = a.id;
    div()
        .id(("app-profile-similar", a.id))
        .min_w_0()
        .p(z(16.))
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .hover(|s| s.bg(tk(idx::BACKGROUND_BASE_LOWEST)).shadow_sm())
        .cursor_pointer()
        .flex()
        .flex_col()
        .on_click(cx.listener(move |_, _, _, cx| {
            open(id);
            cx.notify();
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(16.))
                .child(match a.icon.clone() {
                    Some(u) => img(u).size(z(48.)).flex_none().rounded(z(12.)).into_any_element(),
                    None => div().size(z(48.)).flex_none().rounded(z(12.)).bg(tk(idx::BACKGROUND_SURFACE_HIGH)).into_any_element(),
                })
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), a.name.clone()).overflow_hidden().text_ellipsis().whitespace_nowrap())
                        .children(a.category.clone().map(|c| text(12., 16., FontWeight::MEDIUM, tk(idx::TEXT_MUTED), c).mt(z(4.)))),
                ),
        )
        .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), a.description.clone()).mt(z(16.)).overflow_hidden().text_ellipsis().line_clamp(2))
        .children(a.guild_count.map(|n| {
            div()
                .mt(z(16.))
                .flex()
                .items_center()
                .gap(z(4.))
                .child(icon("server/server", 16., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
                .child(text(12., 16., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!("app_profile.in_servers", n = compact(n))))
        }))
        .into_any_element()
}

fn link_brand(url: &str) -> Option<SharedString> {
    let host = url.split_once("://").map_or(url, |(_, rest)| rest).split(['/', '?', '#']).next().unwrap_or("");
    let reddit = host == "reddit.com" || host.ends_with(".reddit.com");
    reddit.then(|| phoenix_settings_ui::art::connection_icon("reddit")).flatten().map(|(u, _)| u.into())
}

fn support_card<H: AppProfileHost>(g: &SupportGuild, cx: &mut Context<H>) -> AnyElement {
    let splash = g.splash.clone().unwrap_or_else(|| SharedString::new_static(phoenix_home_ui::discovery::STATIC_SPLASH_DARK));
    let art = img(splash).size_full().rounded_t(z(8.)).object_fit(gpui::ObjectFit::Cover);
    let face = div().size(z(58.)).p(z(4.)).rounded_full().bg(tk(idx::BACKGROUND_MOD_NORMAL)).child(match g.icon.clone() {
        Some(u) => img(u).size_full().rounded_full().into_any_element(),
        None => div().size_full().rounded_full().bg(tk(idx::BACKGROUND_SURFACE_HIGH)).into_any_element(),
    });
    let id = g.id;
    let spoken = g.name.clone();
    div()
        .id("app-profile-support")
        .w_full()
        .min_h(z(248.))
        .flex()
        .flex_col()
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_MOD_NORMAL))
        .cursor_pointer()
        .a11y_button(move || spoken.clone())
        .on_click(cx.listener(move |a, _, _, cx| a.app_profile_open_guild(id, cx)))
        .child(div().relative().flex_none().h(z(108.)).mb(z(33.)).child(art).child(div().absolute().left(z(12.)).bottom(z(-32.)).child(face)))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .px(z(16.))
                .pb(z(16.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .mb(z(4.))
                        .when(g.verified || g.partnered, |d| d.child(div().ml(z(-2.)).mr(z(4.)).child(phoenix_home_ui::discovery_view::verified_badge(g.partnered && !g.verified))))
                        .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), g.name.clone()).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap()),
                )
                .child(div().flex_1().mb(z(16.)).child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), g.description.clone()).overflow_hidden().text_ellipsis().line_clamp(2)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .child(icon("user", 16., tk(idx::TEXT_DEFAULT)))
                        .child(text(12., 16., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!("discovery.members", n = phoenix_home_ui::discovery::group_digits(g.members)))),
                ),
        )
        .node("region", || "app-profile-support".into())
        .into_any_element()
}

fn sidebar<H: AppProfileHost>(p: &Profile, shared: &[(SharedString, ImageRef)], cx: &mut Context<H>) -> AnyElement {
    let mut col = div().w(z(SIDE_W)).flex_none().flex().flex_col().gap(z(32.));
    if let Some(row) = p.guild_count.and_then(|n| server_count(n, shared)) {
        col = col.child(div().flex().flex_col().child(side_title(phoenix_i18n::t!("app_profile.server_count"))).child(row));
    }
    if !p.categories.is_empty() {
        let mut chips = div().flex().flex_wrap().gap(z(8.));
        for c in &p.categories {
            chips = chips.child(div().px(z(12.)).py(z(6.)).rounded(z(4.)).border_1().border_color(tk(idx::BORDER_STRONG)).child(text(14., 18., FontWeight::SEMIBOLD, tk(idx::TEXT_DEFAULT), c.clone())));
        }
        col = col.child(div().flex().flex_col().child(side_title(phoenix_i18n::t!("app_profile.categories"))).child(chips));
    }
    if !p.locales.is_empty() {
        let names: Vec<String> = p
            .locales
            .iter()
            .map(|l| {
                let key = format!("app_profile.locale.{l}");
                let t = phoenix_i18n::t!(&key).to_string();
                if t == key { phoenix_server_pages_ui::community::locale_name(l) } else { t }
            })
            .collect();
        col = col.child(div().flex().flex_col().child(side_title(phoenix_i18n::t!("app_profile.languages"))).child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), names.join(", "))));
    }
    if !p.links.is_empty() {
        let mut list = div().flex().flex_col().gap(z(12.));
        for (n, (label, url, path)) in p.links.iter().enumerate() {
            let u = url.clone();
            list = list.child(
                div()
                    .id(("app-profile-link", n))
                    .h(z(20.))
                    .flex()
                    .items_center()
                    .gap(z(8.))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| cx.open_url(&u))
                    .child(match link_brand(url) {
                        Some(u) => img(u).size(z(20.)).flex_none().into_any_element(),
                        None => icon(path, 20., tk(idx::INTERACTIVE_TEXT_DEFAULT)).into_any_element(),
                    })
                    .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), label.clone()).overflow_hidden().text_ellipsis().whitespace_nowrap()),
            );
        }
        col = col.child(div().flex().flex_col().child(side_title(phoenix_i18n::t!("app_profile.links"))).child(list));
    }
    if let Some(g) = &p.support {
        col = col.child(div().flex().flex_col().child(side_title(phoenix_i18n::t!("app_profile.support_server"))).child(support_card(g, cx)));
    }
    col.node("region", || "app-profile-sidebar".into()).into_any_element()
}

fn title_actions_hidden(scrolled: f32, width: f32) -> bool {
    scrolled > (width - 8.).max(0.) / BANNER_RATIO + AVATAR - 52. + 20. + 40.
}

fn actions<H: AppProfileHost>(p: &Profile, compact: bool, cx: &mut Context<H>) -> gpui::Div {
    let size = move |b: gpui::Stateful<gpui::Div>| b.when(compact, |b| b.h(z(32.)).min_w(z(0.)).px(z(12.)).text_size(z(14.)).line_height(z(18.)));
    let square = move |b: gpui::Stateful<gpui::Div>| b.when(compact, |b| b.size(z(32.)));
    let mut row = div().flex().flex_none().items_center().gap(z(8.));
    if p.launchable {
        let id = if compact { "app-profile-launch-header" } else { "app-profile-launch" };
        row = row.child(size(md_button(id, phoenix_i18n::t!("app_profile.launch"), true, cx)));
    }
    let app_id = p.id;
    let id = if compact { "app-profile-add-header" } else { "app-profile-add" };
    let add = phoenix_ui_kit::controls::button(id, phoenix_i18n::t!("app_profile.add"), phoenix_ui_kit::controls::BtnKind::Secondary)
        .debug_selector(move || id.into())
        .on_click(cx.listener(move |a, _, window, cx| a.app_profile_install(app_id, window, cx)));
    let (copy, more) = if compact { ("app-profile-copy-header", "app-profile-more-header") } else { ("app-profile-copy", "app-profile-more-menu") };
    row.child(size(add))
        .child(square(icon_btn(copy, "link", phoenix_i18n::t!("app_profile.copy_link"), cx)))
        .child(square(icon_btn(more, "more-horizontal", phoenix_i18n::t!("app_profile.more"), cx)))
}

fn header<H: AppProfileHost>(p: Option<&Profile>, scrolled: bool, cx: &mut Context<H>) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(z(49.))
        .px(z(16.))
        .flex()
        .items_center()
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .border_b_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .child(
            div()
                .id("app-profile-back")
                .flex_none()
                .size(z(32.))
                .rounded(z(4.))
                .bg(tk(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(|_, _, _, cx| {
                    close();
                    cx.notify();
                }))
                .child(icon("nav/back", 18., tk(idx::INTERACTIVE_TEXT_ACTIVE))),
        )
        .child(div().flex_1().min_w_0().flex().justify_center().children(p.map(|p| text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), p.name.clone()).overflow_hidden().text_ellipsis().whitespace_nowrap())))
        .child(div().size(z(32.)).flex_none())
        .children(p.filter(|_| scrolled).map(|p| div().absolute().top_0().bottom_0().right(z(16.)).flex().items_center().bg(tk(idx::BACKGROUND_BASE_LOW)).child(actions(p, true, cx))))
        .node("header", || "app-profile-header".into())
        .into_any_element()
}

fn similar_columns(width: f32, count: usize) -> u16 {
    (((width + 16.) / 246.).floor().max(1.) as usize).min(count.max(1)) as u16
}

fn capitalize(label: &str) -> String {
    let mut start = true;
    let mut out = String::with_capacity(label.len());
    for c in label.chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
        start = c.is_whitespace() || c == '-';
    }
    out
}

pub fn page<H: AppProfileHost>(app: &H, id: u64, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    ensure(app, id, cx);
    ensure_mutual(app, cx);
    let (data, pending) = STATE.with(|s| (s.borrow().profiles.get(&id).cloned(), s.borrow().profiles.pending(&id)));
    let Some((p, similar)) = data else {
        let failed = (!pending).then(|| div().size_full().pt(z(49.)).flex().child(phoenix_home_ui::discovery_view::load_error()));
        return div().size_full().relative().bg(tk(idx::BACKGROUND_BASE_LOWER)).children(failed).child(header(None, false, cx)).into_any_element();
    };
    let tab = STATE.with(|s| s.borrow().tab);
    let banner = div().w_full().aspect_ratio(BANNER_RATIO).overflow_hidden().bg(tk(idx::BACKGROUND_BASE_LOWER)).children(p.banner.clone().map(|b| {
        img(b.clone()).id(phoenix_media::anim_id(&b)).size_full().object_fit(gpui::ObjectFit::Cover)
    }));
    let avatar = div()
        .absolute()
        .top(z(-52.))
        .left(z(PAD_X - 4.))
        .size(z(AVATAR))
        .rounded(z(24.))
        .border_4()
        .border_color(tk(idx::BACKGROUND_BASE_LOWER))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .overflow_hidden()
        .children(p.icon.clone().map(|u| img(u).size_full().rounded(z(20.))));
    let title = div()
        .flex()
        .items_start()
        .justify_between()
        .gap(z(16.))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(text(32., 40., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), p.name.clone()).overflow_hidden().text_ellipsis().whitespace_nowrap())
                .when(p.monetized, |d| d.child(text(12., 16., FontWeight::NORMAL, tk(idx::TEXT_MUTED), phoenix_i18n::t!("app_profile.in_app_purchases")).mt(z(4.)))),
        )
        .child(actions(&p, false, cx));
    let tabs = p.store.then(|| {
        let mut t = div().flex().items_center().gap(z(16.));
        for (n, key) in ["app_profile.about", "app_profile.store"].iter().enumerate() {
            let on = tab == n;
            t = t.child(
                div()
                    .id(("app-profile-tab", n))
                    .debug_selector(move || format!("app-profile-tab-{n}"))
                    .h(z(40.))
                    .px(z(12.))
                    .rounded(z(8.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .when(on, |d| d.bg(gpui::hsla(240. / 360., 0.04, 0.61, 0.24)))
                    .when(!on, |d| d.hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER))))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        STATE.with(|s| {
                            let mut s = s.borrow_mut();
                            s.tab = n;
                            if let Some(id) = s.open {
                                s.retry(id);
                            }
                        });
                        cx.notify();
                    }))
                    .child(text(16., 20., FontWeight::NORMAL, if on { tk(idx::TEXT_STRONG) } else { tk(idx::INTERACTIVE_TEXT_DEFAULT) }, phoenix_i18n::t!(key))),
            );
        }
        t
    });
    let mut main = div().min_w_0().flex().flex_col().gap(z(32.));
    if tab == 0 {
        main = main.children(carousel(&p, cx)).child(overview(&p, cx)).children(commands(&p)).children(permissions(&p)).child(data_access(&p));
    } else {
        ensure_store(app, p.id, cx);
        ensure_listings(app, p.id, cx);
        ensure_owned(app, p.id, cx);
        if let Some(store) = STATE.with(|s| s.borrow().store(p.id)) {
            for l in &store.subscriptions {
                ensure_plan(app, l.sku, cx);
            }
            if !store.subscriptions.is_empty() {
                ensure_subs(app, cx);
            }
            let plans = plans_of(&store);
            let subs = STATE.with(|s| s.borrow().subs.get(&()).cloned().unwrap_or_default());
            let owned = STATE.with(|s| s.borrow().owned.get(&p.id).cloned().unwrap_or_default());
            let cols = columns(app.app_profile_width(window) - 2. * PAD_X - 8.);
            main = main.child(crate::store_front::tab(&p, &store, |sku| plans.get(&sku).cloned(), &subs, &owned, cols, cx));
        }
    }
    if !similar.is_empty() {
        let side = if tab == 0 { SIDE_W + COL_GAP } else { 0. };
        let cols = similar_columns(app.app_profile_width(window) - 2. * PAD_X - 8. - side, similar.len().min(3));
        let mut grid = div().grid().grid_cols(cols).gap(z(16.));
        for a in similar.iter().take(3) {
            grid = grid.child(similar_card(a, cx));
        }
        main = main
            .child(div().h(z(1.)).bg(tk(idx::BORDER_STRONG)))
            .child(div().flex().flex_col().child(text(14., 18., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), capitalize(&phoenix_i18n::t!("app_profile.similar"))).mb(z(16.))).child(grid));
    }
    let tabbed = tabs.is_some();
    let left = div().flex_1().min_w_0().flex().flex_col().children(tabs).child(main.when(tabbed, |m| m.mt(z(16.))));
    let content = div()
        .px(z(PAD_X))
        .pt(z(AVATAR - 52. + 20.))
        .pb(z(32.))
        .flex()
        .flex_col()
        .child(title)
        .child(div().mt(z(16.)).flex().items_start().gap(z(COL_GAP)).child(left).children((tab == 0).then(|| sidebar(&p, &shared_servers(app, p.id), cx))));
    let scrolled = title_actions_hidden(SCROLL.with(|h| -f32::from(h.offset().y)) / phoenix_theme::zoom(), app.app_profile_width(window));
    let mut scroll = div().id("app-profile-scroll").size_full().overflow_y_scroll().pt(z(49.)).pr(z(8.));
    scroll = SCROLL.with(|h| scroll.track_scroll(h));
    div()
        .size_full()
        .relative()
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .child(scroll.child(div().relative().child(banner.node("region", || "app-profile-banner".into())).child(div().relative().w_full().child(avatar.node("avatar", || "app-profile-avatar".into()))).child(content)))
        .child(header(Some(&p), scrolled, cx))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_failed_request_is_sent_once_until_the_user_comes_back() {
        let mut s = State::default();
        let mut sent = 0;
        for _ in 0..5 {
            if s.mutual.begin(()) {
                sent += 1;
                s.mutual_loaded(Err::<Value, ()>(()));
            }
        }
        assert_eq!(sent, 1);
        s.retry(4);
        assert!(s.mutual.begin(()));
        s.mutual_loaded(Ok::<_, ()>(json!({})));
        s.retry(4);
        assert!(!s.mutual.begin(()));
        assert!(s.stores.begin(4));
        s.store_loaded(4, Err::<Value, ()>(()));
        assert!(!s.stores.begin(4));
        s.retry(4);
        assert!(s.stores.begin(4));
        assert!(s.profiles.begin(4));
        s.profiles.finish(4, None);
        assert!(!s.profiles.begin(4) && !s.profiles.pending(&4));
        s.retry(4);
        assert!(s.profiles.begin(4));
    }

    #[test]
    fn what_was_read_for_an_account_is_asked_again_after_a_change() {
        let mut s = State::default();
        assert!(s.subs.begin(()) && s.owned.begin(4) && s.mutual.begin(()) && s.stores.begin(4));
        s.subs.finish((), Some(Vec::new()));
        s.owned.finish(4, Some(vec![1]));
        s.mutual_loaded(Ok::<_, ()>(json!({})));
        s.forget_account();
        assert!(s.subs.begin(()) && s.owned.begin(4) && s.mutual.begin(()));
        assert!(!s.stores.begin(4));
    }

    #[test]
    fn profile_layout_follows_the_client() {
        assert_eq!((similar_columns(545., 3), similar_columns(833., 3), similar_columns(833., 1)), (2, 3, 1));
        assert_eq!(capitalize("Tu aimeras peut-être aussi"), "Tu Aimeras Peut-Être Aussi");
        assert!(!title_actions_hidden(300., 905.) && title_actions_hidden(320., 905.));
        let guild = json!({"id": "7", "name": "Support", "features": ["DISCOVERABLE"], "approximate_member_count": 12});
        assert_eq!(parse_support(&guild).map(|g| g.members), Some(12));
        assert_eq!(parse_support(&json!({"id": "7", "features": ["COMMUNITY"]})), None);
    }

    #[test]
    fn mutual_servers_follow_the_client_shape() {
        let ids = mutual_guilds(&json!({"20": ["5", "9"], "10": ["5"], "30": ["9"]}), 5);
        assert_eq!(ids, [10, 20]);
        assert_eq!(server_count_label(0, 0), None);
        assert_eq!(server_count_label(2, 2), Some(phoenix_i18n::t!("app_profile.mutual_other", n = 2)));
        assert_eq!(server_count_label(10, 1), Some(phoenix_i18n::t!("app_profile.mutual_more_one", others = "9")));
        assert_eq!(server_count_label(7, 0), Some(phoenix_i18n::t!("app_profile.in_servers", n = "7")));
    }

    #[test]
    fn parses_a_directory_profile_like_the_client() {
        let v = json!({"id": "270904126974590976", "name": "Dank Memer", "icon": "ic", "is_monetized": true, "storefront_available": true, "flags": 10928128,
            "terms_of_service_url": "https://t", "privacy_policy_url": "https://p",
            "bot": {"id": "270904126974590976", "banner": "bn"},
            "install_params": {"permissions": "2147871808"},
            "categories": [{"id": 6, "name": "Jeux"}, {"id": 4, "name": "Divertissements"}],
            "directory_entry": {"guild_count": 8790000, "detailed_description": "# Hi", "supported_locales": ["en-US"],
                "carousel_items": [{"url": "https://a", "proxy_url": "https://pa"}, {"url": "https://b"}],
                "external_urls": [{"name": "Website", "url": "https://w"}],
                "popular_application_command_ids": ["2", "1"],
                "popular_application_commands": [{"id": "1", "name": "fish", "description": "f"}, {"id": "2", "name": "beg", "description": "b"}]}});
        let p = parse_profile(&v).unwrap();
        assert_eq!(p.banner.as_deref(), Some("https://cdn.discordapp.com/banners/270904126974590976/bn.png?size=1024"));
        assert_eq!(p.permissions, vec![10, 11, 13, 14, 15, 16, 6, 18, 31]);
        assert_eq!(p.commands.iter().map(|c| c.name.as_ref()).collect::<Vec<_>>(), ["beg", "fish"]);
        assert_eq!(p.images.iter().map(|c| c.as_ref()).collect::<Vec<_>>(), ["https://pa", "https://b"]);
        assert!(p.monetized && p.store && p.markdown && p.reads_messages && p.reads_members);
        assert_eq!(p.links.len(), 3);
        assert_eq!(p.links[0].0.as_ref(), "Website");
        let e = parse_profile(&json!({"id": "1", "name": "E", "flags": 537002498, "embedded_activity_config": {}, "directory_entry": {"short_description": "s"}})).unwrap();
        assert!(e.launchable && !e.markdown && !e.reads_messages && e.overview == "s" && e.permissions.is_empty());
    }

    #[test]
    fn every_requestable_permission_has_a_label() {
        for bit in PERMISSION_ORDER {
            assert!(!permission_label(bit).starts_with("gs.perm."), "no label for bit {bit}");
        }
        for bit in [41, 47, 53] {
            assert!(permission_label(bit).ends_with(&bit.to_string()));
        }
    }

    #[test]
    fn similar_apps_and_compact_counts() {
        let s = parse_similar(&json!({"applications": [{"id": "5", "name": "Tupperbox", "icon": "i", "categories": [{"name": "Jeux"}], "directory_entry": {"guild_count": 5440000, "short_description": "d"}}]}));
        assert_eq!(s[0].icon.as_deref(), Some("https://cdn.discordapp.com/app-icons/5/i.png?size=96"));
        assert_eq!((s[0].category.as_deref(), s[0].guild_count), (Some("Jeux"), Some(5440000)));
        assert_eq!(compact(353), "353");
        assert!(compact(8_790_000).starts_with("8"));
        assert!(compact(8_790_000).ends_with('M'));
        assert!(compact(1_700_000).contains('7'));
    }

    #[test]
    fn item_prices_come_from_the_published_listings_and_a_failure_is_asked_again() {
        let layout = json!({
            "subscriptions": [{"id": "1", "sku": {"id": "11", "name": {"default": "Perks"}}}],
            "otps": [{"id": "2", "sku": {"id": "22", "type": 3, "name": {"default": "Cache"}}}]
        });
        let listings = json!([{"id": "2", "summary": " ", "sku": {"id": "22", "name": "Cache", "price": {"amount": 1125, "currency": "eur", "currency_exponent": 2}}}]);
        let mut s = State::default();
        assert!(s.stores.begin(4) && s.listings.begin(4));
        s.store_loaded(4, Ok::<_, ()>(layout));
        s.listings_loaded(4, Err::<Value, ()>(()));
        let store = s.store(4).unwrap();
        assert_eq!((store.subscriptions.len(), store.items[0].amount), (1, None));
        assert!(!s.listings.begin(4));
        s.retry(4);
        assert!(s.listings.begin(4));
        assert_eq!(s.store(4).unwrap().subscriptions.len(), 1);
        s.listings_loaded(4, Ok::<_, ()>(listings));
        let item = &s.store(4).unwrap().items[0];
        assert_eq!((item.amount, item.currency.as_str()), (Some(1125), "eur"));
    }
}
