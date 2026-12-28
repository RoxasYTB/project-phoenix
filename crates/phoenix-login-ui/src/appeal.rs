use gpui::{
    AnyElement, Context, FontWeight, HighlightStyle, InteractiveText, IntoElement, ParentElement, SharedString, Styled, StyledText,
    div, prelude::*, svg,
};
use gpui_component::input::Textarea;

use phoenix_backend::backend::{FlaggedMessage, Violation};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button, radio_option};

use crate::{
    host::{LoginAction, LoginHost},
    text::{bracket_links, capitalize},
    state::{self, AGE_VERIFICATION_LINK, Appeal, AppealStep, DSA_LINK, GUIDELINES_LINK, HELP_LINK, HubState, SIGNALS, SOMETHING_ELSE, TOS_LINK, signal_label},
};

type Cx<'a, H> = Context<'a, H>;

fn text(t: impl Into<SharedString>, size: f32, line: f32, weight: FontWeight, color: usize) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).font_weight(weight).text_color(c(tok(color))).child(t.into())
}

fn link_style() -> HighlightStyle {
    HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() }
}

pub(crate) fn linked(id: &'static str, raw: &str, urls: &'static [&'static str], size: f32, line: f32, color: usize) -> gpui::Div {
    let (plain, ranges) = bracket_links(raw);
    let styled = StyledText::new(plain).with_highlights(ranges.iter().map(|r| (r.clone(), link_style())));
    div().text_size(z(size)).line_height(z(line)).text_color(c(tok(color))).child(InteractiveText::new(id, styled).on_click(
        ranges,
        move |i, _, cx| {
            if let Some(url) = urls.get(i) {
                cx.open_url(url);
            }
        },
    ))
}

pub(crate) fn close_button<H: LoginHost>(id: &'static str, on: LoginAction, cx: &mut Cx<H>) -> AnyElement {
    div()
        .id(id)
        .absolute()
        .top(z(8.))
        .right(z(8.))
        .size(z(40.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER))))
        .on_click(cx.listener(move |a, _, w, cx| a.login_action(on, w, cx)))
        .child(svg().path(phoenix_theme::icons::path("close")).size(z(20.)).text_color(c(tok(idx::CONTROL_ICON_ONLY_ICON_DEFAULT))))
        .into_any_element()
}

