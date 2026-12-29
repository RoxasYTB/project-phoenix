use gpui::Context;
use phoenix_backend::backend::BackendError;
use phoenix_backend::state::Slices as _;
use phoenix_backend::types::account::age_may_block;
use phoenix_backend::types::home::Membership;
use phoenix_backend::types::synced::SettingsPatch;

pub use phoenix_modals_ui::accept_invite::*;

use super::{
    Modal,
    invite_age::{self, Gate, Resume},
};
use crate::{
    actions::{close_modal, open_modal, with_modal},
    app::PhoenixApp,
    deeplink::Target,
    model::Id,
    ui::home::data::{InvitePreview, NavRequest},
};

pub fn open_loading(code: &str) {
    open_modal(Modal::AcceptInvite(Box::new(State { code: code.to_owned(), invite: None, busy: false, error: None, join: Default::default(), nickname_input: None, nickname_limit: None })), None);
}

fn is_for(m: &Option<Modal>, code: &str) -> bool {
    matches!(m, Some(Modal::AcceptInvite(s)) if s.code == code)
}

pub fn set_nickname(nickname: String) {
    with_modal(|m| {
        if let Some(Modal::AcceptInvite(s)) = m {
            s.join.nickname = nickname;
        }
    });
}

pub fn show(code: &str, invite: Result<InvitePreview, ()>) {
    with_modal(|m| {
        if let Some(Modal::AcceptInvite(s)) = m
            && s.code == code
        {
            s.invite = Some(invite);
        }
    });
}

pub fn close_if(code: &str) {
    if with_modal(|m| is_for(m, code)) {
        close_modal();
    }
}

pub fn member_route(app: &PhoenixApp, p: &InvitePreview) -> Option<Target> {
    let channel = p.channel_id.filter(|c| app.channels.contains_key(c));
    match p.guild {
        Some(g) if app.guilds.iter().any(|x| x.id == g) => Some(Target::Channel { guild: Some(g), channel, message: None }),
        Some(_) => None,
        None => channel.map(|c| Target::Channel { guild: None, channel: Some(c), message: None }),
    }
}

pub fn joined_route(p: &InvitePreview) -> Option<Target> {
    match (p.guild, p.channel_id) {
        (Some(g), ch) => Some(Target::Channel { guild: Some(g), channel: ch, message: None }),
        (None, Some(ch)) => Some(Target::Channel { guild: None, channel: Some(ch), message: None }),
        (None, None) => None,
    }
}

impl AcceptInviteHost for PhoenixApp {
    fn accept_invite(&mut self, cx: &mut Context<Self>) {
        accept(self, false, cx);
    }

    fn guild_cap_reached(&self, p: &InvitePreview) -> bool {
        at_guild_cap(p, self.guilds.len(), self.backend.premium_tier2(), self.me.flags)
    }

    fn edit_join_settings(&mut self, edit: JoinEdit, cx: &mut Context<Self>) {
        with_modal(|m| {
            if let Some(Modal::AcceptInvite(s)) = m {
                s.join.apply(edit);
            }
        });
        cx.notify();
    }
}

fn age_gated(app: &PhoenixApp) -> bool {
    with_modal(|m| {
        let Some(Modal::AcceptInvite(s)) = m else { return false };
        let Some(Ok(p)) = s.invite.as_ref().filter(|_| !s.busy) else { return false };
        p.guild.is_some() && member_route(app, p).is_none() && invite_age::current_gate(p.nsfw_level, false) == Gate::Adults
    })
}

pub(super) fn accept(app: &mut PhoenixApp, age_confirmed: bool, cx: &mut Context<PhoenixApp>) {
    if !age_confirmed && age_gated(app) {
        if let Some(Modal::AcceptInvite(s)) = with_modal(Option::take) {
            invite_age::open(Resume::Window(s));
        }
        cx.notify();
        return;
    }
    let taken = with_modal(|m| {
        let Some(Modal::AcceptInvite(s)) = m else { return None };
        let Some(Ok(p)) = s.invite.clone().filter(|_| !s.busy) else { return None };
        if application(&p).is_none() && member_route(app, &p).is_none() && app.guild_cap_reached(&p) {
            return None;
        }
        s.busy = true;
        s.error = None;
        Some((s.code.clone(), p, s.join.clone()))
    });
    let Some((code, preview, join)) = taken else { return };
    let (dms, activity) = join.writes(app.synced(), preview.members);
    if let Some(t) = member_route(app, &preview) {
        close_modal();
        crate::deeplink::route_when_ready(app, t, cx);
        cx.notify();
        return;
    }
    let account = app.me.id;
    app.nav_request(NavRequest::AcceptInvite(code.clone(), "Desktop Invite Modal"), cx, move |this, res, cx| match res {
        _ if this.me.id != account => close_if(&code),
        Ok(_) => {
            close_if(&code);
            if let Some(guild) = preview.guild {
                if dms.is_some() || activity.is_some() {
                    let write = this.backend.save_settings(SettingsPatch::GuildPrivacy { guild: guild.0, dms, activity });
                    not_saved_on_error(write, cx);
                }
                if let Some(nick) = join.chosen_nickname(&preview) {
                    this.pending_nicks.retain(|p| p.guild != guild);
                    this.pending_nicks.push(PendingNick { account: this.me.id, guild, nick: nick.to_owned(), seen: false });
                    send_pending_nicks(this, cx);
                }
            }
            if let Some(t) = joined_route(&preview) {
                crate::deeplink::route_when_ready(this, t, cx);
            }
        }
        Err(e) if age_may_block(preview.nsfw_level) && with_modal(|m| is_for(m, &code)) => {
            invite_age::open_refused(&e.0);
            cx.notify();
        }
        Err(e) => with_modal(|m| {
            if let Some(Modal::AcceptInvite(s)) = m
                && s.code == code
            {
                s.busy = false;
                s.error = Some(e.0.into());
            }
        }),
    });
    cx.notify();
}

