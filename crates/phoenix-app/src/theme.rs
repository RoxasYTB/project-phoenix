use std::{sync::atomic::Ordering, time::Duration};

use gpui::{App, Window, px};
use gpui_component::{input::CursorBlink, theme::{Theme, ThemeMode}};

pub use phoenix_theme::*;

#[allow(non_snake_case)]
pub fn FONT_UI() -> &'static str {
    crate::fonts::ui_family()
}
#[allow(non_snake_case)]
pub fn FONT_MONO() -> &'static str {
    crate::fonts::mono_family()
}

const CARET_PHASE: Duration = Duration::from_millis(500);
const CARET_IDLE_TIMEOUT: Duration = Duration::from_secs(10);

pub fn rest_idle_caret(cx: &mut App) {
    Theme::update(cx, |theme| theme.cursor_blink = CursorBlink::blinking(CARET_PHASE).with_idle_timeout(CARET_IDLE_TIMEOUT));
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Render, Styled, TestAppContext, VisualTestContext, div};
    use gpui_component::input::{Textarea, TextareaState};
    use std::{cell::Cell, rc::Rc};

    struct Field {
        state: Entity<TextareaState>,
        renders: Rc<Cell<u32>>,
    }

    impl Render for Field {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders.set(self.renders.get() + 1);
            div().size_full().child(Textarea::new(&self.state))
        }
    }

    fn renders_over(seconds: u64, renders: &Cell<u32>, cx: &mut VisualTestContext) -> u32 {
        let before = renders.get();
        for _ in 0..seconds * 2 {
            cx.executor().advance_clock(CARET_PHASE);
            cx.run_until_parked();
        }
        renders.get() - before
    }

    #[gpui::test]
    fn an_idle_focused_field_stops_redrawing(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            rest_idle_caret(cx);
            Theme::change(ThemeMode::Light, None, cx);
        });
        let renders = Rc::new(Cell::new(0));
        let counter = renders.clone();
        let (field, cx) = cx.add_window_view(|window, cx| Field { state: cx.new(|cx| TextareaState::new(window, cx)), renders: counter });
        cx.update(|window, cx| {
            window.activate_window();
            let focus = field.read(cx).state.focus_handle(cx);
            window.focus(&focus, cx);
        });
        cx.run_until_parked();

        assert!(renders_over(5, &renders, cx) >= 8);
        renders_over(CARET_IDLE_TIMEOUT.as_secs(), &renders, cx);
        assert_eq!(renders_over(30, &renders, cx), 0);

        cx.simulate_input("a");
        assert!(renders_over(5, &renders, cx) >= 8);
    }
}
