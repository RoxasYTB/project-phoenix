use gpui::{AnyElement, Context, Pixels, Point, SharedString, Window};
pub use phoenix_home_ui::discovery::*;
pub use phoenix_home_ui::discovery_page::*;
pub use phoenix_home_ui::discovery_view::*;
use phoenix_home_ui::host::DiscoveryHost;

use crate::{app::PhoenixApp, model::{Id, ImageRef}, theme::z};

impl DiscoveryHost for PhoenixApp {
    fn select_guild_from_discovery(&mut self, guild: Option<Id>, cx: &mut Context<Self>) {
        self.select_guild(guild, cx);
    }

    fn hub_guilds(&self) -> Vec<DiscoverableGuild> {
        self.guilds
            .iter()
            .filter_map(|g| {
                let features = self.backend.guild_features(g.id);
                if !is_hub(&features) {
                    return None;
                }
                let icon = match &g.icon {
                    ImageRef::Url(u) => Some(u.clone()),
                    ImageRef::Default(_) => None,
                };
                let (description, splash) = self.backend.guild_discovery(g.id);
                Some(hub_card(g.id.0, g.name.clone(), description, icon, splash, &features))
            })
            .collect()
    }

    fn open_hub_join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::ui::modals::hub_join::open(self.me.id, window);
        cx.notify();
    }

    fn open_discovery_popout(&mut self, guild: Id, button: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let at = popout_origin(button, z(crate::ui::tag_popout::POPOUT_W), z(8.));
        self.open_tag_popout(guild, SharedString::default(), None, at, window, cx);
    }

    fn mark_lurking(guild: Id) {
        crate::ui::join_flow::mark_lurking(guild);
    }

    fn app_profile_current() -> Option<u64> {
        crate::ui::app_profile::current()
    }

    fn open_app_profile(id: u64) {
        crate::ui::app_profile::open(id);
    }

    fn app_profile_page(&self, id: u64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::app_profile::page(self, id, window, cx)
    }
}
