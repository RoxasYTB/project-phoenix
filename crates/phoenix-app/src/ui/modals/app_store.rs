use gpui::{Context, Window};

use phoenix_host::AppHost as _;

use crate::app::PhoenixApp;

pub fn open(app: u64, sku: u64, window: &mut Window) {
    super::simple((app, sku), render).exposed().open(Some(window));
}

fn render(_: &PhoenixApp, &(app, sku): &(u64, u64), cx: &mut Context<PhoenixApp>) -> gpui::AnyElement {
    let entity = cx.entity();
    let close: phoenix_ui_kit::modal::Action = std::rc::Rc::new(move |_, cx| {
        entity.update(cx, |a, cx| {
            a.close_modal(cx);
            cx.notify();
        });
    });
    phoenix_ui_kit::modal::frame("app-store-detail-frame", close, crate::ui::app_profile::detail(app, sku, cx))
}
