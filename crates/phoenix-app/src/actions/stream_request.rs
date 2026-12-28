use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{Entity, IntoElement, SharedString, Styled};
use phoenix_backend::perms::{SEND_MESSAGES, STREAM, has_perm};
use phoenix_host::AppHost;
use phoenix_theme::{c, generated::idx, tok, z};

use crate::{
    app::PhoenixApp,
    model::{ChannelKind, Id},
    presence::{Activity, ActivityKind},
    ui::context_menu::{Handler, MenuItem},
};

pub const COOLDOWN: Duration = Duration::from_secs(30);
const CONSOLES: [&str; 3] = ["xbox", "ps4", "ps5"];

thread_local! {
    static SENT: RefCell<HashMap<Id, Instant>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Ready,
    Cooldown,
    NotInVoice,
}

pub struct Facts {
    pub game: bool,
    pub can_send: bool,
    pub target_can_stream: bool,
    pub stage: bool,
    pub cooldown: bool,
    pub same_channel: bool,
}

pub fn ask(f: &Facts) -> Option<Ask> {
    if !f.game || !f.can_send || !f.target_can_stream || f.stage {
        return None;
    }
    Some(if f.cooldown {
        Ask::Cooldown
    } else if f.same_channel {
        Ask::Ready
    } else {
        Ask::NotInVoice
    })
}

pub fn game(acts: &[Activity]) -> Option<&Activity> {
    acts.iter().find(|a| a.kind == ActivityKind::Playing && a.application_id.is_some() && !CONSOLES.contains(&a.platform.as_deref().unwrap_or("")))
}

pub fn on_cooldown(user: Id, now: Instant) -> bool {
    SENT.with_borrow(|s| s.get(&user).is_some_and(|t| now.duration_since(*t) < COOLDOWN))
}

fn start_cooldown(user: Id, now: Instant) {
    SENT.with_borrow_mut(|s| {
        s.retain(|_, t| now.duration_since(*t) < COOLDOWN);
        s.insert(user, now);
    });
}

fn send(app: &mut PhoenixApp, channel: Id, user: Id, cx: &mut gpui::Context<PhoenixApp>) {
    let Some(g) = app.activities(user).and_then(game).cloned() else { return };
    let now = Instant::now();
    if on_cooldown(user, now) {
        return;
    }
    start_cooldown(user, now);
    let fut = app.backend.request_stream(channel, user, g.application_id.map(|a| a.to_string()), g.party.map(|p| p.to_string()), g.session_id.map(|s| s.to_string()));
    cx.spawn(async move |_, _| {
        if let Err(e) = fut.await {
            tracing::warn!("stream request failed: {}", e.0);
        }
    })
    .detach();
    cx.notify();
}

pub fn item(app: &PhoenixApp, channel: Id, user: Id, e: &Entity<PhoenixApp>) -> Option<MenuItem> {
    let g = app.activities(user).and_then(game)?;
    let chan = app.channels.get(&channel)?;
    let facts = Facts {
        game: true,
        can_send: app.backend.channel_permissions(channel).is_none_or(|p| has_perm(p, SEND_MESSAGES)),
        target_can_stream: app.backend.member_permissions(channel, user).is_none_or(|p| has_perm(p, STREAM)),
        stage: chan.kind == ChannelKind::Stage,
        cooldown: on_cooldown(user, Instant::now()),
        same_channel: app.voice_channel() == Some(channel),
    };
    let state = ask(&facts)?;
    let label: SharedString = crate::t!("voice.ask_stream_app", app = g.name.clone());
    let icon = gpui::svg().path(phoenix_theme::icons::path("voice/screen")).size(z(18.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))).into_any_element();
    let (subtext, on_click): (Option<SharedString>, Option<Handler>) = match state {
        Ask::Ready => {
            let e = e.clone();
            (None, Some(Rc::new(move |_, _, cx| e.update(cx, |a, cx| send(a, channel, user, cx)))))
        }
        Ask::Cooldown => (Some(crate::t!("voice.ask_stream_cooldown")), None),
        Ask::NotInVoice => (Some(crate::t!("voice.ask_stream_not_in_voice")), None),
    };
    Some(MenuItem::leading(label, icon, subtext, on_click))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts { game: true, can_send: true, target_can_stream: true, stage: false, cooldown: false, same_channel: true }
    }

    fn playing(platform: Option<&str>, app: Option<&str>) -> Activity {
        Activity { kind: ActivityKind::Playing, name: "Game".into(), application_id: app.map(Into::into), platform: platform.map(Into::into), ..Default::default() }
    }

    #[test]
    fn the_item_follows_the_client_gates() {
        assert_eq!(ask(&facts()), Some(Ask::Ready));
        assert_eq!(ask(&Facts { same_channel: false, ..facts() }), Some(Ask::NotInVoice));
        assert_eq!(ask(&Facts { cooldown: true, same_channel: false, ..facts() }), Some(Ask::Cooldown));
        assert_eq!(ask(&Facts { game: false, ..facts() }), None);
        assert_eq!(ask(&Facts { can_send: false, ..facts() }), None);
        assert_eq!(ask(&Facts { target_can_stream: false, ..facts() }), None);
        assert_eq!(ask(&Facts { stage: true, ..facts() }), None);
    }

    #[test]
    fn only_pc_games_with_an_application_count() {
        assert!(game(&[playing(None, Some("1"))]).is_some());
        assert!(game(&[playing(Some("xbox"), Some("1"))]).is_none());
        assert!(game(&[playing(None, None)]).is_none());
    }

    #[test]
    fn a_request_starts_a_thirty_second_cooldown() {
        let t0 = Instant::now();
        let u = Id(77);
        assert!(!on_cooldown(u, t0));
        start_cooldown(u, t0);
        assert!(on_cooldown(u, t0 + Duration::from_secs(29)));
        assert!(!on_cooldown(u, t0 + COOLDOWN));
    }
}
