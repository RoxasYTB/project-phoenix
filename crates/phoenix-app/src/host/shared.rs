use crate::ui::chat::state::ChatActionsHost;
use gpui::{AnyElement, App, Context, Entity, SharedString, Window};
use gpui_component::input::InputState;
use phoenix_backend::types::{home::RelAction, local_prefs::LocalPrefs};
use phoenix_host::SharedHost;

use crate::{
    app::PhoenixApp,
    model::{Id, Reaction, Role, ThreadRef, User},
    ui,
};

impl SharedHost for PhoenixApp {
    fn rebuild_sidebar(&mut self) {
        PhoenixApp::rebuild_sidebar(self);
    }

    fn confirm_block(&mut self, user: Id, cx: &mut Context<Self>) {
        phoenix_menus_ui::extra_state::confirm_relationship(self, user, true, cx);
    }

    fn insert_mention(&mut self, raw: String, window: &mut Window, cx: &mut Context<Self>) {
        ui::chat::rich_input::insert_mention(self, raw, window, cx);
    }

    fn open_shop(&mut self, cx: &mut Context<Self>) {
        self.open_home_view(ui::home::data::HomeView::Shop, cx);
    }

    fn cached_user(&self, id: Id) -> Option<&User> {
        self.users.get(&id)
    }

    fn guild_roles(&self, guild: Id) -> &[Role] {
        self.roles.get(&guild).map(Vec::as_slice).unwrap_or_default()
    }

    fn open_invite_people(&mut self, guild: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_invite_people(self, guild, cx);
    }

    fn set_ptt_recording(on: bool) {
        crate::voice::ptt::set_recording(on);
    }

    fn confirm_delete_thread(&mut self, thread: Id, post: bool, cx: &mut Context<Self>) {
        PhoenixApp::confirm_delete_thread(self, thread, post, cx);
    }

    fn toggle_reaction(&mut self, channel: Id, msg: Id, reaction: &Reaction, cx: &mut Context<Self>) {
        ChatActionsHost::toggle_reaction(self, channel, msg, reaction, cx);
    }

    fn open_thread(&mut self, thread: ThreadRef, window: &mut Window, cx: &mut Context<Self>) {
        ChatActionsHost::open_thread(self, thread, window, cx);
    }

    fn open_group_dm_picker(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::open_group_dm_picker(self, cx)
    }

    fn select_channel(&mut self, id: Id, cx: &mut Context<Self>) {
        crate::ui::community::close(cx);
        crate::ui::guide::close(cx);
        PhoenixApp::select_channel(self, id, cx)
    }

    fn open_voice_status(&mut self, id: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_voice_status(self, id, cx)
    }

    fn local_prefs_mut(&mut self) -> &mut LocalPrefs {
        &mut self.prefs.local
    }

    fn close_overlay(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::close_overlay(self, cx)
    }

    fn markdown(&self, text: &str) -> AnyElement {
        ui::components::markdown(self, text)
    }

    fn connection_icon(kind: &str) -> Option<(String, bool)> {
        ui::settings::art::connection_icon(kind)
    }

    fn open_profile_modal(&mut self, user: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_profile_modal(self, user, cx)
    }

    fn message_user(&mut self, user: Id, cx: &mut Context<Self>) {
        PhoenixApp::message_user(self, user, cx)
    }

    fn select_guild(&mut self, guild: Option<Id>, cx: &mut Context<Self>) {
        PhoenixApp::select_guild(self, guild, cx)
    }

    fn keep_placeholder(input: &Entity<InputState>, key: &str, window: &mut Window, cx: &mut App) {
        ui::locale_inputs::keep_placeholder(input, key, window, cx)
    }

    fn stream_key_in(&self, owner: Id) -> Option<String> {
        ui::call_view::stream_key_in(self, owner)
    }

    fn open_quests_home(&mut self, cx: &mut Context<Self>) {
        self.open_home_view(ui::home::data::HomeView::Quests, cx)
    }

    fn dm_ids(&self) -> &[Id] {
        &self.dms
    }

    fn channel_locked(&self, ch: Id) -> bool {
        self.nav.extras.get(&ch).is_some_and(|e| e.locked)
    }

    fn sidebar_width() -> f32 {
        ui::sidebar_resize::width()
    }

    fn open_shop_home(&mut self, cx: &mut Context<Self>) {
        self.open_home_view(ui::home::data::HomeView::Shop, cx);
    }

    fn streamer_hides_info(&self) -> bool {
        self.prefs.local.streamer_hides_info()
    }

    fn viewport_h_css() -> f32 {
        ui::title_bar::viewport_h_css()
    }

    fn relationship_action(&mut self, user: Id, action: RelAction, cx: &mut Context<Self>) {
        PhoenixApp::relationship_action(self, user, action, cx);
    }

    fn accept_friend_request(&mut self, user: Id, cx: &mut Context<Self>) {
        PhoenixApp::accept_friend_request(self, user, cx);
    }

    fn format_date(ts: i64) -> SharedString {
        crate::presence::format_date(ts)
    }
}
