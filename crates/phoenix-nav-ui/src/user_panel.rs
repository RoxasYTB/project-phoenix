use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_host::AppHost;
use phoenix_theme::{generated::idx, m, space, z};
use phoenix_ui_kit::{a11y, hover, tag::Tag as _};

use crate::channel_list::t;
use phoenix_backend::types::presence::{Activity, ActivityKind};
use phoenix_model::Presence;

pub fn presence_label(p: Presence) -> SharedString {
    match p {
        Presence::Online => phoenix_i18n::t!("status.online"),
        Presence::Idle => phoenix_i18n::t!("status.idle"),
        Presence::Dnd => phoenix_i18n::t!("status.dnd"),
        Presence::Offline => phoenix_i18n::t!("status.invisible"),
    }
}

pub fn status_line(presence: Presence, custom: Option<&SharedString>, activities: Option<&[Activity]>) -> SharedString {
    let act = activities.and_then(|v| v.iter().find(|a| a.kind == ActivityKind::Custom));
    match (custom, act) {
        (Some(c), Some(a)) if a.state.as_ref() == Some(c) => a.headline(),
        (Some(c), _) => c.clone(),
        (None, Some(a)) if a.state.is_none() => a.headline(),
        _ => presence_label(presence),
    }
}

pub fn render<H: AppHost>(host: &H, cx: &mut Context<H>) -> impl IntoElement {
    let me = host.me().id;
    let login = host.me().name.clone();
    let deco = H::avatar_hover_key(3, 0);
    let roll = hover::key("user-panel-roll");
    let zoom = phoenix_theme::zoom();
    let status = status_line(host.self_presence(), host.custom_status(), host.activities(me));
    let sub = match host.self_sub_text() {
        Some(row) => row,
        None => div()
            .text_size(z(12.))
            .line_height(z(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t(idx::INTERACTIVE_TEXT_DEFAULT))
            .text_ellipsis()
            .node("status", || "user-panel-status".into())
            .child(host.status_text(status, 14. * zoom / 1.375))
            .into_any_element(),
    };
    let login_row = div()
        .text_size(z(12.))
        .line_height(z(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t(idx::INTERACTIVE_TEXT_DEFAULT))
        .text_ellipsis()
        .child(login)
        .into_any_element();
    div()
        .relative()
        .overflow_hidden()
        .h(z(m::USER_PANEL_H))
        .flex_none()
        .px(z(space::xs() + 4.))
        .flex()
        .items_center()
        .gap(z(space::xs()))
        .when_some(host.account_nameplate(m::USER_PANEL_H), |d, l| d.child(l))
        .child(
            a11y::named(div().id("me"), gpui::Role::Button, || phoenix_i18n::t!("a11y.manage_profile"))
                .flex_1()
                .min_w_0()
                .ml(z(4. - space::xs()))
                .py(z(5.))
                .px(z(space::xs() - 4.))
                .flex()
                .items_center()
                .gap(z(8.))
                .rounded(z(4.))
                .node("button", || "user-panel-profile".into())
                .cursor_pointer()
                .group("user-panel-avatar")
                .hover(|s| s.bg(t(idx::BACKGROUND_MOD_NORMAL)))
                .on_click(cx.listener(|h: &mut H, _, w, cx| h.toggle_status_picker(w, cx)))
                .child(host.avatar_hover_guard(deco))
                .child(hover::hover_guard(roll))
                .on_hover(cx.listener(move |_: &mut H, on: &bool, _, cx| {
                    let d = H::set_avatar_hover(deco, *on, cx);
                    if hover::set_hover(roll, *on) || d {
                        cx.notify();
                    }
                }))
                .overflow_hidden()
                .relative()
                .map(|d| phoenix_ui_kit::focus_ring::ring_inset(d, phoenix_ui_kit::focus_ring::ACCOUNT_KEY, 4., 4., 4.))
                .child(host.self_avatar(32., deco))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .mt(z(-1.))
                                .mb(z(2.))
                                .text_size(z(16.))
                                .line_height(z(22.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t(idx::TEXT_STRONG))
                                .text_ellipsis()
                                .node("username", || "user-panel-name".into())
                                .child(host.styled_user_name(me, 14.)),
                        )
                        .child(host.hover_roll(roll, 13. * zoom, sub, login_row)),
                ),
        )
        .child(host.self_audio_controls(cx))
}
