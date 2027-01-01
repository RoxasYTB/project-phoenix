use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Entity, FontWeight, HighlightStyle, InteractiveText, IntoElement, ParentElement, SharedString, StyledText, Subscription, Window, div, prelude::*};
use gpui_component::input::{Input, InputEvent, InputState};
use phoenix_backend::backend::Backend;
use phoenix_backend::guard::GuardedWrite;
use phoenix_host::AppHost;
use phoenix_model::{Id, ImageRef};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button};
use serde_json::Value;

use crate::card::{card, close_action};
use crate::fields::field_label;
use crate::slot;

pub const WIDTH: f32 = 440.;
pub const RESEND_EVERY: Duration = Duration::from_secs(1);
const TERMS_URL: &str = "https://discord.com/terms";
const PRIVACY_URL: &str = "https://discord.com/privacy";

static OPENED: AtomicU64 = AtomicU64::new(1);

pub trait HubJoinHost: AppHost {
    fn enter_hub(&mut self, guild: Id, cx: &mut Context<Self>);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Email,
    Select,
    School,
    Pin,
    Waitlist,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct School {
    pub id: u64,
    pub name: String,
    pub icon: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Pin,
    School,
    Only(u64),
    Select(Vec<School>),
}

pub fn next_step(reply: &Value) -> Next {
    let schools: Vec<School> = reply["guilds_info"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| {
            Some(School {
                id: snowflake(&g["id"])?,
                name: g["name"].as_str().unwrap_or_default().to_owned(),
                icon: g["icon"].as_str().map(str::to_owned),
            })
        })
        .collect();
    match schools.len() {
        0 if reply["has_matching_guild"] == true => Next::Pin,
        0 => Next::School,
        1 => Next::Only(schools[0].id),
        _ => Next::Select(schools),
    }
}

fn snowflake(v: &Value) -> Option<u64> {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_u64())
}

pub fn matches(query: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    let mut rest = name.chars();
    query.to_lowercase().chars().all(|q| rest.any(|n| n == q))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    Lookup,
    Chosen(u64),
    Waitlist,
    Code,
    Resend,
}

pub struct State {
    pub token: u64,
    pub account: Id,
    pub step: Step,
    pub back: Step,
    pub email: String,
    pub school: String,
    pub guild: Option<u64>,
    pub schools: Vec<School>,
    pub busy: bool,
    pub picking: Option<u64>,
    pub error: Option<SharedString>,
    pub resent: Option<Instant>,
    pub input: Option<Entity<InputState>>,
    pub enter: Option<Subscription>,
}

impl State {
    pub fn new(account: Id) -> Self {
        Self {
            token: OPENED.fetch_add(1, Ordering::Relaxed),
            account,
            step: Step::Email,
            back: Step::Email,
            email: String::new(),
            school: String::new(),
            guild: None,
            schools: Vec::new(),
            busy: false,
            picking: None,
            error: None,
            resent: None,
            input: None,
            enter: None,
        }
    }

    pub fn goto(&mut self, step: Step) {
        self.step = step;
        self.busy = false;
        self.picking = None;
        self.error = None;
        self.input = None;
        self.enter = None;
    }
}

