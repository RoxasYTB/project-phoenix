use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

use phoenix_voice::audio::effects::Handle;

use super::{VOLUME, is_disabled, play, play_loop};
use crate::host::DesktopHost;
use phoenix_model::Id;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    pub deaf: bool,
    pub mute: bool,
    pub channel: Option<Id>,
    pub stage: bool,
    pub invited: bool,
    pub afk: bool,
    pub connected: bool,
    pub reconnecting: bool,
    pub video: bool,
    pub others: Vec<Id>,
    pub streamers: Vec<Id>,
    pub me: Id,
    pub incoming: bool,
    pub outgoing: bool,
    pub activities: Vec<(u64, Vec<u64>)>,
    pub elsewhere: Option<(u64, usize)>,
    pub stage_live: bool,
    pub stage_speaking: bool,
}

pub fn cues(a: &Snap, b: &Snap, moved: bool) -> Vec<&'static str> {
    let mut out = voice_cues(a, b, moved);
    out.extend(activity_cue(a, b));
    out
}

pub fn activity_cue(a: &Snap, b: &Snap) -> Option<&'static str> {
    if b.channel.is_none() {
        return elsewhere_cue(a, b);
    }
    let mine = |s: &Snap| s.activities.iter().find(|(_, u)| u.contains(&s.me.0)).map(|(_, u)| u.len());
    let (before, after) = (mine(a), mine(b));
    let mut cue = elsewhere_cue(a, b);
    if a.activities.len() < b.activities.len() && a.channel.is_some() {
        cue = Some("activity_launch");
    }
    if after.is_none() && before.is_some() {
        cue = Some("activity_end");
    }
    if before.is_none() && after.is_some_and(|n| n > 1) {
        cue = Some("activity_user_join");
    }
    if let (Some(x), Some(y)) = (before, after) {
        if y > x {
            cue = Some("activity_user_join");
        }
        if y < x {
            cue = Some("activity_user_left");
        }
    }
    cue
}

fn elsewhere_cue(a: &Snap, b: &Snap) -> Option<&'static str> {
    match (a.elsewhere, b.elsewhere) {
        (None, Some(_)) => Some("activity_launch"),
        (Some(_), None) => Some("activity_end"),
        (Some((x, n)), Some((y, m))) if x == y && m > n => Some("activity_user_join"),
        (Some((x, n)), Some((y, m))) if x == y && m < n => Some("activity_user_left"),
        (Some((x, _)), Some((y, _))) if x != y => Some("activity_launch"),
        _ => None,
    }
}

pub fn toggle_cue(a: &Snap, b: &Snap) -> Option<&'static str> {
    if a.deaf != b.deaf {
        Some(if b.deaf { "deafen" } else { "undeafen" })
    } else if a.mute != b.mute {
        Some(if b.mute { "mute" } else { "unmute" })
    } else {
        None
    }
}

fn voice_cues(a: &Snap, b: &Snap, moved: bool) -> Vec<&'static str> {
    let mut out = Vec::new();
    if a.video != b.video && a.channel.is_some() && b.channel.is_some() {
        out.push(if b.video { "camera_on" } else { "camera_off" });
    }
    if !a.connected && b.connected && !b.stage {
        if a.reconnecting && a.channel == b.channel {
            out.push("reconnect");
        } else {
            out.push("user_join");
        }
    } else if a.connected && !b.connected && !b.reconnecting && !a.stage {
        out.push("disconnect");
    }
    if b.invited && !a.invited && b.channel.is_some() {
        out.push("reconnect");
    }
    if moved && a.channel.is_some() && b.channel.is_some() && a.channel != b.channel {
        out.push("user_moved");
    }
    if a.channel == b.channel && b.channel.is_some() && !b.stage && !b.afk && a.connected && b.connected {
        let small = a.others.len() <= 25;
        if b.streamers.iter().any(|u| !a.streamers.contains(u)) {
            out.push("stream_started");
        } else if a.streamers.iter().any(|u| !b.streamers.contains(u) && *u == b.me) {
            out.push("stream_ended");
        } else if small && b.others.len() > a.others.len() {
            out.push("user_join");
        } else if small && b.others.len() < a.others.len() {
            out.push("user_leave");
        }
    }
    out
}

thread_local! {
    static PREV: RefCell<Option<Snap>> = const { RefCell::new(None) };
    static RING_IN: RefCell<Option<Handle>> = const { RefCell::new(None) };
    static RING_OUT: RefCell<Option<Handle>> = const { RefCell::new(None) };
    static STAGE_MUSIC: RefCell<Option<Handle>> = const { RefCell::new(None) };
}

