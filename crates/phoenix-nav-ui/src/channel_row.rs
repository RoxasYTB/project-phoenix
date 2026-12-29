use gpui::{AnyElement, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_backend::voice_start_time as start_time;
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{Palette, c, generated::idx, space, z};
use phoenix_ui_kit::{
    a11y, focus_ring, hover,
    icon::{Icon, icon},
    tag::Tag as _,
    tooltip,
};

use crate::{
    channel_list::{ROW_RADIUS, badge, dm_row_h, t, top_line, user_limit_pill},
    rail_host::{RailHost, RailMenu},
};

pub struct ChannelRowParts {
    pub kind: ChannelKind,
    pub guild: Option<Id>,
    pub mentions: u32,
    pub voice_users: u32,
    pub selected: bool,
    pub is_dm: bool,
    pub unread: bool,
    pub new_channel: bool,
    pub guild_dim: bool,
    pub dm_dim: bool,
    pub fg: gpui::Hsla,
    pub lead: AnyElement,
    pub name: AnyElement,
    pub system_tag: Option<AnyElement>,
    pub server_tag: Option<AnyElement>,
    pub width_probe: Option<AnyElement>,
    pub nameplate: Option<AnyElement>,
    pub deco_guard: Option<AnyElement>,
    pub dm_sub: Option<AnyElement>,
    pub members: Option<SharedString>,
    pub close: Option<AnyElement>,
    pub status_text: Option<AnyElement>,
    pub has_status: bool,
    pub can_set_status: bool,
    pub can_edit: bool,
    pub user_limit: Option<u32>,
    pub a11y_label: SharedString,
}

pub fn channel_row<H: RailHost>(app: &H, entity: &Entity<H>, id: Id) -> AnyElement {
    let Some(p) = app.channel_row_parts(entity, id) else { return div().into_any_element() };
    let ChannelRowParts { kind, guild, mentions, voice_users, selected, is_dm, unread, new_channel, guild_dim, dm_dim, fg, lead, .. } = p;
    let e = entity.clone();
    let group = SharedString::from(format!("chrow{}", id.0));
    let action = move |i: Icon, path: Option<&'static str>| {
        let col = t(if selected { idx::ICON_STRONG } else { idx::INTERACTIVE_TEXT_DEFAULT });
        let hov = move |s: gpui::StyleRefinement| s.text_color(t(if selected { idx::ICON_STRONG } else { idx::INTERACTIVE_TEXT_HOVER }));
        let act = |s: gpui::StyleRefinement| s.text_color(t(idx::INTERACTIVE_TEXT_ACTIVE)).mt(z(0.5));
        div()
            .id(gpui::ElementId::Name(format!("ch-act-{}", path.unwrap_or("gear")).into()))
            .size(z(24.))
            .p(z(4.))
            .flex_none()
            .group("ch-action")
            .tag(move || format!("channel-action-{}-{}", path.unwrap_or("gear"), id.0))
            .child(match path {
                Some(p) => gpui::svg().path(phoenix_theme::icons::path(p)).size(z(16.)).text_color(col).group_hover("ch-action", hov).id("g").group_active("ch-action", act).into_any_element(),
                None => icon(i, 16., col).group_hover("ch-action", hov).id("g").group_active("ch-action", act).into_any_element(),
            })
    };
    let more_threads = !is_dm && matches!(kind, ChannelKind::Text | ChannelKind::Announcement | ChannelKind::Forum) && app.nav().other_threads.get(&id).is_some_and(|v| !v.is_empty());
    let more_popout = more_threads.then(|| crate::thread_more::popout_for(app, entity, id)).flatten();
    let can_set_status = p.can_set_status;
    let status_line = p.has_status || can_set_status;
    let timer = (matches!(kind, ChannelKind::Voice | ChannelKind::Stage) && voice_users > 0)
        .then(|| start_time::get(id.0))
        .flatten()
        .map(|st| {
            div()
                .id(("ch-timer", id.0))
                .flex_none()
                .group_hover(group.clone(), |s| s.hidden())
                .ml(z(12.))
                .pr(z(4.))
                .whitespace_nowrap()
                .font_features(gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::NORMAL)
                .text_color(t(idx::TEXT_FEEDBACK_POSITIVE))
                .child(start_time::format(start_time::now_s() - st))
        });
    let limit_pill = (timer.is_none() && kind == ChannelKind::Voice)
        .then_some(p.user_limit)
        .flatten()
        .map(|limit| div().id(("ch-limit", id.0)).flex_none().group_hover(group.clone(), |s| s.hidden()).child(user_limit_pill(voice_users, limit)));
    let has_info = timer.is_some() || limit_pill.is_some();
    let is_voice = matches!(kind, ChannelKind::Voice | ChannelKind::Stage);
    let chat_entity = entity.clone();
    let invite_entity = entity.clone();
    let can_edit = p.can_edit;
    let invite_hover = (!is_dm).then(|| {
        div()
            .id(("ch-actions", id.0))
            .flex()
            .flex_none()
            .my(z(-4.))
            .mr(z(-4.))
            .when(!selected || has_info, |d| d.hidden().group_hover(group.clone(), |s| s.flex()))
            .when(is_voice, |d| {
                d.child(
                    div()
                        .id(("vc-chat", id.0))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            chat_entity.update(cx, |a, cx| a.open_voice_chat(id, cx));
                        })
                        .tooltip(tooltip::tip(phoenix_i18n::t!("channel.open_chat")))
                        .child(action(Icon::Members, Some("chat"))),
                )
            })
            .child(
                action(Icon::Members, Some("invite"))
                    .cursor_pointer()
                    .on_click({
                        let e = invite_entity.clone();
                        move |_, _, cx| {
                            cx.stop_propagation();
                            if let Some(g) = guild {
                                e.update(cx, |a, cx| a.open_invite_to(g, Some(id), cx));
                            }
                        }
                    })
                    .tooltip(tooltip::tip(phoenix_i18n::t!("perm.create_invite"))),
            )
            .when(can_edit, |d| {
                d.child(
                    action(Icon::Gear, None)
                        .cursor_pointer()
                        .on_click({
                            let e = invite_entity.clone();
                            move |_, _, cx| {
                                cx.stop_propagation();
                                e.update(cx, |a, cx| a.open_channel_settings(id, cx));
                            }
                        })
                        .tooltip(tooltip::tip(phoenix_i18n::t!("menu.edit_channel"))),
                )
            })
    });
    let label = p.a11y_label;
    let status_text = p.status_text;
    div()
        .id(("ch", id.0))
        .relative()
        .pl(z(if is_dm { 8. } else { space::xs() }))
        .pr(z(8.))
        .py(z(1.))
        .child(
            div()
                .absolute()
                .left(z(1.))
                .top(z(if is_dm { dm_row_h() / 2. - 3. } else { 15. }))
                .w(z(4.))
                .h(z(8.))
                .rounded_r(z(4.))
                .when(unread && !selected, |d| d.bg(t(idx::INTERACTIVE_TEXT_ACTIVE))),
        )
        .child(
            a11y::named(div().id(("chrow", id.0)), if is_voice { gpui::Role::Button } else { gpui::Role::Link }, || label)
                .when(a11y::on(), |d| d.aria_selected(selected))
                .group(group)
                .h(z(if is_dm { dm_row_h() } else if status_line { space::channels_name_lh() + 24. } else { space::channels_name_lh() + 8. }))
                .pl(z(if is_dm { 10. } else { space::xs() }))
                .pr(z(if is_dm { 0. } else { space::xs() }))
                .rounded(z(ROW_RADIUS))
                .flex()
                .items_center()
                .gap(z(if is_dm { 12. } else { space::xs() }))
                .cursor_pointer()
                .text_size(z(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .when(selected, |d| d.bg(t(idx::INTERACTIVE_BACKGROUND_SELECTED)))
                .tag(move || if is_dm { format!("private-channels___{}", id.0) } else { format!("channels___{}", id.0) })
                .when(!selected, |d| {
                    d.hover(|s| s.bg(t(idx::INTERACTIVE_BACKGROUND_HOVER)).text_color(t(idx::INTERACTIVE_TEXT_HOVER)))
                    .active(|s| s.bg(t(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                })
                .children(p.deco_guard)
                .on_hover({
                    let e = e.clone();
                    move |hovered: &bool, window, cx| {
                        if is_dm && H::set_row_avatar_hover(id, *hovered, cx) {
                            e.update(cx, |_, cx| cx.notify());
                        }
                        if more_threads {
                            crate::thread_more::row_hover(&e, id, *hovered, window, cx);
                        }
                    }
                })
                .on_mouse_down(gpui::MouseButton::Left, {
                    let e = e.clone();
                    move |_, _, cx| {
                        let closed = crate::thread_more::close();
                        e.update(cx, |a, cx| {
                            a.preload_channel(id, cx);
                            if closed {
                                cx.notify();
                            }
                        })
                    }
                })
                .on_click(move |_, _, cx| e.update(cx, |a, cx| a.select_channel(id, cx)))
                .on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
                    cx.stop_propagation();
                    H::open_rail_menu(RailMenu::Channel(id), ev.position, w)
                })
                .relative()
                .children(more_popout)
                .children(p.nameplate)
                .child(
                    if guild_dim {
                        div().flex_none().opacity(0.5).child(top_line(lead, status_line)).into_any_element()
                    } else if dm_dim {
                        div()
                            .flex_none()
                            .opacity(0.3)
                            .group_hover(SharedString::from(format!("chrow{}", id.0)), |s| s.opacity(1.))
                            .child(top_line(lead, status_line))
                            .into_any_element()
                    } else {
                        top_line(lead, status_line)
                    },
                )
                .child(
                    div()
                        .when(guild_dim, |d| d.opacity(0.5))
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(z(16.))
                                .line_height(z(if is_dm { 20. } else { space::channels_name_lh() }))
                                .font_weight(FontWeight::MEDIUM)
                                .when(is_dm, |d| d.node("text", move || format!("dm-row-name-{}", id.0)))
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .relative()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .child(p.name)
                                        .children(p.system_tag)
                                        .children(p.server_tag)
                                        .children(p.width_probe),
                                ),
                        )
                        .when(status_line, |d| {
                            let status_entity = entity.clone();
                            d.child(
                                div()
                                    .id(("vc-status", id.0))
                                    .group("vc-status")
                                    .flex()
                                    .items_center()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_size(z(12.))
                                    .line_height(z(16.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t(idx::CHANNELS_DEFAULT))
                                    .when(can_set_status, |d| {
                                        d.hover(|s| s.text_color(t(idx::INTERACTIVE_TEXT_HOVER))).on_click(move |_, _, cx| {
                                            cx.stop_propagation();
                                            status_entity.update(cx, |a, cx| a.open_voice_status(id, cx));
                                        })
                                    })
                                    .map(|d| match status_text {
                                        Some(st) => d.child(div().min_w_0().text_ellipsis().whitespace_nowrap().child(st)),
                                        None => d
                                            .child(div().min_w_0().text_ellipsis().whitespace_nowrap().child(phoenix_i18n::t!("voice.set_status")))
                                            .child(
                                                gpui::svg()
                                                    .path(phoenix_theme::icons::path("pen"))
                                                    .ml(z(4.))
                                                    .size(z(12.))
                                                    .flex_none()
                                                    .text_color(t(idx::CHANNELS_DEFAULT))
                                                    .group_hover("vc-status", |s| s.text_color(t(idx::INTERACTIVE_TEXT_HOVER))),
                                            ),
                                    }),
                            )
                        })
                        .children(p.dm_sub)
                        .when_some(p.members, |d, m| {
                            d.child(
                                div()
                                    .text_size(z(12.))
                                    .line_height(z(14.))
                                    .text_color(c(Palette::TEXT_MUTED))
                                    .child(m),
                            )
                        }),
                )
                .when(new_channel && !selected && mentions == 0, |d| {
                    d.child(
                        div()
                            .id(("ch-new", id.0))
                            .flex_none()
                            .group_hover(SharedString::from(format!("chrow{}", id.0)), |s| s.hidden())
                            .h(z(16.))
                            .px(z(8.))
                            .rounded_full()
                            .bg(t(idx::BACKGROUND_BRAND))
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::white())
                            .child(phoenix_i18n::t!("chat.new").to_uppercase()),
                    )
                })
                .when(mentions > 0, |d| d.child(badge(mentions).bg(c(Palette::NOTIFICATION))))
                .when(mentions == 0, |d| d.children(invite_hover.map(|h| top_line(h, status_line))))
                .children(timer.map(|t| top_line(t, status_line)))
                .children(limit_pill)
                .children(p.close)
                .map(|d| focus_ring::ring_inset_edges(d, hover::key(("chrow", id.0)), ROW_RADIUS, 0., 2., 4., 2.)),
        )
        .into_any_element()
}
