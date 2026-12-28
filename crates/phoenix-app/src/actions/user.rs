use gpui::{App, Context};
use phoenix_api::rest::{members::VoiceMod, reporting::ReportTarget};
use phoenix_backend::{perms::{CONNECT, has_perm}, reducers::members};

use super::{ActionRequest, DEAFEN_MEMBERS, MOVE_MEMBERS, MUTE_MEMBERS, has};
use crate::{
    app::PhoenixApp,
    discord_backend::convert::sf,
    model::{ChannelKind, Id},
    ui::context_menu::MenuItem,
};

pub use phoenix_actions::user::{is_ignored, set_member_role, toggle_ignore, voice_moderate};

pub fn note_label(app: &PhoenixApp, u: Id) -> &'static str {
    if app.people.profiles.get(&u).is_some_and(|p| !p.note.is_empty()) { "menu.edit_note" } else { "menu.add_note" }
}

impl PhoenixApp {
    pub fn open_server_profile(&mut self, guild: Id, cx: &mut Context<Self>) {
        crate::ui::settings::open(self, cx);
        if let Some(s) = self.settings.as_mut() {
            s.page = crate::ui::settings::Page::Profiles;
        }
        crate::ui::settings::profile_editor::open_scoped(self, guild, cx);
        cx.notify();
    }

    pub fn open_voice_channel(&mut self, cx: &mut Context<Self>) {
        let Some(ch) = self.vc.voice_channel else { return };
        let guild = self.channels.get(&ch).and_then(|c| c.guild);
        if self.sel.guild != guild || self.side.favorites_view {
            self.select_guild(guild, cx);
        }
        self.open_channel_chat(ch, cx);
        if guild.is_some() {
            crate::ui::call_view::show(ch);
        }
        cx.notify();
    }

    pub fn open_voice_chat(&mut self, channel: Id, cx: &mut Context<Self>) {
        if self.vc.voice_channel == Some(channel) {
            self.open_voice_channel(cx);
        } else {
            self.open_channel_chat(channel, cx);
        }
        crate::ui::call_view::set_chat_open(channel, true);
        cx.notify();
    }

    pub fn open_call_ui(&mut self, user: Id, cx: &mut Context<Self>) {
        self.open_dm_with(user, cx);
        let ch = self.sel.channel.unwrap_or(Id(0));
        crate::ui::modals::member::open_call(ch, user);
        cx.notify();
    }

    pub fn remove_profile_role(&mut self, guild: Id, user: Id, role: &crate::model::Role, cx: &mut Context<Self>) {
        let current = crate::ui::profile::member_role_ids(self, guild, user);
        let remaining: Vec<Id> = current.into_iter().filter(|r| *r != role.id).collect();
        if let Some(m) = members::member_mut(&mut self.members, guild, user) {
            m.roles.retain(|r| *r != role.id);
        }
        if let Some(p) = self.people.profiles.get_mut(&user) {
            p.roles.retain(|r| *r != role.id);
        }
        let req = if role.connection {
            ActionRequest::UnassignRoleConnection { guild, role: role.id }
        } else {
            ActionRequest::SetMemberRoles { guild, user, roles: remaining }
        };
        self.action(req, cx, |a, r, cx| {
            if r.is_err() {
                a.parity_toast(crate::t!("profile.role_update_failed"), cx);
            }
        });
        cx.notify();
    }

    pub fn add_profile_role(&mut self, guild: Id, user: Id, role: &crate::model::Role, cx: &mut Context<Self>) {
        let mut roles = crate::ui::profile::member_role_ids(self, guild, user);
        if roles.contains(&role.id) {
            return;
        }
        roles.push(role.id);
        let id = role.id;
        phoenix_actions::user::set_local_role(self, guild, user, id, true);
        self.action(ActionRequest::SetMemberRoles { guild, user, roles }, cx, move |a, r, cx| {
            if r.is_err() {
                phoenix_actions::user::set_local_role(a, guild, user, id, false);
                a.parity_toast(crate::t!("profile.role_update_failed"), cx);
                cx.notify();
            }
        });
        cx.notify();
    }

    pub fn open_mod_view(&mut self, guild: Id, user: Id, cx: &mut Context<Self>) {
        crate::ui::mod_view::open(self, guild, user, cx);
    }

    pub fn report_user(&mut self, user: Id, guild: Option<Id>, cx: &mut Context<Self>) {
        self.open_report(ReportTarget::User { user: sf(user), guild: guild.map(sf) }, cx);
    }

}

type Ent = gpui::Entity<PhoenixApp>;

