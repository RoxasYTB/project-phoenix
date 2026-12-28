use std::rc::Rc;

use gpui::{Context, Entity, Pixels, Point, SharedString, Window};

use crate::{
    app::PhoenixApp,
    model::{Id, Role},
    ui::{
        context_menu::{self, MenuItem},
        home::data::{NavEvent, NavReply, NavRequest, RelAction, Relationship, RelationshipKind},
    },
};

pub use phoenix_menus_ui::user_menu::*;

impl UserMenuHost for PhoenixApp {
    fn relation(&self, user: Id) -> UserRelation {
        let r = self.nav.relationship(user);
        let kind = r.map(|r| r.kind);
        UserRelation {
            friend: kind == Some(RelationshipKind::Friend),
            blocked: kind == Some(RelationshipKind::Blocked),
            nicknamed: r.is_some_and(|r| r.nickname.is_some()),
            pending: self.nav.pending_friend_actions.contains(&user),
        }
    }

    fn user_in_voice(&self, user: Id) -> bool {
        self.channels.values().any(|c| c.guild.is_some() && c.kind != crate::model::ChannelKind::Category && c.voice_users.contains(&user))
            || self.parity.call_users.values().any(|users| users.contains(&user))
    }

    fn call_ring_state(&self, tile: bool, user: Id) -> Option<(Id, &[Id], &[Id])> {
        let channel = if tile { self.vc.voice_channel } else { self.sel.channel }?;
        if self.channels.get(&channel)?.guild.is_some() || !crate::ui::inbox::dm_recipients(self, channel).contains(&user) {
            return None;
        }
        let in_call = self.parity.call_users.get(&channel).map(Vec::as_slice).unwrap_or_default();
        let ringing = self.parity.call_ringing.get(&channel).map(Vec::as_slice).unwrap_or_default();
        Some((channel, in_call, ringing))
    }

    fn send_call_ring(&mut self, channel: Id, user: Id, action: CallRing, cx: &mut Context<Self>) {
        let write = match action {
            CallRing::Ring => crate::actions::guard::GuardedWrite::ring_call_user(channel.0, user.0),
            CallRing::Stop => crate::actions::guard::GuardedWrite::stop_ringing_user(channel.0, user.0),
        };
        self.blocked_write(write, cx);
    }

    fn note_label(&self, user: Id) -> &'static str {
        crate::actions::user::note_label(self, user)
    }

    fn can_manage_role(&self, guild: Id, role: &Role) -> bool {
        crate::actions::user::can_manage_role(self, guild, role)
    }

    fn can_manage_user(&self, guild: Id, user: Id) -> bool {
        crate::actions::user::can_manage_user(self, guild, user)
    }

    fn voice_menu(&self, user: Id, guild: Option<Id>, e: &Entity<Self>) -> VoiceMenu {
        let v = crate::actions::user::voice_items(self, user, guild, e);
        VoiceMenu { watch: v.watch, moves: v.moves, mods: v.mods }
    }

    fn local_voice_items(&self, user: Id, tile: bool, cx: &mut Context<Self>) -> Vec<MenuItem> {
        crate::ui::voice_panel::user_menu_items(self, user, tile, cx)
    }

    fn app_command_items(&self, e: &Entity<Self>, user: Id, guild: Id, dismiss: context_menu::Dismiss, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let Some(ch) = self.sel.channel.filter(|c| self.channels.get(c).is_some_and(|c| c.guild == Some(guild))) else { return Vec::new() };
        crate::ui::chat::slash::ensure_loaded(self, cx);
        crate::ui::chat::slash::user_commands(self, cx)
            .into_iter()
            .map(|c| {
                let ee = e.clone();
                let dismiss = dismiss.clone();
                let icon = crate::ui::chat::slash::app_icon(&c, 20.);
                let label: SharedString = c.name.clone().into();
                let run: context_menu::Handler = Rc::new(move |_, w, cx| {
                    let c = c.clone();
                    dismiss(w, cx);
                    ee.update(cx, |a, cx| crate::ui::chat::slash::run_message_command(a, c, ch, user, cx))
                });
                MenuItem::leading(label, icon, None, Some(run))
            })
            .collect()
    }

    fn moderation_items(&self, user: Id, guild: Option<Id>, e: &Entity<Self>) -> Vec<MenuItem> {
        crate::ui::inbox::moderation_items(self, user, guild, e)
    }

    fn open_profile_at(&mut self, user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::open_profile(self, user, guild, pos, window, cx);
    }

    fn open_friend_nickname(&mut self, user: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_friend_nickname(self, user, cx);
    }

    fn open_nickname(&mut self, guild: Id, user: Option<Id>, cx: &mut Context<Self>) {
        PhoenixApp::open_nickname(self, guild, user, cx);
    }

    fn friend_menu_action(&mut self, user: Id, cx: &mut Context<Self>) {
        PhoenixApp::friend_menu_action(self, user, cx);
    }
}

impl PhoenixApp {
    pub(crate) fn friend_menu_action(&mut self, user: Id, cx: &mut Context<Self>) {
        if user == self.me.id || self.users.get(&user).is_some_and(|u| u.bot) {
            return;
        }
        let previous = self.nav.relationship(user).map(|r| r.kind).unwrap_or(RelationshipKind::None);
        if matches!(previous, RelationshipKind::Friend | RelationshipKind::Blocked) || !self.nav.pending_friend_actions.insert(user) {
            return;
        }
        let account = self.me.id;
        self.nav_request(NavRequest::Relationship { user, action: RelAction::Accept }, cx, move |app, result, cx| {
            if app.me.id != account || !app.nav.pending_friend_actions.remove(&user) {
                return;
            }
            match result {
                Ok(NavReply::Done) => {
                    let existing = app.nav.relationship(user).cloned();
                    let kind = if previous == RelationshipKind::Incoming { RelationshipKind::Friend } else { RelationshipKind::Outgoing };
                    if existing.as_ref().map(|r| r.kind).unwrap_or(RelationshipKind::None) == previous {
                        app.nav.apply(NavEvent::RelationshipUpsert(Relationship {
                            kind,
                            ..existing.unwrap_or(Relationship { user, kind, nickname: None, since: None, ignored: false, spam: false, note: None })
                        }));
                    }
                    app.refresh_relationships(cx);
                }
                Err(error) => {
                    let tag = app.users.get(&user).map_or("", |u| u.name.as_ref());
                    let msg = crate::ui::home::add_friend::Failure::decode(&error.0)
                        .map_or_else(|| error.0.into(), |failure| crate::ui::home::add_friend::inline_error(&failure, tag));
                    app.parity_toast(msg, cx);
                    app.refresh_relationships(cx);
                }
                _ => {}
            }
        });
        cx.notify();
    }

    pub(crate) fn relationship_action(&mut self, user: Id, action: RelAction, cx: &mut Context<Self>) {
        self.nav_request(NavRequest::Relationship { user, action }, cx, |_, _, _| {});
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{backend::Backend, mock::MockBackend};
    use phoenix_backend::types::commands_state::ParityEvent;

    #[gpui::test]
    fn call_ringing_follows_the_call_events(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let dm = Id(950);
                let call = |ringing: Vec<Id>| ParityEvent::Call { channel: dm, message: None, ringing, voice: None, region: None };
                crate::commands::state::on_event(app, call(vec![Id(2)]), cx);
                assert_eq!(app.parity.call_ringing.get(&dm), Some(&vec![Id(2)]));
                crate::commands::state::on_event(app, call(Vec::new()), cx);
                assert!(!app.parity.call_ringing.contains_key(&dm));
            })
            .unwrap();
    }
}