pub fn prepare<H: HubJoinHost>(s: &mut State, window: &mut Window, cx: &mut Context<H>) {
    if s.input.is_some() || s.step == Step::Waitlist {
        return;
    }
    let placeholder = match s.step {
        Step::Email => phoenix_i18n::t!("discovery.hub.email_placeholder"),
        Step::Select => phoenix_i18n::t!("discovery.search"),
        Step::School => phoenix_i18n::t!("discovery.hub.school_placeholder"),
        Step::Pin | Step::Waitlist => SharedString::default(),
    };
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
    input.update(cx, |i, cx| i.focus(window, cx));
    s.enter = Some(cx.subscribe_in(&input, window, |a, _, ev: &InputEvent, _, cx| {
        match ev {
            InputEvent::PressEnter { .. } => submit(a, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        }
    }));
    s.input = Some(input);
}

pub fn submit<H: HubJoinHost>(app: &mut H, cx: &mut Context<H>) {
    let Some((step, value)) = slot::with(|s: &mut State| {
        let value = s.input.as_ref().map(|i| i.read(cx).value().trim().to_string()).unwrap_or_default();
        (s.step, value)
    }) else {
        return;
    };
    if value.is_empty() {
        return;
    }
    let request = match step {
        Step::Email => Request::Lookup,
        Step::School => Request::Waitlist,
        Step::Pin => Request::Code,
        Step::Select | Step::Waitlist => return,
    };
    start(app, request, value, cx);
}

fn start<H: HubJoinHost>(app: &mut H, request: Request, value: String, cx: &mut Context<H>) {
    let me = app.me().id;
    let picked = slot::with(|s: &mut State| {
        if s.account != me {
            return Some(None);
        }
        if s.busy {
            return None;
        }
        let write = match request {
            Request::Lookup => {
                s.email = value;
                s.guild = None;
                GuardedWrite::hub_email_send(&s.email, None)
            }
            Request::Chosen(id) => {
                s.picking = Some(id);
                GuardedWrite::hub_email_send(&s.email, Some(id))
            }
            Request::Waitlist => {
                s.school = value;
                GuardedWrite::hub_waitlist(&s.email, &s.school)
            }
            Request::Code => GuardedWrite::hub_email_code(&value, s.guild, &s.email),
            Request::Resend => {
                if s.resent.is_some_and(|t| t.elapsed() < RESEND_EVERY) {
                    return None;
                }
                s.resent = Some(Instant::now());
                GuardedWrite::hub_email_send(&s.email, s.guild)
            }
        };
        s.busy = true;
        s.error = None;
        Some(Some((s.token, write)))
    })
    .flatten();
    match picked {
        Some(Some((token, write))) => send(app, token, request, write, cx),
        Some(None) => app.close_modal(cx),
        None => {}
    }
    cx.notify();
}

fn send<H: HubJoinHost>(app: &mut H, token: u64, request: Request, write: GuardedWrite, cx: &mut Context<H>) {
    let reply = app.backend().guarded_json(write);
    phoenix_host::for_account(app, reply, cx, move |a, res, cx| {
        if slot::with(|s: &mut State| s.token) != Some(token) {
            return;
        }
        match res {
            Err(e) => {
                slot::with(|s: &mut State| {
                    s.busy = false;
                    s.picking = None;
                    s.error = Some(crate::app_install::error_text(&e.0));
                });
            }
            Ok(v) => answered(a, token, request, &v, cx),
        }
        cx.notify();
    });
}

fn answered<H: HubJoinHost>(app: &mut H, token: u64, request: Request, reply: &Value, cx: &mut Context<H>) {
    match request {
        Request::Lookup => match next_step(reply) {
            Next::Pin => {
                slot::with(|s: &mut State| s.goto(Step::Pin));
            }
            Next::School => {
                slot::with(|s: &mut State| {
                    s.back = Step::Email;
                    s.goto(Step::School);
                });
            }
            Next::Only(id) => {
                let write = slot::with(|s: &mut State| GuardedWrite::hub_email_send(&s.email, Some(id)));
                if let Some(write) = write {
                    send(app, token, Request::Chosen(id), write, cx);
                }
            }
            Next::Select(schools) => {
                slot::with(|s: &mut State| {
                    s.schools = schools;
                    s.goto(Step::Select);
                });
            }
        },
        Request::Chosen(id) => {
            slot::with(|s: &mut State| {
                s.guild = Some(id);
                s.goto(Step::Pin);
            });
        }
        Request::Waitlist => {
            slot::with(|s: &mut State| s.goto(Step::Waitlist));
        }
        Request::Code => match snowflake(&reply["guild"]["id"]) {
            Some(guild) => {
                app.close_modal(cx);
                app.enter_hub(Id(guild), cx);
            }
            None => {
                slot::with(|s: &mut State| s.busy = false);
            }
        },
        Request::Resend => {
            slot::with(|s: &mut State| s.busy = false);
        }
    }
}

fn change<H: HubJoinHost>(cx: &mut Context<H>, f: impl FnOnce(&mut State)) {
    slot::with(f);
    cx.notify();
}

fn label(t: SharedString, color: usize, size: f32, line: f32) -> gpui::Div {
    div().text_size(z(size)).line_height(z(line)).text_color(c(tok(color))).child(t)
}

fn link<H: HubJoinHost>(id: &'static str, t: SharedString, cx: &mut Context<H>, run: fn(&mut H, &mut Context<H>)) -> gpui::Stateful<gpui::Div> {
    let spoken = t.clone();
    phoenix_ui_kit::a11y::named(div().id(id), gpui::Role::Link, || spoken)
        .debug_selector(move || id.into())
        .text_color(c(tok(idx::TEXT_LINK)))
        .cursor_pointer()
        .hover(|d| d.underline())
        .child(t)
        .on_click(cx.listener(move |a, _, _, cx| run(a, cx)))
}

fn waitlist_link<H: HubJoinHost>(cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    link("hub-waitlist", phoenix_i18n::t!("discovery.hub.waitlist_link"), cx, |_, cx| {
        change(cx, |s| {
            if !s.busy {
                s.back = s.step;
                s.goto(Step::School);
            }
        })
    })
}

fn error_row(t: SharedString) -> gpui::Div {
    div()
        .debug_selector(|| "hub-error".into())
        .mt(z(8.))
        .flex()
        .items_center()
        .gap(z(4.))
        .child(gpui::svg().path(phoenix_theme::icons::path("settings/circle-error")).size(z(16.)).flex_none().text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL))))
        .child(div().flex_1().min_w_0().child(label(t, idx::TEXT_FEEDBACK_CRITICAL, 12., 16.)))
}

