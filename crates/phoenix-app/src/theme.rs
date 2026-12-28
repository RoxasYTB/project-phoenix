use std::sync::atomic::Ordering;

use gpui::{App, Window, px};
use gpui_component::theme::{Theme, ThemeMode};

pub use phoenix_theme::*;

#[allow(non_snake_case)]
pub fn FONT_UI() -> &'static str {
    crate::fonts::ui_family()
}
#[allow(non_snake_case)]
pub fn FONT_MONO() -> &'static str {
    crate::fonts::mono_family()
}

pub fn sync(prefs: &crate::ui::settings::Prefs, window: &mut Window, cx: &mut App) {
    let os_dark = matches!(window.appearance(), gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark);
    let t = theme_index(crate::ui::settings::effective_theme(prefs, os_dark));
    let prev = THEME.swap(t, Ordering::Relaxed);
    let pz = ZOOM.swap(prefs.local.zoom.clamp(50, 200), Ordering::Relaxed);
    let pf = FONT_PX.swap(prefs.local.font_size.round().clamp(12., 24.) as u32, Ordering::Relaxed);
    let vp = window.viewport_size();
    let density = effective_density(prefs.synced.density, prefs.synced.responsive_density, f32::from(vp.width), f32::from(vp.height));
    let pd = DENSITY.swap(density as u8, Ordering::Relaxed);
    let ps = SATURATION.swap(prefs.local.saturation.min(100), Ordering::Relaxed);
    let uc = prefs.local.flag("sat-custom", false);
    if USER_COLORS.swap(uc, Ordering::Relaxed) != uc {
        STYLE_GEN.fetch_add(1, Ordering::Relaxed);
    }
    let hc = prefs.local.flag("contrast", false);
    if HIGH_CONTRAST.swap(hc, Ordering::Relaxed) != hc {
        STYLE_GEN.fetch_add(1, Ordering::Relaxed);
    }
    if client_theme::set_active(crate::ui::settings::client_source(prefs), hc, usize::from(t)) {
        STYLE_GEN.fetch_add(1, Ordering::Relaxed);
    }
    if ps != prefs.local.saturation.min(100) {
        STYLE_GEN.fetch_add(1, Ordering::Relaxed);
    }
    static LOCALE: std::sync::Mutex<&str> = std::sync::Mutex::new("");
    let locale = crate::i18n::locale();
    let locale_changed = LOCALE.lock().map(|mut l| std::mem::replace(&mut *l, locale) != locale).unwrap_or(false);
    if locale_changed || prev != t || pz != zoom_raw() || pf != FONT_PX.load(Ordering::Relaxed) || pd != density as u8 {
        STYLE_GEN.fetch_add(1, Ordering::Relaxed);
    }
    window.set_page_zoom(page_zoom());
    if window.rem_size() != px(16.) {
        window.set_rem_size(px(16.));
    }
    if prev != t {
        let mode = if t == 1 { ThemeMode::Light } else { ThemeMode::Dark };
        Theme::change(mode, Some(window), cx);
    }
    let placeholder = c(tok(generated::idx::INPUT_PLACEHOLDER_TEXT_DEFAULT));
    if Theme::global(cx).muted_foreground != placeholder {
        Theme::global_mut(cx).muted_foreground = placeholder;
    }
}

pub use phoenix_ui_kit::avatar::presence_color;
