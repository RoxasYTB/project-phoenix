use std::time::Duration;

use gpui::{AppContext as _, Context, Window};
use gpui_component::input::TextareaState;
use phoenix_backend::backend::{AccountStatus, AgeCheck, Backend as _, ManualReviewReply, SUSPENDED_EXPIRED, Violation};

use crate::{
    host::{LoginAction, LoginHost},
    state::{APPEALS_LINK, AgeModal, AgeStatus, AgeStep, Appeal, AppealStep, CODE_LEN, HubState, ManualMethods, PhoneForm, SOMETHING_ELSE, SuspendedView},
};

pub fn dsa_eligible<H: LoginHost>(app: &H) -> bool {
    crate::state::dsa_eligible(app.login_ui())
}

pub fn age_verify<H: LoginHost>(app: &H, v: &Violation) -> bool {
    crate::state::age_verify(app.login_ui(), v)
}

pub fn underage_decided<H: LoginHost>(app: &H, v: &Violation) -> bool {
    crate::state::underage_decided(app.login_ui(), v)
}

pub fn digits(value: &str) -> String {
    value.chars().filter(char::is_ascii_digit).take(CODE_LEN).collect()
}

pub fn enter<H: LoginHost>(app: &mut H, status: AccountStatus, cx: &mut Context<H>) {
    match status {
        AccountStatus::PhoneAuthorization => {
            let generation = app.login_ui_mut().phone.generation + 1;
            app.login_ui_mut().phone = PhoneForm { pending_focus: true, generation, ..Default::default() };
        }
        AccountStatus::Suspended => load_hub(app, cx),
        _ => {}
    }
}

pub fn sync<H: LoginHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if app.login_mut().account != Some(AccountStatus::PhoneAuthorization) || !app.login_ui_mut().phone.pending_focus {
        return;
    }
    app.login_ui_mut().phone.pending_focus = false;
    app.login_mut().phone.update(cx, |s, cx| {
        s.set_value("", window, cx);
        s.focus(window, cx);
    });
}

pub fn on_phone_change<H: LoginHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let value = app.login_mut().phone.read(cx).value().to_string();
    let code = digits(&value);
    if code != value {
        app.login_mut().phone.update(cx, |s, cx| s.set_value(code.clone(), window, cx));
    }
    if code.len() == CODE_LEN {
        submit_phone(app, code, window, cx);
    }
    cx.notify();
}

