use std::cell::Cell;

use gpui::{AnyElement, Context, FontWeight, IntoElement, ObjectFit, ParentElement, SharedString, Styled, div, img, prelude::*};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::a11y::A11yExt as _;
use phoenix_ui_kit::controls::{BtnKind, button};
use phoenix_ui_kit::tag::Tag as _;

use crate::game_shop::{Item, store_asset, store_video};
use crate::host::ShopHost;
use crate::model::format_price;
use crate::page::tk;

pub const MODAL_W: f32 = 1077.;
pub const MODAL_H: f32 = 562.;
pub const INFO_W: f32 = 328.;
pub const THUMB: f32 = 48.;
const MARGIN: f32 = 32.;

#[derive(Clone, Debug, PartialEq)]
pub struct Product {
    pub app: u64,
    pub logo: Option<u64>,
    pub item: Item,
}

thread_local! {
    static SELECTED: Cell<usize> = const { Cell::new(0) };
    static MUTED: Cell<bool> = const { Cell::new(true) };
    static OPENING: Cell<u64> = const { Cell::new(0) };
}

pub fn reset() {
    SELECTED.with(|s| s.set(0));
    MUTED.with(|m| m.set(true));
    OPENING.with(|o| o.set(o.get() + 1));
}

pub fn muted() -> bool {
    MUTED.with(Cell::get)
}

pub fn toggle_muted() {
    MUTED.with(|m| m.set(!m.get()));
}

pub fn share_link(app: u64, sku: u64, slug: &str) -> String {
    let link = format!("https://discord.com/shop?tab=game_shops&applicationId={app}&skuId={sku}");
    if slug.is_empty() { link } else { format!("{link}&slug={slug}") }
}

pub fn selected(len: usize) -> usize {
    Some(SELECTED.with(Cell::get)).filter(|i| *i < len).unwrap_or(0)
}

pub fn width(viewport_w: f32) -> f32 {
    if viewport_w > 0. { MODAL_W.min(viewport_w - MARGIN) } else { MODAL_W }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrbsAction {
    Hidden,
    Redeem(u64),
    EarnMore,
}

pub fn orbs_action(item: &Item, balance: Option<u64>) -> OrbsAction {
    match item.orbs {
        Some(o) if o.can_redeem(balance) => OrbsAction::Redeem(o.amount),
        Some(o) if balance.is_some_and(|b| b < o.amount) => OrbsAction::EarnMore,
        _ => OrbsAction::Hidden,
    }
}

fn text(size: f32, line: f32, weight: FontWeight, color: usize, t: SharedString) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(tk(color)).child(t)
}

fn header_button(id: &'static str, icon: &'static str, color: gpui::Hsla) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .size(z(42.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .occlude()
        .bg(tk(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT))
        .border_1()
        .border_color(tk(idx::CONTROL_OVERLAY_SECONDARY_BORDER_DEFAULT))
        .hover(|s| s.bg(tk(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_HOVER)))
        .node("button", move || id.into())
        .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(20.)).text_color(color))
}

pub fn unavailable<H: ShopHost>(app: &mut H, cx: &mut Context<H>) {
    app.toast(phoenix_i18n::t!("game_shop.buy_unavailable"), cx);
}

fn thumbnails<H: ShopHost>(p: &Product, at: usize, cx: &mut Context<H>) -> gpui::Div {
    div().flex().flex_wrap().gap(z(10.)).children(p.item.media.iter().enumerate().map(|(i, m)| {
        let art = m.thumbnail.unwrap_or(m.asset);
        let label = m.label.clone();
        div()
            .id(("game-pdp-thumb", i))
            .size(z(THUMB))
            .rounded(z(8.))
            .overflow_hidden()
            .when(i == at, |d| d.border_2().border_color(tk(idx::BORDER_STRONG)).p(z(2.)))
            .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
            .cursor_pointer()
            .node("button", move || format!("game-pdp-thumb-{i}"))
            .child(img(store_asset(p.app, art, 128)).size_full().when(i == at, |d| d.rounded(z(4.))).object_fit(ObjectFit::Cover))
            .a11y_button(move || label.clone())
            .on_click(cx.listener(move |_, _, _, cx| {
                SELECTED.with(|s| s.set(i));
                cx.notify();
            }))
    }))
}

fn details(p: &Product, at: usize) -> Vec<AnyElement> {
    let media = p.item.media.get(at);
    let label = |m: &crate::game_shop::Media| {
        (!m.label.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .children(m.label_icon.map(|a| img(store_asset(p.app, a, 32)).size(z(16.)).flex_none()))
                .child(text(12., 16., FontWeight::MEDIUM, idx::TEXT_SUBTLE, m.label.clone()))
        })
    };
    let item_block = |title: SharedString, body: SharedString, m: Option<&crate::game_shop::Media>| {
        div()
            .flex()
            .flex_col()
            .when(!title.is_empty(), |d| d.child(text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG, title.clone())))
            .children(m.and_then(label))
            .when(!body.is_empty(), |d| d.child(text(14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE, body.clone())))
    };
    if p.item.media.len() > 1 {
        let head = div()
            .px(z(24.))
            .flex()
            .flex_col()
            .gap(z(8.))
            .child(text(20., 24., FontWeight::SEMIBOLD, idx::TEXT_STRONG, p.item.name.clone()))
            .child(text(14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE, p.item.description.clone()));
        let below = media.map(|m| item_block(m.title.clone(), m.description.clone(), Some(m)).px(z(24.)).py(z(16.)).gap(z(4.)).into_any_element());
        std::iter::once(head.into_any_element()).chain(below).collect()
    } else {
        vec![item_block(p.item.name.clone(), p.item.description.clone(), media).px(z(24.)).gap(z(8.)).into_any_element()]
    }
}

