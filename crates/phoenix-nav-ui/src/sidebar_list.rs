use gpui::{AnyElement, App, Context, Entity, IntoElement, ParentElement, Pixels, Point, SharedString, Styled, Window, div, list, prelude::*};
use phoenix_backend::{backend::Backend as _, sidebar_rules::keep_hidden_muted_category, state::lists::SidebarRow, voice_flags::flags};
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{Palette, c, m, z};
use phoenix_ui_kit::{a11y, scrollbar};

use crate::{channel_dnd, channel_list::drop_empty_categories, sidebar_resize, sidebar_view::SidebarHost};

const SCROLL_GUTTER: f32 = 8.;

pub trait SidebarListHost: SidebarHost + phoenix_host::SharedHost + phoenix_backend::state::Slices {
    fn channel_visible(&self, guild: Id, channel: Id) -> bool;
    fn view_as_active(guild: Id) -> bool;
    fn favorites_rows(&mut self) -> Vec<SidebarRow>;
    fn apply_pins(rows: &mut Vec<SidebarRow>);
    fn voice_names_hidden(channel: Id) -> bool {
        phoenix_voice_ui::voice_row::names_hidden(channel)
    }
    fn hidden_voice_channel(&self, user: Id) -> Option<Id>;
    fn discovery_sidebar(cx: &mut Context<Self>) -> Option<AnyElement>;
    fn ensure_home_quests(&self, cx: &mut Context<Self>);
    fn open_sidebar_blank_menu(guild: Id, pos: Point<Pixels>, window: &mut Window);
    fn unread_bars(&self, cx: &mut Context<Self>) -> Vec<AnyElement>;
    fn guild_menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn stage_audience(&self, channel: Id) -> AnyElement;
    fn collapsed_voice_list(&self, users: &[Id]) -> AnyElement;
    fn move_voice_user(&mut self, guild: Id, user: Id, target: Id, cx: &mut Context<Self>);
    fn voice_user_row(&self, entity: &Entity<Self>, user: Id) -> AnyElement;
}

pub fn voice_user_name<H: SidebarListHost>(app: &H, user: Id) -> SharedString {
    app.member_nick(user).or_else(|| app.user(user).map(|u| u.display_name.clone())).unwrap_or_default()
}

pub fn voice_sort_key<H: SidebarListHost>(app: &H, user: Id) -> (bool, String, String) {
    (!flags(user).stream, voice_user_name(app, user).to_lowercase(), user.0.to_string())
}

fn sorted_voice<H: SidebarListHost>(app: &H, users: impl Iterator<Item = Id>) -> Vec<Id> {
    let mut vu: Vec<((bool, String, String), Id)> = users.map(|u| (voice_sort_key(app, u), u)).collect();
    vu.sort();
    vu.into_iter().map(|(_, u)| u).collect()
}

pub fn thread_unread<H: SidebarListHost>(app: &H, id: Id) -> (bool, u32) {
    let live = app.channel(id);
    match app.backend().thread_info(id) {
        Some(_) if app.selected_channel() == Some(id) => (false, 0),
        Some(i) => (i.unread && !i.member_muted, i.mentions),
        None => (live.is_some_and(|c| c.unread), live.map(|c| c.mentions).unwrap_or(0)),
    }
}

pub fn build_rows<H: SidebarListHost>(app: &mut H) {
    rebuild_rows(app, false);
}

pub fn refresh_rows<H: SidebarListHost>(app: &mut H) {
    rebuild_rows(app, true);
}

fn rebuild_rows<H: SidebarListHost>(app: &mut H, keep_same: bool) {
    let anchor = app.sidebar_lists().sidebar_list.logical_scroll_top();
    let anchor_row = anchor.item_ix.checked_sub(1).and_then(|i| app.sidebar_lists().sidebar_rows.get(i).copied());
    let old_guild = app.sidebar_lists().sidebar_rows_guild;
    let favorites = app.favorites_view();
    app.sidebar_lists_mut().sidebar_rows_guild = if favorites { Some(H::favorites_guild()) } else { app.selected_guild() };
    let old = std::mem::take(&mut app.sidebar_lists_mut().sidebar_rows);
    let rows = match app.selected_guild() {
        _ if favorites => app.favorites_rows(),
        None => {
            let nav = app.nav();
            let (reqs, spam) = (&nav.message_requests, &nav.spam_requests);
            let mut rows: Vec<SidebarRow> = app
                .dm_ids()
                .iter()
                .copied()
                .filter(|id| !reqs.contains(id) && !spam.contains(id))
                .filter(|id| app.channel(*id).is_some_and(|channel| channel.guild.is_none()))
                .map(SidebarRow::Channel)
                .collect();
            H::apply_pins(&mut rows);
            rows
        }
        Some(g) => guild_rows(app, g),
    };
    let lists = app.sidebar_lists_mut();
    if keep_same && old_guild == lists.sidebar_rows_guild && rows == old {
        lists.sidebar_rows = rows;
        return;
    }
    lists.sidebar_rows = rows;
    lists.sidebar_list.reset(lists.sidebar_rows.len() + 2);
    if old_guild == lists.sidebar_rows_guild {
        let new_ix = match anchor_row {
            Some(r) => lists.sidebar_rows.iter().position(|x| *x == r).map(|i| i + 1),
            None => Some(0),
        };
        if let Some(item_ix) = new_ix {
            lists.sidebar_list.scroll_to(gpui::ListOffset { item_ix, offset_in_item: anchor.offset_in_item });
        }
    }
}