pub fn submit_phone<H: LoginHost>(app: &mut H, code: String, window: &mut Window, cx: &mut Context<H>) {
    if app.login_ui_mut().phone.submitting || app.login_mut().account != Some(AccountStatus::PhoneAuthorization) {
        return;
    }
    let login = app.login_mut().email.read(cx).value().to_string();
    let generation = app.login_ui_mut().phone.generation;
    let fut = app.backend().authorize_ip(login, code);
    app.login_ui_mut().phone.submitting = true;
    cx.spawn_in(window, async move |this, cx| {
        let res = fut.await;
        let _ = this.update_in(cx, |a, window, cx| {
            if a.login_ui_mut().phone.generation != generation {
                return;
            }
            a.login_ui_mut().phone.submitting = false;
            match res {
                Ok(()) => a.login_action(LoginAction::Submit, window, cx),
                Err(e) if !e.0.is_empty() => a.login_ui_mut().phone.error = Some(e.0.into()),
                Err(_) => {}
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

pub fn resend<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    let login = app.login_mut().email.read(cx).value().to_string();
    let fut = app.backend().resend_phone_code(login);
    cx.background_executor().spawn(async move {
        let _ = fut.await;
    })
    .detach();
}

pub fn cancel_phone<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    let generation = app.login_ui_mut().phone.generation + 1;
    app.login_ui_mut().phone = PhoneForm { generation, ..Default::default() };
    app.login_mut().account = None;
    app.login_mut().error = None;
    cx.notify();
}

pub fn load_hub<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    let generation = app.login_ui_mut().suspended.generation + 1;
    app.login_ui_mut().suspended = SuspendedView { generation, ..Default::default() };
    let fut = app.backend().suspended_hub();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |a, cx| {
            if a.login_ui_mut().suspended.generation != generation {
                return;
            }
            a.login_ui_mut().suspended.hub = match res {
                Ok(hub) => HubState::Ready(hub),
                Err(e) if e.0 == SUSPENDED_EXPIRED => HubState::Expired,
                Err(_) => HubState::Failed,
            };
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

pub const AGE_FIRST_CHECK: Duration = Duration::from_secs(2);
pub const AGE_CHECK_EVERY: Duration = Duration::from_secs(15);
pub const AGE_MAX_CHECKS: u8 = 5;

pub fn start_age_check<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    let view = &mut app.login_ui_mut().suspended;
    if view.signed_in {
        return;
    }
    view.age.run += 1;
    view.age.attempts = 0;
    view.age.asking = false;
    view.age.status = Some(AgeStatus::Loading);
    let requested_at = view.age.requested_at;
    poll_age(app, requested_at, AGE_FIRST_CHECK, cx);
    cx.notify();
}

fn age_run<H: LoginHost>(app: &H) -> (u64, u64) {
    let view = &app.login_ui().suspended;
    (view.generation, view.age.run)
}

fn age_failed<H: LoginHost>(app: &mut H, error: String) {
    let view = &mut app.login_ui_mut().suspended;
    if error == SUSPENDED_EXPIRED {
        view.hub = HubState::Expired;
        view.age.status = None;
        view.age_modal = None;
        view.detail = None;
        view.appeal = None;
    } else {
        view.age.status = Some(AgeStatus::Error(error));
    }
}

fn poll_age<H: LoginHost>(app: &mut H, requested_at: i64, delay: Duration, cx: &mut Context<H>) {
    let run = age_run(app);
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(delay).await;
        let fut = this.update(cx, |a, _| {
            (age_run(a) == run).then(|| {
                let age = &mut a.login_ui_mut().suspended.age;
                age.attempts += 1;
                a.backend().suspended_age_check(requested_at)
            })
        });
        let Ok(Some(fut)) = fut else { return };
        let res = fut.await;
        let _ = this.update(cx, |a, cx| {
            if age_run(a) != run {
                return;
            }
            let status = match res {
                Ok(AgeCheck::Pending) if a.login_ui().suspended.age.attempts < AGE_MAX_CHECKS => return poll_age(a, requested_at, AGE_CHECK_EVERY, cx),
                Ok(AgeCheck::Pending) => None,
                Ok(AgeCheck::Verified) => Some(AgeStatus::Verified),
                Ok(AgeCheck::OtherViolations) => Some(AgeStatus::OtherViolations),
                Ok(AgeCheck::Underage) => Some(AgeStatus::Underage),
                Ok(AgeCheck::ManualReview) => Some(AgeStatus::ManualReview(ManualMethods::Loading)),
                Err(e) => {
                    age_failed(a, e.0);
                    cx.notify();
                    return;
                }
            };
            a.login_ui_mut().suspended.age.status = status.clone();
            match status {
                Some(AgeStatus::Verified | AgeStatus::OtherViolations) => refresh_hub(a, cx),
                Some(AgeStatus::ManualReview(_)) => load_age_methods(a, cx),
                _ => {}
            }
            cx.notify();
        });
    })
    .detach();
}

fn load_age_methods<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    let run = age_run(app);
    let fut = app.backend().suspended_age_methods();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |a, cx| {
            if age_run(a) != run {
                return;
            }
            let methods = match res {
                Ok(m) if !m.methods.is_empty() => ManualMethods::Available,
                Err(e) if e.0 == SUSPENDED_EXPIRED => {
                    age_failed(a, e.0);
                    cx.notify();
                    return;
                }
                _ => ManualMethods::Missing,
            };
            a.login_ui_mut().suspended.age.status = Some(AgeStatus::ManualReview(methods));
            cx.notify();
        });
    })
    .detach();
}

pub fn refresh_hub<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    let generation = app.login_ui().suspended.generation;
    let fut = app.backend().suspended_hub();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |a, cx| {
            let view = &mut a.login_ui_mut().suspended;
            if view.generation != generation {
                return;
            }
            if let Ok(hub) = res {
                view.hub = HubState::Ready(hub);
                cx.notify();
            }
        });
    })
    .detach();
}

