use gpui::{AnyElement, App, Context, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, prelude::*, px};
use phoenix_model::Id;
use phoenix_theme::{Palette, c, generated::idx, m, z};
use phoenix_ui_kit::{
    a11y,
    icon::{Icon, icon},
    tag::Tag as _,
};

use crate::{
    channel_list::t,
    rail_host::{RailHost, RailMenu},
};

#[derive(IntoElement)]
struct HoverFrames {
    url: SharedString,
}

impl RenderOnce for HoverFrames {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hovered = window.use_keyed_state("banner-hover", cx, |_, _| false);
        let shown = *hovered.read(cx);
        div()
            .id("banner-hover-area")
            .absolute()
            .inset_0()
            .on_hover(move |over, _, cx| {
                hovered.update(cx, |h, cx| {
                    *h = *over;
                    cx.notify();
                })
            })
            .when(shown, |d| {
                d.child(gpui::img(self.url).id("banner-frames").debug_selector(|| "banner-frames".into()).size_full().object_fit(gpui::ObjectFit::Cover))
            })
    }
}

pub fn render<H: RailHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    match app.selected_guild().and_then(|g| app.guild(g)) {
        None => div()
            .h(px(m::HEADER_H + 1.))
            .flex_none()
            .px(z(10.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(t(idx::BORDER_SUBTLE))
            .child(
                div()
                    .w_full()
                    .h(z(31.))
                    .rounded(z(8.))
                    .bg(t(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT))
                    .border_1()
                    .border_color(t(idx::BORDER_MUTED))
                    .px(z(11.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t(idx::TEXT_STRONG))
                    .child(div().min_w_0().text_ellipsis().child(phoenix_i18n::t!("dm.find"))),
            )
            .id("dm-search")
            .cursor_pointer()
            .on_click(cx.listener(|a: &mut H, _, w, cx| a.open_switcher(w, cx)))
            .into_any_element(),
        Some(g) => {
            let hash = app.guild_banner(g.id);
            let full_h = ((crate::sidebar_resize::width() + m::sidebar_extra_w()) * 9. / 21.).round();
            let scrolled = app.sidebar_scrolled();
            let banner_h = full_h - scrolled.min(full_h);
            let banner = hash
                .as_ref()
                .filter(|_| banner_h > m::HEADER_H)
                .map(|_| g.banner_color.unwrap_or(Palette::BG_SECONDARY));
            let menu_open = app.guild_menu_open();
            let gid = g.id.0;
            let mut features = app.guild_features(g.id);
            if g.discoverable {
                features.push("DISCOVERABLE".into());
            }
            let badge_kind = crate::guild_badge::kind(&features);
            let guild_badge_el = crate::guild_badge::element(badge_kind, crate::guild_badge::premium(g.boosts, g.boost_tier), 18.);
            div()
                .id("guild-banner")
                .flex_none()
                .relative()
                .when_some(banner, |d, col| {
                    d.h(px(banner_h))
                        .bg(c(col))
                        .overflow_hidden()
                        .when_some(hash.clone(), |d, hash| {
                            let url = |ext: &str| -> SharedString {
                                format!("https://cdn.discordapp.com/banners/{gid}/{hash}.{ext}?size=480").into()
                            };
                            let animated = hash.starts_with("a_");
                            d.child(gpui::img(url("png")).absolute().bottom_0().left_0().right_0().w_full().h(px(full_h)).object_fit(gpui::ObjectFit::Cover))
                                .when(animated, |d| d.child(HoverFrames { url: url("gif") }))
                        })
                        .child(
                            div().absolute().top_0().left_0().right_0().h(z(56.)).bg(gpui::linear_gradient(
                                180.,
                                gpui::linear_color_stop(gpui::black().opacity(0.4), 0.),
                                gpui::linear_color_stop(gpui::transparent_black(), 1.),
                            )),
                        )
                        .child(
                            div().absolute().bottom_0().left_0().right_0().h(z(40.)).bg(gpui::linear_gradient(
                                180.,
                                gpui::linear_color_stop(gpui::transparent_black(), 0.),
                                gpui::linear_color_stop(c(Palette::BG_TERTIARY).opacity(0.8), 1.),
                            )),
                        )
                })
                .child({
                    let fg = if banner.is_some() { gpui::white() } else { t(idx::TEXT_STRONG) };
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(m::HEADER_H + 1.))
                        .py(z(10.))
                        .px(z(8.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(z(4.))
                        .when(banner.is_none(), |d| d.border_b_1().border_color(t(idx::BORDER_SUBTLE)))
                        .on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
                            cx.stop_propagation();
                            H::open_rail_menu(RailMenu::Guild(Id(gid)), ev.position, w)
                        })
                        .child(
                            a11y::named(div().id("guild-header"), gpui::Role::Button, || phoenix_i18n::t!("a11y.guild_actions", name = g.name))
                                .when(a11y::on(), |d| d.aria_expanded(menu_open))
                                .tag(|| "guild-header".into())
                                .h(z(32.))
                                .min_w_0()
                                .px(z(8.))
                                .flex()
                                .items_center()
                                .gap(z(2.))
                                .rounded(z(8.))
                                .cursor_pointer()
                                .hover(|s| s.bg(t(idx::BACKGROUND_MOD_NORMAL)))
                                .when(menu_open, |d| d.bg(t(idx::BACKGROUND_MOD_NORMAL)))
                                .on_click(cx.listener(|a: &mut H, _, _, cx| {
                                    a.toggle_guild_menu(cx);
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap(z(8.))
                                        .when_some(guild_badge_el, |d, b| d.child(div().w(z(20.)).flex_none().flex().justify_center().child(b)))
                                        .when(badge_kind == crate::guild_badge::Kind::Discoverable, |d| {
                                            d.child(div().w(z(20.)).flex_none().flex().justify_center().child(crate::guild_badge::discovery(18.)))
                                        })
                                        .child(
                                    div()
                                        .min_w_0()
                                        .text_size(z(16.))
                                        .line_height(z(20.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(g.name.clone()),
                                        ),
                                )
                                .child(icon(Icon::Chevron, 16. * phoenix_theme::zoom(), fg).when(menu_open, |i| i.with_transformation(gpui::Transformation::rotate(gpui::radians(std::f32::consts::PI))))),
                        )
                        .child(
                            a11y::named(div().id("guild-invite"), gpui::Role::Button, || phoenix_i18n::t!("a11y.invite_server"))
                                .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("menu.invite")))
                                .on_click(cx.listener(move |a: &mut H, _, _, cx| a.open_invite_people(Id(gid), cx)))
                                .size(z(32.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(z(8.))
                                .cursor_pointer()
                                .hover(|s| s.bg(t(idx::BACKGROUND_MOD_NORMAL)))
                                .child(
                                    gpui::svg()
                                        .path(phoenix_theme::icons::path("invite"))
                                        .size(z(20.))
                                        .flex_none()
                                        .text_color(fg),
                                ),
                        )
                })
                .when(banner.is_none(), |d| d.h(px(m::HEADER_H + 1.)))
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, Render, point};

    struct Banner;

    impl Render for Banner {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().relative().ml(px(50.)).mt(px(50.)).w(px(200.)).h(px(80.)).child(HoverFrames { url: "banner.gif".into() })
        }
    }

    #[gpui::test]
    fn the_animated_banner_is_mounted_only_under_the_pointer(cx: &mut gpui::TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Banner);
        cx.run_until_parked();
        assert!(cx.debug_bounds("banner-frames").is_none());
        cx.simulate_mouse_move(point(px(150.), px(90.)), None, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("banner-frames").map(|b| b.size), Some(gpui::size(px(200.), px(80.))));
        cx.simulate_mouse_move(point(px(150.), px(300.)), None, Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("banner-frames").is_none());
    }
}
