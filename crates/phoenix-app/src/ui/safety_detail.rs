use gpui::{AnyElement, Context, IntoElement};

use crate::app::PhoenixApp;

pub fn open(app: &mut PhoenixApp, id: u64, cx: &mut Context<PhoenixApp>) {
    phoenix_login_ui::gate_flow::open_classification(app, id, open_standing, cx);
}

fn open_standing(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    crate::ui::settings::open(app, cx);
    if let Some(s) = app.settings.as_mut() {
        s.page = crate::ui::settings::Page::MyAccount;
        s.nested = Some(crate::ui::settings::nested::Nested::Standing);
    }
    cx.notify();
}

pub fn layers(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> Vec<AnyElement> {
    if !app.login_ui.suspended.signed_in || app.login_ui.suspended.detail.is_none() {
        return Vec::new();
    }
    phoenix_login_ui::appeal::layers(app, cx).into_iter().map(|l| gpui::deferred(l).with_priority(28).into_any_element()).collect()
}

pub fn escape(app: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) -> bool {
    let view = &app.login_ui.suspended;
    if !view.signed_in || view.detail.is_none() {
        return false;
    }
    if view.appeal.as_ref().is_some_and(|a| a.submitting) {
        return true;
    }
    if view.appeal.is_some() {
        phoenix_login_ui::gate_flow::close_appeal(app, cx);
    } else {
        phoenix_login_ui::gate_flow::close_detail(app, cx);
    }
    true
}
