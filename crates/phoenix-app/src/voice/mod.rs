pub mod call;
pub mod dave_key;
pub mod prefs;
pub mod priority;
pub mod roster;
pub mod soundboard;
pub mod start_time;
pub mod stream;
pub mod ptt;

pub use phoenix_voice::connection::ConnStats;

use crate::model::Id;
pub use phoenix_backend::types::voice::{MediaFailure, PING_HISTORY, Quality, StatusKind, StreamSource, StreamUiEvent, VoiceControl, VoiceStatus, VoiceUi, VoiceUiEvent};

pub fn on_join_clicked(app: &mut crate::app::PhoenixApp, channel: Option<Id>) {
    app.voice.apply(VoiceUiEvent::Status(if channel.is_some() { VoiceStatus::AwaitingEndpoint } else { VoiceStatus::Idle }));
    crate::sounds::watch::on_join_requested(channel);
}

pub fn sync_self_state(app: &crate::app::PhoenixApp) {
    drop(app.backend.voice_control(VoiceControl::SetMute(app.vc.mic_muted || app.vc.deafened)));
    drop(app.backend.voice_control(VoiceControl::SetDeaf(app.vc.deafened)));
    let (m, d) = (app.vc.mic_muted, app.vc.deafened);
    prefs::update(|p| (p.self_mute, p.self_deaf) = (m, d), true);
    crate::sounds::watch::on_self_toggle(app);
    crate::ui::stage::sync_music(app);
}
