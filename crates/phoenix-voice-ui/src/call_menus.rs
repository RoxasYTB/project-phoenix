use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use gpui::{Bounds, IntoElement, Pixels, Styled};
use phoenix_model::Id;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TrayMenu {
    More,
    Streams,
}

thread_local! {
    pub static OPEN: Cell<Option<TrayMenu>> = const { Cell::new(None) };
    pub static MORE_AT: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
    pub static SCREEN_AT: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
    pub static NO_VIDEO_HIDDEN: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
    pub static TOASTS_OFF: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
    pub static SELF_VIDEO_HIDDEN: Cell<bool> = const { Cell::new(false) };
    pub static SELF_STREAM_HIDDEN: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
    pub static REGIONS: RefCell<Option<Vec<(gpui::SharedString, gpui::SharedString)>>> = const { RefCell::new(None) };
    pub static REGIONS_LOADING: Cell<bool> = const { Cell::new(false) };
}

pub fn regions() -> Option<Vec<(gpui::SharedString, gpui::SharedString)>> {
    REGIONS.with_borrow(Clone::clone)
}

pub fn set_regions(list: Vec<(gpui::SharedString, gpui::SharedString)>) {
    REGIONS.with_borrow_mut(|r| *r = Some(list));
}

pub const SPACING: f32 = 16.;

pub fn open(m: Option<TrayMenu>) {
    OPEN.with(|c| c.set(m));
}

pub fn opened() -> Option<TrayMenu> {
    OPEN.with(Cell::get)
}

pub fn toggle(m: TrayMenu) {
    open(if opened() == Some(m) { None } else { Some(m) });
}

pub fn probe(menu: TrayMenu) -> impl IntoElement {
    gpui::canvas(
        move |b, _, _| match menu {
            TrayMenu::More => MORE_AT.with(|c| c.set(Some(b))),
            TrayMenu::Streams => SCREEN_AT.with(|c| c.set(Some(b))),
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

pub fn no_video_hidden(channel: Id) -> bool {
    NO_VIDEO_HIDDEN.with(|s| s.borrow().contains(&channel.0))
}

pub fn set_no_video_hidden(channel: Id, hidden: bool) {
    NO_VIDEO_HIDDEN.with(|s| {
        let mut s = s.borrow_mut();
        if hidden {
            s.insert(channel.0);
        } else {
            s.remove(&channel.0);
        }
    });
}

pub fn chat_toasts(channel: Id) -> bool {
    !TOASTS_OFF.with(|s| s.borrow().contains(&channel.0))
}

pub fn set_chat_toasts(channel: Id, on: bool) {
    TOASTS_OFF.with(|s| {
        let mut s = s.borrow_mut();
        if on {
            s.remove(&channel.0);
        } else {
            s.insert(channel.0);
        }
    });
}

pub fn self_video_hidden() -> bool {
    SELF_VIDEO_HIDDEN.with(Cell::get)
}

pub fn set_self_video_hidden(hidden: bool) {
    SELF_VIDEO_HIDDEN.with(|c| c.set(hidden));
}

pub fn self_stream_hidden(channel: Id) -> bool {
    SELF_STREAM_HIDDEN.with(|s| s.borrow().contains(&channel.0))
}

pub fn set_self_stream_hidden(channel: Id, hidden: bool) {
    SELF_STREAM_HIDDEN.with(|s| {
        let mut s = s.borrow_mut();
        if hidden {
            s.insert(channel.0);
        } else {
            s.remove(&channel.0);
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MoreEntry {
    InviteFriends,
    GridView,
    ShowMyCamera,
    ShowMyStream,
    ShowNoVideo,
    ChatToasts,
    VoiceSettings,
    Region,
    ReportStream,
    Separator,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct MoreCtx {
    pub stage: bool,
    pub guild_voice: bool,
    pub private: bool,
    pub can_invite: bool,
    pub stream_selected: bool,
    pub remote: bool,
    pub self_streaming: bool,
}

pub fn more_layout(c: MoreCtx) -> Vec<MoreEntry> {
    use MoreEntry as M;
    let mut groups: Vec<Vec<MoreEntry>> = Vec::new();
    groups.push(if !c.stage && !c.private && c.can_invite { vec![M::InviteFriends] } else { vec![] });
    let mut view = Vec::new();
    if !c.remote && !c.stage {
        view.push(M::GridView);
    }
    view.push(M::ShowMyCamera);
    if c.self_streaming {
        view.push(M::ShowMyStream);
    }
    if !c.stage {
        view.push(M::ShowNoVideo);
    }
    if c.stage || c.guild_voice {
        view.push(M::ChatToasts);
    }
    groups.push(view);
    let mut settings = vec![M::VoiceSettings];
    if c.private {
        settings.push(M::Region);
    }
    groups.push(settings);
    groups.push(if c.stream_selected { vec![M::ReportStream] } else { vec![] });
    let mut out = Vec::new();
    for g in groups.into_iter().filter(|g| !g.is_empty()) {
        if !out.is_empty() {
            out.push(M::Separator);
        }
        out.extend(g);
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StreamEntry {
    StopStreaming,
    Quality,
    ShareAudio,
    ReportProblem,
    Separator,
}

pub fn streams_layout(live: bool, sound_supported: bool) -> Vec<StreamEntry> {
    use StreamEntry as S;
    if !live {
        return Vec::new();
    }
    let mut out = vec![S::StopStreaming, S::Quality];
    if sound_supported {
        out.push(S::ShareAudio);
    }
    out.push(S::Separator);
    out.push(S::ReportProblem);
    out
}

pub const QUALITY_RESOLUTIONS: [u32; 5] = [480, 720, 1080, 1440, 0];
