use gpui::{AnyElement, Context};

pub use phoenix_menus_ui::nav_view::{Target, any_inbox_bell_open, close_bell, forget_local_guild_mute, guild_muted, is_bell_open, is_inbox_bell_open, is_open, open, toggle_bell, toggle_inbox_bell};
pub use phoenix_menus_ui::nav_build::{guild_dropdown, render, render_inbox_bell};
use phoenix_menus_ui::nav_build::NavBuildHost;
use phoenix_menus_ui::nav_view::NavMenusHost;
use phoenix_modals_ui::gdm::RailRef;

use crate::{
    app::PhoenixApp,
    model::{ChannelKind, Id},
    ui::{
        context_menu::MenuItem,
        home::data::NavRequest,
    },
};

type Ent = gpui::Entity<PhoenixApp>;

impl PhoenixApp {
    pub fn mark_nav_read(&mut self, target: Target, cx: &mut Context<Self>) {
        let req = match target {
            Target::Channel(id) | Target::ChannelBell(id) | Target::InboxBell(id) | Target::Thread(id) => {
                if let Some(ch) = self.channels.get_mut(&id) {
                    ch.unread = false;
                    ch.mentions = 0;
                }
                NavRequest::AckChannel(id)
            }
            Target::Folder(_) | Target::Favorites | Target::FavoritesAdd | Target::RtcChannel(_) | Target::ChannelHeader(_) | Target::SidebarBlank(_) => return,
            Target::Guild(g) => return self.mark_guilds_read(vec![g], cx),
        };
        self.rebuild_sidebar();
        self.nav_request(req, cx, |_, _, _| {});
        cx.notify();
    }

    pub fn mark_guilds_read(&mut self, guilds: Vec<Id>, cx: &mut Context<Self>) {
        for g in &guilds {
            for id in self.guild_channels.get(g).cloned().unwrap_or_default() {
                if let Some(ch) = self.channels.get_mut(&id) {
                    ch.unread = false;
                    ch.mentions = 0;
                }
            }
            if let Some(guild) = self.guilds.iter_mut().find(|x| x.id == *g) {
                guild.unread = false;
                guild.mentions = 0;
            }
        }
        self.rebuild_sidebar();
        self.nav_request(NavRequest::AckGuilds(guilds), cx, |_, _, _| {});
        cx.notify();
    }

    pub(crate) fn apply_nav_mute(&mut self, guild: Option<Id>, channel: Option<Id>, muted: bool, secs: Option<u32>, cx: &mut Context<Self>) {
        match channel {
            Some(id) => {
                let mut category = false;
                if let Some(ch) = self.channels.get_mut(&id) {
                    ch.muted = muted;
                    category = ch.kind == ChannelKind::Category;
                }
                if muted && category && self.side.collapsed.insert(id) {
                    self.save_nav_prefs();
                }
            }
            None => {
                if let Some(g) = guild {
                    phoenix_menus_ui::nav_view::remember_guild_mute(g, muted);
                }
            }
        }
        self.rebuild_sidebar();
        self.nav_request(NavRequest::Mute { guild, channel, muted, secs }, cx, |_, _, _| {});
        self.inbox_mutes_changed(cx);
        cx.notify();
    }
}

impl NavMenusHost for PhoenixApp {
    fn set_nav_mute(&mut self, guild: Option<Id>, channel: Option<Id>, muted: bool, secs: Option<u32>, cx: &mut Context<Self>) {
        self.apply_nav_mute(guild, channel, muted, secs, cx)
    }
}

impl NavBuildHost for PhoenixApp {
    fn guild_channel_list(&self, guild: Id) -> Vec<Id> {
        self.guild_channels.get(&guild).cloned().unwrap_or_default()
    }

    fn under_lockdown(&self, guild: Id) -> bool {
        phoenix_actions::admin::under_lockdown(self, guild)
    }

    fn incident_perms(&self) -> u64 {
        crate::actions::admin::INCIDENT_PERMS
    }

    fn has_entrance_sound(&self, channel: Id) -> bool {
        self.entrance_sound_for(channel).is_some()
    }

