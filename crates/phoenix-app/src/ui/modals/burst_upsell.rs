use gpui::Context;

pub use phoenix_modals_ui::burst_upsell::*;

use crate::actions::with_modal;
use crate::app::PhoenixApp;

use super::Modal;

impl BurstUpsellHost for PhoenixApp {
    fn open_burst_nitro(&mut self, cx: &mut Context<Self>) {
        open_nitro(self, cx);
    }
}

pub fn open(cx: &mut Context<PhoenixApp>) {
    crate::actions::open_modal(Modal::BurstUpsell, None);
    cx.notify();
}

pub fn is_open() -> bool {
    with_modal(|m| matches!(m, Some(Modal::BurstUpsell)))
}

pub fn holds_art() -> bool {
    phoenix_modals_ui::burst_upsell::holds_art()
}

pub fn release_art() {
    phoenix_modals_ui::burst_upsell::release_art(is_open());
}

pub fn open_nitro(a: &mut PhoenixApp, cx: &mut Context<PhoenixApp>) {
    crate::ui::settings::open(a, cx);
    if let Some(s) = a.settings.as_mut() {
        s.page = crate::ui::settings::Page::Nitro;
    }
    cx.notify();
}
