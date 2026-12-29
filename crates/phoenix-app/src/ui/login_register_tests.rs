use std::sync::Arc;

use gpui::VisualTestContext;

use phoenix_login_ui::host::LoginHost as _;

use crate::{
    app::{PhoenixApp, Screen},
    mock::MockBackend,
};

#[gpui::test]
fn the_captcha_shows_over_the_registration_screen(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(MockBackend::synchronous()), w, cx));
    window.update(cx, phoenix_login_ui::register::open).unwrap();
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    let on_form = |app: &mut PhoenixApp, _: &mut gpui::Window, _: &mut gpui::Context<PhoenixApp>| app.screen == Screen::Login && app.login_ui().register.is_some();
    assert!(window.update(cx, on_form).unwrap());
    assert!(cx.debug_bounds("register-card").is_some());
    assert!(cx.debug_bounds("modal-card").is_none());
    phoenix_captcha::preview();
    window.update(cx, |_, _, cx| cx.notify()).unwrap();
    cx.run_until_parked();
    assert!(window.update(cx, on_form).unwrap());
    assert!(cx.debug_bounds("modal-card").is_some());
    phoenix_captcha::cancel();
}

#[gpui::test]
fn without_registration_the_screen_sends_to_the_official_client(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(MockBackend::synchronous().without_registration()), w, cx));
    window.update(cx, phoenix_login_ui::register::open).unwrap();
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    window.update(cx, |_, _, cx| cx.notify()).unwrap();
    cx.run_until_parked();
    assert!(cx.debug_bounds("register-official").is_some());
    assert!(cx.debug_bounds("register-card").is_none());
    window.update(cx, |app, _, cx| phoenix_login_ui::register::submit(app, cx)).unwrap();
    cx.run_until_parked();
    assert!(window.update(cx, |app, _, _| app.screen == Screen::Login && app.login_ui().register.as_ref().is_some_and(|f| f.meta.is_none() && !f.busy)).unwrap());
    let open = cx.debug_bounds("register-official-open").unwrap();
    cx.simulate_click(open.center(), gpui::Modifiers::none());
    assert_eq!(cx.opened_url().as_deref(), Some(phoenix_login_ui::register::REGISTER_LINK));
    let back = cx.debug_bounds("register-login").unwrap();
    cx.simulate_click(back.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(window.update(cx, |app, _, _| app.screen == Screen::Login && app.login_ui().register.is_none()).unwrap());
    assert!(cx.debug_bounds("register-official").is_none());
}
