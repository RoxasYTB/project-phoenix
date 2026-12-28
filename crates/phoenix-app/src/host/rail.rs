use super::*;

impl phoenix_nav_ui::rail_host::RailHost for PhoenixApp {
    fn rail_entries(&self) -> Vec<phoenix_nav_ui::rail_host::RailEntry> {
        ui::server_bar::rail_entries(self)
    }

    fn guild_media(&self, guild: Id) -> ui::server_bar::MediaState {
        self.guilds.iter().find(|g| g.id == guild).map(|g| ui::server_bar::guild_media(self, g)).unwrap_or_default()
    }

    fn folder_media(&self, guilds: &[Id]) -> ui::server_bar::MediaState {
        let gs: Vec<&Guild> = guilds.iter().filter_map(|id| self.guilds.iter().find(|g| g.id == *id)).collect();
        ui::server_bar::folder_media(self, &gs)
    }

    fn dm_media(&self, dm: Id) -> ui::server_bar::MediaState {
        ui::server_bar::dm_media(self, dm)
    }

    fn guild_tooltip(&self, guild: Id) -> ui::server_bar::GuildTooltipState {
        self.guilds.iter().find(|g| g.id == guild).map(|g| ui::server_bar::collect_guild_tooltip(self, g)).unwrap_or_default()
    }

    fn rail_dms(&self) -> Vec<Id> {
        ui::server_bar::unread_dm_ids(self)
    }

    fn home_label(&self) -> SharedString {
        ui::server_bar::home_label(self)
    }

    fn home_click(&mut self, cx: &mut Context<Self>) {
        ui::server_bar::on_home_click(self, cx)
    }

    fn favorites_enabled(&self) -> bool {
        ui::favorites::enabled(self)
    }

    fn favorites_badge(&self) -> (bool, u32) {
        ui::favorites::badge(self)
    }

    fn favorites_tooltip(&self) -> ui::server_bar::GuildTooltipState {
        ui::favorites::tooltip(self)
    }

    fn open_favorites(&mut self, cx: &mut Context<Self>) {
        ui::favorites::open(self, cx)
    }

    fn press_rail_row(&mut self, key: Id, cx: &mut Context<Self>) {
        crate::history_ui::press_target(self, key, cx)
    }

    fn toggle_folder(&mut self, id: u64, cx: &mut Context<Self>) {
        PhoenixApp::toggle_folder(self, id, cx)
    }

    fn open_join_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::open_join_server(self, window, cx)
    }

    fn drop_on_rail(&mut self, src: ui::rail_dnd::RailNode, at: Option<ui::rail_dnd::RailDrop>, cx: &mut Context<Self>) {
        PhoenixApp::drop_on_rail(self, src, at, cx)
    }

    fn sidebar_scrolled(&self) -> f32 {
        let top = self.lists.sidebar_list.logical_scroll_top();
        if top.item_ix > 0 { f32::MAX } else { f32::from(top.offset_in_item) }
    }

    fn open_switcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::open_switcher(self, window, cx)
    }

    fn quest_row(&self) -> phoenix_nav_ui::dm_list::QuestRow {
        let e = ui::quests_page::sidebar_entry(self.nav.quest_onboarding_dismissed);
        phoenix_nav_ui::dm_list::QuestRow {
            onboarding: e.onboarding,
            hero_badge: e.hero_badge,
            hero: e.hero.map(|h| phoenix_nav_ui::dm_list::QuestHero { image: h.image, tooltip: h.tooltip }),
        }
    }

    fn mark_quest_hero_seen() {
        ui::quests_page::mark_hero_seen()
    }

    fn open_home_view(&mut self, view: phoenix_home_ui::state::HomeView, cx: &mut Context<Self>) {
        PhoenixApp::open_home_view(self, view, cx)
    }

    fn dm_more_open() -> bool {
        ui::extra_menus::opened() == Some(ui::extra_menus::Target::DmMore)
    }

    fn open_dm_more(pos: gpui::Point<gpui::Pixels>, window: &mut Window) {
        ui::extra_menus::open(ui::extra_menus::Target::DmMore, pos, window)
    }

    fn thread_unread(&self, id: Id) -> (bool, u32) {
        ui::sidebar::thread_unread(self, id)
    }

    fn toggle_category(&mut self, id: Id, cx: &mut Context<Self>) {
        PhoenixApp::toggle_category_saved(self, id, cx)
    }

    fn open_thread_browser(&mut self, channel: Id, cx: &mut Context<Self>) {
        let forum = self.channels.get(&channel).is_some_and(|c| c.kind == crate::model::ChannelKind::Forum);
        self.select_channel(channel, cx);
        if !forum && !self.parity.threads_open {
            self.toggle_threads_popout(cx);
        }
    }

    fn select_thread(&mut self, id: Id, cx: &mut Context<Self>) {
        PhoenixApp::select_thread(self, id, cx)
    }

    fn open_create_channel(&mut self, guild: Id, parent: Option<Id>, kind: crate::model::ChannelKind, cx: &mut Context<Self>) {
        PhoenixApp::open_create_channel(self, guild, parent, kind, cx)
    }

    fn channel_row_parts(&self, entity: &gpui::Entity<Self>, id: Id) -> Option<phoenix_nav_ui::channel_row::ChannelRowParts> {
        ui::sidebar::channel_row_parts(self, entity, id)
    }

    fn set_row_avatar_hover(id: Id, hovered: bool, cx: &mut gpui::App) -> bool {
        ui::avatar_deco::set_hover(ui::avatar_deco::hover_key(4, id.0), hovered, cx)
    }

    fn preload_channel(&mut self, id: Id, cx: &mut Context<Self>) {
        crate::history_ui::preload(self, id, cx)
    }

    fn open_invite_to(&mut self, guild: Id, channel: Option<Id>, cx: &mut Context<Self>) {
        PhoenixApp::open_invite_to(self, guild, channel, cx)
    }

    fn open_channel_settings(&mut self, id: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_channel_settings(self, id, cx)
    }

    fn open_rail_menu(target: phoenix_nav_ui::rail_host::RailMenu, pos: gpui::Point<gpui::Pixels>, window: &mut Window) {
        use phoenix_nav_ui::rail_host::RailMenu;
        let t = match target {
            RailMenu::Guild(g) => ui::nav_menus::Target::Guild(g),
            RailMenu::Folder(f) => ui::nav_menus::Target::Folder(f),
            RailMenu::Favorites => ui::nav_menus::Target::Favorites,
            RailMenu::Channel(c) => ui::nav_menus::Target::Channel(c),
            RailMenu::Thread(c) => ui::nav_menus::Target::Thread(c),
        };
        ui::nav_menus::open(t, pos, window)
    }
}
