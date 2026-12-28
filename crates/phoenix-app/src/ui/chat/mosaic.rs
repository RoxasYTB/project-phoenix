use gpui::{AnyElement, App, SharedString};
use phoenix_api::rest::frecency::NewFavoriteGif;

pub use phoenix_chat_ui::mosaic::{MosaicHost, is_visual};

use crate::{app::PhoenixApp, model::Attachment};

impl MosaicHost for PhoenixApp {
    fn alt_description(a: &Attachment, hidden_spoiler: bool) -> Option<SharedString> {
        super::alt_text::description(a, hidden_spoiler)
    }
    fn alt_badge(key: SharedString, text: SharedString) -> AnyElement {
        super::alt_text::badge(key, text)
    }
    fn alt_video_badge(key: SharedString, text: SharedString, controls_group: SharedString) -> AnyElement {
        super::alt_text::video_badge(key, text, controls_group)
    }
    fn favorite_in_media(id: SharedString, gif: NewFavoriteGif, group: SharedString, cx: &App) -> AnyElement {
        gpui::IntoElement::into_any_element(super::gif_favorite::in_media(id, gif, group, cx))
    }
    fn media_bar(a: &Attachment, group: SharedString, width: f32, visual: bool, single: bool) -> Option<AnyElement> {
        super::media_actions::bar(a, group, width, visual, single)
    }
}

pub fn render(items: &[&Attachment], cx: &App) -> AnyElement {
    phoenix_chat_ui::mosaic::render::<PhoenixApp>(items, cx)
}

pub fn grid(items: &[&Attachment], max_w: f32, cx: &App) -> gpui::Div {
    phoenix_chat_ui::mosaic::grid::<PhoenixApp>(items, max_w, cx)
}