fn age_modal_run<H: LoginHost>(app: &H) -> (u64, u64) {
    let view = &app.login_ui().suspended;
    (view.generation, view.age_modal_run)
}

fn next_age_modal<H: LoginHost>(app: &mut H, modal: Option<AgeModal>) {
    let view = &mut app.login_ui_mut().suspended;
    view.age_modal_run += 1;
    view.age_modal = modal;
}

fn age_error(error: String) -> gpui::SharedString {
    if error.is_empty() { phoenix_i18n::t!("login.age.failed") } else { error.into() }
}

pub fn open_age<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    if app.login_ui().suspended.signed_in {
        return;
    }
    if app.login_ui().suspended.age_modal.is_none() {
        app.login_ui_mut().suspended.age.requested_at = chrono::Utc::now().timestamp();
    }
    next_age_modal(app, Some(AgeModal::new(AgeStep::Loading)));
    let run = age_modal_run(app);
    let fut = app.backend().suspended_age_methods();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |a, cx| {
            if age_modal_run(a) != run {
                return;
            }
            let view = &mut a.login_ui_mut().suspended;
            let fallback = matches!(&view.hub, HubState::Ready(h) if h.manual_fallback);
            match res {
                Ok(list) => {
                    let empty = list.methods.is_empty() && list.outage.is_empty();
                    let step = if empty && fallback { AgeStep::Fallback } else { AgeStep::Methods };
                    view.age_modal = Some(AgeModal { list, ..AgeModal::new(step) });
                }
                Err(e) if e.0 == SUSPENDED_EXPIRED => age_failed(a, e.0),
                Err(_) => view.age_modal = Some(AgeModal::new(AgeStep::LoadFailed)),
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

pub fn close_age<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    next_age_modal(app, None);
    close_detail(app, cx);
}

pub fn age_done<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    close_age(app, cx);
    start_age_check(app, cx);
}

