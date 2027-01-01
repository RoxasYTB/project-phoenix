use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, svg};

use phoenix_backend::backend::AgeMethod;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button};

use crate::{
    appeal::{card, close_button, footer, linked, overlay},
    gate::{NoticeKind, inline_notice},
    host::{LoginAction, LoginHost},
    state::{AGE_LEARN_LINK, AgeModal, AgeStep, TEEN_CONTENT_LINK},
};

type Cx<'a, H> = Context<'a, H>;

fn text(t: impl Into<SharedString>, size: f32, line: f32, color: usize) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).text_color(c(tok(color))).child(t.into())
}

fn action<H: LoginHost>(id: &'static str, label: SharedString, kind: BtnKind, on: LoginAction, cx: &mut Cx<H>) -> AnyElement {
    button(id, label, kind)
        .on_click(cx.listener(move |a, _, w, cx| a.login_action(on, w, cx)))
        .debug_selector(move || id.into())
        .into_any_element()
}

fn error_notice(message: SharedString, reload: Option<AnyElement>) -> gpui::Div {
    div().child(inline_notice(NoticeKind::Critical, message, reload))
}

fn method_row<H: LoginHost>(index: usize, method: &AgeMethod, busy: Option<usize>, cx: &mut Cx<H>) -> AnyElement {
    let title = SharedString::from(method.title.clone());
    let mut label = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(z(2.))
        .child(text(title.clone(), 16., 20., idx::TEXT_STRONG).font_weight(FontWeight::MEDIUM));
    if !method.description.is_empty() {
        label = label.child(text(method.description.clone(), 14., 18., idx::TEXT_MUTED));
    }
    if !method.provided_by.is_empty() {
        label = label.child(text(method.provided_by.clone(), 12., 16., idx::TEXT_MUTED));
    }
    let tail = if busy == Some(index) {
        phoenix_ui_kit::spinner::spinner().into_any_element()
    } else {
        svg().path(phoenix_theme::icons::path("chevron-right")).size(z(20.)).flex_none().text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))).into_any_element()
    };
    phoenix_ui_kit::a11y::named(div().id(("age-method", index)), gpui::Role::Button, || title)
        .w_full()
        .p(z(12.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
        .flex()
        .items_center()
        .gap(z(12.))
        .when(busy.is_none(), |d| d.cursor_pointer().hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL)))))
        .when(busy.is_some() && busy != Some(index), |d| d.opacity(0.5))
        .on_click(cx.listener(move |a, _, w, cx| a.login_action(LoginAction::AgeChoose(index), w, cx)))
        .child(label)
        .child(tail)
        .debug_selector(move || format!("age-method-{index}"))
        .into_any_element()
}

fn methods<H: LoginHost>(modal: &AgeModal, cx: &mut Cx<H>) -> Vec<AnyElement> {
    let mut body = div().id("age-methods").overflow_y_scroll().px(z(24.)).pb(z(24.)).flex().flex_col().gap(z(8.));
    let subtitle = linked("age-learn-more", &phoenix_i18n::t!("login.age.subtitle"), &[AGE_LEARN_LINK], 14., 18., idx::TEXT_DEFAULT);
    let reload = |cx: &mut Cx<H>| Some(action("age-reload", phoenix_i18n::t!("login.age.reload"), BtnKind::Secondary, LoginAction::AgeOpen, cx));
    match modal.step {
        AgeStep::Loading => body = body.child(div().py(z(24.)).flex().justify_center().child(phoenix_ui_kit::spinner::spinner())),
        AgeStep::LoadFailed => body = body.child(error_notice(phoenix_i18n::t!("login.age.load_failed"), reload(cx))),
        _ => {
            if let Some(error) = modal.error.clone() {
                body = body.child(error_notice(error, None));
            }
            if modal.list.methods.is_empty() {
                body = body.child(error_notice(phoenix_i18n::t!("login.age.no_methods"), reload(cx)));
            } else if !modal.list.outage.is_empty() {
                body = body.child(inline_notice(NoticeKind::Warning, modal.list.outage.clone().into(), None));
            }
            for (index, method) in modal.list.methods.iter().enumerate() {
                body = body.child(method_row(index, method, modal.busy, cx));
            }
            if !modal.list.methods.is_empty() && !modal.list.footer.is_empty() {
                body = body.child(div().mt(z(8.)).text_center().child(text(modal.list.footer.clone(), 14., 18., idx::TEXT_MUTED)));
            }
        }
    }
    let head = div()
        .pt(z(24.))
        .px(z(40.))
        .pb(z(16.))
        .flex()
        .flex_col()
        .items_center()
        .gap(z(8.))
        .text_center()
        .child(text(phoenix_i18n::t!("login.age.title"), 24., 30., idx::TEXT_STRONG).font_weight(FontWeight::SEMIBOLD))
        .child(subtitle);
    vec![head.into_any_element(), body.into_any_element()]
}

