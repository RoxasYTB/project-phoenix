use crate::ui::chat::state::ChatActionsHost;
use gpui::{AnyElement, Context, Div, Entity, IntoElement, Pixels, Point, SharedString, Stateful, Window};

use super::state::EmojiTarget;
use crate::{
    app::PhoenixApp,
    assets::Icon,
    model::{Id, ImageRef, Message, ThreadRef},
};


pub use phoenix_chat_ui::message_ext::{
    MessageExtHost, burst_pill, edit_box, edit_frame, normal_pill, on_right_click, open_author, open_author_menu, open_user, open_user_menu, reactions, thread_chip, toolbar,
};
pub use phoenix_chat_ui::rich_emoji::{RichEmojiHost, link_icon, new_divider, runs_fg_at};
pub use phoenix_chat_ui::row::thread_spine;
pub use phoenix_chat_ui::toolbar::{CROSSPOSTED, ToolbarButton, ToolbarCaps, toolbar_layout};

impl RichEmojiHost for PhoenixApp {
    fn hovered_pill(msg: crate::model::Id, bi: usize) -> Option<usize> {
        super::mention::hovered_pill(msg, bi)
    }

    fn hover_pill(msg: crate::model::Id, bi: usize, start: usize, part: u64, hovered: bool, window: &mut Window) {
        super::mention::hover_pill(msg, bi, start, part, hovered, window)
    }

    fn pill_runs(runs: &[gpui::TextRun], r: &std::ops::Range<usize>, role: bool) -> Vec<gpui::TextRun> {
        super::mention::pill_runs(runs, r, role)
    }
}

impl MessageExtHost for PhoenixApp {
    fn is_local(msg: &Message) -> bool {
        super::pending::is_local(msg)
    }

    fn can_edit(&self, msg: &Message) -> bool {
        ChatActionsHost::can_edit(self, msg)
    }

    fn bookmarked(&self, msg: Id) -> bool {
        self.parity.inbox.saved.iter().any(|m| m.id == msg)
    }

    fn engagement_section() -> usize {
        crate::ui::modals::server_settings::section_index("menu.gs.engagement")
    }

    fn reaction_a11y(token: &str, count: u32, me: bool, burst: bool) -> SharedString {
        if burst { crate::ui::a11y::super_reaction(token, count, me) } else { crate::ui::a11y::reaction(token, count, me) }
    }

    fn edit_box_probe() -> AnyElement {
        crate::ui::autocomplete::edit_box_probe().into_any_element()
    }

    fn textarea_menu(area: &Entity<gpui_component::input::TextareaState>, window: &mut Window) {
        crate::ui::extra_menus::open_textarea(area, window);
    }

    fn composer_button(id: &'static str, icon: Icon, glyph: f32, hover_bg: bool) -> Stateful<Div> {
        crate::ui::states::composer_button_ext(id, icon, glyph, hover_bg)
    }

    fn thread_author_avatar(&self, thread: Id) -> Option<ImageRef> {
        crate::thread_recent::get(thread).and_then(|r| self.users.get(&r.author).map(|u| u.avatar.clone()))
    }

    fn reaction_access(&self, channel: Id) -> phoenix_chat_ui::message_ext::ReactionAccess {
        let Some(ch) = self.channels.get(&channel).or_else(|| self.nav.find_thread(channel)) else {
            return Default::default();
        };
        let extra = self.nav.extras.get(&channel);
        let private = ch.guild.is_none();
        let system_dm = private && ch.voice_users.len() == 1 && ch.voice_users.first().and_then(|u| self.users.get(u)).is_some_and(crate::model::User::is_system);
        let now = chrono::Utc::now().timestamp();
        let timed_out = ch
            .guild
            .and_then(|g| self.backend.member_timeout_until(g, self.me.id))
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok())
            .is_some_and(|t| t.timestamp() > now);
        let parent = self.nav.thread_parent(channel).or(ch.parent);
        phoenix_chat_ui::message_ext::ReactionAccess {
            private,
            system_dm,
            lurking: ch.guild.is_some_and(crate::ui::join_flow::is_lurking),
            timed_out,
            can_add: !extra.is_some_and(|x| x.react_blocked),
            active: !extra.is_some_and(|x| x.thread_archived && x.thread_locked && !x.can_manage_threads),
            media_thread: parent.and_then(|p| self.nav.extras.get(&p)).is_some_and(|x| x.media),
        }
    }

    fn retry_send(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        PhoenixApp::retry_send(self, channel, msg, cx);
    }

    fn discard_local(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        PhoenixApp::discard_local(self, channel, msg, cx);
    }

    fn react_with(&mut self, channel: Id, msg: Id, emoji: SharedString, emoji_id: Option<Id>, cx: &mut Context<Self>) {
        ChatActionsHost::react_with(self, channel, msg, emoji, emoji_id, cx);
    }

    fn mark_unread_from(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        PhoenixApp::mark_unread_from(self, channel, msg, cx);
    }

    fn set_bookmark(&mut self, channel: Id, msg: Id, on: bool, cx: &mut Context<Self>) {
        if on { self.save_message(channel, msg, cx) } else { self.unsave(channel, msg, cx) }
    }

    fn request_pin(&mut self, channel: Id, msg: Id, skip_confirm: bool, cx: &mut Context<Self>) {
        ChatActionsHost::request_pin(self, channel, msg, skip_confirm, cx);
    }

    fn open_create_thread_from(&mut self, channel: Id, msg: Id, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::open_create_thread_from(self, channel, msg, window, cx);
    }

    fn start_reply(&mut self, msg: Id, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::start_reply(self, msg, window, cx);
    }

    fn open_emoji_picker(&mut self, target: EmojiTarget, cx: &mut Context<Self>) {
        PhoenixApp::open_emoji_picker(self, target, cx);
    }

    fn open_thread_link(&mut self, thread: ThreadRef, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::open_thread_link(self, thread, window, cx);
    }

    fn publish(&mut self, channel: Id, msg: Id, cx: &mut Context<Self>) {
        self.blocked_write(crate::actions::guard::GuardedWrite::crosspost(channel.0, msg.0), cx);
    }

    fn request_delete(&mut self, channel: Id, msg: Id, skip_confirm: bool, cx: &mut Context<Self>) {
        PhoenixApp::request_delete(self, channel, msg, skip_confirm, cx);
    }

    fn open_message_menu(&mut self, channel: Id, msg: Id, pos: Point<Pixels>, cx: &mut Context<Self>) {
        PhoenixApp::open_message_menu(self, channel, msg, pos, cx);
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        ChatActionsHost::cancel_edit(self, window, cx);
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        ChatActionsHost::save_edit(self, window, cx);
    }

    fn open_profile(&mut self, user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::open_profile(self, user, guild, pos, window, cx);
    }

    fn open_profile_beside(&mut self, user: Id, guild: Option<Id>, pos: Point<Pixels>, beside: gpui::Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::open_profile_at(self, user, guild, pos, Some(beside), window, cx);
    }

    fn open_user_menu(user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window) {
        crate::ui::user_menu::open(user, guild, pos, window);
    }
}

pub fn rich_with_emoji_scaled(entity: &Entity<PhoenixApp>, msg: crate::model::Id, bi: usize, t: &crate::richtext::RichText, k: f32) -> AnyElement {
    phoenix_chat_ui::rich_emoji::rich_with_emoji_scaled(entity, msg, bi, t, k)
}
