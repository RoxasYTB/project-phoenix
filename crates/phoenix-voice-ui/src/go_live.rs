use std::cell::Cell;

use gpui::SharedString;
use phoenix_backend::backend::Backend;
use phoenix_backend::types::stream::{self, Perks, Quality};
use phoenix_backend::types::voice::{StreamSource, VoiceControl};
use phoenix_host::AppHost;

thread_local! {
    static QUALITY: Cell<Quality> = Cell::new(Quality::default());
    static NOTIFY_FRIENDS: Cell<bool> = const { Cell::new(false) };
    static CAMERA_SOURCE: Cell<bool> = const { Cell::new(false) };
}

pub fn camera_source() -> bool {
    CAMERA_SOURCE.with(Cell::get)
}

pub fn notify_friends() -> bool {
    NOTIFY_FRIENDS.with(Cell::get)
}

pub fn set_notify_friends(on: bool) {
    NOTIFY_FRIENDS.with(|c| c.set(on));
}

pub fn notify_shown<H: AppHost>(app: &H) -> bool {
    let guild = app.voice_channel().and_then(|c| app.channel(c)).and_then(|c| c.guild);
    let members = guild.and_then(|g| app.guild(g)).and_then(|g| g.member_count);
    stream::notify_option_shown(guild.is_some(), members)
}

pub fn quality() -> Quality {
    QUALITY.with(Cell::get)
}

pub fn set_quality(q: Quality) {
    QUALITY.with(|c| c.set(q));
}

pub fn update_quality<H: AppHost>(app: &H, q: Quality) {
    set_quality(q);
    if live(app) {
        let (resolution, fps) = stream::resolve(q, perks(app));
        drop(app.backend().voice_control(VoiceControl::UpdateStreamQuality { resolution, fps, sound: q.sound }));
    }
}

fn perks_guild<G>(voice: Option<Option<G>>, selected: Option<G>) -> Option<G> {
    voice.unwrap_or(selected)
}

pub fn perks<H: AppHost>(app: &H) -> Perks {
    let voice = app.voice_channel().map(|c| app.channel(c).and_then(|c| c.guild));
    let guild_tier = perks_guild(voice, app.selected_guild())
        .and_then(|g| app.guild(g))
        .map_or(0, |g| g.boost_tier);
    Perks { nitro: app.backend().premium_tier2(), guild_tier }
}

pub fn live<H: AppHost>(app: &H) -> bool {
    app.voice().own_stream.is_some() || app.own_stream_pending()
}

pub fn start<H: AppHost>(app: &H, source: StreamSource) {
    let mut q = quality();
    let camera = source.is_camera();
    CAMERA_SOURCE.with(|c| c.set(camera));
    if camera {
        q = stream::for_camera(q);
        set_quality(q);
    }
    let (resolution, fps) = stream::resolve(q, perks(app));
    drop(app.backend().voice_control(VoiceControl::StartStream { source, resolution, fps, sound: q.sound }));
}

pub fn stop<H: AppHost>(app: &H) {
    drop(app.backend().voice_control(VoiceControl::StopStream));
}

pub fn label<H: AppHost>(app: &H) -> SharedString {
    if live(app) { phoenix_i18n::t!("voice.stop_share") } else { phoenix_i18n::t!("voice.share_screen") }
}

#[cfg(test)]
mod tests {
    use super::perks_guild;

    #[test]
    fn a_private_call_gets_no_server_perks() {
        assert_eq!(perks_guild(Some(None), Some(1)), None);
        assert_eq!(perks_guild(Some(Some(2)), Some(1)), Some(2));
        assert_eq!(perks_guild(None, Some(1)), Some(1));
        assert_eq!(perks_guild::<u64>(None, None), None);
    }
}
