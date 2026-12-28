use std::sync::Arc;

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, VisualTestContext, WindowHandle};
use phoenix_home_ui::host::DiscoveryHost;

use crate::{
    actions::{close_modal, with_modal},
    app::PhoenixApp,
    backend::{Backend, Credentials},
    mock::MockBackend,
    model::Id,
    ui::discovery::{self, Category, Tab},
    ui::modals::hub_join::{State, Step},
};

fn setup(cx: &mut gpui::TestAppContext) -> (MockBackend, WindowHandle<PhoenixApp>) {
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    let backend = mock.clone();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(backend), w, cx));
    window.update(cx, |app, _, cx| app.apply_ready(ready, cx)).unwrap();
    cx.run_until_parked();
    (mock, window)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    cx.run_until_parked();
    let bounds = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not on screen"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
}

fn state<R>(f: impl FnOnce(&State) -> R) -> Option<R> {
    phoenix_modals_ui::slot::with(|s: &mut State| f(s))
}

fn step() -> Option<Step> {
    state(|s| s.step)
}

fn error() -> Option<gpui::SharedString> {
    state(|s| s.error.clone()).flatten()
}

fn open(window: WindowHandle<PhoenixApp>, cx: &mut VisualTestContext) {
    window.update(cx, |app, window, cx| app.open_hub_join(window, cx)).unwrap();
    cx.run_until_parked();
}

fn fill(window: WindowHandle<PhoenixApp>, cx: &mut VisualTestContext, value: &str) {
    cx.run_until_parked();
    let input = state(|s| s.input.clone()).flatten().expect("an input on this step");
    window.update(cx, |_, window, cx| input.update(cx, |i, cx| i.set_value(value.to_owned(), window, cx))).unwrap();
    cx.run_until_parked();
}

fn send(window: WindowHandle<PhoenixApp>, cx: &mut VisualTestContext, value: &str) {
    fill(window, cx, value);
    click(cx, "hub-submit");
}

fn press(window: &mut gpui::Window, cx: &mut gpui::App, at: gpui::Point<gpui::Pixels>) {
    window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at, modifiers: Modifiers::default(), click_count: 1, first_mouse: false }), cx);
    window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: at, modifiers: Modifiers::default(), click_count: 1 }), cx);
}

fn guilds_asked(mock: &MockBackend) -> Vec<Option<String>> {
    mock.hub_requests().iter().map(|(_, b)| b["guild_id"].as_str().map(str::to_owned)).collect()
}

#[gpui::test]
fn the_join_card_opens_the_email_step_and_sends_nothing(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    window.update(cx, |_, _, cx| {
        discovery::open(Tab::Servers);
        discovery::set_category(Category::Hubs);
        cx.notify();
    })
    .unwrap();
    click(cx, "discovery-hub-join");
    assert_eq!(step(), Some(Step::Email));
    assert!(mock.hub_requests().is_empty());
    window.update(cx, |app, _, _| assert!(app.parity.toast.is_none())).unwrap();
    click(cx, "hub-submit");
    assert!(mock.hub_requests().is_empty(), "an empty address is not sent");
    close_modal();
    discovery::close();
}

#[gpui::test]
fn one_school_asks_twice_then_the_code_opens_the_server(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    open(window, cx);
    send(window, cx, "me@one.edu");
    assert_eq!(step(), Some(Step::Pin));
    assert_eq!(guilds_asked(&mock), [None, Some("191".into())]);
    send(window, cx, "000000");
    assert_eq!((step(), error().is_some()), (Some(Step::Pin), true));
    assert_eq!(state(|s| s.busy), Some(false));
    send(window, cx, "123456");
    assert!(with_modal(|m| m.is_none()));
    assert_eq!(mock.hub_requests().last().unwrap().1, serde_json::json!({ "code": "123456", "guild_id": "191", "email": "me@one.edu" }));
    window.update(cx, |app, _, _| {
        assert_eq!(app.sel.guild, Some(Id(191)));
        assert!(app.guilds.iter().any(|g| g.id == Id(191)));
    })
    .unwrap();
}