    fn spoiler_revealed(&self, channel: Id) -> bool {
        self.nav.extras.get(&channel).is_some_and(|e| e.spoiler) && crate::ui::join_flow::spoiler_agreed(channel)
    }

    fn rehide_spoiler(&mut self, channel: Id, cx: &mut Context<Self>) {
        crate::ui::join_flow::set_spoiler_agreed(channel, false);
        cx.notify();
    }

    fn voice_status_set(&self, channel: Id) -> bool {
        crate::voice::start_time::status(channel.0).is_some_and(|s| !s.trim().is_empty())
    }

    fn clear_voice_status(&mut self, channel: Id, cx: &mut Context<Self>) {
        self.clear_voice_channel_status(channel, cx);
    }

    fn guild_tag_chip(&self, guild: Id) -> Option<AnyElement> {
        let (tag, badge) = crate::ui::modals::guild_tag::tag_of(self, guild)?;
        let chip = crate::ui::modals::guild_tag::chip(guild, &tag, badge.as_deref(), &crate::ui::modals::guild_tag::MENU_CHIP);
        Some(gpui::IntoElement::into_any_element(chip))
    }

    fn server_settings_visible(&self, guild: Id, key: &str) -> bool {
        crate::ui::modals::server_settings::visible(self, guild, key)
    }

    fn server_settings_section(&self, key: &str) -> usize {
        crate::ui::modals::server_settings::section_index(key)
    }

    fn has_active_threads(&self, guild: Id) -> bool {
        !crate::ui::modals::active_threads::active_threads(self, guild).is_empty()
    }

    fn report_raid_visible(&self, guild: Id) -> bool {
        crate::ui::modals::report_raid::visible(self, guild)
    }