fn actions<H: ShopHost>(balance: Option<u64>, p: &Product, cx: &mut Context<H>) -> gpui::Div {
    let fiat = p.item.price.as_ref().map(|p| format_price(p.0, p.1, &p.2));
    let orbs = orbs_action(&p.item, balance);
    let redeemable = matches!(orbs, OrbsAction::Redeem(_));
    let price_row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(z(4.))
        .children(fiat.clone().map(|f| text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG, f.into()).node("text", || "game-pdp-price".into())))
        .children(p.item.orbs.map(|o| {
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(gpui::svg().path(phoenix_theme::icons::path("orbs")).size(z(16.)).text_color(tk(idx::TEXT_STRONG)))
                .child(text(16., 20., FontWeight::SEMIBOLD, if redeemable { idx::TEXT_STRONG } else { idx::TEXT_MUTED }, o.amount.to_string().into()))
        }));
    let buy_label: SharedString = match &fiat {
        Some(f) => phoenix_i18n::t!("shop.buy_for", price = f.clone()),
        None => phoenix_i18n::t!("shop.buy"),
    };
    let orbs_button = match orbs {
        OrbsAction::Hidden => None,
        OrbsAction::Redeem(amount) => Some(
            button("game-pdp-redeem", SharedString::default(), BtnKind::Primary)
                .w_full()
                .child(crate::game_shop::redeem_label(amount))
                .a11y_button(move || phoenix_i18n::t!("game_shop.redeem_orbs_label", price = amount.to_string()))
                .on_click(cx.listener(|a, _, _, cx| unavailable(a, cx))),
        ),
        OrbsAction::EarnMore => Some(button("game-pdp-earn", phoenix_i18n::t!("game_shop.earn_orbs"), BtnKind::Secondary).w_full().on_click(cx.listener(|a, _, _, cx| {
            a.close_modal(cx);
            a.open_quests_home(cx);
        }))),
    };
    let (first, second) = if redeemable { (orbs_button, None) } else { (None, orbs_button) };
    div()
        .flex_none()
        .px(z(24.))
        .pt(z(12.))
        .pb(z(24.))
        .flex()
        .flex_col()
        .gap(z(8.))
        .border_t_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_SUBTLE, phoenix_i18n::t!("game_shop.in_game_item")).node("text", || "game-pdp-kind".into()))
                .child(price_row),
        )
        .children(first)
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(8.))
                .child(button("game-pdp-buy", buy_label, if redeemable { BtnKind::Secondary } else { BtnKind::Primary }).flex_1().min_w_0().on_click(cx.listener(|a, _, _, cx| unavailable(a, cx))))
                .child(
                    button("game-pdp-gift", SharedString::default(), BtnKind::Secondary)
                        .flex_none()
                        .min_w(z(0.))
                        .w(z(42.))
                        .h(z(42.))
                        .px(z(0.))
                        .a11y_button(|| phoenix_i18n::t!("nitro.gift"))
                        .child(gpui::svg().path(phoenix_theme::icons::path("gift")).size(z(20.)).text_color(tk(idx::TEXT_DEFAULT)))
                        .on_click(cx.listener(|a, _, _, cx| unavailable(a, cx))),
                ),
        )
        .children(second)
}

