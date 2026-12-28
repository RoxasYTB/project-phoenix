use gpui::{Div, FontWeight, Hsla, IntoElement, ParentElement, Styled, div, img, prelude::*};

use phoenix_theme::{c, generated::idx, tok, z};
pub use phoenix_backend::types::profile_widgets::{WidgetItem, AppWidget};
pub use phoenix_backend::types::profile_widgets::{app_ids, identity_data, asset_url, resolve, build};

pub struct WidgetColors {
    pub strong: Hsla,
    pub muted: Hsla,
    pub card: Hsla,
    pub more: bool,
}

pub fn render(w: &AppWidget, col: &WidgetColors) -> Div {
    let header = div()
        .h(z(24.))
        .flex()
        .items_center()
        .gap(z(4.))
        .children(w.icon.clone().map(|u| img(u).size(z(16.)).rounded(z(2.))))
        .child(div().flex_1().min_w_0().truncate().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(col.strong).child(w.name.clone()))
        .children(col.more.then(|| crate::board::more_button(col.strong)));
    let content = div()
        .flex()
        .flex_col()
        .justify_center()
        .gap(z(2.))
        .py(z(32.))
        .w(z(188.))
        .child(div().mb(z(4.)).text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::MEDIUM).text_color(col.strong).child(w.title.clone()))
        .when(!w.subtitle.is_empty(), |d| d.child(div().text_size(z(14.)).line_height(z(18.)).text_color(col.muted).child(w.subtitle.clone())));
    let contained = w.contained.then(|| w.hero.clone()).flatten().map(|u| {
        div()
            .absolute()
            .top(z(48.))
            .right(z(16.))
            .size(z(152.))
            .rounded(z(12.))
            .overflow_hidden()
            .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
            .child(img(u).size_full().object_fit(gpui::ObjectFit::Contain))
    });
    let hero = (!w.contained).then(|| w.hero.clone()).flatten().map(|u| {
        div()
            .absolute()
            .top_0()
            .right_0()
            .w(z(204.))
            .h(z(148.))
            .rounded_tr(z(16.))
            .overflow_hidden()
            .child(img(crate::fade_image::source(u)).w(z(204.)).h(z(151.)).object_fit(gpui::ObjectFit::Cover))
    });
    let content = if w.contained { content.min_h(z(180.)) } else { content };
    let top = div().relative().pt(z(12.)).px(z(16.)).children(hero).children(contained).child(header).child(content);
    let item = |i: &WidgetItem| {
        div()
            .w(z(182.))
            .flex()
            .gap(z(12.))
            .child(match &i.image {
                Some(u) => img(u.clone()).size(z(48.)).rounded(z(8.)).bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).object_fit(gpui::ObjectFit::Contain).into_any_element(),
                None => div().size(z(48.)).rounded(z(8.)).bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).into_any_element(),
            })
            .child(
                div()
                    .min_w_0()
                    .my_auto()
                    .flex()
                    .flex_col()
                    .gap(z(4.))
                    .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(col.strong).child(i.name.clone()))
                    .child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(col.muted).child(i.value.clone())),
            )
    };
    let grid = div()
        .pt(z(24.))
        .px(z(16.))
        .pb(z(16.))
        .flex()
        .flex_wrap()
        .gap(z(16.))
        .children(w.items.iter().map(item));
    div()
        .relative()
        .rounded(z(16.))
        .border_1()
        .border_color(c(tok(idx::BORDER_MUTED)))
        .bg(col.card)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(top)
        .when(!w.items.is_empty(), |d| d.child(div().h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE)))).child(grid))
        .when_some(w.progress.clone(), |d, p| d.child(div().h(z(2.)).bg(c(tok(idx::BORDER_SUBTLE)))).child(progress_row(&p, col)))
}

fn progress_row((pct, it): &(f32, WidgetItem), col: &WidgetColors) -> Div {
    div()
        .pt(z(24.))
        .px(z(16.))
        .pb(z(16.))
        .flex()
        .items_center()
        .gap(z(12.))
        .child(match &it.image {
            Some(u) => img(u.clone()).size(z(50.)).flex_none().rounded(z(8.)).bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).object_fit(gpui::ObjectFit::Contain).into_any_element(),
            None => div().size(z(50.)).flex_none().rounded(z(8.)).bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).into_any_element(),
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(
                    div().h(z(6.)).w_full().rounded(z(12.)).bg(gpui::hsla(240. / 360., 0.04, 0.608, 0.32)).child(
                        div().h_full().w(gpui::relative(pct / 100.)).rounded(z(12.)).bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_DEFAULT))),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .gap(z(2.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(col.strong).child(it.name.clone()))
                                .child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_SUBTLE))).child(it.value.clone())),
                        )
                        .child(div().flex_none().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(col.strong).child(format!("{}%", pct.round()))),
                ),
        )
}

pub fn render_compact(w: &AppWidget, col: &WidgetColors) -> Div {
    let header = div()
        .h(z(16.))
        .flex()
        .items_center()
        .gap(z(4.))
        .children(w.icon.clone().map(|u| img(u).size(z(16.)).rounded(z(2.))))
        .child(div().truncate().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(col.strong).child(w.name.clone()));
    let content = div()
        .py(z(2.))
        .flex()
        .flex_col()
        .gap(z(2.))
        .child(div().truncate().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(col.strong).child(if w.mini_stat.is_empty() { w.title.clone() } else { w.mini_stat.clone() }))
        .child(
            div()
                .id("widget-view-all-stats")
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::NORMAL)
                .text_color(col.strong)
                .cursor_pointer()
                .hover(|s| s.underline())
                .child("View All Stats"),
        );
    let hero = w.mini_hero.clone().or_else(|| w.hero.clone()).map(|u| {
        let s = 79.;
        div()
            .relative()
            .size(z(s))
            .flex_none()
            .child(img(crate::fade_image::source(u)).size(z(s)).object_fit(gpui::ObjectFit::Cover))
    });
    div()
        .flex()
        .flex_none()
        .gap(z(4.))
        .rounded(z(8.))
        .overflow_hidden()
        .when(phoenix_theme::profile_theme::is_light(), |d| d.border_1().border_color(c(tok(idx::BORDER_MUTED))))
        .bg(col.card)
        .child(div().flex_1().min_w_0().p(z(8.)).flex().flex_col().gap(z(8.)).child(header).child(content))
        .children(hero)
}

