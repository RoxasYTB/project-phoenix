use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, img, prelude::*};
use serde_json::Value;

use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::a11y::A11yExt as _;
use phoenix_ui_kit::controls::{BtnKind, button};
use phoenix_ui_kit::tag::Tag as _;

use crate::app_directory::{AppProfileHost, Profile, cdn, icon, s, text, tk};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Benefit {
    pub name: SharedString,
    pub description: SharedString,
    pub emoji: Option<SharedString>,
    pub image: Option<SharedString>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub id: u64,
    pub sku: u64,
    pub name: SharedString,
    pub summary: SharedString,
    pub description: SharedString,
    pub image: Option<SharedString>,
    pub header: Option<SharedString>,
    pub amount: Option<i64>,
    pub currency: String,
    pub durable: bool,
    pub unpublished: bool,
    pub benefits: Vec<Benefit>,
}

impl Listing {
    pub fn price(&self) -> Option<SharedString> {
        self.amount.map(|a| money(a, &self.currency))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Storefront {
    pub subscriptions: Vec<Listing>,
    pub items: Vec<Listing>,
    pub server_subscriptions: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub name: SharedString,
    pub amount: i64,
    pub currency: String,
    pub interval: u64,
    pub count: u64,
    pub ids: Vec<u64>,
}

impl Plan {
    pub fn rate(&self) -> SharedString {
        let price = money(self.amount, &self.currency);
        match (self.interval, self.count) {
            (2, _) => phoenix_i18n::t!("app_profile.rate_year", price = price),
            (1, n) if n > 1 => phoenix_i18n::t!("app_profile.rate_months", price = price, n = n),
            _ => phoenix_i18n::t!("app_profile.rate_month", price = price),
        }
    }
}

const GUILD_SUBSCRIPTION_SKU: u64 = 1 << 7;
const USER_SUBSCRIPTION_SKU: u64 = 1 << 8;
const DURABLE_SKU: u64 = 2;
const CARD_MIN_W: f32 = 230.;
const CARD_GAP_X: f32 = 24.;
pub const DETAIL_W: f32 = 680.;

fn money(amount: i64, currency: &str) -> SharedString {
    let exponent = if matches!(currency, "jpy" | "krw") { 0 } else { 2 };
    phoenix_shop_ui::model::format_price(amount, exponent, currency).into()
}

fn id_of(v: &Value) -> Option<u64> {
    v.as_str()?.parse().ok()
}

pub fn parse_storefront(app: u64, v: &Value) -> Storefront {
    let asset = |a: &Value, size: u32| s(&a["id"]).map(|a| cdn(format!("app-assets/{app}/store/{a}.png?size={size}")));
    let listing = |l: &Value| {
        let sku = &l["sku"];
        let id = id_of(&l["id"])?;
        Some(Listing {
            id,
            sku: id_of(&sku["id"]).unwrap_or(id),
            name: s(&sku["name"]["default"]).or_else(|| s(&sku["name"]))?.into(),
            summary: s(&l["summary"]["default"]).or_else(|| s(&l["summary"])).unwrap_or_default().into(),
            description: s(&l["description"]["default"]).or_else(|| s(&l["description"])).unwrap_or_default().trim().to_owned().into(),
            image: asset(&l["thumbnail"], 256),
            header: asset(&l["header_background"], 512),
            amount: sku["price"]["amount"].as_i64().filter(|_| sku["price"]["currency"].is_string()),
            currency: s(&sku["price"]["currency"]).unwrap_or_default(),
            durable: sku["type"].as_u64() == Some(DURABLE_SKU),
            unpublished: l["published"].as_bool() == Some(false) || sku["available"].as_bool() == Some(false),
            benefits: l["benefits"]
                .as_array()
                .map(|b| {
                    b.iter()
                        .filter_map(|b| {
                            Some(Benefit {
                                name: s(&b["name"])?.into(),
                                description: s(&b["description"]).unwrap_or_default().into(),
                                emoji: s(&b["icon"]["emoji"]).or_else(|| s(&b["emoji_name"])).map(Into::into),
                                image: s(&b["icon"]["store_asset_id"]).map(|a| cdn(format!("app-assets/{app}/store/{a}.png?size=64"))),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
    };
    let list = |key: &str| v[key].as_array().map(|l| l.iter().filter_map(listing).collect()).unwrap_or_default();
    Storefront {
        subscriptions: list("subscriptions"),
        items: list("otps"),
        server_subscriptions: v["subscriptions"].as_array().is_some_and(|l| l.iter().any(|x| x["sku"]["flags"].as_u64().is_some_and(|f| f & GUILD_SUBSCRIPTION_SKU != 0 && f & USER_SUBSCRIPTION_SKU == 0))),
    }
}

pub fn price_items(store: &mut Storefront, listings: &Value) {
    let Some(listings) = listings.as_array() else { return };
    for item in &mut store.items {
        let price = listings.iter().map(|l| &l["sku"]).find(|k| id_of(&k["id"]) == Some(item.sku)).map(|k| &k["price"]);
        if let Some((amount, currency)) = price.and_then(|p| Some((p["amount"].as_i64()?, s(&p["currency"])?))) {
            item.amount = Some(amount);
            item.currency = currency;
        }
    }
}

pub fn parse_plan(v: &Value) -> Option<Plan> {
    let ids: Vec<u64> = v.as_array()?.iter().filter_map(|p| id_of(&p["id"])).collect();
    v.as_array()?
        .iter()
        .filter_map(|p| {
            Some(Plan {
                name: s(&p["name"]).unwrap_or_default().into(),
                amount: p["price"].as_i64()?,
                currency: s(&p["currency"])?,
                interval: p["interval"].as_u64()?,
                count: p["interval_count"].as_u64().unwrap_or(1),
                ids: ids.clone(),
            })
        })
        .min_by_key(|p| (p.interval != 1, p.interval, p.count))
}

const SUBSCRIPTION_CANCELED: u64 = 3;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppSubscription {
    pub plans: Vec<u64>,
    pub upcoming: Vec<u64>,
    pub period_end: Option<chrono::NaiveDate>,
    pub canceled: bool,
}

pub fn parse_app_subscriptions(v: &Value) -> Vec<AppSubscription> {
    let plans = |items: &Value| items.as_array().map(|l| l.iter().filter_map(|i| id_of(&i["plan_id"])).collect::<Vec<_>>()).unwrap_or_default();
    v.as_array()
        .or_else(|| v["subscriptions"].as_array())
        .map(|l| {
            l.iter()
                .filter_map(|sub| {
                    let status = sub["status"].as_u64().filter(|s| matches!(s, 1..=SUBSCRIPTION_CANCELED))?;
                    Some(AppSubscription {
                        plans: plans(&sub["items"]),
                        upcoming: plans(&sub["renewal_mutations"]["items"]),
                        period_end: sub["current_period_end"].as_str().and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok()).map(|d| d.with_timezone(&chrono::Local).date_naive()),
                        canceled: status == SUBSCRIPTION_CANCELED,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubState {
    #[default]
    Available,
    Upcoming,
    Subscribed,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubNote {
    Until(chrono::NaiveDate),
    Starts(chrono::NaiveDate),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    pub state: SubState,
    pub note: Option<SubNote>,
}

pub fn standing(listing: &Listing, tier: &[u64], group: &[u64], subs: &[AppSubscription], personal: bool) -> Standing {
    let any = |a: &[u64], b: &[u64]| a.iter().any(|p| b.contains(p));
    let current = subs.iter().find(|s| any(&s.plans, group));
    let change = subs.iter().find(|s| any(&s.upcoming, group));
    let is_current = current.is_some_and(|s| any(&s.plans, tier));
    let is_next = change.is_some_and(|s| any(&s.upcoming, tier));
    let canceled = current.is_some_and(|s| s.canceled);
    let state = if listing.unpublished {
        SubState::Unavailable
    } else if personal && is_current {
        SubState::Subscribed
    } else if personal && is_next && !canceled {
        SubState::Upcoming
    } else {
        SubState::Available
    };
    let changes = change.is_some_and(|c| current.is_none_or(|s| c.upcoming.iter().any(|p| !s.plans.contains(p))));
    let note = current.and_then(|s| s.period_end).filter(|_| changes).and_then(|end| {
        if is_current {
            Some(SubNote::Until(end))
        } else {
            (is_next && !canceled).then_some(SubNote::Starts(end))
        }
    });
    Standing { state, note }
}

pub fn parse_owned(v: &Value, now: &str) -> Vec<u64> {
    v.as_array()
        .map(|l| {
            l.iter()
                .filter(|e| e["ends_at"].as_str().is_none_or(|t| t.get(..19).is_none_or(|t| t > now)))
                .filter_map(|e| id_of(&e["sku_id"]))
                .collect()
        })
        .unwrap_or_default()
}

pub fn columns(width: f32) -> u16 {
    ((width + CARD_GAP_X) / (CARD_MIN_W + CARD_GAP_X)).floor().max(1.) as u16
}

pub fn by_price(list: &[Listing], price: impl Fn(&Listing) -> i64) -> Vec<&Listing> {
    let mut out: Vec<&Listing> = list.iter().collect();
    out.sort_by_key(|l| price(l));
    out
}

fn section_title(title: SharedString, glyph: Option<&'static str>) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(z(8.))
        .children(glyph.map(|g| icon(g, 20., tk(idx::INTERACTIVE_TEXT_DEFAULT))))
        .child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), title))
}

fn grid(cols: u16) -> gpui::Div {
    div().grid().grid_cols(cols).gap_x(z(CARD_GAP_X)).gap_y(z(16.))
}

fn purchase<H: AppProfileHost>(id: impl Into<gpui::ElementId>, label: SharedString, enabled: bool, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let l = label.clone();
    button(id, label, BtnKind::Primary)
        .when(!enabled, |d| d.opacity(0.5).cursor_not_allowed())
        .on_click(cx.listener(move |a, _, _, cx| {
            cx.stop_propagation();
            if enabled {
                a.app_profile_stub(&l, cx);
            }
        }))
}

fn subscribe_label(plan: Option<&Plan>) -> SharedString {
    plan.map_or_else(|| phoenix_i18n::t!("app_profile.subscribe"), |p| phoenix_i18n::t!("app_profile.subscribe_for", rate = p.rate()))
}

fn subscribe_button<H: AppProfileHost>(id: impl Into<gpui::ElementId>, state: SubState, plan: Option<&Plan>, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let rate = || plan.map(|p| p.rate()).unwrap_or_default();
    match state {
        SubState::Available => purchase(id, subscribe_label(plan), true, cx),
        SubState::Upcoming => purchase(id, phoenix_i18n::t!("app_profile.sub_upcoming", rate = rate()), false, cx),
        SubState::Subscribed => purchase(id, phoenix_i18n::t!("app_profile.sub_current", rate = rate()), false, cx),
        SubState::Unavailable => purchase(id, phoenix_i18n::t!("app_profile.sub_unavailable"), false, cx),
    }
}

fn benefit_glyph(b: &Benefit) -> gpui::Div {
    let glyph = div().size(z(24.)).flex_none().text_size(z(20.)).line_height(z(24.));
    match (&b.image, &b.emoji) {
        (Some(u), _) => glyph.child(img(u.clone()).size(z(24.)).object_fit(gpui::ObjectFit::Cover)),
        (None, Some(e)) => glyph.child(phoenix_media::emoji::emoji_element(e, f32::from(z(22.)))),
        _ => glyph,
    }
}

fn benefit_line(b: &Benefit) -> gpui::Div {
    div().w_full().flex().items_center().gap(z(16.)).child(benefit_glyph(b)).child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), b.name.clone()).min_w_0())
}

fn benefit_row(b: &Benefit) -> gpui::Div {
    div().w_full().flex().gap(z(16.)).child(benefit_glyph(b)).child(
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), b.name.clone()))
            .when(!b.description.is_empty(), |d| d.child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), b.description.clone()))),
    )
}

fn card_shell(id: (&'static str, u64), label: SharedString, clickable: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .min_w_0()
        .mr(z(-2.))
        .flex()
        .flex_col()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(tk(idx::CARD_BACKGROUND_DEFAULT))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .when(clickable, |d| d.cursor_pointer().hover(|s| s.border_color(tk(idx::BORDER_STRONG))).a11y_button(move || label.clone()))
}

fn subscription_card<H: AppProfileHost>(app: u64, l: &Listing, plan: Option<&Plan>, standing: Standing, cx: &mut Context<H>) -> AnyElement {
    let art = div().size(z(80.)).flex_none().rounded(z(12.)).overflow_hidden().bg(tk(idx::BRAND_500)).flex().items_center().justify_center();
    let art = match l.image.clone() {
        Some(u) => art.child(img(u).size(z(80.)).rounded(z(12.)).object_fit(gpui::ObjectFit::Cover)),
        None => art.child(icon("gift", 48., gpui::white())),
    };
    let body = div()
        .p(z(16.))
        .flex()
        .flex_col()
        .items_center()
        .gap(z(16.))
        .child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), l.summary.clone()).w_full().text_center())
        .child(art)
        .child(subscribe_button(("app-store-subscribe", l.id), standing.state, plan, cx).w_full())
        .children(standing.note.map(|n| {
            let t = match n {
                SubNote::Until(d) => phoenix_i18n::t!("app_profile.sub_until", date = phoenix_i18n::short_month_day(d)),
                SubNote::Starts(d) => phoenix_i18n::t!("app_profile.sub_starts", date = phoenix_i18n::short_month_day(d)),
            };
            text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), t).w_full().text_center().node("text", move || format!("app-store-note-{}", l.sku))
        }))
        .when(!l.description.is_empty(), |d| d.child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), l.description.clone()).w_full().text_center().overflow_hidden().text_ellipsis().line_clamp(2)));
    let shown = if standing.note.is_some() { 4 } else { 5 };
    let benefits = (!l.benefits.is_empty()).then(|| {
        let mut list = div()
            .flex_1()
            .p(z(16.))
            .bg(tk(idx::BACKGROUND_BASE_LOWER))
            .flex()
            .flex_col()
            .gap(z(12.))
            .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!("app_profile.benefits")));
        for b in l.benefits.iter().take(shown) {
            list = list.child(benefit_line(b));
        }
        list.when(l.benefits.len() > shown, |d| d.child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_SUBTLE), phoenix_i18n::t!("app_profile.more_benefits", n = l.benefits.len() - shown))))
    });
    let sku = l.sku;
    let clickable = !l.benefits.is_empty();
    card_shell(("app-store-sub", l.id), l.summary.clone(), clickable)
        .debug_selector(move || format!("app-store-sub-{sku}"))
        .when(clickable, |d| d.on_click(cx.listener(move |a, _, window, cx| a.app_profile_open_listing(app, sku, window, cx))))
        .child(body)
        .children(benefits)
        .into_any_element()
}