static CALLS: Mutex<Option<HashMap<Id, bool>>> = Mutex::new(None);
static EXPECTED: Mutex<Option<Option<Id>>> = Mutex::new(None);

pub fn on_call(channel: Id, ringing: &[Id], me: Id) {
    let mut c = CALLS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    c.get_or_insert_with(HashMap::new).insert(channel, ringing.iter().any(|u| *u != me));
}

pub fn on_join_requested(channel: Option<Id>) {
    *EXPECTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(channel);
}

pub fn snapshot<H: DesktopHost>(app: &H) -> Snap {
    snap_of(app.voice_view())
}

fn snap_of(v: crate::host::VoiceView) -> Snap {
    let mut s = v.snap;
    s.outgoing = s.channel.is_some_and(|c| v.dm_alone && CALLS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().and_then(|m| m.get(&c).copied()).unwrap_or(false));
    s
}

fn set_loop(cell: &'static std::thread::LocalKey<RefCell<Option<Handle>>>, on: bool, start: impl FnOnce() -> Option<Handle>) {
    cell.with(|h| {
        let mut h = h.borrow_mut();
        if on && h.as_ref().is_none_or(Handle::is_stopped) {
            *h = start();
        } else if !on && let Some(x) = h.take() {
            x.stop();
        }
    });
}

fn ringtone() -> &'static str {
    let r = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    match r % 1000 {
        499 => {
            if r.is_multiple_of(2) { "call_ringing_beat" } else { "call_ringing_snow_halation" }
        }
        _ => "call_ringing",
    }
}

pub fn watch<H: DesktopHost>(app: &H) {
    let v = app.voice_view();
    let (quiet, dnd) = (v.quiet, v.dnd);
    {
        let mut c = super::ctx();
        c.selected = v.selected;
        c.sidebar = v.sidebar;
        c.dnd = dnd;
        c.quiet = quiet;
    }
    let b = snap_of(v);
    let pending = EXPECTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
    if pending.is_some_and(|w| w != b.channel) {
        *EXPECTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = pending;
    }
    let prev = PREV.with(|p| p.borrow_mut().replace(b.clone()));
    if prev.as_ref().is_some_and(|a| a.channel != b.channel) {
        super::stage_music::on_channel_select();
    }
    if let Some(a) = prev
        && a != b
    {
        for s in cues(&a, &b, pending.is_none()) {
            if !is_disabled(s) {
                play(s, VOLUME);
            }
        }
    }
    set_loop(&RING_IN, b.incoming && !dnd && !quiet && !is_disabled("call_ringing"), || play_loop(ringtone(), VOLUME));
    set_loop(&RING_OUT, b.outgoing && !is_disabled("call_calling"), || play_loop("call_calling", VOLUME));
    let music = super::stage_music::wanted(b.stage && b.channel.is_some(), b.deaf, b.stage_live, b.stage_speaking);
    set_loop(&STAGE_MUSIC, music, || play_loop(super::stage_music::NAME, super::stage_music::VOLUME));
}

pub fn on_self_toggle<H: DesktopHost>(app: &H) {
    let b = snapshot(app);
    let prev = PREV.with(|p| p.borrow().clone());
    if let Some(a) = prev
        && let Some(s) = toggle_cue(&a, &b)
        && !is_disabled(s)
    {
        play(s, VOLUME);
    }
    watch(app);
}

