use gpui::SharedString;
use phoenix_theme::AppTheme;
use super::synced_map;

#[derive(Clone, Debug, PartialEq)]
pub struct SyncedSettings {
    pub loaded: bool,
    pub partial: bool,
    pub theme: AppTheme,
    pub compact: bool,
    pub developer_mode: bool,
    pub locale: SharedString,
    pub allow_server_dms: bool,
    pub proto: std::collections::HashMap<&'static str, u64>,
    pub density: phoenix_theme::Density,
    pub responsive_density: bool,
    pub rest: std::collections::HashMap<&'static str, bool>,
    pub favorites: phoenix_api::rest::favorites::Favorites,
    pub custom_theme: Option<phoenix_theme::client_theme::CustomTheme>,
    pub raid_alerts: std::collections::HashMap<u64, phoenix_api::rest::settings::RaidAlerts>,
    pub join_sounds: std::collections::HashMap<u64, phoenix_api::rest::settings::JoinSound>,
}

impl Default for SyncedSettings {
    fn default() -> Self {
        Self {
            loaded: false,
            partial: false,
            theme: AppTheme::Dark,
            compact: false,
            developer_mode: false,
            locale: "en-US".into(),
            allow_server_dms: true,
            proto: Default::default(),
            density: phoenix_theme::Density::default(),
            rest: Default::default(),
            favorites: Default::default(),
            custom_theme: None,
            raid_alerts: Default::default(),
            responsive_density: false,
            join_sounds: Default::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingsPatch {
    Theme(AppTheme),
    Compact(bool),
    DeveloperMode(bool),
    Locale(SharedString),
    AllowServerDms(bool),
    Proto(&'static str, u64),
    Density(phoenix_theme::Density),
    Rest(&'static str, bool),
    UnsubscribeMarketing,
    Favorites(Box<phoenix_api::rest::favorites::Favorites>),
    RaidAlerts(u64, phoenix_api::rest::settings::RaidAlerts),
    JoinSound(u64, Option<phoenix_api::rest::settings::JoinSound>),
    GuildPrivacy { guild: u64, dms: Option<bool>, activity: Option<bool> },
    ActivityRestricted(Vec<u64>),
}

impl SyncedSettings {
    pub fn apply(&mut self, p: &SettingsPatch) {
        match p {
            SettingsPatch::Theme(t) => self.theme = *t,
            SettingsPatch::Compact(v) => self.compact = *v,
            SettingsPatch::DeveloperMode(v) => self.developer_mode = *v,
            SettingsPatch::Locale(l) => {
                phoenix_i18n::set_locale(l);
                self.locale = l.clone()
            }
            SettingsPatch::AllowServerDms(v) => self.allow_server_dms = *v,
            SettingsPatch::Rest(id, v) => {
                self.rest.insert(id, *v);
            }
            SettingsPatch::UnsubscribeMarketing => {
                for id in synced_map::MARKETING_EMAILS {
                    self.rest.insert(id, false);
                }
            }
            SettingsPatch::Proto(id, v) => {
                let path = synced_map::entry(id).map(|e| e.path);
                for e in synced_map::ENTRIES.iter().filter(|e| Some(e.path) == path) {
                    self.proto.insert(e.id, *v);
                }
                if *id == "favs" {
                    self.favorites.guild_visible = Some(phoenix_api::rest::settings::BoolValue { value: *v != 0 });
                }
            }
            SettingsPatch::Density(d) => {
                self.density = *d;
                self.responsive_density = false;
            }
            SettingsPatch::Favorites(f) => self.favorites = (**f).clone(),
            SettingsPatch::RaidAlerts(g, a) => {
                self.raid_alerts.insert(*g, *a);
            }
            SettingsPatch::JoinSound(guild, sound) => {
                if let Some(sound) = sound {
                    self.join_sounds.insert(*guild, *sound);
                } else {
                    self.join_sounds.remove(guild);
                }
            }
            SettingsPatch::GuildPrivacy { guild, dms, activity } => super::account::restrict_guild(*guild, *dms, *activity),
            SettingsPatch::ActivityRestricted(ids) => super::account::set_activity_restricted(ids.clone()),
        }
    }
    pub fn favorites_writable(&self) -> bool {
        self.loaded && !self.partial
    }
    pub fn flag(&self, id: &str) -> bool {
        if let Some((_, d)) = synced_map::rest(id) {
            return self.rest.get(id).copied().unwrap_or(d);
        }
        synced_map::get_bool(&self.proto, id)
    }
    pub fn pick(&self, id: &str) -> usize {
        synced_map::get_pick(&self.proto, id)
    }
}
