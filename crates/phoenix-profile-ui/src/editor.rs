use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement, SharedString, Stateful, Styled, div, img, prelude::*};
use phoenix_theme::{c, generated::idx, icons, tok, z};
use phoenix_ui_kit::tag::Tag as _;

pub const SWATCHES: [u32; 10] = [0x00A7FF, 0x00FBFF, 0x5865F2, 0xEB459E, 0xED4245, 0xFEE75C, 0x57F287, 0x1ABC9C, 0x9B59B6, 0x23272A];

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |v: u32, s: u32| ((v >> s) & 0xFF) as f32;
    [16, 8, 0].iter().fold(0, |acc, &s| acc | ((ch(a, s) * (1. - t) + ch(b, s) * t).round() as u32) << s)
}

pub fn white(a: f32) -> gpui::Hsla {
    gpui::hsla(0., 0., 1., a)
}

pub fn modal_bg((a, b): (u32, u32)) -> u32 {
    mix(mix(a, b, 0.5), 0, 0.8)
}

pub fn hex(v: u32) -> gpui::Hsla {
    c(v & 0xFFFFFF)
}

pub fn group_label(key: &str, nitro: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(z(4.))
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(phoenix_i18n::t!(key))
        .when(nitro, |d| d.child(gpui::svg().path(icons::path("nitro")).size(z(16.)).text_color(c(tok(idx::TEXT_STRONG)))))
}

pub fn tile(id: &str, w: f32, h: f32, locked: bool) -> Stateful<Div> {
    let grp = SharedString::from(format!("pe-tile-grp-{id}"));
    div()
        .id(SharedString::from(format!("pe-tile-{id}")))
        .group(grp.clone())
        .relative()
        .w(z(w))
        .h(z(h))
        .flex_none()
        .rounded(z(8.))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .group_hover(grp, |s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                .border_1()
                .border_color(c(tok(idx::BORDER_MUTED))),
        )
        .when(locked, |d| d.opacity(0.5))
        .tag(|| format!("pe-tile-{id}"))
}

pub fn plus_icon(size: f32) -> gpui::Svg {
    gpui::svg().path(icons::path("plus-circle")).size(z(size)).text_color(c(tok(idx::ICON_STRONG)))
}

pub fn overlay_button(id: &str, icon: &str) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("pe-ov-{id}")))
        .size(z(31.))
        .flex_none()
        .rounded(z(8.))
        .bg(c(tok(idx::CONTROL_OVERLAY_SECONDARY_BACKGROUND_DEFAULT)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(gpui::svg().path(icons::path(icon)).size(z(16.)).text_color(c(tok(idx::TEXT_OVERLAY_LIGHT))))
}

pub fn section(key: &str, color: gpui::Hsla, body: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(color).child(phoenix_i18n::t!(key)))
        .child(body)
}

pub fn bio_section(server: bool, color: gpui::Hsla, body: impl IntoElement) -> Div {
    let label = if server { phoenix_i18n::t!("pe.server_bio") } else { phoenix_i18n::t!("pe.bio") };
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .child(label)
                .when(server, |d| d.child(gpui::svg().path(icons::path("nitro")).size(z(12.)).flex_none().text_color(color))),
        )
        .child(body)
}

pub fn inline_field(child: AnyElement) -> Div {
    div().rounded(z(8.)).px(z(7.)).ml(z(-7.)).hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))).child(child)
}

pub fn bio_markup(t: SharedString) -> gpui::StyledText {
    let link = gpui::HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let mut hl = Vec::new();
    let mut i = 0;
    while let Some(off) = t[i..].find("http") {
        let st = i + off;
        let rest = &t[st..];
        if rest.starts_with("https://") || rest.starts_with("http://") {
            let len = rest.find(char::is_whitespace).unwrap_or(rest.len());
            hl.push((st..st + len, link));
            i = st + len;
        } else {
            i = st + 4;
        }
    }
    gpui::StyledText::new(t).with_highlights(hl)
}

pub fn tag_select((t, badge): (SharedString, Option<SharedString>), color: gpui::Hsla) -> Div {
    div()
        .flex_none()
        .h(z(24.))
        .pl(z(8.))
        .pr(z(6.))
        .flex()
        .items_center()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(2.))
                .text_size(z(12.))
                .line_height(z(16.))
                .not_italic()
                .text_color(color)
                .when_some(badge, |d, b| d.child(img(b).size(z(14.)).flex_none()))
                .child(t),
        )
        .child(gpui::svg().path(icons::path("chevron")).size(z(16.)).ml(z(2.)).text_color(color))
}

