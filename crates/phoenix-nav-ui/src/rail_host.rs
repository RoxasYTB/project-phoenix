use gpui::{Context, Pixels, Point, SharedString, Window};
use phoenix_backend::backend::Backend as _;
use phoenix_host::AppHost;
use phoenix_model::Id;

use crate::{
    rail::{GuildTooltipState, MediaState},
    rail_dnd::{RailDrop, RailNode},
};

#[derive(Clone, Debug, PartialEq)]
pub enum RailEntry {
    Guild(Id),
    Folder { id: u64, name: SharedString, color: u32, guilds: Vec<Id>, open: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailMenu {
    Guild(Id),
    Folder(u64),
    Favorites,
    Channel(Id),
    Thread(Id),
}

pub trait RailHost: AppHost + phoenix_home_ui::slices::UiSlices + phoenix_host::SharedHost {
    fn rail_entries(&self) -> Vec<RailEntry>;
    fn guild_media(&self, guild: Id) -> MediaState;
    fn folder_media(&self, guilds: &[Id]) -> MediaState;
    fn dm_media(&self, dm: Id) -> MediaState;
    fn guild_tooltip(&self, guild: Id) -> GuildTooltipState;
    fn rail_dms(&self) -> Vec<Id>;
    fn guild_features(&self, guild: Id) -> Vec<String> {
        self.backend().guild_features(guild)
    }
    fn home_pending(&self) -> u32 {
        self.nav().pending_requests() + self.nav().message_requests.len() as u32
    }
    fn home_label(&self) -> SharedString;
    fn home_click(&mut self, cx: &mut Context<Self>);
    fn favorites_enabled(&self) -> bool;
    fn favorites_badge(&self) -> (bool, u32);
    fn favorites_tooltip(&self) -> crate::rail::GuildTooltipState;
    fn open_favorites(&mut self, cx: &mut Context<Self>);
    fn press_rail_row(&mut self, key: Id, cx: &mut Context<Self>);
    fn toggle_folder(&mut self, id: u64, cx: &mut Context<Self>);
    fn open_join_server(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn drop_on_rail(&mut self, src: RailNode, at: Option<RailDrop>, cx: &mut Context<Self>);
    fn guild_banner(&self, guild: Id) -> Option<String> {
        self.nav().banners.get(&guild).cloned()
    }
    fn sidebar_scrolled(&self) -> f32;
    fn guild_menu_open(&self) -> bool {
        self.nav().guild_menu
    }
    fn toggle_guild_menu(&mut self, _: &mut Context<Self>) {
        let nav = self.nav_mut();
        nav.guild_menu = !nav.guild_menu;
    }
    fn open_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn home_view(&self) -> phoenix_home_ui::state::HomeView {
        self.nav().home
    }
    fn message_request_count(&self) -> u32 {
        self.nav().message_requests.len() as u32
    }
    fn pending_friend_requests(&self) -> u32 {
        self.nav().pending_requests()
    }
    fn premium_tier2(&self) -> bool {
        self.backend().premium_tier2()
    }
    fn quest_row(&self) -> crate::dm_list::QuestRow;
    fn mark_quest_hero_seen();
    fn open_home_view(&mut self, view: phoenix_home_ui::state::HomeView, cx: &mut Context<Self>);
    fn stub(&mut self, what: &str, cx: &mut Context<Self>) {
        self.nav_mut().open_overlay(phoenix_home_ui::state::Overlay::Stub(SharedString::from(what.to_owned())));
        cx.notify();
    }
    fn dm_more_open() -> bool;
    fn open_dm_more(pos: Point<Pixels>, window: &mut Window);
    fn nav_thread(&self, id: Id) -> Option<&phoenix_model::Channel> {
        self.nav().find_thread(id)
    }
    fn thread_unread(&self, id: Id) -> (bool, u32);
    fn toggle_category(&mut self, id: Id, cx: &mut Context<Self>);
    fn select_thread(&mut self, id: Id, cx: &mut Context<Self>);
    fn open_thread_browser(&mut self, channel: Id, cx: &mut Context<Self>);
    fn open_create_channel(&mut self, guild: Id, parent: Option<Id>, kind: phoenix_model::ChannelKind, cx: &mut Context<Self>);
    fn channel_row_parts(&self, entity: &gpui::Entity<Self>, id: Id) -> Option<crate::channel_row::ChannelRowParts>;
    fn set_row_avatar_hover(id: Id, hovered: bool, cx: &mut gpui::App) -> bool;
    fn preload_channel(&mut self, id: Id, cx: &mut Context<Self>);
    fn open_invite_to(&mut self, guild: Id, channel: Option<Id>, cx: &mut Context<Self>);
    fn open_channel_settings(&mut self, id: Id, cx: &mut Context<Self>);
    fn open_rail_menu(target: RailMenu, pos: Point<Pixels>, window: &mut Window);
}
