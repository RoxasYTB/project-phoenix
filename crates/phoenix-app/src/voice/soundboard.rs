use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui::Context;
use parking_lot::Mutex;
use phoenix_voice::audio::effects::{self, Pcm};

use crate::app::PhoenixApp;
use crate::model::{Id, SoundboardSound};
pub use phoenix_backend::types::soundboard::{Effect};

pub use phoenix_voice_session::soundboard::{is_sound_playing, is_user_playing, perceptual, playback_volume, sound_url};
use phoenix_voice_session::soundboard::{generation, mark, start_if_current, stop_playing};

pub fn setting_volume(app: &PhoenixApp) -> f32 {
    phoenix_settings_ui::voice_sounds::soundboard_volume(&app.prefs.synced)
}

fn decoded() -> &'static Mutex<HashMap<Id, Arc<Pcm>>> {
    static C: OnceLock<Mutex<HashMap<Id, Arc<Pcm>>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

pub fn clear_cache() { decoded().lock().clear(); }

pub fn stop_all() {
    crate::ui::voice_effects::clear();
    stop_playing();
}

pub fn decode(bytes: &[u8]) -> Option<Pcm> {
    if phoenix_voice::audio::ogg_opus::is_ogg(bytes) {
        return phoenix_voice::audio::ogg_opus::decode(bytes);
    }
    crate::sounds::assets::decode(bytes)
}

fn download(id: Id) -> Option<Vec<u8>> {
    if phoenix_api::offline::active() {
        return None;
    }
    phoenix_base::net::get(&sound_url(id), Some(Duration::from_secs(20)))
}

pub fn load(id: Id) -> Option<Arc<Pcm>> {
    if let Some(p) = decoded().lock().get(&id) {
        return Some(p.clone());
    }
    let p = Arc::new(decode(&download(id)?)?);
    let mut cache = decoded().lock();
    const MAX_SAMPLES: usize = 16 * 1024 * 1024 / size_of::<f32>();
    if p.samples.capacity() > MAX_SAMPLES { return Some(p); }
    cache.remove(&id);
    let mut used = cache.values().map(|x| x.samples.capacity()).sum::<usize>();
    while cache.len() >= 64 || used + p.samples.capacity() > MAX_SAMPLES {
        let Some(&old) = cache.keys().next() else { break };
        if let Some(x) = cache.remove(&old) { used -= x.samples.capacity(); }
    }
    cache.insert(id, p.clone());
    Some(p)
}

fn log(what: &str, sound: Id, user: Id, volume: f32) {
    if std::env::var_os("PHOENIX_SOUND_LOG").is_some() {
        eprintln!("phoenix-soundboard: {what} sound={} user={} volume={volume:.3}", sound.0, user.0);
    }
}

pub fn play(app: &PhoenixApp, sound: Id, sound_volume: f32, user: Id, cx: &mut Context<PhoenixApp>) {
    if app.vc.voice_channel.is_none() || crate::voice::prefs::prefs().lock().user(user).soundboard_muted {
        return;
    }
    play_locally(app, sound, sound_volume, user, cx);
}

pub fn preview(app: &PhoenixApp, sound: &SoundboardSound, cx: &mut Context<PhoenixApp>) {
    play_locally(app, sound.id, sound.volume, app.me.id, cx);
}

fn play_locally(app: &PhoenixApp, sound: Id, sound_volume: f32, user: Id, cx: &mut Context<PhoenixApp>) {
    if app.vc.deafened {
        return;
    }
    let volume = playback_volume(sound_volume, setting_volume(app), crate::voice::prefs::prefs().lock().output_volume);
    let generation = generation();
    log("load", sound, user, volume);
    cx.spawn(async move |this, cx| {
        let Some(pcm) = cx.background_executor().spawn(async move { load(sound) }).await else {
            log("failed", sound, user, volume);
            return;
        };
        let dur = pcm.duration();
        if !start_if_current(generation, || effects::play(pcm, volume, false)) {
            return;
        }
        mark(user, sound, 1);
        log("start", sound, user, volume);
        let _ = this.update(cx, |_, cx| cx.notify());
        let (tx, rx) = futures::channel::oneshot::channel::<()>();
        std::thread::spawn(move || {
            std::thread::sleep(dur);
            let _ = tx.send(());
        });
        let _ = rx.await;
        if self::generation() == generation {
            mark(user, sound, -1);
        }
        log("end", sound, user, volume);
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

pub fn can_play(app: &PhoenixApp, sound: &SoundboardSound) -> bool {
    let Some(ch) = app.vc.voice_channel else { return false };
    let f = crate::ui::voice_panel::flags(app.me.id);
    if app.vc.deafened || f.server_mute || f.server_deaf || f.suppress {
        return false;
    }
    let voice_guild = app.channels.get(&ch).and_then(|c| c.guild);
    let home = sound.guild.filter(|g| g.0 != 0);
    sound.available && (home.is_none() || home == voice_guild || app.backend.has_premium())
}

pub fn play_own(app: &mut PhoenixApp, sound: SoundboardSound, cx: &mut Context<PhoenixApp>) {
    let Some(ch) = app.vc.voice_channel else { return };
    if !can_play(app, &sound) {
        return;
    }
    let fut = app.backend.send_soundboard_sound(ch, sound.clone());
    std::thread::spawn(move || {
        if let Err(e) = futures::executor::block_on(fut) {
            tracing::warn!("soundboard send failed: {}", e.0);
        }
    });
    let me = app.me.id;
    play(app, sound.id, sound.volume, me, cx);
}

pub fn on_effect(app: &mut PhoenixApp, e: Effect, cx: &mut Context<PhoenixApp>) {
    if Some(e.channel) != app.vc.voice_channel {
        return;
    }
    if std::env::var_os("PHOENIX_SOUND_LOG").is_some() {
        eprintln!("phoenix-soundboard: effect {e:?}");
    }
    crate::ui::voice_effects::start(app, &e, cx);
    if let Some(sound) = e.sound
        && e.user != app.me.id
    {
        play(app, sound, e.sound_volume, e.user, cx);
    }
    cx.notify();
}
