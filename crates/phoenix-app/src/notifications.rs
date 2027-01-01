pub use phoenix_desktop::notify::*;
#[cfg(windows)]
pub use phoenix_desktop::windows_tray::activate as restore;

pub fn spawn(cx: &mut gpui::App) {
    phoenix_desktop::notify::spawn::<crate::app::PhoenixApp>(cx);
}
