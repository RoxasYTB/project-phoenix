use std::cell::Cell;

use gpui::{AnyElement, Bounds, Context, FontWeight, IntoElement, ParentElement, Pixels, SharedString, Styled, Window, div, img, prelude::*};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::a11y::A11yExt as _;
use phoenix_ui_kit::tag::Tag as _;

use crate::host::ShopHost;
use crate::page::tk;

pub const WIDTH: f32 = 240.;
pub const OFFSET: f32 = 15.;
const GRADIENT_H: f32 = 93.;
const GRADIENT_FROM: u32 = 0x333764;
const GRADIENT_TO: u32 = 0x202246;
pub const HELP_ARTICLE: &str = "30593690165783";
pub const ORB_ART: &str = "https://cdn.discordapp.com/assets/content/39957396a3a99aa230ad8b925b03ccdf974e156a75357df8491e577903c1b782.png";

thread_local! {
    static OPEN: Cell<bool> = const { Cell::new(false) };
    static TRIGGER: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
}

pub fn is_open() -> bool {
    OPEN.with(Cell::get)
}

pub fn toggle() {
    OPEN.with(|o| o.set(!o.get()));
}

pub fn close() -> bool {
    OPEN.with(|o| o.replace(false))
}

pub fn help_url(locale: &str) -> String {
    format!("https://support.discord.com/hc/{}/articles/{HELP_ARTICLE}", locale.to_lowercase())
}

pub fn anchor() -> impl IntoElement {
    gpui::canvas(|b, _, _| TRIGGER.with(|t| t.set(Some(b))), |_, _, _, _| {}).absolute().inset_0()
}

fn text(size: f32, line: f32, color: gpui::Hsla, t: SharedString) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).text_color(color).text_center().child(t)
}

fn card<H: ShopHost>(balance: Option<u64>, cx: &mut Context<H>) -> impl IntoElement {
    let surface = tk(idx::BACKGROUND_SURFACE_HIGHER);
    let from: gpui::Hsla = gpui::rgb(GRADIENT_FROM).into();
    let to: gpui::Hsla = gpui::rgb(GRADIENT_TO).into();
    let wash = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(z(GRADIENT_H))
        .child(div().absolute().inset_0().rounded_t(z(8.)).bg(gpui::linear_gradient(90., gpui::linear_color_stop(from, 0.), gpui::linear_color_stop(to, 1.))))
        .child(div().absolute().inset_0().bg(gpui::linear_gradient(180., gpui::linear_color_stop(surface.opacity(0.), 0.), gpui::linear_color_stop(surface, 1.))));
    let close_button = div()
        .id("orbs-balance-close")
        .absolute()
        .top(z(20.))
        .right(z(20.))
        .size(z(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(8.))
        .cursor_pointer()
        .hover(|s| s.bg(tk(idx::BACKGROUND_MOD_SUBTLE)))
        .node("button", || "orbs-balance-close".into())
        .child(gpui::svg().path(phoenix_theme::icons::path("close")).size(z(20.)).text_color(tk(idx::ICON_SUBTLE)))
        .a11y_button(|| phoenix_i18n::t!("common.close"))
        .on_click(cx.listener(|_, _, _, cx| {
            close();
            cx.notify();
        }));
    let amount = balance.filter(|b| *b > 0).map(|b| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(z(4.))
            .child(
                text(44., 44., tk(idx::TEXT_DEFAULT), b.to_string().into())
                    .font_family(phoenix_text::fonts::display_family(phoenix_text::fonts::NITRO))
                    .font_weight(FontWeight::BOLD)
                    .node("text", || "orbs-balance-amount".into()),
            )
            .child(text(12., 16., tk(idx::TEXT_MUTED), phoenix_i18n::t!("shop.balance_total")))
    });
    let help = div()
        .flex()
        .justify_center()
        .gap(z(3.))
        .whitespace_nowrap()
        .child(text(12., 16., tk(idx::TEXT_MUTED), phoenix_i18n::t!("shop.balance_need_help")))
        .child(
            text(12., 16., tk(idx::TEXT_LINK), phoenix_i18n::t!("shop.balance_learn_more"))
                .id("orbs-balance-help")
                .cursor_pointer()
                .hover(|s| s.underline())
                .node("button", || "orbs-balance-help".into())
                .a11y_button(|| phoenix_i18n::t!("shop.balance_learn_more"))
                .on_click(|_, _, cx| cx.open_url(&help_url(phoenix_i18n::locale()))),
        );
    div()
        .relative()
        .occlude()
        .w(z(WIDTH))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(surface)
        .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.24), offset: gpui::point(z(0.), z(12.)), blur_radius: z(24.), spread_radius: z(0.), inset: false }])
        .node("popout", || "orbs-balance".into())
        .child(wash)
        .child(
            div()
                .relative()
                .p(z(16.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(div().pt(z(16.)).h(z(69.)).flex().items_center().justify_center().child(img(ORB_ART).size(z(53.))))
                .child(div().pb(z(12.)).flex().flex_col().children(amount))
                .child(
                    phoenix_ui_kit::controls::button("orbs-balance-quests", phoenix_i18n::t!("shop.balance_quests"), phoenix_ui_kit::controls::BtnKind::Primary)
                        .w_full()
                        .h(z(32.))
                        .text_size(z(14.))
                        .on_click(cx.listener(|a, _, _, cx| {
                            close();
                            a.open_quests_home(cx);
                            cx.notify();
                        })),
                )
                .child(help),
        )
        .child(close_button)
}

pub fn popover<H: ShopHost>(balance: Option<u64>, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    window.use_keyed_state("orbs-balance-popout", cx, |_, _| {
        close();
    });
    if !is_open() {
        return None;
    }
    let trigger = TRIGGER.with(Cell::get)?;
    let body = div()
        .child(card(balance, cx))
        .on_mouse_down_out(cx.listener(move |_, e: &gpui::MouseDownEvent, _, cx| {
            if !trigger.contains(&e.position) {
                close();
                cx.notify();
            }
        }));
    let placed = gpui::anchored()
        .anchor(gpui::Anchor::TopRight)
        .position(gpui::point(trigger.right(), trigger.bottom() + z(OFFSET)))
        .snap_to_window_with_margin(z(8.))
        .child(phoenix_ui_kit::popout_motion::popout("orbs-balance-motion", phoenix_ui_kit::popout_motion::Kind::Translate, phoenix_ui_kit::popout_motion::Side::Bottom, body));
    Some(phoenix_media::lru::deferred_full(placed).with_priority(10).into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pill_opens_and_closes_the_balance_menu() {
        close();
        toggle();
        assert!(is_open());
        assert!(close());
        assert!(!is_open() && !close());
    }

    #[test]
    fn help_opens_the_orbs_article_in_the_client_language() {
        assert_eq!(help_url("en-US"), "https://support.discord.com/hc/en-us/articles/30593690165783");
    }
}