    fn note_label(&self, user: Id) -> &'static str {
        crate::actions::user::note_label(self, user)
    }

    fn friend_title(&self, has_nick: bool) -> gpui::SharedString {
        crate::ui::modals::nickname::friend_title(has_nick)
    }

    fn voice_names_hidden(&self, channel: Id) -> bool {
        crate::ui::voice_row::names_hidden(channel)
    }

    fn set_voice_names_hidden(&mut self, channel: Id, hidden: bool, cx: &mut Context<Self>) {
        crate::ui::voice_row::set_names_hidden(channel, hidden);
        self.rebuild_sidebar();
        cx.notify();
    }

    fn show_voice_states(&self) -> bool {
        self.prefs.local.flag(crate::ui::voice_panel::SHOW_VOICE_STATES, false)
    }

    fn set_show_voice_states(&mut self, on: bool, cx: &mut Context<Self>) {
        self.prefs.local.ui.insert(crate::ui::voice_panel::SHOW_VOICE_STATES.into(), u64::from(on));
        self.prefs.local.save();
        cx.notify();
    }

    fn call_popped_out(&self) -> bool {
        crate::ui::call_popout::is_open()
    }

    fn pop_out_call(&mut self, cx: &mut Context<Self>) {
        let app_entity = cx.entity();
        cx.defer(move |cx| crate::ui::call_popout::open(app_entity, cx));
    }

    fn favorite_item(&self, e: &Ent, channel: Id) -> MenuItem {
        crate::actions::channel::favorite_item(self, e, channel)
    }

    fn pin_item(&self, e: &Ent, channel: Id, dm: bool) -> MenuItem {
        crate::actions::channel::pin_item(e, channel, dm)
    }

    fn show_all_item(&self, e: &Ent, guild: Id) -> Option<MenuItem> {
        crate::actions::channel::show_all_item(self, e, guild)
    }

    fn server_settings_item(&self, e: &Ent, guild: Id) -> MenuItem {
        crate::actions::channel::server_settings_item(self, e, guild)
    }

    fn category_move_item(&self, e: &Ent, guild: Id, category: Id) -> Option<MenuItem> {
        crate::actions::channel::category_move_item(self, e, guild, category)
    }

    fn move_to_item(&self, e: &Ent, guild: Id, channel: Id) -> MenuItem {
        crate::actions::channel::move_to_item(self, e, guild, channel)
    }

    fn rail_folder_tree(&self) -> Vec<crate::ui::home::data::GuildFolder> {
        crate::ui::inbox::folder_tree(self)
    }

    fn move_in_rail(&mut self, item: RailRef, dest: phoenix_modals_ui::gdm::Dest, cx: &mut Context<Self>) {
        PhoenixApp::move_in_rail(self, item, dest, cx)
    }

    fn thread_items(&self, e: &Ent, thread: Id) -> Vec<MenuItem> {
        crate::ui::thread_menu::items(self, e, thread, crate::actions::thread::Place::ContextMenu)
    }

    fn thread_mute_item(&self, e: &Ent, thread: Id) -> MenuItem {
        crate::ui::thread_menu::mute_item(self, e, thread)
    }

    fn thread_notify_item(&self, e: &Ent, thread: Id) -> MenuItem {
        crate::ui::thread_menu::notify_item(self, e, thread)
    }

    fn open_boost(&mut self, guild: Id, cx: &mut Context<Self>) {
        crate::ui::boost_layer::open(guild);
        cx.notify();
    }

    fn open_guild_tag_adopt(&mut self, guild: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_guild_tag_adopt(self, guild, cx)
    }

    fn open_create_channel(&mut self, guild: Id, parent: Option<Id>, kind: ChannelKind, cx: &mut Context<Self>) {
        PhoenixApp::open_create_channel(self, guild, parent, kind, cx)
    }

    fn open_active_threads(&mut self, guild: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_active_threads(self, guild, cx)
    }

    fn open_app_directory(&mut self, cx: &mut Context<Self>) {
        crate::ui::modals::server_settings::open_app_directory(cx)
    }

    fn open_guild_notify(&mut self, guild: Id, cx: &mut Context<Self>) {
        let st = crate::ui::modals::guild_notify::State::new(self, guild);
        crate::actions::open_modal(crate::ui::modals::Modal::GuildNotify(st), None);
        cx.notify();
    }

    fn open_privacy_settings(&mut self, guild: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_privacy_settings(self, guild, cx)
    }

    fn toggle_hide_muted(&mut self, guild: Id, cx: &mut Context<Self>) {
        if !self.nav.hide_muted.remove(&guild) {
            self.nav.hide_muted.insert(guild);
        }
        self.rebuild_sidebar();
        self.save_nav_prefs();
        cx.notify();
    }

    fn open_security_actions(&mut self, guild: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_security_actions(self, guild, cx)
    }

    fn open_report_raid(&mut self, guild: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_report_raid(self, guild, cx)
    }

    fn open_report_guild(&mut self, guild: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_report(self, phoenix_api::rest::reporting::ReportTarget::Guild { guild: phoenix_api::models::Snowflake(guild.0) }, cx)
    }

    fn mark_nav_read(&mut self, target: Target, cx: &mut Context<Self>) {
        PhoenixApp::mark_nav_read(self, target, cx)
    }

    fn mark_guilds_read(&mut self, guilds: Vec<Id>, cx: &mut Context<Self>) {
        PhoenixApp::mark_guilds_read(self, guilds, cx)
    }

    fn toggle_category_saved(&mut self, category: Id, cx: &mut Context<Self>) {
        PhoenixApp::toggle_category_saved(self, category, cx)
    }

    fn join_voice_without_sound(&mut self, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::join_voice_without_sound(self, channel, cx)
    }

    fn open_channel_settings(&mut self, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_channel_settings(self, channel, cx)
    }

    fn confirm_delete_channel(&mut self, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::confirm_delete_channel(self, channel, cx)
    }

    fn open_clone_channel(&mut self, guild: Id, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_clone_channel(self, guild, channel, cx)
    }

    fn open_group_invites(&mut self, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_group_invites(self, channel, cx)
    }

    fn open_edit_group(&mut self, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_edit_group(self, channel, cx)
    }

    fn close_dm(&mut self, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::close_dm(self, channel, cx)
    }

    fn open_friend_nickname(&mut self, user: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_friend_nickname(self, user, cx)
    }

    fn open_folder_settings(&mut self, folder: u64, cx: &mut Context<Self>) {
        PhoenixApp::open_folder_settings(self, folder, cx)
    }

    fn close_all_folders(&mut self, cx: &mut Context<Self>) {
        self.nav.expanded_folders.clear();
        self.save_nav_prefs();
        cx.notify();
    }
}