#[gpui::test]
fn several_schools_let_the_user_choose(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    open(window, cx);
    send(window, cx, "me@many.edu");
    assert_eq!((step(), state(|s| s.schools.len())), (Some(Step::Select), Some(3)));
    assert_eq!(guilds_asked(&mock), [None]);
    fill(window, cx, "crab");
    assert!(cx.debug_bounds("hub-school-2").is_some());
    click(cx, "hub-school-2");
    assert_eq!(step(), Some(Step::Pin));
    assert_eq!(guilds_asked(&mock), [None, Some("193".into())]);
    click(cx, "hub-resend");
    assert_eq!(guilds_asked(&mock).len(), 3);
    click(cx, "hub-resend");
    assert_eq!(guilds_asked(&mock).len(), 3, "one resend per second at most");
    close_modal();
}

#[gpui::test]
fn an_unknown_school_goes_to_the_waitlist_and_back(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    open(window, cx);
    send(window, cx, "me@zero.edu");
    assert_eq!(step(), Some(Step::School));
    click(cx, "hub-back");
    assert_eq!(step(), Some(Step::Email));
    send(window, cx, "me@many.edu");
    click(cx, "hub-waitlist");
    assert_eq!(step(), Some(Step::School));
    click(cx, "hub-back");
    assert_eq!(step(), Some(Step::Select));
    click(cx, "hub-waitlist");
    fill(window, cx, "Ferris College");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(step(), Some(Step::Waitlist));
    let (path, body) = mock.hub_requests().last().unwrap().clone();
    assert_eq!((path.as_str(), body), ("/hub-waitlist/signup", serde_json::json!({ "email": "me@many.edu", "school": "Ferris College" })));
    click(cx, "hub-again");
    assert_eq!(step(), Some(Step::Email));
    close_modal();
}

#[gpui::test]
fn two_clicks_send_once(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    open(window, cx);
    fill(window, cx, "me@zero.edu");
    let at = cx.debug_bounds("hub-submit").unwrap().center();
    cx.update(|window, cx| {
        press(window, cx, at);
        press(window, cx, at);
    });
    cx.run_until_parked();
    assert_eq!(mock.hub_requests().len(), 1);
    close_modal();
}

#[gpui::test]
fn a_late_answer_for_a_closed_window_is_ignored(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    open(window, cx);
    fill(window, cx, "me@one.edu");
    let at = cx.debug_bounds("hub-submit").unwrap().center();
    let app = window.root(cx).unwrap();
    cx.update(|window, cx| {
        press(window, cx, at);
        app.update(cx, |app, cx| app.open_hub_join(window, cx));
    });
    cx.run_until_parked();
    assert_eq!(state(|s| (s.step, s.busy)), Some((Step::Email, false)));
    assert_eq!(mock.hub_requests().len(), 1, "the second lookup is not sent");
    close_modal();
}

#[gpui::test]
fn a_closed_write_gate_says_so_under_the_field(cx: &mut gpui::TestAppContext) {
    let (_, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    open(window, cx);
    send(window, cx, "me@closed.edu");
    assert_eq!((step(), error()), (Some(Step::Email), Some(phoenix_i18n::t!("acct.blocked"))));
    assert!(cx.debug_bounds("hub-error").is_some());
    close_modal();
}

#[gpui::test]
fn another_account_cannot_send_from_a_window_left_open(cx: &mut gpui::TestAppContext) {
    let (mock, window) = setup(cx);
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    open(window, cx);
    fill(window, cx, "me@one.edu");
    phoenix_modals_ui::slot::with(|s: &mut State| s.account = Id(999));
    click(cx, "hub-submit");
    assert!(mock.hub_requests().is_empty());
    assert!(with_modal(|m| m.is_none()));
}
