use gpui::{AnyElement, Context, Window};

use crate::app::PhoenixApp;

pub use phoenix_settings_ui::blocks::*;
pub use phoenix_settings_ui::pages::PagesHost;
pub type B = phoenix_settings_ui::blocks::B<PhoenixApp>;
type Pages = phoenix_settings_ui::pages::Pages<PhoenixApp>;

pub const VOICE_SOUNDS: &[B] = Pages::VOICE_SOUNDS;

impl PagesHost for PhoenixApp {
    const CLIPS: &'static [B] = phoenix_voice_ui::game_media::GameMedia::<PhoenixApp>::CLIPS;
    const OVERLAY: &'static [B] = phoenix_voice_ui::game_media::GameMedia::<PhoenixApp>::OVERLAY;

    fn connections(&self, cx: &mut Context<Self>) -> AnyElement {
        super::connections::render(self, cx)
    }

    fn authorized_apps(&self, cx: &mut Context<Self>) -> AnyElement {
        super::authorized_apps::render(self, cx)
    }

    fn guild_order(&self) -> Vec<phoenix_model::Id> {
        crate::ui::inbox::folder_sync(self).into_iter().flat_map(|f| f.guilds).collect()
    }

    fn open_update(window: &mut Window) {
        crate::actions::open_modal(crate::ui::modals::Modal::Update, Some(window));
    }
}

pub fn blocks(p: super::Page) -> &'static [B] {
    Pages::blocks(p)
}

pub fn titles(p: super::Page) -> Vec<gpui::SharedString> {
    Pages::titles(p)
}

pub fn matches(p: super::Page, q: &str) -> bool {
    Pages::matches(p, q)
}

#[cfg(test)]
mod search_tests {
    use super::*;

    static SAMPLE: &[B] = &[
        B::Title("settings.account.security"),
        B::Lead("settings.account.family_d"),
        B::Action("settings.account.password", "", "", false),
        B::Action("settings.account.devices", "", "", false),
        B::Divider,
        B::Title("settings.account.family"),
        B::Action("settings.account.family_setup", "", "", false),
    ];

    fn titles(v: &[&B]) -> Vec<String> {
        v.iter()
            .map(|b| match b {
                B::Title(t) | B::Lead(t) => (*t).to_owned(),
                B::Action(t, ..) => (*t).to_owned(),
                B::Divider => "-".to_owned(),
                _ => "?".to_owned(),
            })
            .collect()
    }

    #[test]
    fn empty_query_keeps_everything() {
        assert_eq!(filter(SAMPLE, "").len(), SAMPLE.len());
    }

    #[test]
    fn query_keeps_matching_rows_under_their_title() {
        let q = tr("settings.account.devices").to_lowercase();
        assert_eq!(titles(&filter(SAMPLE, &q)), ["settings.account.security", "settings.account.devices"]);
    }

    #[test]
    fn matching_title_keeps_its_whole_section() {
        let q = tr("settings.account.family").to_lowercase();
        let got = titles(&filter(SAMPLE, &q));
        assert!(got.ends_with(&["settings.account.family".to_owned(), "settings.account.family_setup".to_owned()]));
    }
}
