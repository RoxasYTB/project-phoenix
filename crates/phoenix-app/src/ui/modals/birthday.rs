use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, prelude::*};
use phoenix_backend::types::auth::BirthdayFailure;
use phoenix_login_ui::register::{AGE_GATE_ARTICLE, DobPart, RegisterAction, dob_date, dob_order, dob_picker, dob_string};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button};

use crate::{
    actions::{Modal, close_modal, with_modal},
    app::PhoenixApp,
    model::{ChannelKind, Id},
    ui::join_flow::{JoinHost as _, is_nsfw_accepted},
    voice::VoiceStatus,
};

const WIDTH: f32 = 440.;
const ADULT_AGE: u32 = 18;

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Entry,
    Confirm(u32),
    Underage(SharedString),
}

pub struct Birthday {
    channel: Option<Id>,
    day: Option<i32>,
    month: Option<i32>,
    year: Option<i32>,
    open: Option<DobPart>,
    step: Step,
    busy: bool,
    error: Option<SharedString>,
}

impl Birthday {
    fn date(&self) -> Option<chrono::NaiveDate> {
        dob_date(self.day, self.month, self.year).flatten()
    }
}

pub fn offer(app: &PhoenixApp, channel: Id) {
    if crate::ui::settings::account::info().adult.is_some() {
        return;
    }
    let Some(guild) = app.channels.get(&channel).map(|c| c.guild) else { return };
    let restricted = app.nav.extras.get(&channel).is_some_and(|e| e.nsfw)
        || guild.is_some_and(|g| app.guilds.iter().any(|x| x.id == g && x.age_restricted));
    if !restricted || is_nsfw_accepted(channel, guild) {
        return;
    }
    open(Some(channel));
}

pub fn offer_invite() {
    open(None);
}

fn open(channel: Option<Id>) {
    let state = Birthday { channel, day: None, month: None, year: None, open: None, step: Step::Entry, busy: false, error: None };
    super::simple(state, render).exposed().open(None);
}

fn update<R>(f: impl FnOnce(&mut Birthday) -> R) -> Option<R> {
    with_modal(|m| match m {
        Some(Modal::View(v)) => v.state()?.downcast_mut::<Birthday>().map(f),
        _ => None,
    })
}

#[cfg(test)]
pub fn step() -> Option<Step> {
    update(|s| s.step.clone())
}

pub fn pick(part: DobPart, value: i32) {
    update(|s| {
        match part {
            DobPart::Day => s.day = Some(value),
            DobPart::Month => s.month = Some(value),
            DobPart::Year => s.year = Some(value),
        }
        let order = dob_order(phoenix_i18n::locale());
        s.open = order.iter().position(|p| *p == part).and_then(|i| order.get(i + 1)).copied();
        s.error = None;
    });
}

fn picker_action(_: &mut PhoenixApp, action: RegisterAction, _: &mut gpui::Window, cx: &mut Context<PhoenixApp>) {
    match action {
        RegisterAction::OpenDob(part) => {
            update(|s| s.open = if s.open == Some(part) { None } else { Some(part) });
        }
        RegisterAction::PickDob(part, value) => pick(part, value),
        _ => return,
    }
    cx.notify();
}

pub fn submit(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let age = update(|s| {
        let date = s.date().filter(|_| !s.busy && s.step == Step::Entry)?;
        let age = chrono::Local::now().date_naive().years_since(date).unwrap_or(0);
        s.open = None;
        if age < ADULT_AGE {
            s.step = Step::Confirm(age);
        }
        Some(age)
    })
    .flatten();
    match age {
        Some(age) if age >= ADULT_AGE => send(app, cx),
        _ => cx.notify(),
    }
}

pub fn send(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let request = update(|s| {
        let date = s.date().filter(|_| !s.busy)?;
        s.busy = true;
        s.error = None;
        Some((s.channel, dob_string(date)))
    })
    .flatten();
    let Some((channel, date)) = request else { return };
    let fut = app.backend.submit_birthday(date);
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |app, cx| {
            if update(|s| s.channel) != Some(channel) {
                return;
            }
            let failure = match res {
                Ok(Ok(())) => {
                    close_modal();
                    app.parity_toast(crate::t!("birthday.success"), cx);
                    cx.notify();
                    return;
                }
                Ok(Err(failure)) => failure,
                Err(e) => BirthdayFailure::Message(e.0),
            };
            update(|s| {
                s.busy = false;
                match failure {
                    BirthdayFailure::Underage(message) => s.step = Step::Underage(message.into()),
                    BirthdayFailure::Message(message) => {
                        s.step = Step::Entry;
                        s.error = Some(message.into());
                    }
                }
            });
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

pub fn leave(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    let Some(channel) = update(|s| s.channel) else { return };
    close_modal();
    let Some(channel) = channel else {
        cx.notify();
        return;
    };
    let joining = app.vc.voice_channel.is_none()
        && app.voice.status != VoiceStatus::Idle
        && app.channels.get(&channel).is_some_and(|c| matches!(c.kind, ChannelKind::Voice | ChannelKind::Stage));
    if app.vc.voice_channel == Some(channel) || joining {
        app.join_voice(None, cx);
    }
    if app.sel.channel == Some(channel) {
        app.join_leave_nsfw(cx);
    }
    cx.notify();
}

pub fn escape(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) -> bool {
    let open = update(|_| ()).is_some();
    if open {
        leave(app, cx);
    }
    open
}

fn text(t: impl Into<SharedString>, size: f32, line: f32, color: usize) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).text_color(c(tok(color))).child(t.into())
}

