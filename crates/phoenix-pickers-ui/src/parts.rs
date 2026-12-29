use gpui::{AnyElement, FontWeight, ParentElement, SharedString, Styled, div, img, prelude::*, px};
use phoenix_backend::types::pickers::StickerData;
use phoenix_media::sticker_url;
use phoenix_theme::{c, generated::idx};
use phoenix_ui_kit::{icon::{Icon, icon}, tag::Tag as _};

pub fn tk(i: usize) -> gpui::Hsla {
    c(phoenix_theme::tok(i))
}
pub fn section_header(lead: Option<AnyElement>, title: SharedString) -> gpui::Div {
    let fg = tk(idx::TEXT_DEFAULT);
    div()
        .w_full()
        .h(px(32.))
        .flex_none()
        .pl(px(8.))
        .pr(px(4.))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .flex()
        .items_center()
        .text_color(fg)
        .node_opt("heading", phoenix_ui_kit::tag::seq("picker-category-header"))
        .children(lead)
        .child(
            div()
                .mx(px(4.))
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(14.))
                .line_height(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(icon(Icon::Chevron, 16., fg))
}

pub fn empty_state(text: SharedString) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(14.))
        .text_color(tk(idx::TEXT_MUTED))
        .child(text)
        .into_any_element()
}

pub const CATEGORY_GLYPH: [&str; 8] = [
    "picker/cat-people",
    "picker/cat-nature",
    "picker/cat-food",
    "picker/cat-activity",
    "picker/cat-travel",
    "picker/cat-objects",
    "picker/cat-symbols",
    "picker/cat-flags",
];

pub fn svg_asset(path: &str) -> Option<&'static str> {
    macro_rules! sv {
        ($b:literal) => {
            concat!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#, $b, "</svg>")
        };
    }
    Some(match path {
        "icons/picker/clock.svg" => sv!(r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>"#),
        "icons/picker/cat-people.svg" => sv!(r#"<circle cx="12" cy="12" r="9"/><path d="M8 14a4.5 4.5 0 0 0 8 0M9 9.5h.01M15 9.5h.01"/>"#),
        "icons/picker/cat-nature.svg" => sv!(r#"<path d="M5 19c0-9 6-14 15-14 0 9-5 15-14 14zM4 21c3-6 7-9 11-11"/>"#),
        "icons/picker/cat-food.svg" => sv!(r#"<path d="M7 3v18M4 3v5a3 3 0 0 0 6 0V3M17 21V3c-3 2-4 6-3 11h3"/>"#),
        "icons/picker/cat-activity.svg" => sv!(r#"<path d="M7 7h10a5 5 0 0 1 4 8c-1 4-4 3-6 0H9c-2 3-5 4-6 0a5 5 0 0 1 4-8zM8 9v4M6 11h4M16 11h.01"/>"#),
        "icons/picker/cat-travel.svg" => sv!(r#"<circle cx="6" cy="16" r="4"/><circle cx="18" cy="16" r="4"/><path d="M6 16l4-7h6l2 7M10 9l3 7H6M14 5h3l-1 4"/>"#),
        "icons/picker/cat-objects.svg" => sv!(r#"<path d="M9 18h6M10 21h4M8 14a6 6 0 1 1 8 0c-1 1-1 2-1 2H9s0-1-1-2z"/>"#),
        "icons/picker/cat-symbols.svg" => sv!(r#"<path d="M12 20s-8-5-8-11a4 4 0 0 1 8-2 4 4 0 0 1 8 2c0 6-8 11-8 11z"/>"#),
        "icons/picker/cat-flags.svg" => sv!(r#"<path d="M5 21V4c5-2 9 3 14 1v9c-5 2-9-3-14-1"/>"#),
        "icons/picker/trophy.svg" => sv!(r#"<path d="M7 4h10v5a5 5 0 0 1-10 0zM7 6H4a3 3 0 0 0 3 4M17 6h3a3 3 0 0 1-3 4M12 14v4M8 21h8"/>"#),
        "icons/picker/trending.svg" => sv!(r#"<path d="m3 17 6-6 4 4 8-8M15 7h6v6"/>"#),
        "icons/picker/fire.svg" => sv!(r#"<path d="M12 22a7 7 0 0 0 7-7c0-4-3-6-4-10-2 2-3 4-3 6-1-1-2-2-2-4-3 3-5 5-5 8a7 7 0 0 0 7 7z"/>"#),
        "icons/picker/star.svg" => sv!(r#"<path d="M12 3l2.8 5.8 6.2.9-4.5 4.3 1.1 6.2L12 17.3 6.4 20.2l1.1-6.2L3 9.7l6.2-.9z"/>"#),
        "icons/picker/nitro.svg" => sv!(r#"<circle cx="14" cy="12" r="7"/><circle cx="14" cy="12" r="3"/><path d="M3 10h4M4 14h3"/>"#),
        _ => return None,
    })
}

pub fn matches(s: &StickerData, q: &str) -> bool {
    q.is_empty()
        || s.name.to_lowercase().contains(q)
        || s.tags.to_lowercase().split([',', ' ']).any(|t| !t.is_empty() && t.starts_with(q))
}

pub fn sticker_graphic(s: &StickerData, size: f32) -> AnyElement {
    match sticker_url(s.id.0, s.format) {
        Some(u) => img(u).size(px(size)).flex_none().object_fit(gpui::ObjectFit::Contain).into_any_element(),
        None => {
            let name = s.name.clone();
            phoenix_media::lottie::image(phoenix_media::lottie::url(s.id.0), (size * 2.) as u32, true)
                .size(px(size))
                .flex_none()
                .with_fallback(move || lottie_name(name.clone(), size))
                .into_any_element()
        }
    }
}

fn lottie_name(name: SharedString, size: f32) -> AnyElement {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .text_size(px(12.))
        .text_color(tk(idx::TEXT_MUTED))
        .child(name)
        .into_any_element()
}

pub fn search_box(input: &gpui::Entity<gpui_component::input::InputState>, label: SharedString) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .h(px(40.))
        .pl(px(4.))
        .pr(px(12.))
        .gap(px(4.))
        .rounded(px(8.))
        .bg(tk(idx::INPUT_BACKGROUND_DEFAULT))
        .border_1()
        .border_color(tk(idx::INPUT_BORDER_ACTIVE))
        .flex()
        .items_center()
        .text_size(px(16.))
        .text_color(tk(idx::TEXT_DEFAULT))
        .node("searchbox", || "picker-search".into())
        .child(div().size(px(30.)).flex_none().flex().items_center().justify_center().child(icon(Icon::Search, 16., tk(idx::TEXT_DEFAULT))))
        .child(div().flex_1().min_w_0().child(gpui_component::input::Input::new(input).aria_label(label).appearance(false).bordered(false).px(px(0.)).text_size(px(16.)).line_height(px(20.))))
}
