use std::{cell::RefCell, rc::Rc};

use gpui::{AnyElement, App, ClickEvent, Context, Entity, Pixels, Point, SharedString, Window};
use phoenix_model::{Id, Role};
use phoenix_ui_kit::context_menu::{self, Dismiss, MenuItem};

use crate::host::MenusHost;

const MANAGE_ROLES: u64 = 1 << 28;
const MANAGE_NICKNAMES: u64 = 1 << 27;
const ROLE_DEFAULT: u32 = 0x99AAB5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserRelation {
    pub friend: bool,
    pub blocked: bool,
    pub nicknamed: bool,
    pub pending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallRing {
    Ring,
    Stop,
}

pub fn call_ring(me: bool, bot: bool, system: bool, friend: bool, user: Id, in_call: &[Id], ringing: &[Id]) -> Option<CallRing> {
    if me || bot || system || !friend || in_call.is_empty() || in_call.contains(&user) {
        return None;
    }
    Some(if ringing.contains(&user) { CallRing::Stop } else { CallRing::Ring })
}

pub struct VoiceMenu {
    pub watch: Option<MenuItem>,
    pub moves: Option<MenuItem>,
    pub mods: Vec<MenuItem>,
}

pub trait UserMenuHost: MenusHost {
    fn relation(&self, user: Id) -> UserRelation;
    fn user_in_voice(&self, user: Id) -> bool;
    fn call_ring_state(&self, tile: bool, user: Id) -> Option<(Id, &[Id], &[Id])>;
    fn send_call_ring(&mut self, channel: Id, user: Id, action: CallRing, cx: &mut Context<Self>);
    fn note_label(&self, user: Id) -> &'static str;
    fn can_manage_role(&self, guild: Id, role: &Role) -> bool;
    fn can_manage_user(&self, guild: Id, user: Id) -> bool;
    fn voice_menu(&self, user: Id, guild: Option<Id>, e: &Entity<Self>) -> VoiceMenu;
    fn local_voice_items(&self, user: Id, tile: bool, cx: &mut Context<Self>) -> Vec<MenuItem>;
    fn app_command_items(&self, e: &Entity<Self>, user: Id, guild: Id, dismiss: Dismiss, cx: &mut Context<Self>) -> Vec<MenuItem>;
    fn moderation_items(&self, user: Id, guild: Option<Id>, e: &Entity<Self>) -> Vec<MenuItem>;
    fn open_profile_at(&mut self, user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>);
    fn open_friend_nickname(&mut self, user: Id, cx: &mut Context<Self>);
    fn open_nickname(&mut self, guild: Id, user: Option<Id>, cx: &mut Context<Self>);
    fn friend_menu_action(&mut self, user: Id, cx: &mut Context<Self>);
}

type Act<H> = Rc<dyn Fn(&mut H, &ClickEvent, &mut Window, &mut Context<H>)>;

#[derive(Clone, Copy)]
struct Open {
    user: Id,
    guild: Option<Id>,
    pos: Point<Pixels>,
    tile: bool,
    media: bool,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

pub fn close() -> bool {
    OPEN.with(|open| open.borrow_mut().take().is_some())
}

pub fn open(user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window) {
    OPEN.with(|o| *o.borrow_mut() = Some(Open { user, guild, pos, tile: false, media: false }));
    window.refresh();
}

pub fn open_media(user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window) {
    OPEN.with(|o| *o.borrow_mut() = Some(Open { user, guild, pos, tile: false, media: true }));
    window.refresh();
}

pub fn open_tile(user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window) {
    OPEN.with(|o| *o.borrow_mut() = Some(Open { user, guild, pos, tile: true, media: true }));
    window.refresh();
}

fn act<H: UserMenuHost>(e: &Entity<H>, label: SharedString, f: Act<H>) -> MenuItem {
    let e = e.clone();
    MenuItem::action(label, None, move |ev, w, cx: &mut App| e.update(cx, |a, cx| f(a, ev, w, cx)))
}

fn copy_id(u: Id) -> MenuItem {
    MenuItem::action(phoenix_i18n::t!("common.copy_user_id"), Some(phoenix_theme::icons::path("id")), move |_, _, cx: &mut App| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(u.0.to_string()))
    })
}