fn guild_rows<H: SidebarListHost>(app: &H, g: Id) -> Vec<SidebarRow> {
    let nav = app.nav();
    let collapsed_set = &app.side().collapsed;
    let sel = app.selected_channel();
    let hide_muted = nav.hide_muted.contains(&g);
    let ids = app.guild_channel_ids(g);
    let mut current_cat: Option<Id> = None;
    let mut rows = Vec::with_capacity(ids.len());
    for &id in &ids {
        let Some(ch) = app.channel(id) else { continue };
        if ch.kind == ChannelKind::Category {
            current_cat = Some(id);
            rows.push(SidebarRow::Category(id));
            continue;
        }
        let selected = Some(id) == sel || sel.and_then(|s| nav.thread_parent(s)) == Some(id);
        if !app.channel_visible(g, id) {
            continue;
        }
        let collapsed = current_cat.is_some_and(|c| collapsed_set.contains(&c));
        let all_threads = selected || (!collapsed && !ch.muted);
        let threads: Vec<Id> = nav
            .threads
            .get(&id)
            .into_iter()
            .flatten()
            .filter(|t| all_threads || (t.unread && !t.muted) || Some(t.id) == sel)
            .chain(nav.other_threads.get(&id).into_iter().flatten().filter(|t| Some(t.id) == sel))
            .map(|t| t.id)
            .collect();
        let mentioned = ch.mentions > 0;
        if collapsed && !selected && !mentioned && threads.is_empty() && !(ch.unread && !ch.muted) && ch.voice_users.is_empty() {
            continue;
        }
        if hide_muted && ch.muted && !selected && !mentioned && threads.is_empty() {
            continue;
        }
        rows.push(SidebarRow::Channel(id));
        rows.extend(threads.into_iter().map(SidebarRow::Thread));
        let stage = ch.kind == ChannelKind::Stage;
        let vu = sorted_voice(app, ch.voice_users.iter().copied().filter(|u| !stage || !flags(*u).suppress));
        let take = if H::voice_names_hidden(id) { 1 } else { usize::MAX };
        rows.extend(vu.into_iter().take(take).map(|user| SidebarRow::VoiceUser { user }));
        if stage && ch.voice_users.iter().any(|u| flags(*u).suppress) {
            rows.push(SidebarRow::StageAudience(id));
        }
    }
    if hide_muted {
        let keep: Vec<SidebarRow> = rows
            .iter()
            .enumerate()
            .filter(|(i, r)| match r {
                SidebarRow::Category(cat) => {
                    let kids: Vec<bool> = ids
                        .iter()
                        .filter_map(|id| app.channel(*id))
                        .filter(|c| c.parent == Some(*cat) && app.channel_visible(g, c.id))
                        .map(|c| c.muted)
                        .collect();
                    keep_hidden_muted_category(matches!(rows.get(i + 1), Some(SidebarRow::Channel(_))), collapsed_set.contains(cat), &kids)
                }
                _ => true,
            })
            .map(|(_, r)| *r)
            .collect();
        rows = keep;
    }
    if H::view_as_active(g) {
        rows = drop_empty_categories(&rows, collapsed_set);
    }
    H::apply_pins(&mut rows);
    rows
}

fn frame_border() -> impl IntoElement {
    let hair = z(phoenix_ui_kit::viewport::hairline_css());
    div().absolute().inset_0().border_l(hair).border_t(hair).border_color(c(Palette::APP_FRAME_BORDER)).rounded_tl(z(m::FRAME_RADIUS))
}