fn message<H: LoginHost>(modal: &AgeModal, asking: bool, cx: &mut Cx<H>) -> Vec<AnyElement> {
    let close = |label: SharedString, kind: BtnKind, cx: &mut Cx<H>| action("age-close-button", label, kind, LoginAction::AgeClose, cx);
    let got_it = || phoenix_i18n::t!("login.age.got_it");
    let mut extra = None;
    let (title, subtitle, buttons): (SharedString, AnyElement, Vec<AnyElement>) = match &modal.step {
        AgeStep::Waiting { manual } => {
            let button = if *manual {
                close(phoenix_i18n::t!("common.close"), BtnKind::Primary, cx)
            } else {
                action("age-done", phoenix_i18n::t!("login.age.done"), BtnKind::Primary, LoginAction::AgeDone, cx)
            };
            (phoenix_i18n::t!("login.age.other_window"), phoenix_i18n::t!("login.age.other_window_d").into_any_element(), vec![button])
        }
        AgeStep::Fallback => {
            extra = modal.error.clone();
            let ask = button("age-request-review", phoenix_i18n::t!("login.age.request_review"), BtnKind::Secondary)
                .when(asking, |b| b.opacity(0.5))
                .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::ManualReview, w, cx)))
                .into_any_element();
            (
                phoenix_i18n::t!("login.age.fallback_title"),
                phoenix_i18n::t!("login.age.fallback_d").into_any_element(),
                vec![close(got_it(), BtnKind::Primary, cx), ask],
            )
        }
        AgeStep::ReviewTeen { range, passed } => {
            let range = if range.is_empty() { "13-17" } else { range };
            let body = if *passed { phoenix_i18n::t!("login.age.teen_passed", range = range) } else { phoenix_i18n::t!("login.age.teen_failed") };
            (
                phoenix_i18n::t!("login.age.teen_title"),
                linked("age-teen-content", &body, &[TEEN_CONTENT_LINK], 16., 20., idx::TEXT_DEFAULT).into_any_element(),
                vec![close(got_it(), BtnKind::Primary, cx)],
            )
        }
        _ => (
            phoenix_i18n::t!("login.age.pending_title"),
            phoenix_i18n::t!("login.age.pending_d").into_any_element(),
            vec![close(got_it(), BtnKind::Primary, cx)],
        ),
    };
    let mut out = vec![
        div().pt(z(24.)).px(z(40.)).text_center().child(text(title, 24., 30., idx::TEXT_STRONG).font_weight(FontWeight::SEMIBOLD)).into_any_element(),
        div().px(z(24.)).py(z(16.)).text_center().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(subtitle).into_any_element(),
    ];
    if let Some(error) = extra {
        out.push(div().px(z(24.)).pb(z(8.)).child(error_notice(error, None)).into_any_element());
    }
    out.push(footer(buttons).into_any_element());
    out
}

pub fn layer<H: LoginHost>(app: &H, cx: &mut Cx<H>) -> Option<AnyElement> {
    let view = &app.login_ui().suspended;
    let modal = view.age_modal.clone()?;
    let asking = view.age.asking;
    let children = match modal.step {
        AgeStep::Loading | AgeStep::Methods | AgeStep::LoadFailed => methods(&modal, cx),
        _ => message(&modal, asking, cx),
    };
    let el = card(500.).children(children).child(close_button("age-close", LoginAction::AgeClose, cx)).debug_selector(|| "age-modal".into());
    Some(overlay("age-layer", el.into_any_element(), LoginAction::AgeClose, cx))
}