pub fn render<H: UserMenuHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let o = OPEN.with(|o| *o.borrow())?;
    let e = cx.entity();
    let me = o.user == app.me().id;
    let (u, g) = (o.user, o.guild);
    let dismiss: Dismiss = Rc::new(|w, _| {
        OPEN.with(|o| *o.borrow_mut() = None);
        w.refresh();
    });
    if !me && app.user(u).is_none() {
        return Some(context_menu::render(o.pos, vec![copy_id(u)], dismiss));
    }
    let voice = app.voice_menu(u, g, &e);
    let mut items = Vec::new();
    items.push(act(&e, phoenix_i18n::t!("menu.profile"), Rc::new(move |a: &mut H, _, _, cx| a.open_profile_modal(u, cx))));
    if app.selected_channel().is_some() {
        items.push(act(&e, phoenix_i18n::t!("menu.mention"), Rc::new(move |a: &mut H, _, w, cx| a.insert_mention(format!("<@{}>", u.0), w, cx))));
    }
    if !me {
        items.push(act(&e, phoenix_i18n::t!("menu.send_message"), Rc::new(move |a: &mut H, _, _, cx| a.message_user(u, cx))));
    }
    let rel = app.relation(u);
    let bot = app.user(u).is_some_and(|x| x.bot);
    if !me && !bot && rel.friend && !rel.blocked {
        items.push(act(&e, phoenix_i18n::t!("menu.start_call"), Rc::new(move |a: &mut H, _, _, cx| a.open_call_ui(u, cx))));
    }
    if let Some((channel, in_call, ringing)) = app.call_ring_state(o.tile, u) {
        let system = app.user(u).is_some_and(|x| x.is_system());
        if let Some(action) = call_ring(me, bot, system, rel.friend, u, in_call, ringing) {
            let key = match action {
                CallRing::Ring => "menu.ring_call",
                CallRing::Stop => "menu.stop_ringing",
            };
            items.push(act(&e, phoenix_i18n::t!(key), Rc::new(move |a: &mut H, _, _, cx| a.send_call_ring(channel, u, action, cx))));
        }
    }
    if !me && !app.streamer_hides_info() {
        items.push(
            act(&e, phoenix_i18n::t!(app.note_label(u)), Rc::new(move |a: &mut H, ev, w, cx| a.open_profile_at(u, g, ev.position(), w, cx)))
                .with_subtext(phoenix_i18n::t!("menu.note_subtext")),
        );
    }
    if !me && rel.friend {
        items.push(act(&e, phoenix_modals_ui::nickname::friend_title(rel.nicknamed), Rc::new(move |a: &mut H, _, _, cx| a.open_friend_nickname(u, cx))));
    }
    if let Some(w) = voice.watch {
        items.push(w);
    }
    items.push(MenuItem::Separator);
    if o.media && app.user_in_voice(u) {
        let local = app.local_voice_items(u, o.tile, cx);
        if me {
            items.extend(local.into_iter().take(2));
        } else {
            items.extend(local);
        }
    }
    if let Some(gid) = g {
        if me {
            items.push(act(&e, phoenix_i18n::t!("menu.edit_server_profile"), Rc::new(move |a: &mut H, _, _, cx| a.open_server_profile(gid, cx))));
        } else if app.has_permission(Some(gid), MANAGE_NICKNAMES) && app.can_manage_user(gid, u) {
            items.push(act(&e, phoenix_i18n::t!("menu.change_nickname"), Rc::new(move |a: &mut H, _, _, cx| a.open_nickname(gid, Some(u), cx))));
        }
        let apps = app.app_command_items(&e, u, gid, dismiss.clone(), cx);
        let apps = if apps.is_empty() { vec![MenuItem::disabled(phoenix_i18n::t!("menu.apps_none"), None)] } else { apps };
        items.push(MenuItem::submenu_with_icon(phoenix_i18n::t!("menu.apps"), "apps", apps));
    }
    if !me {
        if !bot {
            let invites: Vec<MenuItem> = app
                .guilds()
                .iter()
                .filter(|x| Some(x.id) != g)
                .map(|x| {
                    let gid = x.id;
                    act(&e, x.name.clone(), Rc::new(move |a: &mut H, _, _, cx| a.open_invite_people(gid, cx)))
                })
                .collect();
            if !invites.is_empty() {
                items.push(MenuItem::submenu(phoenix_i18n::t!("menu.invite_to_server"), invites));
            }
            if rel.friend {
                items.push(act(&e, phoenix_i18n::t!("menu.remove_friend"), Rc::new(move |a: &mut H, _, _, cx| a.confirm_remove_friend(u, cx))));
            } else if rel.pending {
                items.push(MenuItem::disabled(phoenix_i18n::t!("friends.request_sent_menu"), None));
            } else if rel.blocked {
                items.push(MenuItem::disabled(phoenix_i18n::t!("friends.add"), None));
            } else {
                items.push(act(&e, phoenix_i18n::t!("friends.add"), Rc::new(move |a: &mut H, _, _, cx| a.friend_menu_action(u, cx))));
            }
        }
        if rel.blocked {
            items.push(act(&e, phoenix_i18n::t!("friends.unblock"), Rc::new(move |a: &mut H, _, _, cx| a.unblock_user(u, cx))));
        } else {
            let ign = if app.user_ignored(u) { "menu.unignore" } else { "menu.ignore" };
            items.push(act(&e, phoenix_i18n::t!(ign), Rc::new(move |a: &mut H, _, _, cx| a.request_ignore(u, cx))));
            items.push(MenuItem::danger(phoenix_i18n::t!("menu.block"), None, {
                let e = e.clone();
                move |_, _, cx: &mut App| e.update(cx, |a, cx| a.confirm_block(u, cx))
            }));
        }
    }
    let mut roles_shown = false;
    if let Some(gid) = g {
        let manage = app.has_permission(Some(gid), MANAGE_ROLES);
        let has = app.member_roles(gid, u);
        let mut roles: Vec<&Role> = app.guild_roles(gid).iter().filter(|r| r.id != gid && (manage || has.contains(&r.id))).collect();
        roles.sort_by_key(|r| -r.position);
        let rows: Vec<MenuItem> = roles
            .into_iter()
            .filter_map(|r| {
                let e = e.clone();
                let (role, on) = (r.id, has.contains(&r.id));
                let locked = !app.can_manage_role(gid, r);
                if locked && !on {
                    return None;
                }
                let row = MenuItem::check(r.name.clone(), on, move |_, _, cx: &mut App| e.update(cx, |a, cx| a.set_member_role(gid, u, role, !on, cx)))
                    .with_dot(r.color.unwrap_or(ROLE_DEFAULT));
                Some(if locked { row.as_disabled() } else { row })
            })
            .collect();
        if !rows.is_empty() {
            items.push(MenuItem::Separator);
            items.push(MenuItem::submenu(phoenix_i18n::t!("menu.roles"), rows));
            roles_shown = true;
        }
    }
    if let Some(m) = voice.moves {
        if !roles_shown {
            items.push(MenuItem::Separator);
        }
        items.push(m);
    }
    let mut moderation = app.moderation_items(u, g, &e);
    if !voice.mods.is_empty() {
        let at = if moderation.is_empty() {
            moderation.push(MenuItem::Separator);
            1
        } else {
            let has_mod_view = moderation.get(1).is_some_and(|m| matches!(m, MenuItem::Action { danger: false, .. }));
            1 + has_mod_view as usize
        };
        moderation.splice(at..at, voice.mods);
    }
    items.extend(moderation);
    if app.synced().developer_mode {
        items.push(MenuItem::Separator);
        items.push(copy_id(u));
    }
    Some(context_menu::render(o.pos, items, dismiss))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_entry_follows_the_call() {
        let (u, other) = (Id(2), Id(1));
        let ring = |me, bot, system, friend, in_call: &[Id], ringing: &[Id]| call_ring(me, bot, system, friend, u, in_call, ringing);
        assert_eq!(ring(false, false, false, true, &[other], &[]), Some(CallRing::Ring));
        assert_eq!(ring(false, false, false, true, &[other], &[u]), Some(CallRing::Stop));
        assert_eq!(ring(false, false, false, true, &[other, u], &[]), None);
        assert_eq!(ring(false, false, false, true, &[other, u], &[u]), None);
        assert_eq!(ring(false, false, false, true, &[], &[u]), None);
        assert_eq!(ring(true, false, false, true, &[other], &[]), None);
        assert_eq!(ring(false, true, false, true, &[other], &[]), None);
        assert_eq!(ring(false, false, true, true, &[other], &[]), None);
        assert_eq!(ring(false, false, false, false, &[other], &[]), None);
    }
}
