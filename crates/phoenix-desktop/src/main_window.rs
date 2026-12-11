use std::sync::Arc;

use gpui::{App, Bounds, Pixels, Size, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, point, px, size};

fn window_icon() -> Option<Arc<image::RgbaImage>> {
    image::load_from_memory_with_format(crate::WINDOW_ICON_PNG, image::ImageFormat::Png)
        .ok()
        .map(|i| Arc::new(i.to_rgba8()))
}

const RESTORED_SIZE: Size<Pixels> = Size { width: px(1280.), height: px(720.) };
const MIN_SIZE: Size<Pixels> = Size { width: px(940.), height: px(500.) };

fn main_window_bounds(display: Option<Bounds<Pixels>>) -> WindowBounds {
    let Some(area) = display else {
        return WindowBounds::Maximized(Bounds::new(point(px(0.), px(0.)), RESTORED_SIZE));
    };
    let restored = size(RESTORED_SIZE.width.min(area.size.width), RESTORED_SIZE.height.min(area.size.height));
    let origin = point(
        area.origin.x + (area.size.width - restored.width) * 0.5,
        area.origin.y + (area.size.height - restored.height) * 0.5,
    );
    WindowBounds::Maximized(Bounds::new(origin, restored))
}

const NO_MINIMIZE_SESSIONS: [&str; 4] = ["HYPRLAND_INSTANCE_SIGNATURE", "SWAYSOCK", "NIRI_SOCKET", "I3SOCK"];

pub fn close_hides(minimize_to_tray: bool, tray_running: bool, can_minimize: bool, no_minimize_session: bool) -> bool {
    minimize_to_tray && tray_running && can_minimize && !no_minimize_session
}

pub fn hides_on_close(minimize_to_tray: bool, tray_running: bool, window: &gpui::Window) -> bool {
    let no_minimize_session = NO_MINIMIZE_SESSIONS.iter().any(|k| std::env::var_os(k).is_some());
    let hide = close_hides(minimize_to_tray, tray_running, window.window_controls().minimize, no_minimize_session);
    if minimize_to_tray && tray_running && !hide {
        tracing::info!("the compositor cannot minimize windows, closing instead of hiding to the tray");
    }
    hide
}

pub fn window_options(cx: &App) -> WindowOptions {
    let display = cx.primary_display();
    WindowOptions {
        window_bounds: Some(crate::local_update::restored_bounds().unwrap_or_else(|| main_window_bounds(display.as_ref().map(|d| d.visible_bounds())))),
        display_id: display.map(|d| d.id()),
        titlebar: Some(TitlebarOptions {
            title: Some("Discord Phoenix".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some(phoenix_base::APP_ID.into()),
        icon: window_icon(),
        window_min_size: Some(MIN_SIZE),
        inactive_frame_interval: None,
        ..Default::default()
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;

    #[test]
    fn main_window_opens_maximized_centered_on_primary() {
        let area = Bounds::new(point(px(1920.), px(0.)), size(px(2560.), px(1400.)));
        let WindowBounds::Maximized(b) = main_window_bounds(Some(area)) else { panic!("not maximized") };
        assert_eq!(b.size, RESTORED_SIZE);
        assert_eq!(b.origin, point(px(1920. + 640.), px(340.)));
    }

    #[test]
    fn restored_size_fits_small_displays() {
        let area = Bounds::new(point(px(0.), px(0.)), size(px(1024.), px(600.)));
        let WindowBounds::Maximized(b) = main_window_bounds(Some(area)) else { panic!("not maximized") };
        assert_eq!(b.size, size(px(1024.), px(600.)));
        assert_eq!(b.origin, point(px(0.), px(0.)));
    }

    #[test]
    fn close_hides_only_when_the_window_can_really_be_minimized() {
        assert!(close_hides(true, true, true, false));
        assert!(!close_hides(false, true, true, false));
        assert!(!close_hides(true, false, true, false));
        assert!(!close_hides(true, true, false, false));
        assert!(!close_hides(true, true, true, true));
    }

    #[test]
    fn maximized_without_display() {
        assert!(matches!(main_window_bounds(None), WindowBounds::Maximized(_)));
    }
}