pub(crate) fn card(width: f32) -> gpui::Div {
    div()
        .relative()
        .w(z(width))
        .max_h(z(720.))
        .rounded(z(12.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .flex()
        .flex_col()
}

pub(crate) fn section_label(t: impl Into<SharedString>, plain: bool) -> gpui::Div {
    text(t, 14., 18., FontWeight::MEDIUM, if plain { idx::TEXT_SUBTLE } else { idx::TEXT_MUTED })
}

fn bullet(t: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex()
        .gap(z(8.))
        .child(text("\u{2022}", 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT))
        .child(div().flex_1().min_w_0().child(text(t, 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT)))
}

pub(crate) fn row_link(id: &'static str, label: SharedString, url: SharedString) -> AnyElement {
    div()
        .id(id)
        .w_full()
        .p(z(12.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(z(8.))
        .on_click(move |_, _, cx| cx.open_url(&url))
        .child(div().flex_1().min_w_0().child(text(label, 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT)))
        .child(svg().path(phoenix_theme::icons::path("chevron-right")).size(z(20.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
        .into_any_element()
}

fn expiration(v: &Violation) -> Option<String> {
    let date = v.expires?.with_timezone(&chrono::Local).date_naive();
    Some(phoenix_i18n::t!("login.appeal.until", date = phoenix_i18n::medium_date(date)).to_string())
}

fn policy_url(v: &Violation) -> SharedString {
    match v.explainer_link.as_deref() {
        Some(u) if !u.is_empty() => u.to_owned().into(),
        _ => GUIDELINES_LINK.into(),
    }
}

pub const SENT_ART: &str = "https://discord.com/assets/60e9812b94a3894e.png";

#[derive(Clone, Copy)]
struct Flags {
    dsa: bool,
    age: bool,
    underage: bool,
    global: bool,
}

fn flags<H: LoginHost>(app: &H, v: &Violation) -> Flags {
    let ui = app.login_ui();
    Flags { dsa: state::dsa_eligible(ui), age: state::age_verify(ui, v), underage: state::underage_decided(ui, v), global: state::age_verify_global(ui, v) }
}

fn username<H: LoginHost>(app: &H) -> String {
    match &app.login_ui().suspended.hub {
        HubState::Ready(h) => h.username.clone(),
        _ => String::new(),
    }
}

fn flagged_preview(f: &FlaggedMessage, name: &str) -> gpui::Div {
    let initial = name.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    let avatar = div()
        .size(z(40.))
        .flex_none()
        .rounded_full()
        .bg(c(tok(idx::BACKGROUND_BRAND)))
        .flex()
        .items_center()
        .justify_center()
        .child(text(initial, 16., 20., FontWeight::SEMIBOLD, idx::WHITE));
    let mut body = div().flex_1().min_w_0().flex().flex_col().gap(z(2.)).child(text(name.to_owned(), 16., 22., FontWeight::MEDIUM, idx::TEXT_STRONG));
    if !f.content.is_empty() {
        body = body.child(text(f.content.clone(), 16., 22., FontWeight::NORMAL, idx::TEXT_DEFAULT));
    }
    for (i, a) in f.attachments.iter().enumerate() {
        body = body.child(
            div()
                .id(("appeal-flagged-file", i))
                .mt(z(4.))
                .p(z(12.))
                .rounded(z(8.))
                .border_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .flex()
                .items_center()
                .gap(z(8.))
                .child(svg().path(phoenix_theme::icons::path("image")).size(z(20.)).flex_none().text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
                .child(div().flex_1().min_w_0().truncate().child(text(a.clone(), 14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT))),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(section_label(phoenix_i18n::t!("login.appeal.recent_activity"), false))
        .child(
            div()
                .p(z(12.))
                .rounded(z(8.))
                .border_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .flex()
                .gap(z(16.))
                .child(avatar)
                .child(body),
        )
}

fn too_late() -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(z(4.))
        .child(text(phoenix_i18n::t!("login.appeal.too_late"), 16., 20., FontWeight::MEDIUM, idx::TEXT_DEFAULT))
        .child(text(phoenix_i18n::t!("login.appeal.too_late_d"), 14., 18., FontWeight::NORMAL, idx::TEXT_MUTED))
        .into_any_element()
}

fn underage_sections() -> Vec<AnyElement> {
    vec![
        div().flex().flex_col().gap(z(8.)).child(section_label(phoenix_i18n::t!("login.appeal.means"), true)).child(bullet(phoenix_i18n::t!("login.appeal.underage_deleted"))).into_any_element(),
        div().flex().flex_col().gap(z(8.)).child(section_label(phoenix_i18n::t!("login.appeal.can_do"), true)).child(bullet(phoenix_i18n::t!("login.appeal.underage_review"))).into_any_element(),
        linked("appeal-future-links", &phoenix_i18n::t!("login.appeal.future_accounts"), &[TOS_LINK, GUIDELINES_LINK], 14., 18., idx::TEXT_MUTED).into_any_element(),
    ]
}

fn appeal_line<H: LoginHost>(v: &Violation, age: bool, cx: &mut Cx<H>) -> AnyElement {
    if v.appealed {
        return text(phoenix_i18n::t!("login.appeal.requested"), 16., 20., FontWeight::NORMAL, idx::TEXT_MUTED).into_any_element();
    }
    if !age && v.appeal_window_expired(chrono::Utc::now()) {
        return too_late();
    }
    let (plain, ranges) = bracket_links(&phoenix_i18n::t!("login.appeal.let_us_know"));
    let styled = StyledText::new(plain).with_highlights(ranges.iter().map(|r| (r.clone(), link_style())));
    let this = cx.entity().downgrade();
    div()
        .text_size(z(16.))
        .line_height(z(20.))
        .text_color(c(tok(idx::TEXT_MUTED)))
        .child(InteractiveText::new("appeal-let-us-know", styled).on_click(ranges, move |_, window, cx| {
            let _ = this.update(cx, |a, cx| a.login_action(LoginAction::LetUsKnow, window, cx));
        }))
        .into_any_element()
}

fn age_appeal<H: LoginHost>(cx: &mut Cx<H>) -> gpui::Div {
    let row = phoenix_ui_kit::a11y::named(div().id("appeal-age-confirm"), gpui::Role::Button, || phoenix_i18n::t!("login.age.confirm_row"))
        .w_full()
        .p(z(16.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .flex()
        .items_center()
        .gap(z(12.))
        .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::AgeOpen, w, cx)))
        .child(div().flex_1().min_w_0().child(text(phoenix_i18n::t!("login.age.confirm_row"), 16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT)))
        .child(svg().path(phoenix_theme::icons::path("chevron-right")).size(z(24.)).flex_none().text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
        .debug_selector(|| "appeal-age-confirm".into());
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(section_label(phoenix_i18n::t!("login.age.mistake"), true))
        .child(row)
        .child(linked("appeal-age-standing", &phoenix_i18n::t!("login.appeal.good_standing"), &[TOS_LINK, GUIDELINES_LINK], 14., 18., idx::TEXT_MUTED))
}

fn detail_card<H: LoginHost>(v: &Violation, f: Flags, name: &str, cx: &mut Cx<H>) -> AnyElement {
    let (body, range) = crate::text::violation_text(v);
    let bold = HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() };
    let heading = div()
        .pr(z(40.))
        .text_size(z(24.))
        .line_height(z(30.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(StyledText::new(body).with_highlights([(range, bold)]));
    let mut means = div().flex().flex_col().gap(z(8.)).child(section_label(phoenix_i18n::t!("login.appeal.means"), false));
    if let Some(until) = expiration(v) {
        means = means.child(bullet(until));
    }
    let url = policy_url(v);
    let policy = div()
        .id("appeal-policy")
        .w_full()
        .mt(z(16.))
        .p(z(16.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .flex()
        .items_center()
        .gap(z(12.))
        .on_click(move |_, _, cx| cx.open_url(&url))
        .child(svg().path(phoenix_theme::icons::path("shield")).size(z(24.)).flex_none().text_color(c(tok(idx::BORDER_FOCUS))))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(text(phoenix_i18n::t!("login.appeal.learn_policy", policy = v.description.clone()), 16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT)),
        )
        .child(svg().path(phoenix_theme::icons::path("chevron-right")).size(z(24.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))));
    let can_do = div()
        .flex()
        .flex_col()
        .child(section_label(phoenix_i18n::t!("login.appeal.can_do"), false))
        .child(div().mt(z(8.)).child(linked(
            "appeal-standing-links",
            &phoenix_i18n::t!("login.appeal.good_standing"),
            &[TOS_LINK, GUIDELINES_LINK],
            14.,
            18.,
            idx::TEXT_DEFAULT,
        )))
        .child(policy)
        .child(div().mt(z(16.)).child(appeal_line(v, f.age, cx)));
    let mut body = div().id("appeal-detail-body").overflow_y_scroll().p(z(24.)).flex().flex_col().gap(z(24.));
    if let Some(flagged) = &v.flagged {
        body = body.child(flagged_preview(flagged, name));
    }
    body = if f.underage {
        body.children(underage_sections())
    } else if f.global {
        body.child(means).child(age_appeal(cx))
    } else {
        body.child(means).child(can_do)
    };
    card(600.)
        .child(div().pt(z(24.)).px(z(24.)).child(heading))
        .child(body)
        .child(close_button("appeal-detail-close", LoginAction::CloseDetail, cx))
        .into_any_element()
}

fn header(title: SharedString, subtitle: SharedString) -> gpui::Div {
    div()
        .pt(z(24.))
        .px(z(24.))
        .pb(z(16.))
        .flex()
        .flex_col()
        .items_center()
        .gap(z(8.))
        .text_center()
        .child(text(title, 24., 30., FontWeight::SEMIBOLD, idx::TEXT_STRONG))
        .child(text(subtitle, 16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT))
}

pub(crate) fn footer(children: Vec<AnyElement>) -> gpui::Div {
    div().px(z(24.)).pb(z(24.)).pt(z(8.)).flex().flex_row_reverse().gap(z(8.)).children(children)
}

fn speed_bump<H: LoginHost>(v: &Violation, f: Flags, name: &str, cx: &mut Cx<H>) -> Vec<AnyElement> {
    let mut body = div().px(z(24.)).pb(z(16.)).flex().flex_col().gap(z(8.));
    if let Some(flagged) = &v.flagged {
        body = body.child(div().mb(z(8.)).child(flagged_preview(flagged, name)));
    }
    let link = if v.coppa {
        row_link("appeal-age-link", phoenix_i18n::t!("login.appeal.age_verify"), AGE_VERIFICATION_LINK.into())
    } else {
        row_link("appeal-policy-link", phoenix_i18n::t!("login.appeal.policy_link"), policy_url(v))
    };
    let mut body = body
        .child(text(phoenix_i18n::t!("login.appeal.policy"), 12., 16., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT))
        .child(
            div()
                .p(z(16.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .child(text(capitalize(&v.description), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT)),
        )
        .child(link);
    if !v.coppa && f.dsa {
        body = body.child(div().mt(z(8.)).child(linked("appeal-dsa", &phoenix_i18n::t!("login.appeal.dsa"), &[DSA_LINK], 12., 16., idx::TEXT_DEFAULT)));
    }
    let mut out = vec![header(phoenix_i18n::t!("login.appeal.title"), phoenix_i18n::t!("login.appeal.mistake")).into_any_element(), body.into_any_element()];
    if !v.coppa {
        let next = button("appeal-next", phoenix_i18n::t!("login.appeal.next"), BtnKind::Primary).on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::AppealNext, w, cx)));
        out.push(footer(vec![next.into_any_element()]).into_any_element());
    }
    out
}

fn note_box(appeal: &Appeal) -> Option<gpui::Div> {
    let note = appeal.note.as_ref()?;
    Some(
        div()
            .p(z(8.))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
            .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
            .text_size(z(16.))
            .child(Textarea::new(note).appearance(false).bordered(false)),
    )
}

fn collect_signal<H: LoginHost>(appeal: &Appeal, cx: &mut Cx<H>) -> Vec<AnyElement> {
    let mut list = div().px(z(24.)).pb(z(16.)).flex().flex_col().gap(z(8.));
    for s in SIGNALS {
        let selected = appeal.signal == Some(s);
        list = list.child(
            radio_option(("appeal-signal", s as usize), signal_label(s), selected)
                .p(z(12.))
                .bg(c(tok(if selected { idx::BACKGROUND_MOD_NORMAL } else { idx::BACKGROUND_MOD_SUBTLE })))
                .hover(|d| d.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                .on_click(cx.listener(move |a, _, w, cx| a.login_action(LoginAction::SelectSignal(s), w, cx))),
        );
    }
    if appeal.signal == Some(SOMETHING_ELSE)
        && let Some(note) = note_box(appeal)
    {
        list = list.child(note).child(text(phoenix_i18n::t!("login.appeal.note_hint"), 14., 18., FontWeight::NORMAL, idx::TEXT_MUTED));
    }
    list = list.child(div().mt(z(8.)).child(linked(
        "appeal-false-reports",
        &phoenix_i18n::t!("login.appeal.false_reports"),
        &[GUIDELINES_LINK],
        14.,
        18.,
        idx::TEXT_DEFAULT,
    )));
    let next = button("appeal-next", phoenix_i18n::t!("login.appeal.next"), BtnKind::Primary).on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::AppealNext, w, cx)));
    let back = button("appeal-back", phoenix_i18n::t!("login.appeal.back"), BtnKind::Secondary).on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::AppealBack, w, cx)));
    vec![
        header(phoenix_i18n::t!("login.appeal.title"), phoenix_i18n::t!("login.appeal.select_reason")).into_any_element(),
        list.into_any_element(),
        footer(vec![next.into_any_element(), back.into_any_element()]).into_any_element(),
    ]
}

fn confirm<H: LoginHost>(appeal: &Appeal, v: &Violation, cx: &mut Cx<H>) -> Vec<AnyElement> {
    let mut body = div().px(z(24.)).pb(z(16.)).flex().flex_col().gap(z(16.));
    let note = appeal.note_text(cx);
    let mut items = div().flex().flex_col().gap(z(8.));
    if let Some(s) = appeal.signal {
        items = items.child(bullet(signal_label(s)));
    }
    if !note.is_empty() {
        items = items.child(bullet(note.clone()));
    }
    body = body.child(items);
    if appeal.note.is_some() {
        let label = if note.is_empty() { phoenix_i18n::t!("login.appeal.add_details") } else { phoenix_i18n::t!("login.appeal.edit_details") };
        body = body.child(
            div()
                .id("appeal-note-toggle")
                .cursor_pointer()
                .hover(|s| s.underline())
                .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::ToggleNote, w, cx)))
                .child(text(label, 16., 20., FontWeight::MEDIUM, idx::TEXT_LINK)),
        );
        if appeal.editing_note
            && let Some(b) = note_box(appeal)
        {
            body = body.child(b);
        }
    }
    body = body
        .child(
            div()
                .p(z(16.))
                .rounded(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .child(text(capitalize(&v.description), 16., 20., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT)),
        )
        .child(text(phoenix_i18n::t!("login.appeal.sent_to_team"), 12., 16., FontWeight::MEDIUM, idx::TEXT_DEFAULT));
    let error = appeal.error.clone().map(|e| div().px(z(24.)).pb(z(8.)).child(text(e, 16., 20., FontWeight::NORMAL, idx::TEXT_FEEDBACK_CRITICAL)));
    let submitting = appeal.submitting;
    let submit = button("appeal-submit", phoenix_i18n::t!("login.appeal.submit"), BtnKind::Critical)
        .when(submitting, |b| b.opacity(0.5))
        .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::AppealNext, w, cx)));
    let back = button("appeal-back", phoenix_i18n::t!("login.appeal.back"), BtnKind::Secondary)
        .when(submitting, |b| b.opacity(0.5))
        .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::AppealBack, w, cx)));
    let mut out = vec![header(phoenix_i18n::t!("login.appeal.title"), phoenix_i18n::t!("login.appeal.summary")).into_any_element(), body.into_any_element()];
    out.extend(error.map(IntoElement::into_any_element));
    out.push(footer(vec![submit.into_any_element(), back.into_any_element()]).into_any_element());
    out
}