pub fn render<H: SidebarListHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let width = z(sidebar_resize::width() + m::sidebar_extra_w() - 1. + phoenix_ui_kit::viewport::hairline_css());
    if let Some(sidebar) = H::discovery_sidebar(cx) {
        return div()
            .w(width)
            .flex_none()
            .h_full()
            .rounded_tl(z(m::FRAME_RADIUS))
            .overflow_hidden()
            .relative()
            .child(sidebar)
            .child(frame_border())
            .child(sidebar_resize::handle(cx))
            .into_any_element();
    }
    let favorites = app.favorites_view();
    if app.selected_guild().is_none() && !favorites {
        app.ensure_home_quests(cx);
    }
    let entity = cx.entity();
    let guild = app.selected_guild();
    a11y::named(div().id("channels-nav"), gpui::Role::Navigation, || match guild.and_then(|g| app.guild(g)) {
        Some(g) => phoenix_i18n::t!("a11y.guild_nav", name = g.name),
        None => phoenix_i18n::t!("a11y.direct_messages"),
    })
    .w(width)
    .flex_none()
    .h_full()
    .flex()
    .flex_col()
    .bg(phoenix_theme::client_theme::surface(
        phoenix_theme::client_theme::Level::AppFrame,
        Some(phoenix_theme::client_theme::Level::AppFrame),
        Palette::BG_TERTIARY,
    ))
    .rounded_tl(z(m::FRAME_RADIUS))
    .overflow_hidden()
    .relative()
    .child(crate::sidebar_view::header(app, cx))
    .child(
        a11y::named(div().id("channels-list"), gpui::Role::List, || phoenix_i18n::t!("a11y.channels"))
            .flex_1()
            .min_h_0()
            .when(guild.is_some(), |d| d.mr(z(1.)).mb(z(3.)))
            .when(guild.is_none(), |d| d.ml(z(phoenix_ui_kit::viewport::hairline_css())).mb(z(-1.)))
            .relative()
            .group(scrollbar::THIN_FADE_GROUP)
            .when(favorites, |d| d.on_mouse_down(gpui::MouseButton::Right, |ev, w, _| H::open_favorites_add(ev.position, w)))
            .when_some(guild.filter(|_| !favorites), |d, g| {
                d.on_mouse_down(gpui::MouseButton::Right, move |ev, w, _| H::open_sidebar_blank_menu(g, ev.position, w))
            })
            .child(list(app.sidebar_lists().sidebar_list.clone(), move |ix, _w, cx| row(&entity, ix, cx)).size_full())
            .children(scrollbar::thin_fade_scrollbar("sidebar", &app.sidebar_lists().sidebar_list))
            .children(app.unread_bars(cx)),
    )
    .children(app.guild_menu_overlay(cx))
    .child(frame_border())
    .child(sidebar_resize::handle(cx))
    .into_any_element()
}

#[derive(Clone)]
struct VoiceDrag {
    user: Id,
    guild: Id,
    source: Id,
    name: SharedString,
}

fn can_move(own: bool, source: u64, destination: u64) -> bool {
    use phoenix_backend::perms::{MOVE_MEMBERS, has_perm};
    const CONNECT: u64 = 1 << 20;
    has_perm(destination, CONNECT) && (own || has_perm(source, MOVE_MEMBERS))
}

fn permits_drop<H: SidebarListHost>(app: &H, drag: &VoiceDrag, target: Id) -> bool {
    let (Some(from), Some(to)) = (app.channel(drag.source), app.channel(target)) else { return false };
    if drag.source == target || app.selected_guild() != Some(drag.guild)
        || from.guild != Some(drag.guild) || to.guild != from.guild
        || !from.voice_users.contains(&drag.user)
        || !matches!(to.kind, ChannelKind::Voice | ChannelKind::Stage)
        || H::view_as_active(drag.guild)
    {
        return false;
    }
    let permissions = |id| app.backend().channel_permissions(id)
        .unwrap_or_else(|| app.backend().guild_permissions(drag.guild));
    can_move(drag.user == app.me().id, permissions(drag.source), permissions(target))
}

