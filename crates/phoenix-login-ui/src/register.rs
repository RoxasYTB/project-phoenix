use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use chrono::Datelike as _;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, FocusHandle, Focusable, FontWeight, HighlightStyle, InteractiveText, IntoElement, KeyDownEvent, ParentElement,
    ScrollHandle, SharedString, StyledText, Styled, Subscription, Window, div, prelude::*,
};
use gpui_component::input::{InputEvent, InputState};
use phoenix_backend::{
    backend::Backend as _,
    types::auth::{LocationMetadata, RegisterFailure, RegisterRequest},
};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button, checkbox_option_el};

use crate::{
    host::{LoginAction, LoginHost},
    login::{card, error_line, field, label, text_link},
    state::TOS_LINK,
};

pub const PRIVACY_LINK: &str = "https://discord.com/privacy";
pub const AGE_GATE_ARTICLE: &str = "https://support.discord.com/hc/articles/360040724612";
pub const UNDERAGE_LOCK: Duration = Duration::from_secs(2 * 60 * 60);
pub const NAME_MAX: usize = 32;
pub const USERNAME_MIN: usize = 2;
pub const USERNAME_MAX: usize = 32;
pub const YEARS: i32 = 101;
pub const DAYS: u32 = 31;
pub const VISIBLE_OPTIONS: usize = 6;
const OPTION_H: f32 = 40.;
pub const TYPEAHEAD_RESET: Duration = Duration::from_secs(1);
pub const ERROR_FOCUS_ORDER: [&str; 5] = ["email", "phone", "username", "global_name", "password"];

static UNDERAGE_AT: Mutex<Option<Instant>> = Mutex::new(None);

pub fn mark_underage() {
    if let Ok(mut at) = UNDERAGE_AT.lock() {
        *at = Some(Instant::now());
    }
}

pub fn clear_underage() {
    if let Ok(mut at) = UNDERAGE_AT.lock() {
        *at = None;
    }
}

pub fn underage_locked_at(at: Option<Instant>, now: Instant) -> bool {
    at.is_some_and(|t| now.saturating_duration_since(t) < UNDERAGE_LOCK)
}

