pub mod account;
pub use phoenix_settings_ui::nested;
pub use phoenix_settings_ui::sessions;
pub use phoenix_settings_ui::art;
pub use phoenix_settings_ui::authorized_apps;
pub use phoenix_settings_ui::connections;
pub use phoenix_settings_ui::billing;
use phoenix_settings_ui::boost;
use phoenix_settings_ui::games;
mod pages;
pub mod subscriptions;
pub mod synced_map;
pub mod game_draft;
pub mod widget_add;
pub mod effects;
pub use phoenix_settings_ui::emoticons;
pub(crate) mod profile_editor;
pub mod collectibles;
pub use phoenix_settings_ui::profile_activity;
pub mod profile_widgets;
pub(crate) mod view;
pub(crate) mod voice;

use gpui::{Context, actions};

use crate::app::PhoenixApp;

pub use view::render;

actions!(phoenix_settings, [OpenSettings]);

pub use crate::theme::AppTheme;
pub use phoenix_backend::types::synced::{SyncedSettings, SettingsPatch};

pub use phoenix_backend::types::local_prefs::{LocalPrefs, PROTECTED_WRITES};

pub use phoenix_settings_ui::appearance::{LOCAL_CLIENT_THEME, LOCAL_THEME, client_preset, client_source, effective_theme};

pub use phoenix_settings_ui::state::Prefs;

pub fn load_prefs() -> Prefs {
    let local = LocalPrefs::load();
    crate::notifications::set_enabled(local.notifications_on());
    crate::sounds::sync_prefs(&local);
    crate::voice::dave_key::sync_prefs(&local);
    crate::clips::sync_prefs(&local);
    Prefs { synced: SyncedSettings::default(), local }
}

pub use phoenix_settings_ui::state::{NAV, Page};

pub use phoenix_settings_ui::state::SettingsState;

pub fn set_proto_bool(app: &mut PhoenixApp, id: &'static str, v: bool, cx: &mut Context<PhoenixApp>) {
    pages::set_proto_bool(app, id, v, cx);
}

pub fn open(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    if app.screen == crate::app::Screen::Main {
        app.settings = Some(SettingsState::default());
        nested::reset();
        view::reset_nav();
        account::fetch_sessions(app, cx);
        billing::fetch(app, cx);
        subscriptions::fetch(app, cx);
        authorized_apps::fetch(app, cx);
        connections::fetch(app, cx);
        boost::fetch(app, cx);
        cx.notify();
    }
}

pub fn open_action(app: &mut PhoenixApp, _: &OpenSettings, _: &mut gpui::Window, cx: &mut Context<PhoenixApp>) {
    open(app, cx);
}

pub fn on_escape(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) -> bool {
    let Some(s) = app.settings.as_mut() else { return false };
    if widget_add::close() {
        cx.notify();
        return true;
    }
    if s.page == Page::Profiles {
        if profile_editor::on_escape(s) {
            app.settings = None;
        }
        cx.notify();
        return true;
    }
    if authorized_apps::close_confirm() {
        cx.notify();
        return true;
    }
    if s.confirm_hwaccel.is_some() {
        s.confirm_hwaccel = None;
    } else if s.show_changelog {
        s.show_changelog = false;
    } else if s.confirm_logout {
        s.confirm_logout = false;
    } else if s.open_select.is_some() {
        s.open_select = None;
    } else {
        app.settings = None;
    }
    cx.notify();
    true
}

pub fn on_ready(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let fut = app.backend.load_settings();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |this, cx| {
            if let Ok(s) = res {
                let before = crate::i18n::locale();
                crate::i18n::set_locale(&s.locale);
                if crate::i18n::locale() != before {
                    this.people.relocalize();
                    for m in this.members.values_mut().flatten() {
                        if let Some(acts) = this.people.activities.get(&m.user) {
                            m.activity = crate::presence::summary(acts);
                        }
                    }
                }
                this.prefs.synced = s;
                this.chat.style_gen = u32::MAX;
                cx.notify();
            }
        });
    })
    .detach();
}

pub use phoenix_settings_ui::blocks::{save, update_local};

pub fn local_prefs_changed(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    if app.clips.active() && !app.prefs.local.flag(crate::clips::ENABLED, false) {
        app.clips.stop();
    }
    if crate::ui::game_overlay::is_open() && !app.prefs.local.flag(crate::ui::game_overlay::ENABLED, false) {
        crate::ui::game_overlay::close(cx);
    }
    crate::notifications::set_enabled(app.prefs.local.notifications_on());
    crate::sounds::sync_prefs(&app.prefs.local);
    crate::voice::dave_key::sync_prefs(&app.prefs.local);
    crate::clips::sync_prefs(&app.prefs.local);
    phoenix_settings_ui::video_background::apply(&app.prefs.local, cx);
    crate::automation::sync(app.prefs.local.mcp_automation(), cx);
    app.prefs.local.save();
    cx.notify();
}
