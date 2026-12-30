use gpui::{AnyElement, Context, Div, SharedString, Window};

use super::Page;
use crate::app::PhoenixApp;
use phoenix_settings_ui::my_account::AccountEdit;

pub use phoenix_settings_ui::view::{
    SettingsViewHost, go_to_page, render, reset_nav,
};

type Cx<'a> = Context<'a, PhoenixApp>;

impl phoenix_settings_ui::my_account::MyAccountHost for PhoenixApp {
    fn edit_account(&mut self, edit: AccountEdit, window: &mut Window, cx: &mut Cx) {
        use crate::ui::modals::account_edit::{EmailStep, Flow};
        let info = super::account::info();
        let flow = match edit {
            AccountEdit::Email if info.email.is_some() && info.verified => Flow::Email(EmailStep::Start),
            AccountEdit::Email => Flow::Email(EmailStep::Form),
            AccountEdit::Phone if info.phone.is_some() => Flow::Phone,
            AccountEdit::Phone => Flow::PhoneEntry,
            AccountEdit::Username => Flow::Username,
            AccountEdit::Password => Flow::Password,
        };
        self.open_account_edit(flow, window, cx);
    }

    fn start_removal(&mut self, delete: bool, window: &mut Window, cx: &mut Cx) {
        super::account::start_removal(self, delete, window, cx);
    }
}

impl SettingsViewHost for PhoenixApp {
    fn settings_page(&self, page: Page, cx: &mut Cx) -> Div {
        match page {
            Page::MyAccount => phoenix_settings_ui::my_account::render(self, cx),
            Page::VoiceVideo => super::voice::render(self, cx),
            p => super::pages::render(self, super::pages::blocks(p), cx),
        }
    }

    fn profile_editor(&self, window: &mut Window, cx: &mut Cx) -> AnyElement {
        super::profile_editor::render(self, window, cx)
    }

    fn page_titles(page: Page) -> Vec<SharedString> {
        super::pages::titles(page)
    }

    fn page_matches(page: Page, q: &str) -> bool {
        super::pages::matches(page, q)
    }

    fn page_opened(&mut self, page: Page, cx: &mut Cx) {
        if page == Page::RegisteredGames {
            super::games::refresh(self, cx);
        }
    }

    fn close_settings(&mut self) {
        self.settings = None;
    }

    fn log_out(&mut self, cx: &mut Cx) {
        self.logout(cx);
    }

    fn debug_report(&self, window: &mut Window) -> String {
        let gpu = window.gpu_specs().map(crate::diagnostics::Gpu::from);
        crate::diagnostics::collect(gpu, &self.prefs.local).render()
    }

    fn version_line() -> String {
        crate::diagnostics::version_line()
    }

    fn log_dir() -> Option<std::path::PathBuf> {
        crate::logging::log_dir()
    }

    fn more_menu_open() -> bool {
        crate::ui::extra_menus::opened() == Some(crate::ui::extra_menus::Target::SettingsMore)
    }

    fn open_more_menu(at: gpui::Point<gpui::Pixels>, window: &mut Window) {
        crate::ui::extra_menus::open(crate::ui::extra_menus::Target::SettingsMore, at, window)
    }

    fn save_hwaccel(&mut self, on: bool) {
        self.prefs.local.ui.insert(crate::hwaccel::PREF.to_owned(), on as u64);
        self.prefs.local.save_blocking();
    }

    fn relaunch(cx: &mut gpui::App) {
        crate::hwaccel::relaunch(cx);
    }

    fn settings_overlays(cx: &mut Cx) -> Option<AnyElement> {
        super::authorized_apps::confirm_modal(cx).or_else(|| phoenix_settings_ui::rewards_claim::modal(cx))
    }
}