fn availability(l: &Listing, owned: bool) -> Option<SharedString> {
    l.durable.then(|| if owned { phoenix_i18n::t!("app_profile.available_none") } else { phoenix_i18n::t!("app_profile.available_one") })
}

fn item_button<H: AppProfileHost>(id: impl Into<gpui::ElementId>, l: &Listing, owned: bool, price: SharedString, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    if l.durable && owned {
        purchase(id, phoenix_i18n::t!("app_profile.owned"), false, cx)
    } else {
        purchase(id, phoenix_i18n::t!("app_profile.buy_for", price = price), true, cx)
    }
}

fn item_card<H: AppProfileHost>(app: u64, l: &Listing, owned: bool, price: SharedString, cx: &mut Context<H>) -> AnyElement {
    let header = div().w_full().h(z(187.)).bg(tk(idx::BRAND_400)).flex().items_center().justify_center().overflow_hidden();
    let header = match l.header.clone().or_else(|| l.image.clone()) {
        Some(u) => header.child(img(u).size_full().object_fit(gpui::ObjectFit::Cover)),
        None => header.child(icon("gift", 80., gpui::white())),
    };
    let details = div()
        .flex_1()
        .p(z(16.))
        .flex()
        .flex_col()
        .gap(z(10.))
        .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), l.name.clone()))
        .when(!l.description.is_empty(), |d| d.child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_MUTED), l.description.clone()).h(z(36.)).overflow_hidden().text_ellipsis().line_clamp(2)));
    let footer = div()
        .p(z(16.))
        .border_t_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .flex()
        .items_center()
        .justify_between()
        .gap(z(8.))
        .child(text(14., 18., FontWeight::NORMAL, tk(idx::INTERACTIVE_TEXT_DEFAULT), availability(l, owned).unwrap_or_default()))
        .child(item_button(("app-store-buy", l.id), l, owned, price, cx));
    let sku = l.sku;
    let clickable = !l.description.is_empty();
    card_shell(("app-store-item", l.id), l.name.clone(), clickable)
        .debug_selector(move || format!("app-store-item-{sku}"))
        .when(clickable, |d| d.on_click(cx.listener(move |a, _, window, cx| a.app_profile_open_listing(app, sku, window, cx))))
        .child(header)
        .child(details)
        .child(footer)
        .into_any_element()
}