fn item(e: &Ent, label: gpui::SharedString, f: impl Fn(&mut PhoenixApp, &mut Context<PhoenixApp>) + 'static) -> MenuItem {
    let e = e.clone();
    MenuItem::action(label, None, move |_, _, cx: &mut App| e.update(cx, |a, cx| f(a, cx)))
}

#[derive(Default)]
pub struct VoiceItems {
    pub watch: Option<MenuItem>,
    pub moves: Option<MenuItem>,
    pub mods: Vec<MenuItem>,
}

pub fn voice_items(app: &PhoenixApp, user: Id, guild: Option<Id>, e: &Ent) -> VoiceItems {
    let mut out = VoiceItems::default();
    let Some(vc) = app.channels.values().find(|c| c.kind != ChannelKind::Category && c.guild.is_some() && c.voice_users.contains(&user)).map(|c| (c.id, c.guild)) else {
        return out;
    };
    let me = user == app.me.id;
    let g = guild.or(vc.1);
    let f = crate::ui::voice_panel::flags(user);
    if f.stream && !me {
        out.watch = Some(item(e, crate::t!("voice.watch_stream"), move |a, cx| {
            let key = crate::voice::stream::key(vc.1.map(|g| g.0), vc.0.0, user.0);
            crate::ui::voice_row::watch_from_sidebar(a, key, cx);
        }));
    } else if !me {
        out.watch = super::stream_request::item(app, vc.0, user, e);
    }
    let Some(g) = g else { return out };
    out.moves = move_items(app, vc.0, g, user, e);
    out.mods.extend(crate::ui::stage::user_items(app, vc.0, user, e));
    if has(app, Some(g), MUTE_MEMBERS) {
        let on = f.server_mute;
        let e = e.clone();
        out.mods.push(
            MenuItem::check(crate::t!("voice.server_mute"), on, move |_, _, cx: &mut App| {
                e.update(cx, |a, cx| voice_moderate(a, g, user, VoiceMod::Mute(!on), cx))
            })
            .as_danger(),
        );
    }
    if has(app, Some(g), DEAFEN_MEMBERS) {
        let on = f.server_deaf;
        let e = e.clone();
        out.mods.push(
            MenuItem::check(crate::t!("voice.server_deafen"), on, move |_, _, cx: &mut App| {
                e.update(cx, |a, cx| voice_moderate(a, g, user, VoiceMod::Deafen(!on), cx))
            })
            .as_danger(),
        );
    }
    let mover = has(app, Some(g), MOVE_MEMBERS);
    if mover && !me {
        let e2 = e.clone();
        out.mods.push(MenuItem::danger(crate::t!("menu.disconnect_member"), None, move |_, _, cx: &mut App| {
            e2.update(cx, |a, cx| voice_moderate(a, g, user, VoiceMod::Move(None), cx))
        }));
    }
    out
}

fn move_items(app: &PhoenixApp, current: Id, guild: Id, user: Id, e: &Ent) -> Option<MenuItem> {
    let me = user == app.me.id;
    if !me && !has(app, Some(guild), MOVE_MEMBERS) {
        return None;
    }
    let mut targets: Vec<_> = app
        .channels
        .values()
        .filter(|c| c.guild == Some(guild) && c.id != current && matches!(c.kind, ChannelKind::Voice | ChannelKind::Stage))
        .filter(|c| {
            let mine = app.backend.channel_permissions(c.id);
            let theirs = if me { None } else { app.backend.member_permissions(c.id, user) };
            move_target(me, mine, theirs, crate::ui::call_view::channel_full(app, c.id))
        })
        .map(|c| (c.position, c.id, c.name.clone()))
        .collect();
    targets.sort_by_key(|t| (t.0, t.1.0));
    if targets.is_empty() {
        return None;
    }
    let rows = targets
        .into_iter()
        .map(|(_, ch, name)| {
            item(e, name, move |a, cx| move_member(a, guild, user, ch, cx))
        })
        .collect();
    Some(MenuItem::submenu(crate::t!("voice.move_to"), rows))
}

fn move_target(me: bool, mine: Option<u64>, theirs: Option<u64>, full: bool) -> bool {
    let may = |p: Option<u64>, bit| p.is_none_or(|p| has_perm(p, bit));
    let reachable = if me { may(mine, CONNECT) } else { may(mine, MOVE_MEMBERS) && (may(mine, CONNECT) || may(theirs, CONNECT)) };
    reachable && !full
}

pub fn move_member(app: &mut PhoenixApp, guild: Id, user: Id, channel: Id, cx: &mut Context<PhoenixApp>) {
    if user == app.me.id {
        app.join_voice(Some(channel), cx);
    } else {
        voice_moderate(app, guild, user, VoiceMod::Move(Some(sf(channel))), cx);
    }
}

