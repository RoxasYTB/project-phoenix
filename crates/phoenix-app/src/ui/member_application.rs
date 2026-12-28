use gpui::{AnyElement, App, Context, IntoElement, SharedString};

pub use phoenix_moderation_ui::application::*;
pub use phoenix_moderation_ui::application_view::*;
use crate::{
    app::PhoenixApp,
    backend::BackendError,
    model::Id,
    ui::home::data::{NavReply, NavRequest},
};

impl ApplicationHost for PhoenixApp {
    fn application_nav(&mut self, req: NavRequest, cx: &mut Context<Self>, done: impl FnOnce(&mut Self, Result<NavReply, BackendError>, &mut Context<Self>) + 'static) {
        self.nav_request(req, cx, done);
    }

    fn application_guild_card(&self, guild: Id, members: Option<u64>, icon: Option<SharedString>) -> AnyElement {
        let g = self.guilds.iter().find(|g| g.id == guild);
        let card = crate::ui::discovery::StaticCard {
            guild: crate::ui::discovery::DiscoverableGuild {
                id: guild.0,
                name: g.map(|g| g.name.clone()).unwrap_or_default(),
                description: SharedString::default(),
                icon,
                banner: None,
                online: 0,
                members: members.unwrap_or(0),
                verified: false,
                partnered: false,
            },
            online: None,
            members,
            local_splash: None,
        };
        crate::ui::discovery::static_card(&card, 280., crate::ui::discovery::STATIC_CARD_H).into_any_element()
    }

    fn application_icon_palette(url: &str) -> Option<Vec<[u8; 3]>> {
        crate::ui::avatar_color::icon_palette(url)
    }

    fn application_ensure_palette(url: &str, cx: &mut App) {
        crate::ui::avatar_color::ensure_palette(url, cx);
    }

    fn application_rules_accepted(&mut self, guild: Id) {
        if let Some(m) = self.backend.my_membership(guild) {
            phoenix_moderation_ui::flow::accept_rules(m.user, guild);
        }
    }
}
