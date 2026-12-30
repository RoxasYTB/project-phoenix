use std::sync::Arc;

use gpui::{Modifiers, VisualTestContext, http_client::FakeHttpClient, px, size};

use crate::{
    app::PhoenixApp,
    backend::{Backend, Credentials},
    mock::MockBackend,
};

#[gpui::test]
fn store_cards_overflow_their_grid_cell_by_their_border(cx: &mut gpui::TestAppContext) {
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_http_client(FakeHttpClient::create(|_| std::future::pending()));
    });
    let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(mock), w, cx));
    window
        .update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            app.select_guild(None, cx);
            app.sel.channel = None;
            crate::ui::discovery::open(crate::ui::discovery::Tab::Apps);
            crate::ui::app_profile::open(9001);
        })
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1280.), px(800.)));
    cx.run_until_parked();
    let tab = cx.debug_bounds("app-profile-tab-1").expect("store tab");
    cx.simulate_click(tab.center(), Modifiers::default());
    cx.run_until_parked();
    for (first, second) in [("app-store-sub-11", "app-store-sub-12"), ("app-store-item-21", "app-store-item-22")] {
        let a = cx.debug_bounds(first).expect(first);
        let b = cx.debug_bounds(second).expect(second);
        let cell = f32::from(b.left() - a.left()) - 24.;
        let over = f32::from(a.size.width) - cell;
        assert!((over - 2.).abs() < 0.6, "{first}: {over}");
    }
    crate::ui::app_profile::close();
}
