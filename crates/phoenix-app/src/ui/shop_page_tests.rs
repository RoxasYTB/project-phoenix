use std::sync::Arc;

use gpui::{Modifiers, SharedString, VisualTestContext, http_client::FakeHttpClient};
use phoenix_chat_ui::video_player::{self, State};
use phoenix_shop_ui::{
    game_pdp::{self, Product},
    game_shop::{Item, Media},
    host::ShopHost,
};

use crate::{
    app::PhoenixApp,
    backend::{Backend, Credentials},
    mock::MockBackend,
};

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not on screen"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_header_buttons_do_not_reach_the_product_video(cx: &mut gpui::TestAppContext) {
    if !video_player::supported() {
        return;
    }
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_http_client(FakeHttpClient::create(|_| std::future::pending()));
    });
    let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(mock), w, cx));
    let item = Item { sku: 7, slug: "pack".into(), media: vec![Media { asset: 31, video: true, ..Default::default() }], ..Default::default() };
    window
        .update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            app.open_game_product(Product { app: 10, logo: None, item }, cx);
        })
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    let key: SharedString = "game-pdp-video-31".into();
    let state = |cx: &mut VisualTestContext| cx.update(|_, cx| video_player::state_of_player(cx, &key));
    assert_eq!(state(cx), Some(State::Playing));
    click(cx, "game-pdp-mute");
    assert!(!game_pdp::muted());
    assert_eq!(state(cx), Some(State::Playing), "the sound button does not pause the video");
    click(cx, "game-pdp-share");
    assert_eq!(state(cx), Some(State::Playing), "the share button does not pause the video");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(copied.as_deref(), Some("https://discord.com/shop?tab=game_shops&applicationId=10&skuId=7&slug=pack"));
}