pub fn legal<H: AppProfileHost>(p: &Profile, cx: &mut Context<H>) -> Option<AnyElement> {
    let link = |id: &'static str, label: SharedString, url: SharedString, cx: &mut Context<H>| {
        let l = label.clone();
        div()
            .id(id)
            .text_color(tk(idx::TEXT_LINK))
            .cursor_pointer()
            .a11y_button(move || l.clone())
            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
            .child(label)
    };
    if p.terms.is_none() && p.privacy.is_none() {
        return None;
    }
    let mut row = div().w_full().flex().flex_wrap().justify_center().gap(z(4.)).text_size(z(14.)).line_height(z(18.)).text_color(tk(idx::TEXT_STRONG)).child(phoenix_i18n::t!("app_profile.legal_view"));
    if let Some(u) = p.terms.clone() {
        row = row.child(link("app-store-terms", phoenix_i18n::t!("app_profile.legal_terms"), u, cx));
    }
    if p.terms.is_some() && p.privacy.is_some() {
        row = row.child(phoenix_i18n::t!("app_profile.legal_and"));
    }
    if let Some(u) = p.privacy.clone() {
        row = row.child(link("app-store-privacy", phoenix_i18n::t!("app_profile.legal_privacy"), u, cx));
    }
    Some(row.into_any_element())
}