pub fn choose_age_method<H: LoginHost>(app: &mut H, index: usize, cx: &mut Context<H>) {
    let Some(modal) = app.login_ui_mut().suspended.age_modal.as_mut() else { return };
    if modal.step != AgeStep::Methods || modal.busy.is_some() {
        return;
    }
    let Some(method) = modal.list.methods.get(index).cloned() else { return };
    modal.busy = Some(index);
    modal.error = None;
    let run = age_modal_run(app);
    let fut = app.backend().suspended_age_request(method);
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |a, cx| {
            if age_modal_run(a) != run {
                return;
            }
            if let Err(e) = &res
                && e.0 == SUSPENDED_EXPIRED
            {
                age_failed(a, e.0.clone());
                cx.notify();
                return;
            }
            let Some(modal) = a.login_ui_mut().suspended.age_modal.as_mut() else { return };
            modal.busy = None;
            match res {
                Ok(url) if url.starts_with("https://") => {
                    modal.step = AgeStep::Waiting { manual: false };
                    cx.open_url(&url);
                }
                Ok(_) => modal.error = Some(age_error(String::new())),
                Err(e) => modal.error = Some(age_error(e.0)),
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

pub fn request_manual_review<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    if app.login_ui().suspended.age.asking {
        return;
    }
    app.login_ui_mut().suspended.age.asking = true;
    if let Some(modal) = app.login_ui_mut().suspended.age_modal.as_mut() {
        modal.error = None;
    }
    let run = age_run(app);
    let modal_run = age_modal_run(app);
    let fut = app.backend().suspended_manual_review();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |a, cx| {
            if age_run(a) != run {
                return;
            }
            a.login_ui_mut().suspended.age.asking = false;
            if age_modal_run(a) != modal_run {
                cx.notify();
                return;
            }
            let step = match res {
                Ok(ManualReviewReply::Submitted) => AgeStep::ReviewPending,
                Ok(ManualReviewReply::DecidedTeen { range, passed }) => AgeStep::ReviewTeen { range, passed },
                Ok(ManualReviewReply::Page(url)) if url.starts_with("https://") => {
                    cx.open_url(&url);
                    AgeStep::Waiting { manual: true }
                }
                Ok(ManualReviewReply::Page(_)) => {
                    review_failed(a, String::new());
                    cx.notify();
                    return;
                }
                Err(e) => {
                    review_failed(a, e.0);
                    cx.notify();
                    return;
                }
            };
            if let Some(AgeStatus::ReviewFailed(_)) = a.login_ui().suspended.age.status {
                a.login_ui_mut().suspended.age.status = Some(AgeStatus::ManualReview(ManualMethods::Missing));
            }
            next_age_modal(a, Some(AgeModal::new(step)));
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

fn review_failed<H: LoginHost>(app: &mut H, error: String) {
    if error == SUSPENDED_EXPIRED {
        return age_failed(app, error);
    }
    let view = &mut app.login_ui_mut().suspended;
    if let Some(modal) = view.age_modal.as_mut() {
        modal.error = Some(age_error(error.clone()));
    }
    view.age.status = Some(AgeStatus::ReviewFailed(error));
}

pub fn open_classification<H: LoginHost>(app: &mut H, id: u64, on_missing: fn(&mut H, &mut Context<H>), cx: &mut Context<H>) {
    let generation = app.login_ui_mut().suspended.generation + 1;
    app.login_ui_mut().suspended = SuspendedView { generation, signed_in: true, detail: Some(id), ..Default::default() };
    let fut = app.backend().safety_hub();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |a, cx| {
            let view = &mut a.login_ui_mut().suspended;
            if view.generation != generation || view.detail != Some(id) {
                return;
            }
            match res {
                Ok(hub) if hub.violations.iter().any(|v| v.id == id) => view.hub = HubState::Ready(hub),
                _ => {
                    view.detail = None;
                    view.hub = HubState::Failed;
                    on_missing(a, cx);
                }
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

pub fn toggle<H: LoginHost>(app: &mut H, list: usize, cx: &mut Context<H>) {
    app.login_ui_mut().suspended.open[list] = !app.login_ui_mut().suspended.open[list];
    cx.notify();
}

pub fn more<H: LoginHost>(app: &mut H, list: usize, total: usize, cx: &mut Context<H>) {
    let step = app.login_ui_mut().suspended.next_page(list, total);
    app.login_ui_mut().suspended.shown[list] += step;
    cx.notify();
}

pub fn violation<H: LoginHost>(app: &H, id: u64) -> Option<&Violation> {
    crate::state::violation(app.login_ui(), id)
}

pub fn open_detail<H: LoginHost>(app: &mut H, id: u64, cx: &mut Context<H>) {
    app.login_ui_mut().suspended.detail = Some(id);
    cx.notify();
}

pub fn close_detail<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    app.login_ui_mut().suspended.detail = None;
    app.login_ui_mut().suspended.appeal = None;
    cx.notify();
}

pub fn let_us_know<H: LoginHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let Some(id) = app.login_ui_mut().suspended.detail else { return };
    let age = violation(app, id).is_some_and(|v| age_verify(app, v));
    let eligible = age || matches!(&app.login_ui().suspended.hub, HubState::Ready(h) if h.appeal_eligible);
    if !eligible {
        cx.open_url(APPEALS_LINK);
        return;
    }
    let note = dsa_eligible(app).then(|| cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 4).placeholder(phoenix_i18n::t!("login.appeal.note_placeholder"))));
    app.login_ui_mut().suspended.appeal =
        Some(Appeal { violation: id, step: AppealStep::SpeedBump, signal: None, submitting: false, error: None, note, editing_note: false });
    cx.notify();
}

pub fn toggle_note<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    if let Some(a) = app.login_ui_mut().suspended.appeal.as_mut() {
        a.editing_note = !a.editing_note;
    }
    cx.notify();
}

pub fn close_appeal<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    app.login_ui_mut().suspended.appeal = None;
    cx.notify();
}

pub fn select_signal<H: LoginHost>(app: &mut H, signal: u8, window: &mut Window, cx: &mut Context<H>) {
    let Some(a) = app.login_ui_mut().suspended.appeal.as_mut() else { return };
    a.signal = Some(signal);
    if signal != SOMETHING_ELSE
        && let Some(note) = a.note.clone()
    {
        note.update(cx, |s, cx| s.set_value("", window, cx));
    }
    cx.notify();
}

pub fn appeal_next<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(step) = app.login_ui_mut().suspended.appeal.as_ref().map(|a| a.step) else { return };
    match step.next() {
        Some(AppealStep::Sent) => return submit_appeal(app, cx),
        Some(next) => {
            if let Some(a) = app.login_ui_mut().suspended.appeal.as_mut() {
                a.step = next;
            }
        }
        None => app.login_ui_mut().suspended.appeal = None,
    }
    cx.notify();
}

