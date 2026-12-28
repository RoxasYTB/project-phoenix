use gpui::{AnyElement, App, FontWeight, IntoElement, SharedString, StyledText, Window, div, prelude::*};
use phoenix_model::EmbedMedia;
use phoenix_theme::{Palette, c, generated::idx, z};
use phoenix_ui_kit::bidi;

use crate::{row::edited_font, tk, video_player};

pub fn format_time_tooltip(ts: i64) -> SharedString {
    use chrono::{Local, TimeZone};
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|d| phoenix_i18n::full_datetime(d).into())
        .unwrap_or_default()
}

pub fn time_tooltip(ts: i64) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
    move |window, cx| phoenix_ui_kit::tooltip::tip(format_time_tooltip(ts))(window, cx)
}

pub fn edited_marker(ts: i64) -> impl IntoElement {
    div()
        .id(("edited", ts as u64))
        .tooltip(time_tooltip(ts))
        .text_size(z(10.))
        .line_height(z(10.))
        .font_weight(FontWeight::NORMAL)
        .text_color(tk(idx::TEXT_MUTED))
        .child(bidi::label(phoenix_i18n::t!("chat.edited")))
}

pub fn edited_overlay(layout: gpui::TextLayout, at: usize) -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        move |_, _, window, cx| {
            let (Some(here), Some(next)) = (layout.position_for_index(at), layout.position_for_index(at + 1)) else {
                return;
            };
            let origin = if next.y > here.y { gpui::point(layout.bounds().origin.x, next.y) } else { here };
            let lh = layout.line_height();
            let text_size = window.text_style().font_size.to_pixels(window.rem_size());
            let size = z(10.);
            let font = edited_font();
            let label = bidi::label(phoenix_i18n::t!("chat.edited"));
            let run = gpui::TextRun { len: label.len(), font: font.clone(), color: c(Palette::TEXT_MUTED), background_color: None, underline: None, strikethrough: None };
            let ts = window.text_system().clone();
            let id = ts.resolve_font(&font);
            let baseline = |s: gpui::Pixels| {
                let (a, d) = (ts.ascent(id, s).abs(), ts.descent(id, s).abs());
                (lh - a - d) / 2. + a
            };
            let dy = baseline(text_size) - baseline(size);
            let line = ts.shape_line(label, size, &[run], None);
            let _ = line.paint(gpui::point(origin.x, origin.y + dy), lh, gpui::TextAlign::Left, None, window, cx);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_0()
}

pub fn discovery_notice_text() -> AnyElement {
    let lead = phoenix_i18n::t!("chat.discovery_notice");
    let more = phoenix_i18n::t!("chat.discovery_more");
    if phoenix_i18n::is_rtl() && bidi::has_rtl(&lead) {
        let core = lead.trim();
        let word = core.trim_end_matches(|ch: char| ch.is_ascii_punctuation() || matches!(ch, '،' | '؛' | '؟' | '…'));
        let punct = &core[word.len()..];
        return div()
            .flex()
            .flex_wrap()
            .flex_row_reverse()
            .justify_start()
            .gap(z(4.))
            .children(word.split_whitespace().map(|w| bidi::label(w.to_owned())))
            .when(!punct.is_empty(), |d| d.child(div().ml(z(-4.)).child(punct.to_owned())))
            .child(div().border_b_1().border_color(tk(idx::TEXT_DEFAULT)).line_height(z(16.)).child(bidi::label(more)))
            .into_any_element();
    }
    let start = lead.len();
    let text = format!("{lead}{more}");
    let underline = gpui::HighlightStyle {
        underline: Some(gpui::UnderlineStyle { thickness: gpui::px(1.), ..Default::default() }),
        ..Default::default()
    };
    let end = text.len();
    StyledText::new(text).with_highlights([(start..end, underline)]).into_any_element()
}

pub fn header_label(id: &str, selected: bool) -> SharedString {
    match id {
        "threads" => phoenix_i18n::t!("threads.title"),
        "bell" => phoenix_i18n::t!("menu.notify_settings"),
        "pin" => phoenix_i18n::t!("pins.title"),
        "members" | "gdm-members" if selected => phoenix_i18n::t!("header.members_hide"),
        "members" | "gdm-members" => phoenix_i18n::t!("header.members_show"),
        "dm-call" => phoenix_i18n::t!("header.voice_call"),
        "dm-video" => phoenix_i18n::t!("header.video_call"),
        "dm-add" => phoenix_i18n::t!("header.add_to_dm"),
        "gdm-add" => phoenix_i18n::t!("header.add_to_gdm"),
        "dm-profile" if selected => phoenix_i18n::t!("header.profile_hide"),
        "dm-profile" => phoenix_i18n::t!("header.profile_show"),
        _ => phoenix_i18n::t!("header.more"),
    }
}

pub fn embed_player(v: &EmbedMedia, poster: SharedString, size: (f32, f32), cx: &App) -> AnyElement {
    div()
        .mt(z(8.))
        .w(z(size.0))
        .max_w_full()
        .aspect_ratio(size.0 / size.1.max(1.))
        .child(video_player::attachment(
            video_player::Spec {
                key: v.url.clone(),
                src: v.url.clone(),
                poster,
                layout: video_player::Layout::Single,
                portrait: v.height > v.width,
                width: size.0,
                radius: 4.,
                viewer: None,
            },
            cx,
        ))
        .into_any_element()
}

type ReplyPreview = (gpui::SharedString, Vec<phoenix_text::richtext::PreviewSpan>);

thread_local! {
    static REPLY_PREVIEWS: std::cell::RefCell<std::collections::HashMap<(phoenix_model::Id, u64), ReplyPreview>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

const REPLY_PREVIEWS_CAP: usize = 4_096;

pub fn reply_preview_cached(id: phoenix_model::Id, text: &str, build: impl FnOnce() -> (String, Vec<phoenix_text::richtext::PreviewSpan>)) -> ReplyPreview {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    let key = (id, h.finish());
    if let Some(hit) = REPLY_PREVIEWS.with_borrow(|c| c.get(&key).cloned()) {
        return hit;
    }
    let (t, m) = build();
    let out: ReplyPreview = (gpui::SharedString::from(t), m);
    REPLY_PREVIEWS.with_borrow_mut(|c| {
        if c.len() >= REPLY_PREVIEWS_CAP {
            c.clear();
        }
        c.insert(key, out.clone());
    });
    out
}

pub fn clear_reply_previews() {
    REPLY_PREVIEWS.with_borrow_mut(|c| c.clear());
}
