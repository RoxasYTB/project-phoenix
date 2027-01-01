use gpui::{App, Context};

use crate::notify::Target;
use crate::sounds::watch::Snap;

pub struct VoiceView {
    pub snap: Snap,
    pub dm_alone: bool,
    pub selected: Option<u64>,
    pub sidebar: Option<u64>,
    pub dnd: bool,
    pub quiet: bool,
}

pub trait DesktopHost: Sized + 'static {
    fn voice_view(&self) -> VoiceView;
    fn ptt_cue_allowed(&self) -> bool;
    fn open_notification(&mut self, target: Target, cx: &mut Context<Self>);
    #[cfg(target_os = "linux")]
    fn tray_state(&self) -> crate::tray::TrayState;
    #[cfg(target_os = "linux")]
    fn tray_command(&mut self, cmd: crate::tray::Cmd, cx: &mut Context<Self>);
    #[cfg(windows)]
    fn tray_voice(&self) -> crate::windows_tray::Voice;
    #[cfg(windows)]
    fn tray_action(&mut self, action: crate::windows_tray::VoiceAction, cx: &mut Context<Self>);
    fn quit(cx: &mut App);
}