pub fn appeal_back<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(a) = app.login_ui_mut().suspended.appeal.as_mut() else { return };
    if a.submitting {
        return;
    }
    match a.step.prev() {
        Some(step) => a.step = step,
        None => app.login_ui_mut().suspended.appeal = None,
    }
    cx.notify();
}

fn submit_appeal<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(a) = app.login_ui_mut().suspended.appeal.as_mut() else { return };
    if a.submitting {
        return;
    }
    a.submitting = true;
    a.error = None;
    let (id, signal) = (a.violation, a.signal);
    let note = a.note_text(cx);
    let generation = app.login_ui_mut().suspended.generation;
    let fut = if app.login_ui().suspended.signed_in {
        app.backend().request_review(id, signal, note)
    } else {
        app.backend().request_suspended_review(id, signal, note)
    };
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |app, cx| {
            let view = &mut app.login_ui_mut().suspended;
            if view.generation != generation {
                return;
            }
            let Some(a) = view.appeal.as_mut().filter(|a| a.violation == id) else { return };
            a.submitting = false;
            match res {
                Ok(()) => {
                    a.step = AppealStep::Sent;
                    if let HubState::Ready(hub) = &mut view.hub
                        && let Some(v) = hub.violations.iter_mut().find(|v| v.id == id)
                    {
                        v.appealed = true;
                    }
                }
                Err(e) => a.error = Some(if e.0.is_empty() { phoenix_i18n::t!("login.appeal.error") } else { e.0.into() }),
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

pub fn close_suspended<H: LoginHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    app.backend().close_suspended();
    let generation = app.login_ui_mut().suspended.generation + 1;
    app.login_ui_mut().suspended = SuspendedView { generation, ..Default::default() };
    app.login_action(LoginAction::ReturnToLogin, window, cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::SIGNALS;

    #[test]
    fn the_code_keeps_six_digits_like_the_client_boxes() {
        assert_eq!(digits("12a3 4-5"), "12345");
        assert_eq!(digits("123456789"), "123456");
        assert_eq!(digits("abc"), "");
        assert_eq!(digits("١٢٣"), "");
    }

    #[test]
    fn appeal_slides_follow_the_client_order() {
        assert_eq!(AppealStep::SpeedBump.next(), Some(AppealStep::Signal));
        assert_eq!(AppealStep::Signal.next(), Some(AppealStep::Confirm));
        assert_eq!(AppealStep::Confirm.next(), Some(AppealStep::Sent));
        assert_eq!(AppealStep::Sent.next(), None);
        assert_eq!(AppealStep::SpeedBump.prev(), None);
        assert_eq!(AppealStep::Confirm.prev(), Some(AppealStep::Signal));
        assert_eq!(AppealStep::Sent.prev(), None);
        assert_eq!(SIGNALS.len(), 4);
    }

    #[test]
    fn violations_page_by_three() {
        let v = SuspendedView::default();
        assert_eq!((v.shown(0, 7), v.next_page(0, 7)), (3, 3));
        let v = SuspendedView { shown: [3, 0], ..Default::default() };
        assert_eq!((v.shown(0, 7), v.next_page(0, 7)), (6, 1));
        let v = SuspendedView { shown: [6, 0], ..Default::default() };
        assert_eq!((v.shown(0, 7), v.next_page(0, 7)), (7, 0));
        assert_eq!(v.shown(1, 2), 2);
    }
}
