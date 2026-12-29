pub use phoenix_profile_ui::app_directory::*;

use phoenix_host::AppHost as _;

use crate::app::PhoenixApp;

impl AppProfileHost for PhoenixApp {
    fn app_profile_stub(&mut self, what: &str, cx: &mut gpui::Context<Self>) {
        PhoenixApp::stub(self, what, cx)
    }

    fn app_profile_open_guild(&mut self, guild: u64, cx: &mut gpui::Context<Self>) {
        phoenix_home_ui::discovery_page::lurk(self, guild, cx);
    }

    fn app_profile_install(&mut self, app_id: u64, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        crate::ui::modals::app_install::start(self, app_id, window, cx);
    }

    fn app_profile_width(&self, window: &gpui::Window) -> f32 {
        f32::from(window.viewport_size().width) / crate::theme::zoom() - <Self as phoenix_host::SharedHost>::sidebar_width() - 72.
    }

    fn app_profile_open_listing(&mut self, app: u64, sku: u64, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        crate::ui::modals::app_store::open(app, sku, window);
        cx.notify();
    }

    fn app_profile_close_listing(&mut self, cx: &mut gpui::Context<Self>) {
        self.close_modal(cx);
        cx.notify();
    }

    fn app_profile_guilds(&self, ids: &[u64]) -> Vec<(gpui::SharedString, crate::model::ImageRef)> {
        self.guilds.iter().filter(|g| ids.contains(&g.id.0)).map(|g| (g.name.clone(), g.icon.clone())).collect()
    }
}