fn hierarchy(app: &PhoenixApp, guild: Id) -> members::Hierarchy<'_> {
    members::Hierarchy::of(app.me.id, &app.guilds, &app.roles, &app.members, guild)
}

pub fn can_manage_user(app: &PhoenixApp, guild: Id, user: Id) -> bool {
    hierarchy(app, guild).can_manage_user(user)
}

pub fn can_grant_role(app: &PhoenixApp, guild: Id, role: &crate::model::Role) -> bool {
    hierarchy(app, guild).can_grant_role(app.backend.my_role_ids(guild).as_deref(), role)
}

pub fn can_manage_role(app: &PhoenixApp, guild: Id, role: &crate::model::Role) -> bool {
    hierarchy(app, guild).can_manage_role(role)
}

pub fn is_admin(app: &PhoenixApp, guild: Id, user: Id) -> bool {
    members::guild_owner(&app.guilds, guild) == Some(user)
        || app
            .guild_channels
            .get(&guild)
            .and_then(|v| v.first())
            .and_then(|ch| app.backend.member_permissions(*ch, user))
            .is_some_and(|p| p & super::ADMINISTRATOR != 0)
}

#[cfg(test)]
mod voice_menu_tests {
    use std::sync::Arc;

    use super::*;
    use crate::{backend::{Backend, Credentials}, mock::MockBackend};

    fn labels(items: &[MenuItem]) -> Vec<String> {
        items
            .iter()
            .filter_map(|i| match i {
                MenuItem::Action { label, .. } | MenuItem::Check { label, .. } | MenuItem::Submenu { label, .. } => Some(label.to_string()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn move_targets_follow_the_client_rules() {
        assert!(move_target(true, None, None, false));
        assert!(!move_target(true, Some(0), None, false));
        assert!(move_target(true, Some(CONNECT), None, false));
        assert!(!move_target(true, Some(CONNECT), None, true));
        assert!(!move_target(false, Some(CONNECT), Some(CONNECT), false));
        assert!(move_target(false, Some(MOVE_MEMBERS), Some(CONNECT), false));
        assert!(!move_target(false, Some(MOVE_MEMBERS), Some(0), false));
    }

    #[gpui::test]
    fn voice_participant_menu_depends_on_who_is_in_voice(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let g = Id(101);
                app.select_guild(Some(g), cx);
                let voice = app.guild_channels[&g].iter().copied().filter(|c| matches!(app.channels[c].kind, ChannelKind::Voice | ChannelKind::Stage)).collect::<Vec<_>>();
                let me = app.me.id;
                let other = Id(3);
                let e = cx.entity();
                app.channels.values_mut().for_each(|c| c.voice_users.clear());
                let outside = voice_items(app, other, Some(g), &e);
                assert!(outside.moves.is_none() && outside.mods.is_empty() && outside.watch.is_none());
                app.channels.get_mut(&voice[0]).unwrap().voice_users = vec![me, other];
                let mine = voice_items(app, me, Some(g), &e);
                assert_eq!(labels(&mine.mods), vec![crate::t!("voice.server_mute").to_string(), crate::t!("voice.server_deafen").to_string()]);
                let targets = match mine.moves {
                    Some(MenuItem::Submenu { items, .. }) => labels(&items),
                    _ => Vec::new(),
                };
                assert_eq!(targets, voice[1..].iter().map(|c| app.channels[c].name.to_string()).collect::<Vec<_>>());
                backend.set_channel_permissions(voice[1], 0);
                let limited = match voice_items(app, me, Some(g), &e).moves {
                    Some(MenuItem::Submenu { items, .. }) => labels(&items),
                    _ => Vec::new(),
                };
                assert_eq!(limited, voice[2..].iter().map(|c| app.channels[c].name.to_string()).collect::<Vec<_>>());
                let theirs = voice_items(app, other, Some(g), &e);
                assert_eq!(
                    labels(&theirs.mods),
                    vec![crate::t!("voice.server_mute").to_string(), crate::t!("voice.server_deafen").to_string(), crate::t!("menu.disconnect_member").to_string()]
                );
                let own = crate::ui::voice_panel::user_menu_items(app, me, false, cx);
                assert_eq!(labels(&own)[..2], [crate::t!("voice.mute").to_string(), crate::t!("voice.deafen").to_string()]);
                let their_local = crate::ui::voice_panel::user_menu_items(app, other, false, cx);
                assert_eq!(labels(&their_local)[..3], [crate::t!("voice.mute").to_string(), crate::t!("voice.mute_soundboard").to_string(), crate::t!("voice.disable_video").to_string()]);
            })
            .unwrap();
    }
}
