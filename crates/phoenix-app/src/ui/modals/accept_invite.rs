use gpui::Context;
use phoenix_backend::state::Slices as _;

pub use phoenix_modals_ui::accept_invite::*;

use super::Modal;
use crate::{
    actions::{close_modal, open_modal, with_modal},
    app::PhoenixApp,
    deeplink::Target,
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
        accept(self, cx);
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

fn accept(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let taken = with_modal(|m| {
        let Some(Modal::AcceptInvite(s)) = m else { return None };
        let Some(Ok(p)) = s.invite.clone().filter(|_| !s.busy) else { return None };
        s.busy = true;
        s.error = None;
        Some((s.code.clone(), p, s.join.clone()))
    });
    let Some((code, preview, join)) = taken else { return };
    let dms = app.synced().allow_server_dms;
    if let Some(t) = member_route(app, &preview) {
        close_modal();
        crate::deeplink::route_when_ready(app, t, cx);
        cx.notify();
        return;
    }
    app.nav_request(NavRequest::AcceptInvite(code.clone(), "Desktop Invite Modal"), cx, move |this, res, cx| match res {
        Ok(_) => {
            close_if(&code);
            if offers_join_settings(&preview) && join.changed(dms, preview.members) {
                this.parity_toast(crate::t!("invite.join.not_saved"), cx);
            }
            if let Some((guild, nick)) = preview.guild.zip(join.chosen_nickname(&preview)) {
                let write = this.backend.guarded_write(crate::actions::guard::GuardedWrite::join_nickname(guild.0, nick));
                cx.spawn(async move |this, cx| {
                    if write.await.is_err() {
                        let _ = this.update(cx, |app, cx| app.parity_toast(crate::t!("invite.join.not_saved"), cx));
                    }
                })
                .detach();
            }
            if let Some(t) = joined_route(&preview) {
                crate::deeplink::route_when_ready(this, t, cx);
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Id;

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