pub fn is_underage_anonymous() -> bool {
    UNDERAGE_AT.lock().is_ok_and(|at| underage_locked_at(*at, Instant::now()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DobPart {
    Day,
    Month,
    Year,
}

impl DobPart {
    fn key(self) -> &'static str {
        match self {
            Self::Day => "register.day",
            Self::Month => "register.month",
            Self::Year => "register.year",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Month => "month",
            Self::Year => "year",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegisterAction {
    Open,
    Close,
    Submit,
    ToggleConsent,
    TogglePromo,
    OpenDob(DobPart),
    PickDob(DobPart, i32),
    TypeDob(DobPart, char),
    LearnMore,
    BirthdaySubmit,
    BirthdayBack,
}

pub fn push_typed(prev: &str, last: Option<Instant>, now: Instant, ch: char) -> String {
    let fresh = last.is_none_or(|t| now.saturating_duration_since(t) >= TYPEAHEAD_RESET);
    let mut out = if fresh { String::new() } else { prev.to_owned() };
    out.extend(ch.to_lowercase());
    out
}

pub fn typeahead_match(options: &[(i32, String)], typed: &str) -> Option<i32> {
    options.iter().find(|(_, label)| label.to_lowercase().starts_with(typed)).map(|(v, _)| *v)
}

pub fn first_error_field<'a>(fields: impl IntoIterator<Item = &'a str> + Clone) -> Option<&'static str> {
    ERROR_FOCUS_ORDER.into_iter().find(|k| fields.clone().into_iter().any(|f| f == *k))
}

pub struct Dob {
    pub day: Option<i32>,
    pub month: Option<i32>,
    pub year: Option<i32>,
    pub open: Option<DobPart>,
    pub typed: String,
    pub typed_at: Option<Instant>,
    pub focus: [FocusHandle; 3],
    pub scroll: ScrollHandle,
}

impl Dob {
    pub fn new(cx: &mut gpui::App) -> Self {
        Self { day: None, month: None, year: None, open: None, typed: String::new(), typed_at: None, focus: [cx.focus_handle(), cx.focus_handle(), cx.focus_handle()], scroll: ScrollHandle::new() }
    }

    pub fn date(&self) -> Option<Option<chrono::NaiveDate>> {
        dob_date(self.day, self.month, self.year)
    }

    pub fn value(&self, part: DobPart) -> Option<i32> {
        match part {
            DobPart::Day => self.day,
            DobPart::Month => self.month,
            DobPart::Year => self.year,
        }
    }

    pub fn set(&mut self, part: DobPart, v: i32) {
        match part {
            DobPart::Day => self.day = Some(v),
            DobPart::Month => self.month = Some(v),
            DobPart::Year => self.year = Some(v),
        }
    }

    pub fn handle(&self, part: DobPart) -> &FocusHandle {
        &self.focus[part as usize]
    }
}

pub struct BirthdayGate {
    pub dob: Dob,
    pub error: Option<SharedString>,
    pub busy: bool,
}

impl BirthdayGate {
    pub fn new(cx: &mut gpui::App) -> Self {
        Self { dob: Dob::new(cx), error: None, busy: false }
    }
}

pub fn dob_order(locale: &str) -> [DobPart; 3] {
    use DobPart::*;
    match locale {
        "en-US" => [Month, Day, Year],
        "ja" | "zh-CN" | "zh-TW" | "ko" | "hu" | "lt" | "sv-SE" => [Year, Month, Day],
        _ => [Day, Month, Year],
    }
}

pub fn year_options(current: i32) -> Vec<i32> {
    (0..YEARS).map(|i| current - i).collect()
}

pub fn dob_date(day: Option<i32>, month: Option<i32>, year: Option<i32>) -> Option<Option<chrono::NaiveDate>> {
    let (d, m, y) = (day?, month?, year?);
    Some(chrono::NaiveDate::from_ymd_opt(y, u32::try_from(m).ok()?, u32::try_from(d).ok()?))
}

pub fn dob_string(date: chrono::NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

pub fn username_error(name: &str) -> Option<SharedString> {
    if !name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.') {
        return Some(phoenix_i18n::t!("register.username_hint"));
    }
    if name.contains("..") {
        return Some(phoenix_i18n::t!("register.username_dots"));
    }
    let len = name.encode_utf16().count();
    if !(USERNAME_MIN..=USERNAME_MAX).contains(&len) {
        return Some(phoenix_i18n::t!("register.username_length", min = USERNAME_MIN, max = USERNAME_MAX));
    }
    None
}

pub fn join_errors(errors: &[String]) -> String {
    errors.iter().map(|e| e.strip_suffix('.').unwrap_or(e)).collect::<Vec<_>>().join(". ").trim().to_owned()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Missing {
    pub email: bool,
    pub username: bool,
    pub password: bool,
    pub dob: bool,
}

impl Missing {
    pub fn any(self) -> bool {
        self.email || self.username || self.password || self.dob
    }
}

pub fn merge_fields(api: &mut Vec<(String, Vec<String>)>, fields: Vec<(String, String)>) {
    for (k, v) in fields {
        match api.iter_mut().find(|(key, _)| *key == k) {
            Some((_, list)) => list.push(v),
            None => api.push((k, vec![v])),
        }
    }
}

pub fn missing(email: &str, username: &str, password: &str, dob: bool) -> Missing {
    Missing { email: email.is_empty(), username: username.is_empty(), password: password.is_empty(), dob: !dob }
}

pub fn can_submit(meta_loaded: bool, consent: bool, rate_limited: bool) -> bool {
    meta_loaded && consent && !rate_limited
}

pub struct RegisterForm {
    pub email: Entity<InputState>,
    pub global_name: Entity<InputState>,
    pub username: Entity<InputState>,
    pub password: Entity<InputState>,
    pub dob: Dob,
    pub meta: Option<LocationMetadata>,
    pub consent: bool,
    pub promo: bool,
    pub missing: Missing,
    pub api: Vec<(String, Vec<String>)>,
    pub message: Option<SharedString>,
    pub busy: bool,
    pub retry_until: Option<Instant>,
    pub reveal: bool,
    _subs: Vec<Subscription>,
}

impl RegisterForm {
    pub fn api_error(&self, key: &str) -> Option<String> {
        self.api.iter().find(|(k, _)| k == key).map(|(_, v)| join_errors(v))
    }

    pub fn clear_api(&mut self, key: &str) {
        self.api.retain(|(k, _)| k != key);
    }

    pub fn date(&self) -> Option<Option<chrono::NaiveDate>> {
        self.dob.date()
    }

    pub fn rate_limited(&self) -> bool {
        self.retry_until.is_some_and(|t| Instant::now() < t)
    }

    pub fn apply_meta(&mut self, meta: LocationMetadata) {
        self.consent = !meta.consent_required;
        self.promo = meta.promo_email.is_some_and(|p| p.pre_checked);
        self.meta = Some(meta);
    }

    pub fn apply_failure(&mut self, fail: RegisterFailure) {
        match fail {
            RegisterFailure::Fields(fields) => merge_fields(&mut self.api, fields),
            RegisterFailure::Message(m) => self.message = Some(m.into()),
            RegisterFailure::RetryAfter(secs) => self.retry_until = Some(Instant::now() + Duration::from_secs(secs)),
        }
    }
}

fn watch<H: LoginHost>(entity: &Entity<InputState>, key: &'static str, window: &mut Window, cx: &mut Context<H>) -> Subscription {
    cx.subscribe_in(entity, window, move |app: &mut H, st, ev: &InputEvent, w, cx| {
        if !matches!(ev, InputEvent::Change) {
            return;
        }
        let value = st.read(cx).value().to_string();
        if key == "username" {
            let lower = value.to_lowercase();
            if lower != value {
                st.update(cx, |s, cx| s.set_value(lower, w, cx));
            }
        }
        if key == "global_name" && value.chars().count() > NAME_MAX {
            let cut: String = value.chars().take(NAME_MAX).collect();
            st.update(cx, |s, cx| s.set_value(cut, w, cx));
        }
        if let Some(f) = app.login_ui_mut().register.as_mut() {
            let empty = value.is_empty();
            match key {
                "email" => f.missing.email = empty,
                "username" => f.missing.username = empty,
                "password" => f.missing.password = empty,
                _ => {}
            }
            f.clear_api(key);
        }
        cx.notify();
    })
}

pub fn open<H: LoginHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let email = cx.new(|cx| InputState::new(window, cx));
    let global_name = cx.new(|cx| InputState::new(window, cx));
    let username = cx.new(|cx| InputState::new(window, cx));
    let password = cx.new(|cx| InputState::new(window, cx).masked(true));
    let subs = vec![
        watch(&email, "email", window, cx),
        watch(&global_name, "global_name", window, cx),
        watch(&username, "username", window, cx),
        watch(&password, "password", window, cx),
    ];
    email.update(cx, |s, cx| s.focus(window, cx));
    app.backend().cancel_remote_auth();
    app.login_ui_mut().qr = crate::state::QrState::Idle;
    app.login_ui_mut().register = Some(RegisterForm {
        email,
        global_name,
        username,
        password,
        dob: Dob::new(cx),
        meta: None,
        consent: false,
        promo: false,
        missing: Missing::default(),
        api: Vec::new(),
        message: None,
        busy: false,
        retry_until: None,
        reveal: false,
        _subs: subs,
    });
    let fut = app.backend().location_metadata();
    cx.spawn(async move |this, cx| {
        let meta = fut.await.unwrap_or_default();
        let _ = this.update(cx, |this, cx| {
            if let Some(f) = this.login_ui_mut().register.as_mut()
                && f.meta.is_none()
            {
                f.apply_meta(meta);
                cx.notify();
            }
        });
    })
    .detach();
    cx.notify();
}

pub fn close<H: LoginHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let email = app.login_ui().register.as_ref().map(|f| f.email.read(cx).value().to_string()).unwrap_or_default();
    app.login_ui_mut().register = None;
    app.login_mut().error = None;
    if !email.is_empty() {
        app.login_mut().email.update(cx, |s, cx| s.set_value(email, window, cx));
    }
    app.login_ui_mut().qr = crate::state::QrState::Idle;
    cx.notify();
}

pub fn request(f: &RegisterForm, cx: &gpui::App) -> Option<RegisterRequest> {
    let date = f.date()??;
    let promo = f.meta.and_then(|m| m.promo_email).filter(|p| p.required).map(|_| f.promo);
    Some(RegisterRequest {
        email: f.email.read(cx).value().to_string(),
        username: f.username.read(cx).value().to_string(),
        global_name: f.global_name.read(cx).value().to_string(),
        password: f.password.read(cx).value().to_string(),
        date_of_birth: dob_string(date),
        consent: f.consent,
        promotional_email_opt_in: promo,
    })
}

fn focus_first_error<H: LoginHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let Some(f) = app.login_ui().register.as_ref() else { return };
    let Some(key) = first_error_field(f.api.iter().map(|(k, _)| k.as_str())) else { return };
    let target = match key {
        "email" | "phone" => &f.email,
        "username" => &f.username,
        "global_name" => &f.global_name,
        _ => &f.password,
    };
    target.clone().update(cx, |s, cx| s.focus(window, cx));
}

pub fn submit<H: LoginHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    let Some(f) = app.login_ui_mut().register.as_mut() else { return };
    if f.meta.is_none() || f.busy || f.rate_limited() {
        return;
    }
    let date_ok = matches!(f.date(), Some(Some(_)));
    let miss = missing(
        &f.email.read(cx).value(),
        &f.username.read(cx).value(),
        &f.password.read(cx).value(),
        date_ok,
    );
    f.missing = miss;
    if miss.any() || !f.consent {
        cx.notify();
        return;
    }
    let Some(req) = request(f, cx) else { return };
    f.busy = true;
    f.api.clear();
    f.message = None;
    let fut = app.backend().register(req);
    cx.notify();
    cx.spawn_in(window, async move |this, cx| {
        let res = fut.await;
        let _ = this.update_in(cx, |this, window, cx| {
            match res {
                Ok(Ok(ready)) => {
                    this.login_ui_mut().register = None;
                    clear_underage();
                    this.finish_login(ready, cx);
                }
                Ok(Err(fail)) => {
                    let underage = matches!(&fail, RegisterFailure::Fields(list) if list.iter().any(|(k, _)| k == "date_of_birth"));
                    if underage {
                        mark_underage();
                    }
                    if let Some(f) = this.login_ui_mut().register.as_mut() {
                        f.busy = false;
                        f.apply_failure(fail);
                    }
                    focus_first_error(this, window, cx);
                }
                Err(e) => {
                    if let Some(f) = this.login_ui_mut().register.as_mut() {
                        f.busy = false;
                        f.message = Some(e.0.into());
                    }
                }
            }
            cx.notify();
        });
    })
    .detach();
}