fn why_link() -> AnyElement {
    text(crate::t!("birthday.why"), 14., 18., idx::TEXT_LINK)
        .id("birthday-why")
        .cursor_pointer()
        .on_click(|_, _, cx| cx.open_url(AGE_GATE_ARTICLE))
        .into_any_element()
}

fn action(
    id: &'static str,
    label: SharedString,
    kind: BtnKind,
    enabled: bool,
    run: fn(&mut PhoenixApp, &mut Context<PhoenixApp>),
    cx: &mut Context<PhoenixApp>,
) -> impl IntoElement {
    button(id, label, kind)
        .debug_selector(move || id.into())
        .flex_1()
        .when(!enabled, |b| b.opacity(0.5).cursor_not_allowed())
        .when(enabled, |b| b.on_click(cx.listener(move |a, _, _, cx| run(a, cx))))
}

fn back_to_entry(_: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    update(|s| {
        if !s.busy {
            s.step = Step::Entry;
        }
    });
    cx.notify();
}

fn inputs(s: &Birthday, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let invalid = matches!(dob_date(s.day, s.month, s.year), Some(None)).then(|| crate::t!("register.invalid_dob"));
    let error = invalid.or_else(|| s.error.clone());
    let cells = dob_order(phoenix_i18n::locale()).map(|part| {
        let value = match part {
            DobPart::Day => s.day,
            DobPart::Month => s.month,
            DobPart::Year => s.year,
        };
        let cell = div().child(dob_picker("birthday-dob", part, value, s.open == Some(part), true, picker_action, cx));
        match part {
            DobPart::Month => cell.w(gpui::relative(0.35)),
            _ => cell.w(gpui::relative(0.30)),
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(why_link())
        .child(text(crate::t!("register.birthday"), 16., 20., idx::TEXT_STRONG).mt(z(8.)).font_weight(FontWeight::MEDIUM))
        .child(div().w_full().flex().justify_between().children(cells))
        .children(error.map(|e| text(e, 14., 18., idx::TEXT_FEEDBACK_CRITICAL)))
        .into_any_element()
}

fn render(_: &PhoenixApp, s: &Birthday, cx: &mut Context<PhoenixApp>) -> AnyElement {
    let footer = div().flex_1().flex().gap(z(8.));
    let (title, subtitle, body, footer) = match &s.step {
        Step::Entry => (
            if s.channel.is_some() { crate::t!("birthday.title") } else { crate::t!("birthday.invite_title") },
            Some(crate::t!("birthday.subtitle")),
            inputs(s, cx),
            footer
                .child(action("birthday-leave", crate::t!("birthday.go_back"), BtnKind::Secondary, true, leave, cx))
                .child(action("birthday-submit", crate::t!("birthday.submit"), BtnKind::Primary, s.date().is_some() && !s.busy, submit, cx)),
        ),
        Step::Confirm(age) => (
            if *age == 1 { crate::t!("birthday.confirm_title_one", age = age) } else { crate::t!("birthday.confirm_title", age = age) },
            Some(crate::t!("birthday.subtitle")),
            why_link(),
            footer
                .child(action("birthday-back", crate::t!("birthday.go_back"), BtnKind::Secondary, !s.busy, back_to_entry, cx))
                .child(action("birthday-confirm", crate::t!("birthday.confirm"), BtnKind::Primary, !s.busy, send, cx)),
        ),
        Step::Underage(message) => (
            crate::t!("birthday.underage_title"),
            None,
            text(format!("{message} {}", crate::t!("birthday.underage_delete")), 16., 20., idx::TEXT_DEFAULT).into_any_element(),
            footer
                .child(
                    button("birthday-learn", crate::t!("register.learn_more"), BtnKind::Secondary)
                        .flex_1()
                        .on_click(|_, _, cx| cx.open_url(AGE_GATE_ARTICLE)),
                )
                .child(action("birthday-leave", crate::t!("birthday.go_back"), BtnKind::Primary, true, leave, cx)),
        ),
    };
    let owner = cx.entity();
    let dismiss: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| owner.update(cx, leave));
    super::card_with(WIDTH, title, subtitle, body, Some(footer.into_any_element()), dismiss)
}