fn sent<H: LoginHost>(cx: &mut Cx<H>) -> Vec<AnyElement> {
    let body = div()
        .px(z(24.))
        .pb(z(16.))
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(div().mb(z(4.)).child(text(phoenix_i18n::t!("login.appeal.more"), 14., 18., FontWeight::SEMIBOLD, idx::TEXT_STRONG)))
        .child(row_link("appeal-guidelines", phoenix_i18n::t!("login.appeal.guidelines"), GUIDELINES_LINK.into()))
        .child(row_link("appeal-enforce", phoenix_i18n::t!("login.appeal.enforce"), HELP_LINK.into()));
    let done = button("appeal-done", phoenix_i18n::t!("login.appeal.done"), BtnKind::Primary).w_full().on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::AppealNext, w, cx)));
    let art = div().pt(z(24.)).flex().justify_center().child(gpui::img(SharedString::from(SENT_ART)).w(z(258.)).h(z(235.)).object_fit(gpui::ObjectFit::Contain));
    vec![
        art.into_any_element(),
        header(phoenix_i18n::t!("login.appeal.sent_title"), phoenix_i18n::t!("login.appeal.sent_body")).into_any_element(),
        body.into_any_element(),
        div().px(z(24.)).pb(z(24.)).child(done).into_any_element(),
    ]
}

