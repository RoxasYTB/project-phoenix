use phoenix_chat_ui::uploads::ChatStateHost;
use gpui::{AnyElement, Context, Entity};

pub use phoenix_chat_ui::attach::{AttachHost, EMBED_STREAM_GROUP, file_class, file_icon_url, human_size, loadable, video_group};
use phoenix_chat_ui::state::Sending;

use crate::app::PhoenixApp;
use crate::model::Message;

impl AttachHost for PhoenixApp {
    fn upload_in_flight(&self, nonce: u64) -> Option<&Sending> {
        self.chat.sending.iter().find(|s| s.nonce == Some(nonce))
    }

    fn cancel_sending(&mut self, key: u64, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.cancel_upload(key, window, cx);
    }
}

pub fn upload_progress_card(app: &PhoenixApp, entity: &Entity<PhoenixApp>, msg: &Message) -> Option<AnyElement> {
    phoenix_chat_ui::attach::upload_progress_card(app, entity, msg)
}