pub fn action<H: LoginHost>(app: &mut H, action: RegisterAction, window: &mut Window, cx: &mut Context<H>) {
    match action {
        RegisterAction::Open => open(app, window, cx),
        RegisterAction::Close => close(app, window, cx),
        RegisterAction::Submit => submit(app, window, cx),
        RegisterAction::LearnMore => cx.open_url(AGE_GATE_ARTICLE),
        RegisterAction::BirthdaySubmit => submit_birthday(app, cx),
        RegisterAction::BirthdayBack => {
            app.login_ui_mut().birthday = None;
            app.login_mut().account = None;
            cx.notify();
        }
        RegisterAction::ToggleConsent | RegisterAction::TogglePromo => {
            let Some(f) = app.login_ui_mut().register.as_mut() else { return };
            if action == RegisterAction::ToggleConsent {
                f.consent = !f.consent;
            } else {
                f.promo = !f.promo;
            }
            cx.notify();
        }
        RegisterAction::OpenDob(_) | RegisterAction::PickDob(..) | RegisterAction::TypeDob(..) => dob_action(app, action, window, cx),
    }
}

fn dob_changed<H: LoginHost>(app: &mut H) {
    if let Some(f) = app.login_ui_mut().register.as_mut() {
        if let Some(Some(_)) = f.date() {
            f.missing.dob = false;
        }
        f.clear_api("date_of_birth");
    } else if let Some(g) = app.login_ui_mut().birthday.as_mut() {
        g.error = None;
    }
}

