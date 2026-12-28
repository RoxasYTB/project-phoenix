use std::cell::RefCell;

use gpui::{AnyElement, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*};
use phoenix_theme::{c, generated::idx, tok, z};

use crate::discovery::*;
use phoenix_ui_kit::tag::Tag as _;

pub fn tk(i: usize) -> Hsla {
    c(tok(i))
}

pub fn text(size: f32, line: f32, weight: FontWeight, color: Hsla, s: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(color).child(s.into())
}

pub fn tab_label(t: Tab) -> SharedString {
    match t {
        Tab::Apps => phoenix_i18n::t!("discovery.apps"),
        Tab::Servers => phoenix_i18n::t!("discovery.servers"),
    }
}

pub fn tab_icon(t: Tab) -> &'static str {
    match t {
        Tab::Apps => "apps",
        Tab::Servers => "server/server",
    }
}

pub fn verified_check_badge() -> AnyElement {
    verified_badge(false)
}

pub fn verified_badge(partner: bool) -> AnyElement {
    div()
        .size(z(16.))
        .flex_none()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path("guild/flower-star"))
                .absolute()
                .inset_0()
                .size(z(16.))
                .text_color(tk(if partner { idx::BRAND_500 } else { idx::GREEN_360 })),
        )
        .child(gpui::svg().path(phoenix_theme::icons::path(if partner { "guild/partner" } else { "check-small" })).size(z(10.)).text_color(gpui::white()))
        .into_any_element()
}

pub fn static_card(card: &StaticCard, w: f32, h: f32) -> gpui::Div {
    let g = &card.guild;
    let light = phoenix_theme::is_light();
    let splash = match (&card.local_splash, &g.banner) {
        (Some(p), _) => img(p.clone()),
        (None, Some(u)) => img(u.clone()),
        _ => img(SharedString::new_static(if light { STATIC_SPLASH_LIGHT } else { STATIC_SPLASH_DARK })),
    };
    let acronym = phoenix_model::acronym(&g.name);
    let inner = match g.icon.clone() {
        Some(u) => phoenix_ui_kit::squircle::image(u, 40.).size_full().into_any_element(),
        None => div()
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(phoenix_ui_kit::squircle::shape().absolute().top_0().left_0().size_full().text_color(tk(idx::BRAND_500)))
            .child(text(acronym_size(&acronym), 18., FontWeight::NORMAL, gpui::white(), acronym))
            .into_any_element(),
    };
    let icon = div()
        .absolute()
        .left(z(12.))
        .bottom(z(-21.))
        .size(z(48.))
        .p(z(4.))
        .child(phoenix_ui_kit::squircle::shape().absolute().top_0().left_0().size_full().text_color(tk(if light { idx::BACKGROUND_SURFACE_HIGH } else { idx::BACKGROUND_MOD_NORMAL })))
        .child(div().relative().size_full().child(inner));
    let count = |dot: Hsla, label: SharedString, last: bool| div().flex().items_center().when(!last, |d| d.mr(z(16.))).child(div().size(z(8.)).mr(z(4.)).flex_none().rounded_full().bg(dot)).child(text(12., 16., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), label));
    let mut counts = div().flex().flex_none();
    if let Some(n) = card.online {
        counts = counts.child(count(tk(idx::GREEN_360), phoenix_i18n::t!("discovery.card_online", membersOnline = group_digits(n)), card.members.is_none()));
    }
    if let Some(n) = card.members {
        counts = counts.child(count(tk(idx::TEXT_MUTED), phoenix_i18n::t!("discovery.card_members", count = group_digits(n)), true));
    }
    div()
        .relative()
        .w(z(w.max(STATIC_CARD_W)))
        .h(z(h.max(STATIC_CARD_H)))
        .flex_none()
        .flex()
        .flex_col()
        .rounded(z(phoenix_theme::generated::global::RADIUS_SM))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .shadow(phoenix_ui_kit::shadow::popout_shadow())
        .child(div().relative().flex_none().h(z(112.)).mb(z(28.)).child(div().absolute().top_0().left_0().size_full().overflow_hidden().child(splash.size_full().object_fit(gpui::ObjectFit::Cover))).child(icon))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .px(z(12.))
                .pb(z(12.))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .when(g.verified || g.partnered, |d| d.child(div().ml(z(-2.)).mr(z(4.)).child(verified_badge(g.partnered && !g.verified))))
                        .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_DEFAULT), g.name.clone()).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap()),
                )
                .child(div().flex_1().min_h_0().child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), g.description.clone()).my(z(8.)).line_clamp(3)))
                .child(counts),
        )
}

pub fn static_search() -> gpui::Div {
    search_shell().child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_MUTED), phoenix_i18n::t!("discovery.search")))
}

pub fn search_shell() -> gpui::Div {
    div()
        .flex_none()
        .w(z(240.))
        .h(z(32.))
        .px(z(4.))
        .rounded(z(8.))
        .bg(gpui::hsla(0., 0., 0., 0.12))
        .border_1()
        .border_color(tk(idx::INPUT_BORDER_DEFAULT))
        .flex()
        .items_center()
        .gap(z(4.))
        .child(div().flex_none().size(z(22.)).flex().items_center().justify_center().child(gpui::svg().path(phoenix_theme::icons::path("search")).size(z(16.)).text_color(tk(idx::TEXT_DEFAULT))))
}

