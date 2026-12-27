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
    assert!(cx.debug_bounds("modal-card").is_none());
    phoenix_captcha::preview();
    window.update(cx, |_, _, cx| cx.notify()).unwrap();
    cx.run_until_parked();
    assert!(window.update(cx, on_form).unwrap());
    assert!(cx.debug_bounds("modal-card").is_some());
    phoenix_captcha::cancel();
}