fn active_dob<H: LoginHost>(app: &mut H) -> Option<&mut Dob> {
    let ui = app.login_ui_mut();
    match ui.register.as_mut() {
        Some(f) => Some(&mut f.dob),
        None => ui.birthday.as_mut().map(|g| &mut g.dob),
    }
}

fn dob_action<H: LoginHost>(app: &mut H, action: RegisterAction, window: &mut Window, cx: &mut Context<H>) {
    let Some(dob) = active_dob(app) else { return };
    let before = dob.date();
    match action {
        RegisterAction::OpenDob(part) => {
            dob.open = if dob.open == Some(part) { None } else { Some(part) };
            window.focus(dob.handle(part));
        }
        RegisterAction::PickDob(part, v) => {
            dob.set(part, v);
            let order = dob_order(phoenix_i18n::locale());
            let next = order.iter().position(|p| *p == part).and_then(|i| order.get(i + 1)).copied();
            dob.open = next;
            if let Some(n) = next {
                window.focus(dob.handle(n));
            }
        }
        RegisterAction::TypeDob(part, ch) => {
            let now = Instant::now();
            dob.typed = push_typed(&dob.typed, dob.typed_at, now, ch);
            dob.typed_at = Some(now);
            let opts: Vec<(i32, String)> = options(part).into_iter().map(|v| (v, option_label(part, v).to_string())).collect();
            if let Some(v) = typeahead_match(&opts, &dob.typed) {
                dob.set(part, v);
                if dob.open == Some(part)
                    && let Some(ix) = opts.iter().position(|(o, _)| *o == v)
                {
                    dob.scroll.scroll_to_item(ix);
                }
            }
        }
        _ => return,
    }
    let changed = active_dob(app).is_some_and(|d| d.date() != before);
    if changed {
        dob_changed(app);
    }
    cx.notify();
}

pub fn submit_birthday<H: LoginHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(g) = app.login_ui_mut().birthday.as_mut() else { return };
    if g.busy {
        return;
    }
    let Some(Some(date)) = g.dob.date() else {
        g.error = Some(phoenix_i18n::t!("register.invalid_dob"));
        cx.notify();
        return;
    };
    g.busy = true;
    g.error = None;
    let fut = app.backend().submit_birthday(dob_string(date));
    cx.notify();
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |this, cx| {
            match res {
                Ok(ready) => {
                    this.login_ui_mut().birthday = None;
                    this.login_mut().account = None;
                    this.finish_login(ready, cx);
                }
                Err(e) => {
                    if let Some(g) = this.login_ui_mut().birthday.as_mut() {
                        g.busy = false;
                        g.error = Some(if e.0.is_empty() { phoenix_i18n::t!("register.birthday_failed") } else { e.0.into() });
                    }
                }
            }
            cx.notify();
        });
    })
    .detach();
}

