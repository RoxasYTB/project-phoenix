use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::tag::{Tag as _, id_for, note_text, slug};

pub fn text(size: f32, line: f32, weight: FontWeight, color: usize, t: impl Into<SharedString>) -> Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(c(tok(color))).child(t.into())
}

pub fn cat_header(title: SharedString, subtitle: Option<AnyElement>, trailing: Option<AnyElement>) -> Div {
    let nid = id_for(|| format!("settings-header-{}", slug(&title)));
    let tid = nid.as_ref().map(|n| format!("{n}-title"));
    div()
        .node_opt("header", nid)
        .pb(z(24.))
        .flex()
        .items_center()
        .gap(z(24.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(text(24., 32., FontWeight::MEDIUM, idx::TEXT_STRONG, title).node_opt("heading", tid))
                .children(subtitle),
        )
        .children(trailing.map(|t| div().flex_none().flex().gap(z(16.)).child(t)))
}

pub fn subtitle(t: SharedString) -> AnyElement {
    text(14., 18., FontWeight::NORMAL, idx::TEXT_SUBTLE, t).into_any_element()
}

pub fn links(t: SharedString, color: usize, size: f32, line: f32) -> AnyElement {
    let link = gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let mut plain = String::new();
    let mut hl = Vec::new();
    let mut start = None;
    for ch in t.chars() {
        match ch {
            '[' => start = Some(plain.len()),
            ']' => {
                if let Some(s) = start.take() {
                    hl.push((s..plain.len(), link));
                }
            }
            _ => plain.push(ch),
        }
    }
    div()
        .text_size(z(size))
        .line_height(z(line))
        .text_color(c(tok(color)))
        .child(gpui::StyledText::new(plain).with_highlights(hl))
        .into_any_element()
}

pub fn session_row(icon: &'static str, muted: bool, label: SharedString, sub: Option<SharedString>, desc: AnyElement, trailing: Option<AnyElement>) -> Div {
    let nid = id_for(|| format!("setting-row-{}", slug(&label)));
    let tid = nid.as_ref().map(|n| format!("{n}-title"));
    if let (Some(n), Some(t)) = (&nid, &tid) {
        note_text(n, &label);
        note_text(t, &label);
    }
    div()
        .node_opt("setting-row", nid)
        .flex()
        .items_center()
        .gap(z(16.))
        .child(
            div()
                .flex_none()
                .w(z(48.))
                .h(z(48.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::svg().path(phoenix_theme::icons::path(icon)).size(z(24.)).flex_none().text_color(c(tok(if muted { idx::ICON_MUTED } else { idx::TEXT_DEFAULT })))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(z(10.))
                        .child(text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_STRONG, label).min_w_0().node_opt("title", tid))
                        .children(sub.map(|s| {
                            div()
                                .min_w_0()
                                .flex()
                                .gap(z(10.))
                                .child(text(16., 20., FontWeight::MEDIUM, idx::TEXT_SUBTLE, "\u{2022}"))
                                .child(text(16., 20., FontWeight::MEDIUM, idx::TEXT_SUBTLE, s).min_w_0())
                        })),
                )
                .child(div().min_w_0().max_w_full().child(desc)),
        )
        .children(trailing.map(|t| div().flex_none().child(t)))
}

pub fn group(title: SharedString, rows: Vec<AnyElement>) -> Div {
    let nid = id_for(|| format!("settings-group-{}", slug(&title)));
    let tid = nid.as_ref().map(|n| format!("{n}-title"));
    div()
        .node_opt("group", nid)
        .py(z(18.))
        .flex()
        .flex_col()
        .gap(z(30.))
        .child(text(16., 20., FontWeight::SEMIBOLD, idx::TEXT_MUTED, title).node_opt("heading", tid))
        .child(div().flex().flex_col().gap(z(30.)).children(rows))
}

pub fn linked_desc(t: SharedString) -> AnyElement {
    let link = gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let (plain, hl) = bracket_runs(&t, link);
    div()
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_SUBTLE)))
        .child(gpui::StyledText::new(plain).with_highlights(hl))
        .into_any_element()
}

pub fn bold_desc(t: SharedString) -> AnyElement {
    let strong = gpui::HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
    let (plain, hl) = bracket_runs(&t, strong);
    div()
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_SUBTLE)))
        .child(gpui::StyledText::new(plain).with_highlights(hl))
        .into_any_element()
}

pub fn bracket_runs(t: &str, style: gpui::HighlightStyle) -> (String, Vec<(std::ops::Range<usize>, gpui::HighlightStyle)>) {
    let mut plain = String::new();
    let mut hl = Vec::new();
    let mut start = None;
    for ch in t.chars() {
        match ch {
            '[' => start = Some(plain.len()),
            ']' => {
                if let Some(s) = start.take() {
                    hl.push((s..plain.len(), style));
                }
            }
            _ => plain.push(ch),
        }
    }
    (plain, hl)
}