pub fn on_ptt<H: DesktopHost>(app: &H, pressed: bool) {
    if !app.ptt_cue_allowed() {
        return;
    }
    let s = if pressed { "ptt_start" } else { "ptt_stop" };
    if !is_disabled(s) {
        play(s, VOLUME);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s() -> Snap {
        Snap { channel: Some(Id(1)), connected: true, me: Id(9), ..Default::default() }
    }

    #[test]
    fn activity_cues_follow_the_client() {
        let a = s();
        let launched = Snap { activities: vec![(7, vec![5])], ..a.clone() };
        assert_eq!(activity_cue(&a, &launched), Some("activity_launch"));
        let joined = Snap { activities: vec![(7, vec![5, 9])], ..a.clone() };
        assert_eq!(activity_cue(&launched, &joined), Some("activity_user_join"));
        let third = Snap { activities: vec![(7, vec![5, 9, 6])], ..a.clone() };
        assert_eq!(activity_cue(&joined, &third), Some("activity_user_join"));
        assert_eq!(activity_cue(&third, &joined), Some("activity_user_left"));
        assert_eq!(activity_cue(&joined, &launched), Some("activity_end"));
        let alone = Snap { activities: vec![(7, vec![9])], ..a.clone() };
        assert_eq!(activity_cue(&a, &alone), Some("activity_launch"));
        assert_eq!(activity_cue(&alone, &a), Some("activity_end"));
        let watching = Snap { activities: vec![(7, vec![5, 6])], ..a.clone() };
        assert_eq!(activity_cue(&launched, &watching), None, "others joining an activity we are not in");
        let text = Snap { elsewhere: Some((7, 1)), ..a.clone() };
        assert_eq!(activity_cue(&a, &text), Some("activity_launch"), "an activity outside the voice channel");
        assert_eq!(activity_cue(&text, &Snap { elsewhere: Some((7, 2)), ..a.clone() }), Some("activity_user_join"));
        assert_eq!(activity_cue(&Snap { elsewhere: Some((7, 2)), ..a.clone() }, &text), Some("activity_user_left"));
        let off = Snap { channel: None, connected: false, ..a.clone() };
        assert_eq!(activity_cue(&Snap { elsewhere: Some((7, 1)), ..off.clone() }, &off), Some("activity_end"));
        let idle = Snap { channel: None, connected: false, ..joined.clone() };
        assert_eq!(activity_cue(&joined, &Snap { activities: vec![], ..idle }), None, "leaving voice is silent");
        assert_eq!(cues(&a, &launched, false), ["activity_launch"]);
    }

    #[test]
    fn voice_cues() {
        let a = s();
        assert!(cues(&a, &Snap { deaf: true, ..a.clone() }, false).is_empty(), "restored state is silent");
        assert_eq!(toggle_cue(&a, &Snap { deaf: true, mute: true, ..a.clone() }), Some("deafen"));
        assert_eq!(toggle_cue(&a, &Snap { mute: true, ..a.clone() }), Some("mute"));
        let idle = Snap { channel: None, connected: false, ..a.clone() };
        assert_eq!(cues(&Snap { connected: false, ..a.clone() }, &a, false), ["user_join"]);
        assert_eq!(cues(&a, &idle, false), ["disconnect"]);
        assert!(cues(&Snap { stage: true, ..a.clone() }, &Snap { stage: true, ..idle.clone() }, false).is_empty(), "stages are silent");
        assert_eq!(cues(&a, &Snap { channel: Some(Id(2)), ..a.clone() }, true), ["user_moved"]);
        assert!(cues(&a, &Snap { channel: Some(Id(2)), ..a.clone() }, false).is_empty(), "our own switch");
        let joined = Snap { others: vec![Id(5)], ..a.clone() };
        assert_eq!(cues(&a, &joined, false), ["user_join"]);
        assert_eq!(cues(&joined, &a, false), ["user_leave"]);
        let afk = |x: &Snap| Snap { afk: true, ..x.clone() };
        assert!(cues(&afk(&a), &afk(&joined), false).is_empty(), "AFK channel is silent");
        let big = Snap { others: (0..26).map(Id).collect(), ..a.clone() };
        assert!(cues(&big, &Snap { others: (0..27).map(Id).collect(), ..a.clone() }, false).is_empty(), "over 25 users");
        let live = Snap { streamers: vec![Id(5)], ..joined.clone() };
        assert_eq!(cues(&joined, &live, false), ["stream_started"]);
        assert!(cues(&live, &joined, false).is_empty(), "someone else's stream ended");
        let mine = Snap { streamers: vec![Id(9)], ..a.clone() };
        assert_eq!(cues(&mine, &a, false), ["stream_ended"]);
        assert_eq!(cues(&a, &Snap { video: true, ..a.clone() }, false), ["camera_on"]);
        let reconn = Snap { connected: false, reconnecting: true, ..a.clone() };
        assert!(cues(&a, &reconn, false).is_empty(), "entering reconnect does not play disconnect");
        assert_eq!(cues(&reconn, &a, false), ["reconnect"]);
        let stage = Snap { stage: true, ..a.clone() };
        let invited = Snap { invited: true, ..stage.clone() };
        assert_eq!(cues(&stage, &invited, false), ["reconnect"], "an invite to speak plays the client cue");
        assert!(cues(&invited, &invited, false).is_empty());
    }
}