pub fn store_standing(store: &Storefront, l: &Listing, tier: Option<&Plan>, plan: &impl Fn(u64) -> Option<Plan>, subs: &[AppSubscription]) -> Standing {
    let group: Vec<u64> = store.subscriptions.iter().filter_map(|s| plan(s.sku)).flat_map(|p| p.ids).collect();
    standing(l, tier.map_or(&[], |p| p.ids.as_slice()), &group, subs, !store.server_subscriptions)
}

pub fn tab<H: AppProfileHost>(p: &Profile, store: &Storefront, plan: impl Fn(u64) -> Option<Plan>, subs: &[AppSubscription], owned: &[u64], cols: u16, cx: &mut Context<H>) -> AnyElement {
    let mut out = div().flex().flex_col().gap(z(32.));
    if !store.subscriptions.is_empty() {
        let (key, glyph) = if store.server_subscriptions { ("app_profile.store_server_subs", "server/server") } else { ("app_profile.store_user_subs", "user") };
        let mut g = grid(cols);
        for l in by_price(&store.subscriptions, |l| plan(l.sku).map(|p| p.amount).or(l.amount).unwrap_or(0)) {
            let tier = plan(l.sku);
            let standing = store_standing(store, l, tier.as_ref(), &plan, subs);
            g = g.child(subscription_card(p.id, l, tier.as_ref(), standing, cx));
        }
        out = out.child(div().flex().flex_col().gap(z(16.)).child(section_title(phoenix_i18n::t!(key), Some(glyph))).child(g));
    }
    let items: Vec<(&Listing, SharedString)> = store.items.iter().filter_map(|l| Some((l, l.price()?))).collect();
    if !items.is_empty() {
        let mut g = grid(cols);
        for (l, price) in items {
            g = g.child(item_card(p.id, l, owned.contains(&l.sku), price, cx));
        }
        out = out.child(div().flex().flex_col().gap(z(16.)).child(section_title(phoenix_i18n::t!("app_profile.store_items"), None)).child(g));
    }
    out.children(legal(p, cx)).into_any_element()
}

