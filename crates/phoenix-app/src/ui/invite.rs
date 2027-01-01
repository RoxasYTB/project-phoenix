use gpui::{AnyElement, Context, Window};

use crate::{app::PhoenixApp, model::Id};

pub use phoenix_home_ui::invite::{InviteHost, guild_icon, modal, preview_card, render};

impl InviteHost for PhoenixApp {
    fn open_add_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::open_add_server(self, window, cx);
    }

    fn guild_channel_ids(&self, guild: Id) -> &[Id] {
        self.guild_channels.get(&guild).map_or(&[], Vec::as_slice)
    }

    fn record_invite(&mut self, guild: Id) {
        crate::ui::chat::welcome::record_invite(self, guild);
    }

    fn is_lurking(guild: Id) -> bool {
        crate::ui::join_flow::is_lurking(guild)
    }

    fn finish_lurking(&mut self, guild: Id, cx: &mut Context<Self>) {
        crate::ui::join_flow::finish_lurking(self, guild, false, cx);
    }

    fn guild_removed(&mut self, guild: Id, cx: &mut Context<Self>) {
        self.handle_event(crate::backend::AppEvent::GuildDelete(guild), cx);
    }

    fn hides_invites(&self) -> bool {
        crate::streamer::hides_invites(&self.prefs.local)
    }

    fn can_grant_role(&self, guild: Id, role: &crate::model::Role) -> bool {
        crate::actions::user::can_grant_role(self, guild, role)
    }

    fn show_age_refusal(&mut self, error: &str) {
        crate::ui::modals::invite_age::open_refused(error);
    }

    fn render_join_server(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::add_server::render_modal(self, window, cx)
    }

    fn render_guild_template(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::guild_template::render(self, window, cx)
    }
}

impl PhoenixApp {
    pub fn open_join_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        phoenix_home_ui::invite::open_join_server(self, window, cx);
    }

    pub(crate) fn preview_invite(&mut self, cx: &mut Context<Self>) {
        phoenix_home_ui::invite::preview_invite(self, cx);
    }

    pub fn open_invite_people(&mut self, guild: Id, cx: &mut Context<Self>) {
        phoenix_home_ui::invite::open_invite_people(self, guild, cx);
    }

    pub fn open_invite_to(&mut self, guild: Id, channel: Option<Id>, cx: &mut Context<Self>) {
        phoenix_home_ui::invite::open_invite_to(self, guild, channel, cx);
    }

    pub(crate) fn prepare_invite_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        phoenix_home_ui::invite::prepare_invite_dialog(self, window, cx);
    }
}
