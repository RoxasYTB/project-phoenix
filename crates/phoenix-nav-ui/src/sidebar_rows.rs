use gpui::{AnyElement, Entity, FontWeight, IntoElement, ParentElement, Styled, Transformation, div, prelude::*};
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{Palette, c, generated::idx, space, z};
use phoenix_ui_kit::{
    a11y,
    icon::{Icon, icon},
    tag::Tag as _,
    tooltip,
};

use crate::{
    channel_list::{ROW_RADIUS, badge, t},
    rail_host::{RailHost, RailMenu},
};

pub fn category_row<H: RailHost>(app: &H, entity: &Entity<H>, id: Id) -> AnyElement {
    let Some(ch) = app.channel(id) else { return div().into_any_element() };
    let collapsed = app.side().collapsed.contains(&id);
    let fav_cat = ch.guild == Some(crate::favorites::GUILD);
    let cat_guild = ch.guild;
    let manage = app.has_permission(cat_guild, 1 << 4);
    let add_entity = entity.clone();
    let e = entity.clone();
    let muted = ch.muted && !fav_cat;
    let rest = if muted { idx::TEXT_MUTED } else { idx::CHANNELS_DEFAULT };
    a11y::named(div().id(("cat", id.0)).tag(move || format!("channels___{}", id.0)), gpui::Role::Button, || crate::a11y::category(&ch.name))
        .when(a11y::on(), |d| d.aria_expanded(!collapsed))
        .group("cat")
        .pt(z(space::category_before()))
        .pl(z(20.))
        .pr(z(6.))
        .h(z(24. + space::category_before()))
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .cursor_pointer()
        .text_size(z(14.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t(rest))
        .hover(|s| s.text_color(t(idx::INTERACTIVE_TEXT_HOVER)))
        .on_click(move |_, _, cx| e.update(cx, |a, cx| a.toggle_category(id, cx)))
        .when(!fav_cat, |d| {
            d.on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
                cx.stop_propagation();
                H::open_rail_menu(RailMenu::Channel(id), ev.position, w)
            })
        })
        .child(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(
                    div()
                        .min_w_0()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_ellipsis()
                        .when(muted, |d| d.opacity(0.5))
                        .child(phoenix_ui_kit::emoji_text::label(ch.name.clone(), 14.)),
                )
                .child(
                    icon(Icon::Chevron, 12., t(rest))
                        .when(muted, |d| d.opacity(0.5))
                        .group_hover("cat", |s| s.text_color(t(idx::INTERACTIVE_TEXT_HOVER)))
                        .with_transformation(Transformation::rotate(gpui::radians(if collapsed {
                            -std::f32::consts::FRAC_PI_2
                        } else {
                            0.
                        }))),
                ),
        )
        .when(!fav_cat && manage, |d| d.child(
            div()
                .size(z(24.))
                .flex_none()
                .p(z(4.))
                .id(("cat-add", id.0))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    if let Some(g) = cat_guild {
                        add_entity.update(cx, |a, cx| a.open_create_channel(g, Some(id), ChannelKind::Text, cx));
                    }
                })
                .tooltip(tooltip::tip(phoenix_i18n::t!("menu.create_channel")))
                .group("cat-add")
                .active(|s| s.pt(z(4.5)))
                .child(
                    icon(Icon::Plus, 16. * phoenix_theme::zoom(), t(idx::CHANNELS_DEFAULT))
                        .group_hover("cat-add", |s| s.text_color(t(idx::INTERACTIVE_TEXT_HOVER))),
                ),
        ))
        .into_any_element()
}

pub fn thread_row<H: RailHost>(app: &H, entity: &Entity<H>, id: Id) -> AnyElement {
    let Some(th) = app.nav_thread(id) else { return div().into_any_element() };
    let selected = app.selected_channel() == Some(id);
    let (unread, mentions) = app.thread_unread(id);
    let e = entity.clone();
    div()
        .id(("thread", id.0))
        .relative()
        .pl(z(space::xs()))
        .pr(z(8.))
        .py(z(1.))
        .child(
            div()
                .absolute()
                .left(z(1.))
                .top(z(15.))
                .w(z(4.))
                .h(z(8.))
                .rounded_r(z(4.))
                .when(unread && !selected, |d| d.bg(t(idx::INTERACTIVE_TEXT_ACTIVE))),
        )
        .child(
            div()
                .absolute()
                .left(z(space::spine_left()))
                .top_0()
                .w(z(10.))
                .h(z(19.))
                .border_l_1()
                .border_b_1()
                .rounded_bl(z(8.))
                .border_color(t(idx::SPINE_DEFAULT)),
        )
        .child(
            div()
                .id(("threadrow", id.0))
                .tag(move || format!("channels___{}", id.0))
                .ml(z(space::spine_left()))
                .h(z(space::channels_name_lh() + 8.))
                .px(z(10.))
                .rounded(z(ROW_RADIUS))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(z(14.))
                .line_height(z(space::channels_name_lh()))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t(if selected || unread { idx::INTERACTIVE_TEXT_ACTIVE } else { idx::CHANNELS_DEFAULT }))
                .when(selected, |d| d.bg(t(idx::INTERACTIVE_BACKGROUND_SELECTED)))
                .when(!selected, |d| {
                    d.hover(|s| s.bg(t(idx::INTERACTIVE_BACKGROUND_HOVER)).text_color(t(idx::INTERACTIVE_TEXT_HOVER)))
                        .active(|s| s.bg(t(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                })
                .on_click(move |_, _, cx| e.update(cx, |a, cx| a.select_thread(id, cx)))
                .on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
                    cx.stop_propagation();
                    H::open_rail_menu(RailMenu::Thread(id), ev.position, w)
                })
                .child(div().flex_1().min_w_0().text_ellipsis().child(phoenix_ui_kit::emoji_text::label(th.name.clone(), 14.)))
                .when(mentions > 0, |d| d.child(badge(mentions).bg(c(Palette::NOTIFICATION)))),
        )
        .into_any_element()
}