pub fn render<H: ShopHost>(app: &H, p: &Product, cx: &mut Context<H>) -> AnyElement {
    let balance = crate::page::orbs_balance(app, cx);
    let at = selected(p.item.media.len());
    let w = width(phoenix_ui_kit::viewport::viewport_w_css());
    let info = div()
        .w(z(INFO_W))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .child(div().flex_none().p(z(24.)).h(z(83.)).children(p.logo.map(|a| img(store_asset(p.app, a, 256)).h(z(32.)))))
        .child(
            div()
                .id("game-pdp-info")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(div().flex_1())
                .children(p.item.exclusive.then(|| {
                    div().px(z(24.)).mb(z(16.)).flex().child(
                        text(12., 16., FontWeight::SEMIBOLD, idx::TEXT_STRONG, phoenix_i18n::t!("game_shop.exclusive"))
                            .px(z(8.))
                            .rounded_full()
                            .bg(tk(idx::BACKGROUND_BRAND)),
                    )
                }))
                .map(|d| {
                    let mut blocks = details(p, at).into_iter();
                    let first = blocks.next();
                    d.children(first)
                        .when(p.item.media.len() > 1, |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .px(z(24.))
                                    .pt(z(24.))
                                    .flex()
                                    .flex_col()
                                    .gap(z(8.))
                                    .child(text(12., 16., FontWeight::SEMIBOLD, idx::TEXT_SUBTLE, phoenix_i18n::t!("game_shop.contents")))
                                    .child(thumbnails(p, at, cx)),
                            )
                        })
                        .children(blocks)
                })
                .child(div().flex_1()),
        )
        .child(actions(balance, p, cx));
    let wished = crate::page::wished(p.item.sku);
    let (sku, current) = (p.item.sku, wished.clone());
    let media = p.item.media.get(at);
    let art = media.map(|m| m.asset).or(p.item.card_image);
    let video = media.filter(|m| m.video).and_then(|m| {
        let (src, poster) = (store_video(p.app, m.asset), store_asset(p.app, m.asset, 1024));
        let key: SharedString = format!("game-pdp-video-{}", m.asset).into();
        H::product_video(key, src, poster, muted(), OPENING.with(Cell::get), cx)
    });
    let buttons = div()
        .absolute()
        .top(z(16.))
        .right(z(16.))
        .flex()
        .gap(z(12.))
        .child(
            header_button("game-pdp-wishlist", if wished.is_some() { "heart" } else { "heart-outline" }, if wished.is_some() { gpui::rgb(crate::model::WISH_PINK).into() } else { gpui::white() })
                .a11y_button(|| phoenix_i18n::t!("a11y.wishlist"))
                .on_click(cx.listener(move |a, _, _, cx| a.write_wish(sku, current.as_ref(), cx))),
        )
        .child({
            let link = share_link(p.app, p.item.sku, &p.item.slug);
            header_button("game-pdp-share", "chat/forwarded", gpui::white()).a11y_button(|| phoenix_i18n::t!("game_shop.share_link")).on_click(cx.listener(move |a, _, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.clone()));
                a.toast(phoenix_i18n::t!("viewer.link_copied"), cx);
            }))
        })
        .children(video.is_some().then(|| {
            let off = muted();
            header_button("game-pdp-mute", if off { "volume-off" } else { "speaker" }, gpui::white())
                .a11y_button(move || if off { phoenix_i18n::t!("game_shop.unmute") } else { phoenix_i18n::t!("game_shop.mute") })
                .on_click(cx.listener(|_, _, _, cx| {
                    toggle_muted();
                    cx.notify();
                }))
        }))
        .child(header_button("game-pdp-close", "close", gpui::white()).a11y_button(|| phoenix_i18n::t!("common.close")).on_click(cx.listener(|a, _, _, cx| a.close_modal(cx))));
    let right = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .relative()
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .children(media.and_then(|m| m.background).or_else(|| media.is_none().then_some(p.item.card_background).flatten()).map(|a| img(store_asset(p.app, a, 1024)).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Cover)))
        .children(art.map(|a| img(store_asset(p.app, a, 1024)).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Cover)))
        .children(video.map(|v| div().absolute().inset_0().node("video", || "game-pdp-video".into()).child(v)))
        .child(buttons);
    let card = div()
        .id("game-pdp")
        .w(z(w))
        .h(z(MODAL_H))
        .max_h_full()
        .rounded(z(12.))
        .overflow_hidden()
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .flex()
        .node("dialog", || "game-pdp".into())
        .child(info)
        .child(right);
    phoenix_ui_kit::modal::frame("game-pdp-modal", phoenix_modals_ui::card::close_action(cx), card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_shop::OrbPrice;

    #[test]
    fn the_product_page_keeps_the_client_size_when_it_fits() {
        assert_eq!(width(1280.), 1077.);
        assert_eq!(width(900.), 868.);
        assert_eq!(width(0.), 1077.);
    }

    #[test]
    fn the_shared_link_is_the_client_product_route() {
        assert_eq!(share_link(10, 1, "one-pack"), "https://discord.com/shop?tab=game_shops&applicationId=10&skuId=1&slug=one-pack");
        assert_eq!(share_link(10, 1, ""), "https://discord.com/shop?tab=game_shops&applicationId=10&skuId=1");
    }

    #[test]
    fn the_product_video_starts_muted_again_on_each_opening() {
        reset();
        let first = OPENING.with(Cell::get);
        assert!(muted());
        toggle_muted();
        assert!(!muted());
        reset();
        assert!(muted());
        assert_eq!(OPENING.with(Cell::get), first + 1);
    }

    #[test]
    fn orbs_button_follows_the_balance() {
        let item = Item { orbs: Some(OrbPrice { amount: 500, earned: true }), ..Default::default() };
        assert_eq!(orbs_action(&item, Some(500)), OrbsAction::Redeem(500));
        assert_eq!(orbs_action(&item, Some(499)), OrbsAction::EarnMore);
        assert_eq!(orbs_action(&item, None), OrbsAction::Hidden);
        assert_eq!(orbs_action(&Item::default(), Some(9000)), OrbsAction::Hidden);
    }
}