fn input_box(input: &Entity<InputState>, name: SharedString) -> gpui::Div {
    div()
        .debug_selector(|| "hub-input".into())
        .h(z(40.))
        .px(z(12.))
        .rounded(z(8.))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .flex()
        .items_center()
        .text_size(z(16.))
        .child(div().flex_1().min_w_0().child(Input::new(input).aria_label(name).appearance(false).bordered(false).px(z(0.)).text_size(z(16.)).line_height(z(20.))))
}

fn field(s: &State, name: SharedString) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .child(field_label(name.clone(), false))
        .children(s.input.as_ref().map(|i| input_box(i, name)))
        .children(s.error.clone().map(error_row))
}

fn legal() -> AnyElement {
    let terms = phoenix_i18n::t!("discovery.hub.terms");
    let privacy = phoenix_i18n::t!("discovery.hub.privacy");
    let text = phoenix_i18n::t!("discovery.hub.legal", terms = terms, privacy = privacy);
    let mut links: Vec<(std::ops::Range<usize>, &'static str)> = [(terms, TERMS_URL), (privacy, PRIVACY_URL)]
        .into_iter()
        .filter_map(|(l, url)| text.find(&*l).map(|i| (i..i + l.len(), url)))
        .collect();
    links.sort_by_key(|(r, _)| r.start);
    let style = HighlightStyle { color: Some(c(tok(idx::TEXT_LINK))), ..Default::default() };
    let styled = StyledText::new(text).with_highlights(links.iter().map(|(r, _)| (r.clone(), style)).collect::<Vec<_>>());
    let ranges = links.iter().map(|(r, _)| r.clone()).collect();
    let urls: Vec<&'static str> = links.iter().map(|(_, u)| *u).collect();
    div()
        .text_size(z(12.))
        .line_height(z(16.))
        .text_color(c(tok(idx::TEXT_MUTED)))
        .child(InteractiveText::new("hub-legal", styled).on_click(ranges, move |n, _, cx| {
            if let Some(url) = urls.get(n) {
                cx.open_url(url);
            }
        }))
        .into_any_element()
}

fn school_row<H: HubJoinHost>(n: usize, school: &School, picking: bool, cx: &mut Context<H>) -> AnyElement {
    let id = school.id;
    let spoken: SharedString = school.name.clone().into();
    let icon = school.icon.as_ref().map(|h| ImageRef::Url(format!("{}/icons/{id}/{h}.png?size=80", phoenix_api::models::CDN_BASE).into()));
    phoenix_ui_kit::a11y::named(div().id(("hub-school", n)), gpui::Role::Button, || spoken.clone())
        .debug_selector(move || format!("hub-school-{n}"))
        .flex_none()
        .h(z(56.))
        .px(z(8.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .gap(z(12.))
        .cursor_pointer()
        .hover(|d| d.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .child(div().flex_none().size(z(40.)).child(phoenix_ui_kit::guild_icon::guild_icon(icon.as_ref(), &school.name, 40.)))
        .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(label(spoken.clone(), idx::TEXT_STRONG, 16., 20.)))
        .child(if picking {
            label("…".into(), idx::TEXT_MUTED, 16., 20.).into_any_element()
        } else {
            gpui::svg().path(phoenix_theme::icons::path("chevron-right")).size(z(16.)).flex_none().text_color(c(tok(idx::TEXT_MUTED))).into_any_element()
        })
        .on_click(cx.listener(move |a, _, _, cx| start(a, Request::Chosen(id), String::new(), cx)))
        .into_any_element()
}

fn select_body<H: HubJoinHost>(s: &State, cx: &mut Context<H>) -> gpui::Div {
    let query = s.input.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default();
    let found: Vec<(usize, &School)> = s.schools.iter().enumerate().filter(|(_, g)| matches(&query, &g.name)).collect();
    let body = div()
        .flex()
        .flex_col()
        .gap(z(12.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(z(4.))
                .child(label(phoenix_i18n::t!("discovery.hub.select_missing"), idx::TEXT_SUBTLE, 14., 18.))
                .child(div().text_size(z(14.)).line_height(z(18.)).child(waitlist_link(cx))),
        )
        .children(s.input.as_ref().map(|i| input_box(i, phoenix_i18n::t!("discovery.search"))))
        .children(s.error.clone().map(error_row));
    if found.is_empty() {
        body.child(div().py(z(24.)).flex().flex_col().items_center().gap(z(8.)).font_weight(FontWeight::SEMIBOLD).child(label(phoenix_i18n::t!("discovery.hub.no_match"), idx::TEXT_STRONG, 20., 24.)))
    } else {
        let rows: Vec<AnyElement> = found.into_iter().map(|(n, g)| school_row(n, g, s.picking == Some(g.id), cx)).collect();
        body.child(div().flex().flex_col().gap(z(4.)).children(rows))
    }
}

fn action<H: HubJoinHost>(id: &'static str, t: SharedString, kind: BtnKind, busy: bool, cx: &mut Context<H>, run: fn(&mut H, &mut Context<H>)) -> gpui::Stateful<gpui::Div> {
    let b = button(id, t, kind).debug_selector(move || id.into());
    let b = if kind == BtnKind::Secondary { b.flex_none() } else { b.flex_1() };
    if busy { b.opacity(0.5).cursor_default() } else { b.on_click(cx.listener(move |a, _, _, cx| run(a, cx))) }
}

fn footer(buttons: Vec<gpui::Stateful<gpui::Div>>) -> AnyElement {
    div().flex_1().flex().gap(z(8.)).children(buttons).into_any_element()
}

pub fn render<H: HubJoinHost>(_: &H, s: &State, cx: &mut Context<H>) -> AnyElement {
    let (title, subtitle, body, foot): (SharedString, Option<SharedString>, AnyElement, Option<AnyElement>) = match s.step {
        Step::Email => (
            phoenix_i18n::t!("discovery.hub.join_title"),
            None,
            div().flex().flex_col().gap(z(12.)).child(field(s, phoenix_i18n::t!("discovery.hub.email_label"))).child(legal()).into_any_element(),
            Some(footer(vec![action("hub-submit", phoenix_i18n::t!("discovery.hub.join"), BtnKind::Primary, s.busy, cx, submit)])),
        ),
        Step::Select => (phoenix_i18n::t!("discovery.hub.select_title"), None, select_body(s, cx).into_any_element(), None),
        Step::School => {
            let back = action("hub-back", phoenix_i18n::t!("common.back"), BtnKind::Secondary, s.busy, cx, |_, cx| change(cx, |s| s.goto(s.back)));
            let join = action("hub-submit", phoenix_i18n::t!("discovery.hub.waitlist_join"), BtnKind::Primary, s.busy, cx, submit);
            (
                phoenix_i18n::t!("discovery.hub.waitlist_title"),
                Some(phoenix_i18n::t!("discovery.hub.waitlist_sub")),
                field(s, phoenix_i18n::t!("discovery.hub.school_label")).into_any_element(),
                Some(footer(vec![back, join])),
            )
        }
        Step::Pin => {
            let resend = link("hub-resend", phoenix_i18n::t!("discovery.hub.pin_resend"), cx, |a, cx| start(a, Request::Resend, String::new(), cx));
            let body = div()
                .flex()
                .flex_col()
                .gap(z(12.))
                .child(label(phoenix_i18n::t!("discovery.hub.pin_sub"), idx::TEXT_SUBTLE, 14., 18.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(z(4.))
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .child(label(phoenix_i18n::t!("discovery.hub.pin_missing"), idx::TEXT_SUBTLE, 14., 18.))
                        .child(resend)
                        .child(label(phoenix_i18n::t!("discovery.hub.pin_to", email = s.email.clone()), idx::TEXT_SUBTLE, 14., 18.)),
                )
                .child(field(s, phoenix_i18n::t!("discovery.hub.pin_label")));
            (
                phoenix_i18n::t!("discovery.hub.pin_title"),
                None,
                body.into_any_element(),
                Some(footer(vec![action("hub-submit", phoenix_i18n::t!("discovery.hub.pin_submit"), BtnKind::Primary, s.busy, cx, submit)])),
            )
        }
        Step::Waitlist => {
            let again = action("hub-again", phoenix_i18n::t!("discovery.hub.other_email"), BtnKind::Primary, false, cx, |_, cx| change(cx, |s| s.goto(Step::Email)));
            (
                phoenix_i18n::t!("discovery.hub.thanks_title"),
                None,
                label(phoenix_i18n::t!("discovery.hub.thanks_sub", school = s.school.clone()), idx::TEXT_SUBTLE, 16., 20.).into_any_element(),
                Some(footer(vec![again])),
            )
        }
    };
    let card = card(WIDTH, title, subtitle, body, foot, cx);
    phoenix_ui_kit::modal::frame("hub-join", close_action(cx), card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_lookup_answer_picks_the_next_step() {
        let school = |id: &str| json!({ "id": id, "name": "U", "icon": null });
        assert_eq!(next_step(&json!({ "guilds_info": [], "has_matching_guild": false })), Next::School);
        assert_eq!(next_step(&json!({})), Next::School);
        assert_eq!(next_step(&json!({ "guilds_info": [], "has_matching_guild": true })), Next::Pin);
        assert_eq!(next_step(&json!({ "guilds_info": [school("7")], "has_matching_guild": false })), Next::Only(7));
        assert_eq!(next_step(&json!({ "guilds_info": [school("7")], "has_matching_guild": true })), Next::Only(7));
        let Next::Select(list) = next_step(&json!({ "guilds_info": [school("7"), school("8"), school("9"), json!({ "name": "broken" })] })) else {
            panic!("expected a choice")
        };
        assert_eq!(list.iter().map(|s| s.id).collect::<Vec<_>>(), [7, 8, 9]);
    }

    #[test]
    fn the_school_search_is_a_loose_subsequence() {
        assert!(matches("", "Ferris University"));
        assert!(matches("fru", "Ferris University"));
        assert!(!matches("zz", "Ferris University"));
    }
}