pub fn bar(left: gpui::AnyElement, right: Option<gpui::Div>, opaque: bool) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(z(HEADER_H))
        .px(z(16.))
        .flex()
        .items_center()
        .gap(z(20.))
        .when(opaque, |d| d.bg(tk(idx::BACKGROUND_BASE_LOWEST)))
        .border_b_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .child(div().flex_1().min_w_0().h_full().flex().items_center().gap(z(20.)).child(left))
        .children(right)
        .node("header", || "discovery-header".into())
        .into_any_element()
}

pub fn label_w(window: &Window, text: &str, size: f32, weight: FontWeight) -> f32 {
    let mut font = phoenix_text::richtext::ui_font();
    font.weight = weight;
    let run = gpui::TextRun { len: text.len(), font, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
    f32::from(window.text_system().layout_line(text, gpui::px(size), &[run], None).width)
}

thread_local! {
    static HERO_IMG: RefCell<Option<(Option<u32>, std::sync::Arc<gpui::RenderImage>)>> = const { RefCell::new(None) };
}

pub fn hero_image(light_under: Option<[f32; 3]>) -> std::sync::Arc<gpui::RenderImage> {
    let key = light_under.map(|u| ((u[0] as u32) << 16) | ((u[1] as u32) << 8) | (u[2] as u32));
    if let Some(i) = HERO_IMG.with(|h| h.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, i)| i.clone())) {
        return i;
    }
    let (w, h) = (640u32, 200u32);
    let mut out = image::RgbaImage::new(w, h);
    for (x, y, p) in out.enumerate_pixels_mut() {
        let (fx, fy) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        let [r, g, b] = match light_under {
            Some(u) => hero_pixel_light(fx, fy, u),
            None => hero_pixel(fx, fy),
        };
        *p = image::Rgba([b, g, r, 255]);
    }
    let arc = std::sync::Arc::new(gpui::RenderImage::new(vec![image::Frame::new(out)]));
    HERO_IMG.with(|h| *h.borrow_mut() = Some((key, arc.clone())));
    arc
}

pub fn hero(lines: &[SharedString], desc: SharedString) -> AnyElement {
    let mut title = div().max_w(z(740.)).flex().flex_col();
    for l in lines {
        title = title.child(text(44., 44., FontWeight::BOLD, tk(idx::TEXT_STRONG), l.to_uppercase()).font_family(phoenix_text::fonts::display_family(phoenix_text::fonts::NITRO)));
    }
    let light = phoenix_theme::is_light();
    let under = light.then(|| {
        let c = gpui::Rgba::from(tk(idx::BACKGROUND_BASE_LOWEST));
        [c.r * 255., c.g * 255., c.b * 255.]
    });
    div()
        .relative()
        .w_full()
        .h(z(HERO_H))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .inset_0()
                .when(!light, |d| d.bg(gpui::black()))
                .child(img(gpui::ImageSource::Render(hero_image(under))).size_full().object_fit(gpui::ObjectFit::Fill)),
        )
        .child(
            div()
                .absolute()
                .top(z(60.))
                .bottom_0()
                .left_0()
                .pl(z(32.))
                .flex()
                .flex_col()
                .justify_center()
                .child(title.node("heading", || "discovery-hero-title".into()))
                .child(text(16., 20., FontWeight::MEDIUM, tk(if light { idx::TEXT_STRONG } else { idx::TEXT_MUTED }), desc).mt(z(16.)).max_w(z(600.))),
        )
        .node("region", || "discovery-hero".into())
        .into_any_element()
}

pub const ERROR_ART: &str = "https://discord.com/assets/3aa7e375b23dc56f.svg";

pub fn load_error() -> AnyElement {
    div()
        .flex_1()
        .w_full()
        .py(z(48.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(img(ERROR_ART).w(z(300.)).h(z(200.)).mb(z(16.)).object_fit(gpui::ObjectFit::Contain))
        .child(text(24., 30., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("discovery.error_title")).mb(z(8.)).text_center())
        .child(text(16., 20., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!("discovery.error_body")).text_center())
        .node("region", || "discovery-error".into())
        .into_any_element()
}

pub fn no_app_results(category: Option<SharedString>, widen: phoenix_ui_kit::modal::Action) -> AnyElement {
    let title = category.clone().map_or_else(|| phoenix_i18n::t!("discovery.no_results"), |c| phoenix_i18n::t!("discovery.no_results_in", category = c));
    let mut line = div().flex().flex_wrap().justify_center().gap(z(4.)).text_size(z(16.)).line_height(z(20.)).text_color(tk(idx::TEXT_DEFAULT));
    line = match category {
        Some(_) => {
            let label = phoenix_i18n::t!("discovery.no_results_link");
            let spoken = label.clone();
            line.child(phoenix_i18n::t!("discovery.no_results_or")).child(
                phoenix_ui_kit::a11y::named(div().id("discovery-app-widen"), gpui::Role::Button, move || spoken.clone())
                    .text_color(tk(idx::TEXT_LINK))
                    .cursor_pointer()
                    .on_click(move |_, window, cx| widen(window, cx))
                    .child(label),
            )
        }
        None => line.child(phoenix_i18n::t!("discovery.no_results_try")),
    };
    div()
        .w_full()
        .h(z(400.))
        .p(z(16.))
        .rounded(z(8.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(text(24., 30., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), title).mb(z(8.)).text_center())
        .child(line)
        .node("region", || "discovery-no-results".into())
        .into_any_element()
}