fn not_saved_on_error<T: 'static>(write: impl std::future::Future<Output = Result<T, BackendError>> + 'static, cx: &mut Context<PhoenixApp>) {
    cx.spawn(async move |this, cx| {
        if write.await.is_err() {
            let _ = this.update(cx, |app, cx| app.parity_toast(crate::t!("invite.join.not_saved"), cx));
        }
    })
    .detach();
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingNick {
    pub account: Id,
    pub guild: Id,
    pub nick: String,
    pub seen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NickStep {
    Wait,
    Send,
    Drop,
}

pub fn nick_step(p: &PendingNick, account: Id, joined: bool, membership: Option<Membership>) -> NickStep {
    if p.account != account || (p.seen && !joined) {
        NickStep::Drop
    } else if joined && membership.is_some_and(|m| !m.pending) {
        NickStep::Send
    } else {
        NickStep::Wait
    }
}

pub fn send_pending_nicks(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    for mut p in std::mem::take(&mut app.pending_nicks) {
        let joined = app.guilds.iter().any(|g| g.id == p.guild);
        match nick_step(&p, app.me.id, joined, app.backend.my_membership(p.guild)) {
            NickStep::Wait => {
                p.seen |= joined;
                app.pending_nicks.push(p);
            }
            NickStep::Send => {
                let write = app.backend.guarded_write(crate::actions::guard::GuardedWrite::join_nickname(p.guild.0, &p.nick));
                not_saved_on_error(write, cx);
            }
            NickStep::Drop => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview(guild: Option<u64>, channel: Option<u64>) -> InvitePreview {
        InvitePreview { code: "abc".into(), guild: guild.map(Id), channel_id: channel.map(Id), ..Default::default() }
    }

    #[test]
    fn joining_routes_to_the_invite_channel() {
        assert_eq!(joined_route(&preview(Some(1), Some(2))), Some(Target::Channel { guild: Some(Id(1)), channel: Some(Id(2)), message: None }));
        assert_eq!(joined_route(&preview(Some(1), None)), Some(Target::Channel { guild: Some(Id(1)), channel: None, message: None }));
        assert_eq!(joined_route(&preview(None, Some(5))), Some(Target::Channel { guild: None, channel: Some(Id(5)), message: None }));
        assert_eq!(joined_route(&preview(None, None)), None);
    }

    #[test]
    fn a_nickname_waits_for_the_screening_and_is_dropped_when_stale() {
        let mut p = PendingNick { account: Id(1), guild: Id(2), nick: "Al".into(), seen: false };
        let member = |pending| Some(Membership { user: Id(1), pending, ..Default::default() });
        assert_eq!(nick_step(&p, Id(1), false, None), NickStep::Wait);
        assert_eq!(nick_step(&p, Id(1), true, None), NickStep::Wait);
        assert_eq!(nick_step(&p, Id(1), true, member(true)), NickStep::Wait);
        assert_eq!(nick_step(&p, Id(1), true, member(false)), NickStep::Send);
        assert_eq!(nick_step(&p, Id(3), true, member(false)), NickStep::Drop);
        p.seen = true;
        assert_eq!(nick_step(&p, Id(1), false, None), NickStep::Drop);
    }

    #[test]
    fn modal_state_follows_its_own_code() {
        open_loading("abc");
        show("other", Err(()));
        assert!(with_modal(|m| matches!(m, Some(Modal::AcceptInvite(s)) if s.invite.is_none())));
        show("abc", Err(()));
        assert!(with_modal(|m| matches!(m, Some(Modal::AcceptInvite(s)) if matches!(s.invite, Some(Err(()))))));
        close_if("other");
        assert!(with_modal(|m| m.is_some()));
        close_if("abc");
        assert!(with_modal(|m| m.is_none()));
    }
}