fn plain_label(text: SharedString) -> impl IntoElement {
    div()
        .mb(z(8.))
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_STRONG)))
        .child(text)
}

fn hint(text: SharedString, color: usize) -> gpui::Div {
    div().mt(z(8.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(color))).child(text)
}

fn month_name(m: i32) -> SharedString {
    phoenix_i18n::t(&format!("register.month_{m}"), &[])
}

fn option_label(part: DobPart, v: i32) -> SharedString {
    match part {
        DobPart::Month => month_name(v),
        _ => SharedString::from(v.to_string()),
    }
}

fn options(part: DobPart) -> Vec<i32> {
    match part {
        DobPart::Day => (1..=DAYS as i32).collect(),
        DobPart::Month => (1..=12).collect(),
        DobPart::Year => year_options(chrono::Local::now().year()),
    }
}

fn dob_select<H: LoginHost>(f: &Dob, part: DobPart, cx: &mut Context<H>) -> AnyElement {
    let value = f.value(part);
    let open = f.open == Some(part);
    let shown: SharedString = value.map_or_else(|| phoenix_i18n::t(part.key(), &[]), |v| option_label(part, v));
    let field = div()
        .id(SharedString::from(format!("register-dob-{}", part.slug())))
        .h(z(40.))
        .pl(z(12.))
        .flex()
        .items_center()
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(if open { idx::INPUT_BORDER_ACTIVE } else { idx::INPUT_BORDER_DEFAULT })))
        .hover(|s| s.border_color(c(tok(idx::INPUT_BORDER_HOVER))))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .cursor_pointer()
        .track_focus(f.handle(part))
        .on_key_down(cx.listener(move |a, ev: &KeyDownEvent, w, cx| {
            let ks = &ev.keystroke;
            if ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform {
                return;
            }
            let Some(ch) = ks.key_char.as_deref().and_then(|t| t.chars().next()).filter(char::is_ascii_alphanumeric) else { return };
            a.login_action(LoginAction::Register(RegisterAction::TypeDob(part, ch)), w, cx);
            cx.stop_propagation();
        }))
        .on_click(cx.listener(move |a, _, w, cx| a.login_action(LoginAction::Register(RegisterAction::OpenDob(part)), w, cx)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(if value.is_some() { idx::TEXT_STRONG } else { idx::INPUT_PLACEHOLDER_TEXT_DEFAULT })))
                .child(shown),
        )
        .child(
            div()
                .w(z(36.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .pr(z(4.))
                .child(gpui::svg().path("icons/chevron.svg").size(z(20.)).text_color(c(tok(idx::TEXT_STRONG)))),
        );
    let list = open.then(|| {
        let rows = options(part).into_iter().map(|v| {
            let selected = value == Some(v);
            div()
                .id(SharedString::from(format!("register-dob-{}-{v}", part.slug())))
                .h(z(OPTION_H))
                .flex_none()
                .px(z(12.))
                .flex()
                .items_center()
                .rounded(z(4.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_STRONG)))
                .when(selected, |d| d.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                .cursor_pointer()
                .on_click(cx.listener(move |a, _, w, cx| a.login_action(LoginAction::Register(RegisterAction::PickDob(part, v)), w, cx)))
                .child(option_label(part, v))
        });
        div()
            .absolute()
            .bottom_full()
            .left_0()
            .right_0()
            .mb(z(4.))
            .occlude()
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
            .p(z(4.))
            .child(
                div()
                    .id(SharedString::from(format!("register-dob-{}-list", part.slug())))
                    .track_scroll(&f.scroll)
                    .max_h(z(OPTION_H * VISIBLE_OPTIONS as f32))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
    });
    div().relative().child(field).children(list).into_any_element()
}

fn dob_field<H: LoginHost>(f: &RegisterForm, cx: &mut Context<H>) -> AnyElement {
    let error = match f.date() {
        Some(None) => Some(phoenix_i18n::t!("register.invalid_dob").to_string()),
        _ if f.missing.dob => Some(phoenix_i18n::t!("register.required").to_string()),
        _ => f.api_error("date_of_birth"),
    };
    div()
        .mt(z(20.))
        .mb(z(20.))
        .flex()
        .flex_col()
        .child(label(phoenix_i18n::t!("register.birthday")))
        .child(dob_inputs(&f.dob, cx))
        .children(error_line(error.as_deref()))
        .into_any_element()
}

fn dob_inputs<H: LoginHost>(f: &Dob, cx: &mut Context<H>) -> gpui::Div {
    let inputs = dob_order(phoenix_i18n::locale()).map(|part| {
        let cell = div().child(dob_select(f, part, cx));
        match part {
            DobPart::Month => cell.w(gpui::relative(0.35)),
            DobPart::Day => cell.w(gpui::relative(0.30)).min_w(z(86.)),
            DobPart::Year => cell.w(gpui::relative(0.30)).min_w(z(102.)),
        }
    });
    div().mb(z(4.)).w_full().flex().justify_between().children(inputs)
}

pub fn birthday_modal<H: LoginHost>(g: &BirthdayGate, cx: &mut Context<H>) -> AnyElement {
    let body = phoenix_i18n::t!("register.birthday_body");
    let why = phoenix_i18n::t!("register.birthday_why");
    let full = format!("{body}{why}");
    let range = body.len()..full.len();
    let styled = StyledText::new(full).with_highlights([(range.clone(), HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() })]);
    let text = InteractiveText::new("register-birthday-why", styled).on_click(vec![range], |_, _, cx| cx.open_url(AGE_GATE_ARTICLE));
    let submit = button("register-birthday-submit", if g.busy { SharedString::from("…") } else { phoenix_i18n::t!("register.birthday_submit") }, BtnKind::Primary)
        .w_full()
        .when(g.busy, |b| b.opacity(0.5).cursor_not_allowed())
        .when(!g.busy, |b| b.on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Register(RegisterAction::BirthdaySubmit), w, cx))));
    card()
        .id("register-birthday")
        .w(z(480.))
        .p(z(32.))
        .flex()
        .flex_col()
        .child(
            div()
                .mb(z(8.))
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .text_center()
                .child(phoenix_i18n::t!("register.birthday_title")),
        )
        .child(div().mb(z(20.)).text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_DEFAULT))).text_center().child(text))
        .child(label(phoenix_i18n::t!("register.birthday")))
        .child(dob_inputs(&g.dob, cx))
        .children(error_line(g.error.as_deref()))
        .child(div().mt(z(20.)).child(submit))
        .child(
            div()
                .mt(z(20.))
                .flex()
                .child(text_link("register-birthday-back", phoenix_i18n::t!("register.birthday_back")).on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Register(RegisterAction::BirthdayBack), w, cx)))),
        )
        .into_any_element()
}

