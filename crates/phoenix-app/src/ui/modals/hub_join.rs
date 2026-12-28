use gpui::{Context, Window};

pub use phoenix_modals_ui::hub_join::*;

use crate::{app::PhoenixApp, model::Id};

pub fn open(account: Id, window: &mut Window) {
    super::simple(State::new(account), render).exposed().prepared(prepare).open(Some(window));
}

impl HubJoinHost for PhoenixApp {
    fn enter_hub(&mut self, guild: Id, cx: &mut Context<Self>) {
        self.select_guild(Some(guild), cx);
    }
}
