use std::ops::Range;

use gpui::{AnyElement, App, Context, Entity, FontWeight, Hsla, Pixels, Point, SharedString, TextRun, Window};
use phoenix_api::rest::frecency::NewFavoriteGif;
use phoenix_host::AppHost;
use phoenix_media::StickerFormat;
use phoenix_model::{Attachment, Id};
use phoenix_text::markdown::Mention;
use phoenix_text::richtext::{ClickTarget, RBlock, RichText};

use crate::panels::MenuItemTarget;

pub trait ChatHost: AppHost + crate::mosaic::MosaicHost {
    fn mono_font() -> &'static str;
    fn inline_rich(&self, src: &str, base: Hsla, links: bool, weight: FontWeight) -> RichText;
    fn parse_embed_blocks(&self, src: &str) -> Vec<RBlock>;
    fn format_time_full(ts: i64) -> SharedString {
        phoenix_i18n::stamps::format_time_full(ts)
    }
    fn open_link(&mut self, shown: &str, url: &str, window: &mut Window, cx: &mut Context<Self>);
    fn links_covered() -> bool {
        false
    }
    fn link_tip(entity: &Entity<Self>, label: &str, url: &str, cx: &App) -> SharedString;

    fn anchor_at(ranges: &[Range<usize>], targets: &[ClickTarget], ix: usize) -> Option<(Range<usize>, SharedString)> {
        crate::mention::anchor_at(ranges, targets, ix)
    }
    fn set_anchor(msg: Id, bi: usize, scope: Range<usize>, r: Option<Range<usize>>, window: &mut Window) {
        crate::mention::set_anchor(msg, bi, scope, r, window)
    }
    fn anchor_runs(msg: Id, bi: usize, offset: usize, runs: &[TextRun]) -> Option<Vec<TextRun>> {
        crate::mention::anchor_runs(msg, bi, offset, runs)
    }
    fn hovered_runs(msg: Id, bi: usize, seed: u64, ranges: &[Range<usize>], targets: &[ClickTarget], runs: &[TextRun]) -> Option<Vec<TextRun>> {
        crate::mention::hovered_runs(msg, bi, seed, ranges, targets, runs)
    }
    fn on_hover(msg: Id, bi: usize, seed: u64, ranges: &[Range<usize>], targets: &[ClickTarget], ix: Option<usize>, window: &mut Window) {
        crate::mention::on_hover(msg, bi, seed, ranges, targets, ix, window)
    }
    fn leave(msg: Id, bi: usize, seed: Option<u64>, scope: Range<usize>, window: &mut Window) {
        crate::mention::leave(msg, bi, seed, scope, window)
    }
    fn mention_click(entity: &Entity<Self>, m: &Mention, window: &mut Window, cx: &mut App);
    fn open_classification(entity: &Entity<Self>, id: u64, cx: &mut App);
    fn rich_context_menu(entity: &Entity<Self>, msg: Id, bi: usize, pos: Point<Pixels>, window: &mut Window, cx: &mut App);
    fn rich_with_emoji(entity: &Entity<Self>, msg: Id, bi: usize, t: &RichText, k: f32) -> AnyElement;
    fn reveal_spoiler(&mut self, msg: Id, spoiler: usize, cx: &mut Context<Self>);
    fn leave_guard(id: gpui::ElementId, msg: Id, bi: usize, seed: Option<u64>, scope: Range<usize>, child: AnyElement) -> gpui::Stateful<gpui::Div> {
        crate::mention::leave_guard(id, msg, bi, seed, scope, child)
    }

    fn inline_attachments() -> bool {
        phoenix_base::prefs::inline_attachments()
    }
    fn sticker_wrap(entity: &Entity<Self>, key: SharedString, id: u64, name: SharedString, format: StickerFormat, el: AnyElement) -> AnyElement;
    fn set_menu_item(t: MenuItemTarget) {
        crate::menu_targets::set_menu_item(t)
    }
    fn set_menu_media(url: SharedString) {
        crate::menu_targets::set_menu_media(url)
    }
    fn text_previewable(name: &str) -> bool {
        phoenix_text::plaintext::previewable(name)
    }
    fn text_preview(a: &Attachment, cx: &App) -> Option<AnyElement>;
    fn mosaic(items: &[&Attachment], cx: &App) -> AnyElement;
    fn gif_favorite(id: SharedString, gif: NewFavoriteGif, group: SharedString, cx: &App) -> gpui::Stateful<gpui::Div>;
}

pub trait UnreadBarHost: AppHost + phoenix_host::SharedHost + phoenix_backend::state::Slices {
    fn hides_muted(&self, guild: Id) -> bool;
    fn guild_channel_ids(&self, guild: Id) -> &[Id];
}
