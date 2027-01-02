use phoenix_chat_ui::uploads::ChatStateHost;
use gpui::Context;

use crate::{
    app::PhoenixApp,
    backend::{AppEvent, Upload, UploadProgress},
    model::{Id, Message, User},
};

pub use phoenix_chat_ui::pending::{PendingHost, SYSTEM_BOT, ephemeral_footer, is_local, local_copy, make_nonce};

impl PendingHost for PhoenixApp {
    fn push_message(&mut self, m: Message, cx: &mut Context<Self>) {
        self.append_message(m, cx);
    }

    fn upload_progress_for(&mut self, key: u64, cx: &mut Context<Self>) -> Option<UploadProgress> {
        self.upload_progress(key, cx)
    }

    fn upload_finished(&mut self, key: u64) {
        self.chat.sending.retain(|s| s.key != key);
    }

    fn after_sent(&mut self, channel: Id, nonce: u64, message: Id, cx: &mut Context<Self>) {
        super::announce::after_sent(self, channel, nonce, message, cx);
    }

    fn record_sent(&mut self, m: &Message) {
        super::welcome::record_message(self, m);
    }

    fn ensure_user(&mut self, user: User) {
        self.users.entry(user.id).or_insert(user);
    }

    fn delete_local(&mut self, channel: Id, id: Id, cx: &mut Context<Self>) {
        self.handle_event(AppEvent::MessageDelete { channel, id }, cx);
    }
}

impl PhoenixApp {
    pub(crate) fn send_optimistic(&mut self, channel: Id, content: String, reply: Option<(Id, bool)>, files: Vec<Upload>, upload: Option<u64>, cx: &mut Context<Self>) -> u64 {
        phoenix_chat_ui::pending::send_optimistic(self, channel, content, reply, files, upload, cx)
    }

    pub(crate) fn take_echo(&mut self, m: &Message, cx: &mut Context<Self>) -> bool {
        phoenix_chat_ui::pending::take_echo(self, m, cx)
    }

    pub fn retry_send(&mut self, ch: Id, id: Id, cx: &mut Context<Self>) {
        phoenix_chat_ui::pending::retry_send(self, ch, id, cx);
    }

    pub fn discard_local(&mut self, ch: Id, id: Id, cx: &mut Context<Self>) {
        phoenix_chat_ui::pending::discard_local(self, ch, id, cx);
    }
}