fn linked(id: &'static str, parts: [SharedString; 5]) -> AnyElement {
    let [a, terms, b, privacy, end] = parts;
    let full = format!("{a}{terms}{b}{privacy}{end}");
    let t0 = a.len();
    let t1 = t0 + terms.len();
    let p0 = t1 + b.len();
    let p1 = p0 + privacy.len();
    let style = HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let styled = StyledText::new(full).with_highlights([(t0..t1, style), (p0..p1, style)]);
    InteractiveText::new(id, styled)
        .on_click(vec![t0..t1, p0..p1], |i, _, cx| cx.open_url(if i == 0 { TOS_LINK } else { PRIVACY_LINK }))
        .into_any_element()
}

fn consent_block<H: LoginHost>(f: &RegisterForm, cx: &mut Context<H>) -> AnyElement {
    let required = f.meta.is_some_and(|m| m.consent_required);
    if required {
        let text = linked(
            "register-consent-text",
            [
                phoenix_i18n::t!("register.consent_a"),
                phoenix_i18n::t!("register.terms"),
                phoenix_i18n::t!("register.consent_b"),
                phoenix_i18n::t!("register.privacy"),
                phoenix_i18n::t!("register.consent_c"),
            ],
        );
        div()
            .mt(z(8.))
            .mb(z(8.))
            .child(
                checkbox_option_el("register-consent", div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_SUBTLE))).child(text).into_any_element(), f.consent)
                    .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Register(RegisterAction::ToggleConsent), w, cx))),
            )
            .into_any_element()
    } else {
        let text = linked(
            "register-consent-sub",
            [
                phoenix_i18n::t!("register.subtext_a"),
                phoenix_i18n::t!("register.terms"),
                phoenix_i18n::t!("register.subtext_b"),
                phoenix_i18n::t!("register.privacy"),
                phoenix_i18n::t!("register.subtext_c"),
            ],
        );
        div().mt(z(8.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_SUBTLE))).child(text).into_any_element()
    }
}

fn promo_block<H: LoginHost>(f: &RegisterForm, cx: &mut Context<H>) -> Option<AnyElement> {
    f.meta.and_then(|m| m.promo_email).filter(|p| p.required)?;
    let text = div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_SUBTLE))).child(phoenix_i18n::t!("register.promo"));
    Some(
        div()
            .mt(z(8.))
            .child(
                checkbox_option_el("register-promo", text.into_any_element(), f.promo)
                    .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Register(RegisterAction::TogglePromo), w, cx))),
            )
            .into_any_element(),
    )
}

