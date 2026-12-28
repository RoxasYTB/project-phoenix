use gpui::{AnyElement, Bounds, ClipboardItem, Context, IntoElement, Pixels, SharedString, Window};

pub use phoenix_chat_ui::announce::*;
use phoenix_chat_ui::uploads::ChatStateHost;
use phoenix_chat_ui::announce_view::AnnounceHost;
pub use phoenix_chat_ui::announce_view::{active, after_sent, channel, enter_inserts_newline, finish_submit, is_active, prepare_submit, render};

use crate::{
    actions::guard::GuardedWrite,
    app::PhoenixApp,
    model::Id,
    ui::chat::state::{EmojiTarget, PendingFile},
    ui::extra_menus::{Target, open, opened},
    ui::pickers,
};

impl AnnounceHost for PhoenixApp {
    fn uploads_mut(&mut self) -> &mut Vec<PendingFile> {
        &mut self.chat.uploads
    }

    fn push_upload(&mut self, name: String, bytes: Vec<u8>) -> bool {
        ChatStateHost::push_upload(self, name, bytes)
    }

    fn paste_clipboard(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        ChatStateHost::paste_clipboard(self, item, cx)
    }

    fn prompt_attach(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::prompt_attach(self, cx);
    }

    fn submit_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        PhoenixApp::submit_composer(self, window, cx);
    }

    fn can_thread(&self, channel: Id) -> bool {
        crate::commands::builtin::context(self, channel).thread
    }

    fn send_blocked(&self, channel: Id) -> bool {
        self.nav.extras.get(&channel).is_some_and(|x| x.send_blocked)
    }

    fn composer_placeholder(&self) -> SharedString {
        super::composer::placeholder(self)
    }

    fn typing_bar(&self, window: &Window) -> AnyElement {
        super::composer::typing(self, window).into_any_element()
    }

    fn upload_tray(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        super::composer::upload_tray_for(self, cx)
    }

    fn toggle_gif_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        pickers::toggle(self, pickers::Tab::Gif, pickers::EmojiTarget::Composer, window, cx);
    }

    fn open_composer_emoji(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::open_emoji_picker(self, EmojiTarget::Composer, cx);
    }

    fn create_thread_from(&mut self, channel: Id, message: Id, name: &str, cx: &mut Context<Self>) {
        self.blocked_write(GuardedWrite::thread_from_message(channel.0, message.0, name), cx);
    }

    fn crosspost(&mut self, channel: Id, message: Id, cx: &mut Context<Self>) {
        self.blocked_write(GuardedWrite::crosspost(channel.0, message.0), cx);
    }

    fn announce_flags(channel: Id) -> (bool, bool) {
        crate::ui::extra_menus::announce_flags(channel)
    }

    fn any_menu_open() -> bool {
        opened().is_some()
    }

    fn open_send_menu(channel: Id, can_thread: bool, trigger: Bounds<Pixels>, window: &mut Window) {
        let pos = phoenix_ui_kit::context_menu::hover_popout_anchor(trigger);
        open(Target::AnnouncementSend { channel, can_thread, trigger }, pos, window);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::{
        app::PhoenixApp,
        backend::{Backend, Credentials},
        mock::MockBackend,
        model::{ChannelKind, Id},
    };

    #[gpui::test]
    fn publishing_and_threading_follow_a_successful_send_only(cx: &mut gpui::TestAppContext) {
        super::force(true);
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        let ch = window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let g = Id(101);
                app.select_guild(Some(g), cx);
                let ch = app.guild_channels[&g].iter().copied().find(|c| app.channels[c].kind == ChannelKind::Announcement).unwrap();
                app.select_channel(ch, cx);
                ch
            })
            .unwrap();
        cx.run_until_parked();
        let send = |cx: &mut gpui::TestAppContext, text: &'static str| {
            window
                .update(cx, |app, window, cx| {
                    app.composer.update(cx, |s, cx| s.set_value(text, window, cx));
                    app.submit_composer(window, cx);
                })
                .unwrap();
            cx.run_until_parked();
        };
        let touched = |cx: &mut gpui::TestAppContext| {
            window
                .update(cx, |app, _, _| {
                    app.messages[&ch].msgs.iter().filter(|m| m.flags & 1 != 0 || m.thread.is_some()).map(|m| (m.content.to_string(), m.flags & 1 != 0, m.thread.as_ref().map(|t| t.name.to_string()))).collect::<Vec<_>>()
                })
                .unwrap()
        };
        send(cx, "!captcha refused");
        assert_eq!(touched(cx), Vec::new());
        send(cx, "Release day");
        assert_eq!(touched(cx), vec![("Release day".to_owned(), true, Some("Release day".to_owned()))]);
    }
}