fn voice_target<H: SidebarListHost>(entity: &Entity<H>, target: Id, key: (&'static str, u64), row: AnyElement) -> AnyElement {
    let check = entity.clone();
    let drop_to = entity.clone();
    div().id(key).w_full().rounded(z(6.))
        .drag_over::<VoiceDrag>(move |style, drag, _, cx| {
            if permits_drop(check.read(cx), drag, target) {
                style.bg(c(Palette::BLURPLE))
            } else {
                style
            }
        })
        .on_drop(move |drag: &VoiceDrag, _, cx| {
            drop_to.update(cx, |app, cx| {
                if permits_drop(app, drag, target) {
                    app.move_voice_user(drag.guild, drag.user, target, cx);
                }
            });
        })
        .child(row).into_any_element()
}

#[cfg(test)]
mod voice_drag_tests {
    use super::can_move;
    use phoenix_backend::perms::{ADMINISTRATOR, MANAGE_CHANNELS, MOVE_MEMBERS};

    #[test]
    fn moving_members_requires_voice_permissions_not_channel_reordering() {
        let connect = 1 << 20;
        assert!(can_move(false, MOVE_MEMBERS, connect));
        assert!(!can_move(false, MANAGE_CHANNELS, connect));
        assert!(!can_move(false, MOVE_MEMBERS, 0));
        assert!(can_move(false, ADMINISTRATOR, ADMINISTRATOR));
        assert!(can_move(true, 0, connect));
        assert!(!can_move(true, 0, 0));
    }
}

fn row<H: SidebarListHost>(entity: &Entity<H>, ix: usize, cx: &mut App) -> AnyElement {
    let app = entity.read(cx);
    if ix == 0 {
        return if app.favorites_view() {
            div().w_full().pt(z(12.)).into_any_element()
        } else if app.selected_guild().is_none() {
            crate::dm_list::top(entity, cx).into_any_element()
        } else {
            crate::sidebar_view::guild_top(app, entity.clone(), cx).into_any_element()
        };
    }
    if ix == app.sidebar_lists().sidebar_rows.len() + 1 {
        return div().w_full().h(z(bottom_spacer_h(app.vc().voice_channel.is_some()))).into_any_element();
    }
    let Some(r) = app.sidebar_lists().sidebar_rows.get(ix - 1).copied() else {
        return div().into_any_element();
    };
    if !cx.has_active_drag() {
        channel_dnd::set_over(None);
    }
    match r {
        SidebarRow::Category(id) => crate::sidebar_view::reorderable(
            app,
            entity,
            id,
            div().w_full().pr(z(SCROLL_GUTTER)).child(crate::sidebar_rows::category_row(app, entity, id)).into_any_element(),
        ),
        SidebarRow::Channel(id) => {
            let row = crate::sidebar_view::reorderable(app, entity, id, crate::channel_row::channel_row(app, entity, id));
            if app.channel(id).is_some_and(|ch| ch.guild.is_some() && matches!(ch.kind, ChannelKind::Voice | ChannelKind::Stage)) {
                voice_target(entity, id, ("voice-drop", id.0), row)
            } else {
                row
            }
        }
        _ => other_row(app, entity, r, ix),
    }
}

fn other_row<H: SidebarListHost>(app: &H, entity: &Entity<H>, r: SidebarRow, ix: usize) -> AnyElement {
    match r {
        SidebarRow::Category(id) | SidebarRow::Channel(id) => crate::channel_row::channel_row(app, entity, id),
        SidebarRow::Thread(id) => crate::sidebar_rows::thread_row(app, entity, id),
        SidebarRow::StageAudience(id) => app.stage_audience(id),
        SidebarRow::VoiceUser { user } => {
            if let Some(ch) = app.hidden_voice_channel(user).and_then(|id| app.channel(id)) {
                let users = sorted_voice(app, ch.voice_users.iter().copied());
                return app.collapsed_voice_list(&users);
            }
            let last = !matches!(app.sidebar_lists().sidebar_rows.get(ix), Some(SidebarRow::VoiceUser { .. } | SidebarRow::StageAudience(_)));
            let mut row = app.voice_user_row(entity, user);
            let source = app.sidebar_lists().sidebar_rows[..ix - 1].iter().rev().find_map(|r| match r {
                SidebarRow::Channel(id) => Some(*id),
                _ => None,
            });
            if let Some(source) = source
                && let Some(ch) = app.channel(source)
                && let Some(guild) = ch.guild
                && app.selected_guild() == Some(guild)
                && ch.voice_users.contains(&user)
                && matches!(ch.kind, ChannelKind::Voice | ChannelKind::Stage)
            {
                let drag = VoiceDrag { user, guild, source, name: voice_user_name(app, user) };
                let source_row = div().id(("voice-drag", user.0)).w_full()
                    .on_drag(drag, |d: &VoiceDrag, _, _, cx| {
                        cx.new(|_| crate::channel_list::DraggedChannel { id: d.user, name: d.name.clone() })
                    })
                    .child(row).into_any_element();
                row = voice_target(entity, source, ("voice-drop-user", user.0), source_row);
            }
            div().w_full().flex().flex_col().when(last, |d| d.pb(z(16.))).child(row).into_any_element()
        }
    }
}

pub fn bottom_spacer_h(in_voice: bool) -> f32 {
    crate::sidebar_view::panels_spacing() + crate::sidebar_view::PANELS_OVERLAP + 64. + if in_voice { 96. } else { 0. }
}

#[cfg(test)]
mod tests {
    use super::bottom_spacer_h;
    use crate::sidebar_view::{PANELS_OVERLAP, panels_spacing};
    use phoenix_theme::m;

    #[test]
    fn bottom_spacer_clears_user_and_voice_panels() {
        let base = bottom_spacer_h(false);
        let voice = bottom_spacer_h(true);
        assert!(base >= panels_spacing() + PANELS_OVERLAP + m::USER_PANEL_H);
        assert!(voice > base);
    }
}
