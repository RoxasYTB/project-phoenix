use std::rc::Rc;

use gpui::Context;
use phoenix_api::rest::stage::{PRIVACY_GUILD_ONLY, StageCall};

use crate::actions::ActionRequest;
use crate::app::PhoenixApp;
use phoenix_host::AppHost as _;
use crate::discord_backend::convert::sf;
use crate::model::{Channel, Id};
pub use phoenix_voice_ui::stage::*;
pub use phoenix_voice_ui::stage_view::*;

const MUSIC_MUTED: &str = "stage-music-muted";
const MANAGE_EVENTS: u64 = 1 << 33;
const CREATE_EVENTS: u64 = 1 << 44;

pub fn live(ch: &Channel) -> bool {
    ch.guild.is_some_and(|g| crate::guild_live::get(g.0).stages.values().any(|c| *c == ch.id.0))
}

pub fn topic(ch: &Channel) -> Option<String> {
    crate::guild_live::stage_topic(ch.guild?.0, ch.id.0).filter(|t| !t.is_empty())
}

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn guild_of(app: &PhoenixApp, ch: Id) -> Option<(Id, Id)> {
    stage_channel(app, ch).and_then(|c| c.guild.map(|g| (g, c.id)))
}

impl PhoenixApp {
    pub fn stage_call(&mut self, call: StageCall, cx: &mut Context<Self>) {
        self.action_toast(ActionRequest::Stage(call), None, cx);
    }
}

impl StageHost for PhoenixApp {
    fn stage_live(ch: &Channel) -> bool {
        live(ch)
    }

    fn stage_topic(ch: &Channel) -> Option<String> {
        topic(ch)
    }

    fn stage_search_box(input: Option<&gpui::Entity<gpui_component::input::InputState>>) -> gpui::Div {
        crate::ui::modals::server_settings::kit::search_box(input)
    }

    fn stage_raise_hand(&mut self, ch: Id, raise: bool, cx: &mut Context<Self>) {
        let Some((g, c)) = guild_of(self, ch) else { return };
        self.stage_call(StageCall::RequestToSpeak { guild: sf(g), channel: sf(c), at: raise.then(now_iso) }, cx);
    }

    fn stage_set_self_suppress(&mut self, ch: Id, suppress: bool, cx: &mut Context<Self>) {
        let Some((g, c)) = guild_of(self, ch) else { return };
        let call = if suppress {
            StageCall::MoveSelfToAudience { guild: sf(g), channel: sf(c) }
        } else {
            StageCall::SetSelfSuppress { guild: sf(g), channel: sf(c), suppress: false, silent: false }
        };
        self.stage_call(call, cx);
    }

    fn stage_set_user_suppress(&mut self, ch: Id, user: Id, suppress: bool, cx: &mut Context<Self>) {
        let Some((g, c)) = guild_of(self, ch) else { return };
        self.stage_call(StageCall::SetUserSuppress { guild: sf(g), channel: sf(c), user: sf(user), suppress }, cx);
    }

    fn stage_invite_to_speak(&mut self, ch: Id, user: Id, cx: &mut Context<Self>) {
        let Some((g, c)) = guild_of(self, ch) else { return };
        self.stage_call(StageCall::InviteToSpeak { guild: sf(g), channel: sf(c), user: sf(user), at: now_iso() }, cx);
    }

    fn stage_move_to_audience(&mut self, ch: Id, user: Id, cx: &mut Context<Self>) {
        let Some((g, c)) = guild_of(self, ch) else { return };
        self.stage_call(StageCall::MoveUserToAudience { guild: sf(g), channel: sf(c), user: sf(user) }, cx);
    }

    fn stage_end(&mut self, ch: Id, cx: &mut Context<Self>) {
        self.stage_call(StageCall::End { channel: sf(ch) }, cx);
    }

    fn open_stage_topic(&mut self, ch: Id, cx: &mut Context<Self>) {
        let Some(chan) = stage_channel(self, ch) else { return };
        let editing = live(chan);
        let current = topic(chan).unwrap_or_default();
        let guild = chan.guild;
        let notify = !editing && has_all(perms(self, chan), MENTION_EVERYONE);
        let members = guild.and_then(|g| self.guilds.iter().find(|x| x.id == g)).and_then(|g| g.member_count);
        let (title, subtitle, submit) = if editing {
            (crate::t!("stage.edit"), crate::t!("stage.edit_body"), crate::t!("stage.save_changes"))
        } else {
            (crate::t!("stage.start_title"), crate::t!("stage.start_body"), crate::t!("stage.start"))
        };
        let field = crate::ui::modals::Field::new(crate::t!("stage.topic_label"), crate::t!("stage.topic_placeholder"), current).max_len(TOPIC_MAX).required();
        crate::actions::open_modal(
            crate::ui::modals::Modal::Form(crate::ui::modals::Form {
                title,
                subtitle: Some(subtitle),
                fields: vec![field],
                choices: Vec::new(),
                choice: None,
                check: notify.then(|| (crate::t!("stage.notify_everyone"), notify_by_default(members))),
                submit,
                danger: false,
                preview: None,
                width: 440.,
                on_submit: Rc::new(move |a, v, _, cx| {
                    let mut v = v.into_iter();
                    let topic = v.next().unwrap_or_default().trim().to_owned();
                    let send_start_notification = notify && v.next().as_deref() == Some("1");
                    if topic.is_empty() {
                        a.parity_toast(crate::t!("stage.topic_required"), cx);
                        return;
                    }
                    if editing {
                        a.stage_call(StageCall::Edit { channel: sf(ch), topic, privacy_level: PRIVACY_GUILD_ONLY }, cx);
                        return;
                    }
                    let start = StageCall::Start { channel: sf(ch), topic, privacy_level: PRIVACY_GUILD_ONLY, send_start_notification };
                    a.action(ActionRequest::Stage(start), cx, move |a, r, cx| match r {
                        Ok(_) => {
                            if let Some(g) = guild {
                                a.stage_call(StageCall::SetSelfSuppress { guild: sf(g), channel: sf(ch), suppress: false, silent: true }, cx);
                            }
                        }
                        Err(e) => a.parity_toast(e.0, cx),
                    });
                }),
            }),
            None,
        );
        cx.notify();
    }

    fn stage_set_everyone_requests(&mut self, ch: Id, on: bool, cx: &mut Context<Self>) {
        let Some(g) = stage_channel(self, ch).and_then(|c| c.guild) else { return };
        let (_, allow, deny) = self.backend.everyone_overwrite(ch).unwrap_or_default();
        let (allow, deny) = toggled_overwrite(allow, deny, REQUEST_TO_SPEAK, on);
        self.admin_toast(phoenix_api::rest::guild_manage::AdminCall::SetOverwrite { channel: sf(ch), target: sf(g), kind: 0, allow, deny }, None, cx);
    }

    fn stage_leave(&mut self, cx: &mut Context<Self>) {
        self.join_voice(None, cx)
    }

    fn stage_music_muted(&self) -> bool {
        self.prefs.local.flag(MUSIC_MUTED, false)
    }

    fn stage_set_music_muted(&mut self, muted: bool) {
        self.prefs.local.ui.insert(MUSIC_MUTED.into(), u64::from(muted));
        self.prefs.local.save();
    }

    fn stage_deafened(&self) -> bool {
        self.vc.deafened
    }

    fn stage_can_create_event(&self, guild: Id) -> bool {
        self.has_permission(Some(guild), MANAGE_EVENTS) || self.has_permission(Some(guild), CREATE_EVENTS)
    }
}
