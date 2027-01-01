use gpui::{AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled, Window, div, prelude::*};
use phoenix_backend::{backend::Backend as _, perms::{CONNECT, MOVE_MEMBERS, has_perm}};
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{Palette, c, z};

use crate::sidebar_list::{SidebarListHost, voice_user_name};

#[derive(Clone)]
pub struct VoiceDrag {
    pub user: Id,
    pub guild: Id,
    pub source: Id,
    pub name: SharedString,
}

impl Render for VoiceDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(z(10.))
            .py(z(6.))
            .rounded(z(8.))
            .bg(c(Palette::BG_FLOATING))
            .text_size(z(14.))
            .text_color(c(Palette::TEXT_NORMAL))
            .child(self.name.clone())
    }
}

fn permissions<H: SidebarListHost>(app: &H, guild: Id, channel: Id) -> u64 {
    app.backend().channel_permissions(channel).unwrap_or_else(|| app.backend().guild_permissions(guild))
}

fn may_take(source: u64) -> bool {
    has_perm(source, MOVE_MEMBERS)
}

fn may_put(source: u64, destination: u64) -> bool {
    may_take(source) && has_perm(destination, MOVE_MEMBERS) && has_perm(destination, CONNECT)
}

pub fn drag_of<H: SidebarListHost>(app: &H, user: Id) -> Option<VoiceDrag> {
    let guild = app.selected_guild().filter(|_| !app.favorites_view())?;
    if H::view_as_active(guild) {
        return None;
    }
    let source = app.guild_channel_ids(guild).into_iter().find(|id| app.channel(*id).is_some_and(|ch| ch.voice_users.contains(&user)))?;
    may_take(permissions(app, guild, source)).then(|| VoiceDrag { user, guild, source, name: voice_user_name(app, user) })
}

pub fn permits_drop<H: SidebarListHost>(app: &H, drag: &VoiceDrag, target: Id) -> bool {
    let (Some(from), Some(to)) = (app.channel(drag.source), app.channel(target)) else { return false };
    if drag.source == target
        || from.guild != Some(drag.guild)
        || to.guild != from.guild
        || !from.voice_users.contains(&drag.user)
        || !matches!(to.kind, ChannelKind::Voice | ChannelKind::Stage)
        || H::view_as_active(drag.guild)
    {
        return false;
    }
    may_put(permissions(app, drag.guild, drag.source), permissions(app, drag.guild, target))
}

pub fn drop_voice_user<H: SidebarListHost>(app: &mut H, drag: &VoiceDrag, target: Id, cx: &mut Context<H>) {
    if permits_drop(app, drag, target) {
        app.move_voice_user(drag.guild, drag.user, target, cx);
        cx.notify();
    }
}

pub fn source<H: SidebarListHost>(app: &H, user: Id, row: gpui::Div) -> AnyElement {
    let row = row.id(("voice-drag", user.0));
    match drag_of(app, user) {
        Some(drag) => row.on_drag(drag, |drag: &VoiceDrag, _, _, cx| cx.new(|_| drag.clone())).into_any_element(),
        None => row.into_any_element(),
    }
}

pub fn target<H: SidebarListHost>(app: &H, entity: &Entity<H>, id: Id, row: AnyElement) -> AnyElement {
    if !app.channel(id).is_some_and(|ch| matches!(ch.kind, ChannelKind::Voice | ChannelKind::Stage)) {
        return row;
    }
    let check = entity.clone();
    let drop_to = entity.clone();
    div()
        .id(("voice-drop", id.0))
        .w_full()
        .rounded(z(8.))
        .drag_over::<VoiceDrag>(move |style, drag, _, cx| if permits_drop(check.read(cx), drag, id) { style.bg(c(Palette::BLURPLE).opacity(0.4)) } else { style })
        .on_drop(move |drag: &VoiceDrag, _, cx| drop_to.update(cx, |app, cx| drop_voice_user(app, drag, id, cx)))
        .child(row)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_needs_move_members_on_both_sides_and_connect_on_the_destination() {
        let both = MOVE_MEMBERS | CONNECT;
        assert!(may_put(MOVE_MEMBERS, both));
        assert!(!may_take(CONNECT));
        assert!(!may_put(CONNECT, both));
        assert!(!may_put(MOVE_MEMBERS, CONNECT));
        assert!(!may_put(MOVE_MEMBERS, MOVE_MEMBERS));
        assert!(may_put(1 << 3, 1 << 3));
    }
}