pub struct Detail<'a> {
    pub profile: &'a Profile,
    pub listing: &'a Listing,
    pub subscription: Option<bool>,
    pub plan: Option<Plan>,
    pub owned: bool,
    pub state: SubState,
}

pub fn detail_card<H: AppProfileHost>(d: Detail, cx: &mut Context<H>) -> AnyElement {
    let l = d.listing;
    let art: AnyElement = if d.subscription.is_some() { l.image.clone() } else { l.header.clone().or_else(|| l.image.clone()) }.map_or_else(
        || icon("gift", 96., tk(idx::TEXT_MUTED)).into_any_element(),
        |u| img(u).max_w(z(DETAIL_W * 0.595)).h(z(if d.subscription.is_some() { 160. } else { 220. })).rounded(z(8.)).object_fit(gpui::ObjectFit::Contain).into_any_element(),
    );
    let header = div().w_full().h(z(260.)).mb(z(24.)).overflow_hidden().bg(tk(idx::BACKGROUND_BASE_LOWEST)).flex().items_center().justify_center().child(art);
    let tag = match d.subscription {
        Some(user) => Some((if user { "user" } else { "server/server" }, if user { phoenix_i18n::t!("app_profile.personal_sub") } else { phoenix_i18n::t!("app_profile.server_sub") })),
        None => availability(l, d.owned).map(|t| ("gift", t)),
    };
    let title = d.plan.as_ref().filter(|p| d.subscription.is_some() && !p.name.is_empty()).map(|p| p.name.clone()).unwrap_or_else(|| if d.subscription.is_some() { l.summary.clone() } else { l.name.clone() });
    let mut details = div()
        .px(z(16.))
        .flex()
        .flex_col()
        .gap(z(8.))
        .children(tag.map(|(glyph, t)| {
            div().flex().child(div().px(z(8.)).py(z(2.)).rounded(z(12.)).bg(tk(idx::BACKGROUND_BASE_LOWEST)).flex().items_center().gap(z(4.)).child(icon(glyph, 12., tk(idx::INTERACTIVE_TEXT_DEFAULT))).child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_STRONG), t)))
        }))
        .child(text(24., 30., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), title))
        .when(!l.description.is_empty(), |d| d.child(text(16., 20., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), l.description.clone())));
    if d.subscription.is_some() && !l.benefits.is_empty() {
        let mut list = div().mt(z(8.)).pt(z(16.)).border_t_1().border_color(tk(idx::BORDER_SUBTLE)).flex().flex_col().gap(z(16.)).child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!("app_profile.benefits")));
        for b in &l.benefits {
            list = list.child(benefit_row(b));
        }
        details = details.child(list);
    }
    let close = cx.listener(|a, _, _, cx| a.app_profile_close_listing(cx));
    let head = div()
        .flex_none()
        .px(z(16.))
        .py(z(12.))
        .flex()
        .items_center()
        .gap(z(8.))
        .children(d.profile.icon.clone().map(|u| img(u).size(z(24.)).rounded_full()))
        .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), d.profile.name.clone()).flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap())
        .child(
            div()
                .id("app-store-detail-close")
                .size(z(32.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .a11y_button(|| phoenix_i18n::t!("common.close"))
                .debug_selector(|| "app-store-detail-close".into())
                .on_click(close)
                .child(icon("close", 20., tk(idx::INTERACTIVE_TEXT_DEFAULT))),
        );
    let mut legal_links = div().flex_1().min_w_0().flex().items_center().gap(z(4.)).text_size(z(14.)).line_height(z(18.));
    let links = [(d.profile.terms.clone(), phoenix_i18n::t!("app_profile.terms"), "app-store-detail-terms"), (d.profile.privacy.clone(), phoenix_i18n::t!("app_profile.privacy"), "app-store-detail-privacy")];
    let mut shown = 0;
    for (url, label, id) in links {
        let Some(url) = url else { continue };
        if shown > 0 {
            legal_links = legal_links.child(div().text_color(tk(idx::TEXT_STRONG)).child("\u{2022}"));
        }
        shown += 1;
        legal_links = legal_links.child(div().id(id).text_color(tk(idx::TEXT_LINK)).cursor_pointer().on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url))).child(label));
    }
    if shown == 0 {
        legal_links = legal_links.child(text(12., 16., FontWeight::NORMAL, tk(idx::TEXT_STRONG), phoenix_i18n::t!("app_profile.no_legal")).min_w_0());
    }
    let link = format!("https://discord.com/discovery/applications/{}/store/{}", d.profile.id, l.sku);
    let copy = div()
        .id("app-store-detail-copy")
        .size(z(40.))
        .flex_none()
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_SUBTLE)))
        .a11y_button(|| phoenix_i18n::t!("app_profile.copy_link"))
        .on_click(cx.listener(move |_, _, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.clone()))))
        .child(icon("link", 16., tk(idx::INTERACTIVE_TEXT_DEFAULT)));
    let buy = match d.subscription {
        Some(_) => Some(subscribe_button("app-store-detail-subscribe", d.state, d.plan.as_ref(), cx)),
        None => l.price().map(|p| item_button("app-store-detail-buy", l, d.owned, p, cx)),
    };
    let footer = div().flex_none().p(z(16.)).flex().items_center().gap(z(12.)).child(legal_links).child(copy).children(buy);
    div()
        .w(z(DETAIL_W))
        .max_h(z(720.))
        .flex()
        .flex_col()
        .rounded(z(12.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .child(head)
        .child(div().id("app-store-detail-body").flex_shrink_1().min_h_0().overflow_y_scroll().pb(z(24.)).bg(tk(idx::BACKGROUND_BASE_LOWER)).child(header).child(details))
        .child(footer)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_held_subscription_disables_its_tier_and_dates_the_change() {
        let day = |d| chrono::NaiveDate::from_ymd_opt(2030, 1, d).unwrap();
        let subs = parse_app_subscriptions(&json!([
            {"status": 1, "current_period_end": "2030-01-12T12:00:00+00:00", "items": [{"plan_id": "111"}], "renewal_mutations": {"items": [{"plan_id": "121"}]}},
            {"status": 4, "items": [{"plan_id": "999"}]}
        ]));
        assert_eq!(subs.len(), 1);
        let listing = Listing::default();
        let group = [111, 121, 131];
        let held = |tier: u64, personal| standing(&listing, &[tier], &group, &subs, personal);
        assert_eq!(held(111, true), Standing { state: SubState::Subscribed, note: Some(SubNote::Until(day(12))) });
        assert_eq!(held(121, true), Standing { state: SubState::Upcoming, note: Some(SubNote::Starts(day(12))) });
        assert_eq!(held(131, true), Standing::default());
        assert_eq!(held(111, false).state, SubState::Available);
        let canceled = [AppSubscription { canceled: true, upcoming: Vec::new(), ..subs[0].clone() }];
        assert_eq!(standing(&listing, &[111], &group, &canceled, true), Standing { state: SubState::Subscribed, note: None });
        let gone = Listing { unpublished: true, ..Listing::default() };
        assert_eq!(standing(&gone, &[131], &group, &[], true).state, SubState::Unavailable);
    }

    #[test]
    fn storefront_keeps_what_the_cards_and_sheets_show() {
        let store = parse_storefront(4, &json!({
            "subscriptions": [{"id": "1", "summary": {"default": "Perks"}, "description": {"default": " All of it "}, "thumbnail": {"id": "7"},
                "benefits": [{"name": "Plot", "description": "More", "icon": {"type": 2, "emoji": "x"}}], "sku": {"id": "11", "name": "Gold", "flags": 128, "type": 5}}],
            "otps": [{"id": "2", "summary": {"default": "Coins"}, "header_background": {"id": "77"}, "sku": {"id": "22", "name": "Pack", "type": 2, "price": {"amount": 199, "currency": "eur"}}}]
        }));
        assert!(store.server_subscriptions);
        let sub = &store.subscriptions[0];
        assert_eq!((sub.sku, sub.summary.as_ref(), sub.description.as_ref(), sub.benefits.len()), (11, "Perks", "All of it", 1));
        let item = &store.items[0];
        assert_eq!(item.header.as_deref(), Some("https://cdn.discordapp.com/app-assets/4/store/77.png?size=512"));
        assert!(item.durable && item.price().is_some_and(|p| p.contains("99")));
        assert_eq!(parse_storefront(4, &Value::Null), Storefront::default());
    }

    #[test]
    fn the_monthly_plan_wins_and_expired_entitlements_do_not_count() {
        let plan = parse_plan(&json!([
            {"name": "Year", "price": 4999, "currency": "eur", "interval": 2, "interval_count": 1},
            {"name": "Quarter", "price": 1399, "currency": "eur", "interval": 1, "interval_count": 3},
            {"name": "Month", "price": 499, "currency": "eur", "interval": 1, "interval_count": 1}
        ]))
        .unwrap();
        assert_eq!(plan.name.as_ref(), "Month");
        assert!(plan.rate().contains("99"));
        assert_eq!(parse_plan(&json!([])), None);
        let owned = parse_owned(&json!([{"sku_id": "1"}, {"sku_id": "2", "ends_at": "2020-01-01T00:00:00+00:00"}, {"sku_id": "3", "ends_at": "2099-01-01T00:00:00+00:00"}]), "2026-12-28T00:00:00");
        assert_eq!(owned, [1, 3]);
    }

    #[test]
    fn the_grid_fills_like_the_client_one() {
        assert_eq!([columns(100.), columns(483.), columns(484.), columns(740.)], [1, 1, 2, 3]);
    }

    #[test]
    fn a_real_store_layout_keeps_its_cards_though_names_are_localized() {
        let name = |n: &str| json!({"default": n});
        let store = parse_storefront(4, &json!({
            "subscriptions": [{"id": "11", "summary": name("Elite"), "description": name("All of it"), "published": true, "thumbnail": {"id": "7"},
                "benefits": [{"id": "1", "name": "Plot", "description": "More", "icon": {"type": 2, "emoji": "x"}}],
                "sku": {"id": "11", "type": 5, "flags": 260, "name": name("Elite Memer")}}],
            "otps": [{"id": "2", "summary": name(" "), "description": name(" 1,000 Gems"), "published": true, "header_background": {"id": "77"}, "benefits": [],
                "sku": {"id": "22", "type": 3, "flags": 4, "price_tier": 1199, "name": name("Creator's Cache")}}],
            "subscription_plans": []
        }));
        assert_eq!((store.subscriptions.len(), store.items.len()), (1, 1));
        assert_eq!((store.subscriptions[0].summary.as_ref(), store.items[0].name.as_ref()), ("Elite", "Creator's Cache"));
        assert!(!store.server_subscriptions);
    }
}