fn text_field(state: &Entity<InputState>, error: Option<&str>, trailing: Option<AnyElement>, window: &Window, cx: &gpui::App) -> AnyElement {
    let h = if trailing.is_some() { 40. } else { 44. };
    let pad = if trailing.is_some() { 12. } else { 10. };
    div().flex().flex_col().child(field(state, h, pad, error.is_some(), trailing, window, cx)).children(error_line(error)).into_any_element()
}

fn reveal<H: LoginHost>(revealed: bool, cx: &mut Context<H>) -> AnyElement {
    div()
        .id("register-reveal")
        .size(z(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(4.))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .on_click(cx.listener(|a, _, w, cx| {
            let Some(f) = a.login_ui_mut().register.as_mut() else { return };
            f.reveal = !f.reveal;
            let masked = !f.reveal;
            f.password.update(cx, |s, cx| s.set_masked(masked, w, cx));
            cx.notify();
        }))
        .child(gpui::svg().path(phoenix_theme::icons::path(if revealed { "eye-slash" } else { "eye" })).size(z(16.)).text_color(c(tok(idx::TEXT_STRONG))))
        .into_any_element()
}

pub fn underage_page<H: LoginHost>(min_age: Option<u32>, cx: &mut Context<H>) -> AnyElement {
    let reason = match min_age {
        Some(age) => phoenix_i18n::t!("register.underage_min", age = age),
        None => phoenix_i18n::t!("register.underage_country"),
    };
    let learn = button("register-learn-more", phoenix_i18n::t!("register.learn_more"), BtnKind::Primary)
        .w_full()
        .gap(z(4.))
        .child(gpui::svg().path(phoenix_theme::icons::path("link-external")).flex_none().size(z(16.)).text_color(gpui::white()))
        .on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Register(RegisterAction::LearnMore), w, cx)));
    card()
        .id("register-underage")
        .w(z(480.))
        .p(z(32.))
        .flex()
        .flex_col()
        .child(
            div()
                .mb(z(8.))
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(phoenix_i18n::t!("register.underage_title")),
        )
        .child(
            div()
                .mb(z(24.))
                .text_size(z(16.))
                .line_height(z(20.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(phoenix_i18n::t!("register.underage_body", message = reason)),
        )
        .child(learn)
        .into_any_element()
}

pub fn render<H: LoginHost>(f: &RegisterForm, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    if is_underage_anonymous() || f.api_error("date_of_birth").is_some() {
        return underage_page(f.meta.and_then(|m| m.minimum_age), cx);
    }
    let req = phoenix_i18n::t!("register.required").to_string();
    let email_err = if f.missing.email { Some(req.clone()) } else { f.api_error("email").or_else(|| f.api_error("phone")) };
    let user_err = if f.missing.username { Some(req.clone()) } else { f.api_error("username") };
    let pass_err = if f.missing.password { Some(req.clone()) } else { f.api_error("password") };
    let name_err = f.api_error("global_name");
    let name_focused = f.global_name.read(cx).focus_handle(cx).is_focused(window);
    let user_focused = f.username.read(cx).focus_handle(cx).is_focused(window);
    let username = f.username.read(cx).value().to_string();
    let local = (!username.is_empty()).then(|| username_error(&username)).flatten();
    let user_hint = (user_focused || local.is_some()).then(|| match &local {
        Some(e) => hint(e.clone(), idx::TEXT_FEEDBACK_CRITICAL),
        None => hint(phoenix_i18n::t!("register.username_hint"), idx::TEXT_DEFAULT),
    });
    let enabled = can_submit(f.meta.is_some(), f.consent, f.rate_limited());
    let submit = button("register-submit", if f.busy { SharedString::from("…") } else { phoenix_i18n::t!("register.submit") }, BtnKind::Primary)
        .w_full()
        .when(!enabled, |b| b.opacity(0.5).cursor_not_allowed())
        .when(enabled, |b| b.on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Register(RegisterAction::Submit), w, cx))));
    let needs_consent = !f.consent && f.meta.is_some_and(|m| m.consent_required);
    let submit = div()
        .id("register-submit-wrap")
        .when(needs_consent, |d| d.tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("register.consent_tooltip"))))
        .child(submit);
    let message = f.message.clone().map(|m| div().mt(z(20.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))).child(m));
    let body = div()
        .mt(z(20.))
        .flex()
        .flex_col()
        .child(div().mb(z(20.)).flex().flex_col().child(label(phoenix_i18n::t!("register.email"))).child(text_field(&f.email, email_err.as_deref(), None, window, cx)))
        .child(
            div()
                .mb(z(if name_focused { 8. } else { 20. }))
                .flex()
                .flex_col()
                .child(plain_label(phoenix_i18n::t!("register.display_name")))
                .child(text_field(&f.global_name, name_err.as_deref(), None, window, cx)),
        )
        .when(name_focused, |d| d.child(div().mb(z(20.)).child(hint(phoenix_i18n::t!("register.display_name_hint"), idx::TEXT_DEFAULT).mt(z(0.)))))
        .child(
            div()
                .mb(z(if user_hint.is_some() { 8. } else { 20. }))
                .flex()
                .flex_col()
                .child(label(phoenix_i18n::t!("register.username")))
                .child(text_field(&f.username, user_err.as_deref(), None, window, cx)),
        )
        .children(user_hint.map(|h| div().mb(z(20.)).child(h.mt(z(0.)))))
        .child(div().flex().flex_col().child(label(phoenix_i18n::t!("register.password"))).child(text_field(&f.password, pass_err.as_deref(), Some(reveal(f.reveal, cx)), window, cx)))
        .child(dob_field(f, cx))
        .children(promo_block(f, cx))
        .child(consent_block(f, cx))
        .child(div().mt(z(20.)).child(submit))
        .children(message)
        .child(
            div()
                .mt(z(20.))
                .flex()
                .child(text_link("register-login", phoenix_i18n::t!("register.have_account")).on_click(cx.listener(|a, _, w, cx| a.login_action(LoginAction::Register(RegisterAction::Close), w, cx)))),
        );
    card()
        .id("register-card")
        .w(z(480.))
        .p(z(32.))
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .text_center()
                .child(phoenix_i18n::t!("register.title")),
        )
        .child(body)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dob_fields_follow_the_locale_date_order() {
        assert_eq!(dob_order("en-US"), [DobPart::Month, DobPart::Day, DobPart::Year]);
        assert_eq!(dob_order("fr"), [DobPart::Day, DobPart::Month, DobPart::Year]);
        assert_eq!(dob_order("ja"), [DobPart::Year, DobPart::Month, DobPart::Day]);
    }

    #[test]
    fn years_go_back_one_hundred_years_from_now() {
        let y = year_options(2026);
        assert_eq!((y.len(), y[0], y[100]), (101, 2026, 1926));
    }

    #[test]
    fn dob_is_parsed_like_moment_strict_dd_mm_yyyy() {
        assert_eq!(dob_date(Some(1), Some(2), None), None);
        assert_eq!(dob_date(Some(31), Some(2), Some(2000)), Some(None));
        assert_eq!(dob_date(Some(29), Some(2), Some(2000)), Some(chrono::NaiveDate::from_ymd_opt(2000, 2, 29)));
        assert_eq!(dob_date(Some(29), Some(2), Some(2001)), Some(None));
        assert_eq!(dob_string(chrono::NaiveDate::from_ymd_opt(2001, 3, 4).unwrap()), "2001-03-04");
    }

    #[test]
    fn username_rules_match_attempt_username() {
        assert_eq!(username_error("phoenix_user.1"), None);
        assert_eq!(username_error("ab"), None);
        assert!(username_error("a").is_some());
        assert!(username_error(&"a".repeat(33)).is_some());
        assert_eq!(username_error(&"a".repeat(32)), None);
        assert_eq!(username_error("bad name"), Some(phoenix_i18n::t!("register.username_hint")));
        assert_eq!(username_error("a..b"), Some(phoenix_i18n::t!("register.username_dots")));
        assert_eq!(username_error("é..a"), Some(phoenix_i18n::t!("register.username_hint")));
    }

    #[test]
    fn api_errors_are_joined_without_trailing_dots() {
        assert_eq!(join_errors(&["Too short.".into(), "Too common.".into()]), "Too short. Too common");
        assert_eq!(join_errors(&["Email is already registered.".into()]), "Email is already registered");
    }

    #[test]
    fn submit_checks_required_fields_and_consent() {
        let m = missing("", "name", "", true);
        assert!(m.any() && m.email && m.password && !m.username && !m.dob);
        assert!(!missing("a@b.c", "name", "pw", true).any());
        assert!(missing("a@b.c", "name", "pw", false).dob);
        assert!(!can_submit(false, true, false));
        assert!(!can_submit(true, false, false));
        assert!(!can_submit(true, true, true));
        assert!(can_submit(true, true, false));
    }

    #[test]
    fn underage_lock_lasts_two_hours() {
        let now = Instant::now();
        assert!(!underage_locked_at(None, now));
        assert!(underage_locked_at(Some(now), now));
        assert!(underage_locked_at(Some(now), now + Duration::from_secs(2 * 3600 - 1)));
        assert!(!underage_locked_at(Some(now), now + UNDERAGE_LOCK));
    }

    #[test]
    fn failures_land_on_their_fields() {
        let mut api = Vec::new();
        merge_fields(&mut api, vec![("email".into(), "Taken.".into()), ("password".into(), "Short.".into()), ("email".into(), "Invalid.".into())]);
        assert_eq!(api.len(), 2);
        assert_eq!(join_errors(&api[0].1), "Taken. Invalid");
        assert!(LocationMetadata::default().consent_required);
    }
}