fn appeal_card<H: LoginHost>(appeal: &Appeal, v: &Violation, f: Flags, name: &str, cx: &mut Cx<H>) -> AnyElement {
    let children = match appeal.step {
        AppealStep::SpeedBump => speed_bump(v, f, name, cx),
        AppealStep::Signal => collect_signal(appeal, cx),
        AppealStep::Confirm => confirm(appeal, v, cx),
        AppealStep::Sent => sent(cx),
    };
    let mut el = card(500.).children(children);
    if appeal.step != AppealStep::Sent {
        el = el.child(close_button("appeal-close", LoginAction::CloseAppeal, cx));
    }
    el.into_any_element()
}

pub(crate) fn overlay<H: LoginHost>(id: &'static str, card: AnyElement, on_close: LoginAction, cx: &mut Cx<H>) -> AnyElement {
    div()
        .id(id)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |a, _, w, cx| a.login_action(on_close, w, cx)))
        .child(div().absolute().top_0().left_0().size_full().bg(c(tok(idx::BACKGROUND_SCRIM))))
        .child(div().occlude().on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(card))
        .into_any_element()
}

pub fn layers<H: LoginHost>(app: &H, cx: &mut Cx<H>) -> Vec<AnyElement> {
    let view = &app.login_ui().suspended;
    let mut out = Vec::new();
    let Some(id) = view.detail else { return out };
    if view.signed_in && view.hub == HubState::Loading {
        let loading = card(600.).h(z(240.)).flex().items_center().justify_center().child(phoenix_ui_kit::spinner::spinner()).child(close_button("appeal-detail-close", LoginAction::CloseDetail, cx));
        out.push(overlay("appeal-detail-layer", loading.into_any_element(), LoginAction::CloseDetail, cx));
        return out;
    }
    let Some(v) = state::violation(app.login_ui(), id).cloned() else { return out };
    let f = flags(app, &v);
    let name = username(app);
    let detail = detail_card(&v, f, &name, cx);
    out.push(overlay("appeal-detail-layer", detail, LoginAction::CloseDetail, cx));
    if let Some(appeal) = view.appeal.clone() {
        let card = appeal_card(&appeal, &v, f, &name, cx);
        out.push(overlay("appeal-layer", card, LoginAction::CloseAppeal, cx));
    }
    out
}