pub fn badges_row(p: Option<&phoenix_backend::types::presence::Profile>) -> Option<Div> {
    let b = p.map(|p| p.badges.as_slice()).unwrap_or_default();
    (!b.is_empty()).then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(z(2.))
            .my(z(1.))
            .px(z(3.))
            .py(z(1.))
            .rounded(z(8.))
            .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
            .border_1()
            .border_color(c(tok(idx::BORDER_MUTED)))
            .children(b.iter().enumerate().map(|(n, b)| crate::parts::badge_icon(b, n)))
    })
}

pub use phoenix_ui_kit::color::{lab_shift, lin, luminance, unlin};

pub fn gradient_button_color(primary: u32) -> u32 {
    let contrast = |c: u32| 1.05 / (luminance(c) + 0.05);
    let mut c = primary;
    for _ in 0..100 {
        let k = contrast(c);
        if k < 7. {
            c = lab_shift(c, -18.);
        } else if k > 10. {
            c = lab_shift(c, 18.);
        } else {
            break;
        }
    }
    c
}

pub const SLIDE_MS: u64 = 300;

pub fn panel_open(collapsed: bool, since: Option<std::time::Duration>) -> (f32, bool) {
    let target = if collapsed { 0. } else { 1. };
    let Some(d) = since else { return (target, false) };
    let t = d.as_secs_f32() * 1000. / SLIDE_MS as f32;
    if t >= 1. {
        return (target, false);
    }
    let eased = phoenix_ui_kit::hover::cubic_bezier(0., 0., 0.58, 1.)(t);
    (if collapsed { 1. - eased } else { eased }, true)
}

pub type Click = std::rc::Rc<dyn Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App)>;

pub fn unsaved_bar(error: Option<SharedString>, saving: bool, on_reset: Click, on_save: Click) -> Div {
    let critical = error.is_some();
    let message = error.unwrap_or_else(|| phoenix_i18n::t!("pe.unsaved"));
    phoenix_ui_kit::unsaved::mark_kind(message.clone(), phoenix_ui_kit::unsaved::Kind::Profile);
    let paint: phoenix_ui_kit::unsaved::Paint = std::rc::Rc::new(move |p| {
        let (on_reset, on_save) = (on_reset.clone(), on_save.clone());
        div()
            .min_w(z(500.))
            .p(z(8.))
            .pl(z(12.))
            .rounded(z(12.))
            .bg(p.bg)
            .border_1()
            .border_color(p.border)
            .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.24), offset: gpui::point(z(0.), z(12.)), blur_radius: z(24.), spread_radius: z(0.), inset: false }])
            .flex()
            .items_center()
            .justify_between()
            .gap(z(32.))
            .child(div().flex_1().min_w_0().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::NORMAL).truncate().text_color(p.text).child(message.clone()))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(z(8.))
                    .child(
                        phoenix_ui_kit::controls::button_sm("pe-reset", phoenix_i18n::t!("pe.reset"), phoenix_ui_kit::controls::BtnKind::Secondary)
                            .when(saving, |d| d.opacity(0.5).cursor_not_allowed())
                            .when(!saving, |d| d.on_click(move |ev, w, cx| on_reset(ev, w, cx))),
                    )
                    .child(
                        phoenix_ui_kit::controls::button_sm("pe-save", phoenix_i18n::t!("pe.save"), phoenix_ui_kit::controls::BtnKind::Primary)
                            .when(saving, |d| d.opacity(0.5).cursor_not_allowed())
                            .when(!saving, |d| d.on_click(move |ev, w, cx| on_save(ev, w, cx))),
                    ),
            )
            .into_any_element()
    });
    div().absolute().top(z(56.)).left(z(48.)).child(phoenix_ui_kit::unsaved::animate(paint, critical))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_panel_slides_for_300ms_with_css_ease_out() {
        use std::time::Duration;
        assert_eq!(panel_open(false, None), (1., false));
        assert_eq!(panel_open(true, None), (0., false));
        assert_eq!(panel_open(true, Some(Duration::from_millis(SLIDE_MS))), (0., false));
        let (open, anim) = panel_open(false, Some(Duration::from_millis(150)));
        assert!(anim && open > 0.5 && open < 0.9, "{open}");
        let (closing, _) = panel_open(true, Some(Duration::from_millis(150)));
        assert!((closing - (1. - open)).abs() < 1e-5);
        let (early, _) = panel_open(false, Some(Duration::from_millis(1)));
        assert!(early < 0.05);
    }

    #[test]
    fn button_color_matches_client() {
        let got = gradient_button_color(0x00A7FF);
        for sh in [16, 8, 0] {
            assert!((((got >> sh) & 0xff) as i32 - ((0x004D9A >> sh) & 0xff)).abs() <= 1, "{got:06x}");
        }
    }
}
