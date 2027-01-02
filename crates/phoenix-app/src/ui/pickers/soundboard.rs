use gpui::{Context, Pixels, Point, SharedString, Window};

pub use phoenix_pickers_ui::sound::*;
pub use phoenix_pickers_ui::soundboard_view::*;
pub use phoenix_pickers_ui::state::{Kind, Row, Section, SoundboardState};
use phoenix_pickers_ui::host::PickersHost;
use crate::{
    app::PhoenixApp,
    model::{Id, SoundboardSound},
};

pub fn disabled(app: &PhoenixApp) -> bool {
    disabled_reason(app).is_some()
}

pub fn disabled_reason(app: &PhoenixApp) -> Option<SharedString> {
    let f = crate::ui::voice_panel::flags(app.me.id);
    if app.vc.deafened || f.server_deaf {
        Some(crate::t!("soundboard.disabled_deaf"))
    } else if f.server_mute {
        Some(crate::t!("soundboard.disabled_server_mute"))
    } else if f.suppress {
        Some(crate::t!("soundboard.disabled_suppressed"))
    } else {
        None
    }
}

fn voice_guild(app: &PhoenixApp) -> Option<Id> {
    app.vc.voice_channel.and_then(|c| app.channels.get(&c)).and_then(|c| c.guild)
}

impl PickersHost for PhoenixApp {
    fn sb_voice_guild(&self) -> Option<Id> {
        voice_guild(self)
    }

    fn sb_has_new_sounds(&self, cx: &mut Context<Self>) -> bool {
        has_new_sounds(self, cx)
    }

    fn sb_is_playing(sound: Id) -> bool {
        crate::voice::soundboard::is_sound_playing(sound)
    }

    fn sb_preview(&self, sound: &SoundboardSound, cx: &mut Context<Self>) {
        crate::voice::soundboard::preview(self, sound, cx)
    }

    fn sb_play(&mut self, sound: SoundboardSound, cx: &mut Context<Self>) {
        crate::voice::soundboard::play_own(self, sound, cx)
    }

    fn sb_set_favorite(&mut self, sound: Id, on: bool, cx: &mut Context<Self>) {
        self.set_favorite_expression(crate::actions::ActionRequest::FavoriteSound { id: sound.0, on }, cx);
    }

    fn sb_toast(&mut self, text: SharedString, cx: &mut Context<Self>) {
        self.parity_toast(text, cx);
    }

    fn sb_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        ensure_loaded(self, cx);
        super::load_frecency(self, cx);
    }

    fn sb_sounds_seen(&self, guild: Id) -> Option<u64> {
        self.nav.sounds_seen.get(&guild).copied()
    }

    fn sb_sound_menu(sound: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window) {
        crate::ui::extra_menus::open(crate::ui::extra_menus::Target::Sound { id: sound, guild }, pos, window);
    }

    fn sb_volume_menu(guild: Option<Id>, pos: Point<Pixels>, window: &mut Window) {
        crate::ui::extra_menus::open(crate::ui::extra_menus::Target::SoundboardVolume(guild), pos, window);
    }
}
