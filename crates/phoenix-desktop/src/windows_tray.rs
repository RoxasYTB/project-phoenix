use std::{cell::RefCell, sync::{Arc, OnceLock}};
use futures::{StreamExt, channel::mpsc};
use gpui::{App, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::{TrayIconBuilder, TrayIcon, TrayIconEvent, Icon, MouseButton, MouseButtonState, menu::{Menu, MenuEvent, MenuItem}};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{ShowWindowAsync, SW_HIDE, SW_SHOW, SW_RESTORE, IsIconic, SetForegroundWindow}};
use crate::{host::DesktopHost, notify::Target};

#[derive(Copy, Clone, PartialEq, Eq)]
pub struct Voice { pub connected: bool, pub muted: bool, pub blocked: bool, pub deafened: bool, pub speaking: bool }
pub enum VoiceAction { Toggle, Disconnect }
impl Voice {
    fn apply(self, mic: &MenuItem, leave: &MenuItem) {
        mic.set_text(if self.muted || self.blocked { phoenix_i18n::t!("voice.unmute") } else { phoenix_i18n::t!("voice.mute") });
        mic.set_enabled(self.connected && !self.blocked);
        leave.set_enabled(self.connected);
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Indicator { Idle, Speaking, Muted, Deafened }

impl Voice {
    fn indicator(self) -> Indicator {
        if self.deafened { Indicator::Deafened }
        else if self.muted || (self.connected && self.blocked) { Indicator::Muted }
        else if self.connected && self.speaking { Indicator::Speaking }
        else { Indicator::Idle }
    }
}

impl Indicator {
    fn tooltip(self) -> &'static str {
        match self {
            Self::Idle => "Discord Phoenix",
            Self::Speaking => "Discord Phoenix - Speaking",
            Self::Muted => "Discord Phoenix - Muted",
            Self::Deafened => "Discord Phoenix - Deafened",
        }
    }

    fn pixels(self) -> image::RgbaImage {
        let img = image::RgbaImage::from_fn(128, 128, |x, y| {
            let (x, y) = ((x as f32 - 63.5) / 4., (y as f32 - 63.5) / 4.);
            let r = x.hypot(y);
            if r > 15.8 { return image::Rgba([0; 4]); }
            let a = x.abs();
            let (bg, white) = match self {
                Self::Idle | Self::Speaking => {
                    let eyes = ((a - 4.) / 2.).hypot((y - 0.6) / 2.55) < 1.;
                    let top = -7.5 + if a < 4.5 { 1.6 } else { 0. } + (a - 5.).abs() * 0.22;
                    let bottom = if a < 5. { 5.2 - a * 0.12 } else { 8. - (a - 5.) * 0.55 };
                    let logo = !eyes && y >= top && y <= bottom && a < 11.6 - (y - 3.).powi(2) * 0.036;
                    (if self == Self::Speaking { [17, 166, 85] } else { [88, 101, 242] }, logo)
                }
                Self::Muted | Self::Deafened => {
                    let glyph = if self == Self::Muted {
                        x.hypot(y - y.clamp(-6., 0.)) < 3.7 ||
                        (y >= -1. && r > 5.6 && r < 8.) ||
                        (a < 1.5 && y > 6. && y < 10.) || (a < 5. && (y - 10.).abs() < 1.)
                    } else {
                        (y <= 1. && r > 7.3 && r < 10.2) ||
                        ((a - 7.8).abs() < 2.8 && (-1.0..8.0).contains(&y))
                    };
                    let slash = (x - y).abs();
                    ([206, 48, 64], (glyph && slash > 4.) || (slash < 1.8 && r < 13.))
                }
            };
            let [red, green, blue] = if white { [255; 3] } else { bg };
            image::Rgba([red, green, blue, 255])
        });
        image::imageops::resize(&img, 32, 32, image::imageops::FilterType::Triangle)
    }
}

#[test]
fn tray_voice_priority_and_icons() {
    let mut v = Voice { connected: true, muted: false, blocked: false, deafened: false, speaking: true };
    assert_eq!(v.indicator(), Indicator::Speaking);
    v.muted = true;
    assert_eq!(v.indicator(), Indicator::Muted);
    v.deafened = true;
    assert_eq!(v.indicator(), Indicator::Deafened);
    v.deafened = false;
    v.muted = false;
    v.blocked = true;
    assert_eq!(v.indicator(), Indicator::Muted);
    v.connected = false;
    assert_eq!(v.indicator(), Indicator::Idle);
    for state in [Indicator::Idle, Indicator::Speaking, Indicator::Muted, Indicator::Deafened] {
        let img = state.pixels();
        assert_eq!(img.get_pixel(0, 0).0[3], 0);
        assert_eq!(img.get_pixel(16, 16).0[3], 255);
    }
    assert_ne!(Indicator::Muted.pixels(), Indicator::Deafened.pixels());
}

enum Action { Voice(VoiceAction), Show, Open(Target), Quit }
static TX: OnceLock<mpsc::UnboundedSender<Action>> = OnceLock::new();
thread_local! {
    static ICON: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
}
pub fn running() -> bool { ICON.with_borrow(|i| i.is_some()) }
pub fn notification(target: Target) {
    if let Some(tx) = TX.get() { let _ = tx.unbounded_send(Action::Open(target)); }
}
fn hwnd(w: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(w).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}
pub fn hide(w: &mut Window) {
    if let Some(h) = hwnd(w) {
        // SAFETY: the handle belongs to the main window, which is borrowed for the call.
        if unsafe { ShowWindowAsync(h, SW_HIDE) }.as_bool() { return; }
    }
    w.minimize_window();
}
pub fn activate(cx: &mut App) {
    if let Some(main) = cx.try_global::<Main>() {
        let handle = main.0;
        let _ = handle.update(cx, |_, w, _| {
            if let Some(h) = hwnd(w) {
                // SAFETY: the handle belongs to the main window, which is borrowed for the calls.
                unsafe {
                    let _ = ShowWindowAsync(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
                    let _ = SetForegroundWindow(h);
                }
            }
            w.activate_window();
        });
    }
}
struct Main(gpui::AnyWindowHandle);
impl gpui::Global for Main {}
pub fn bind<H: DesktopHost>(cx: &mut App, w: &Window, view: gpui::WeakEntity<H>) {
    cx.set_global(Main(w.window_handle()));
    let (tx, mut rx) = mpsc::unbounded();
    if TX.set(tx.clone()).is_err() { return; }
    let observed = view.clone();
    cx.spawn(async move |cx| {
        while let Some(action) = rx.next().await {
            cx.update(|cx| {
                if matches!(action, Action::Quit) { H::quit(cx); return; }
                if let Action::Voice(cmd) = action {
                    if let Some(v) = view.upgrade() { v.update(cx, |a, cx| a.tray_action(cmd, cx)); }
                    return;
                }
                activate(cx);
                if let Action::Open(t) = action && let Some(v) = view.upgrade() {
                    v.update(cx, |a, cx| { a.open_notification(t, cx); cx.notify(); });
                }
            });
        }
    }).detach();
    let menu = Menu::new();
    let open = MenuItem::with_id("phoenix-open", phoenix_i18n::t!("tray.open"), true, None);
    let quit = MenuItem::with_id("phoenix-quit", phoenix_i18n::t!("tray.quit"), true, None);
    let mic = MenuItem::with_id("phoenix-mic", phoenix_i18n::t!("voice.mute"), false, None);
    let leave = MenuItem::with_id("phoenix-leave", phoenix_i18n::t!("voice.disconnect"), false, None);
    let separator = tray_icon::menu::PredefinedMenuItem::separator;
    if menu.append_items(&[&open, &separator(), &mic, &leave, &separator(), &quit]).is_err() { return; }
    let Some(v) = observed.upgrade() else { return };
    let mut previous = v.read(cx).tray_voice();
    previous.apply(&mic, &leave);
    let icons = [Indicator::Idle, Indicator::Speaking, Indicator::Muted, Indicator::Deafened]
        .map(|state| Icon::from_rgba(state.pixels().into_raw(), 32, 32))
        .into_iter().collect::<Result<Vec<_>, _>>();
    let Ok(icons) = icons else { return };
    let initial = previous.indicator();
    let tray = TrayIconBuilder::new().with_tooltip(initial.tooltip()).with_icon(icons[initial as usize].clone())
        .with_menu(Box::new(menu)).with_menu_on_left_click(false).build();
    let Ok(tray) = tray else { tracing::warn!("Windows tray unavailable"); return };
    ICON.with_borrow_mut(|i| *i = Some(tray));
    cx.spawn(async move |cx| {
        loop {
            let delay = if previous.connected { 100 } else { 500 };
            cx.background_executor().timer(std::time::Duration::from_millis(delay)).await;
            let Some(next) = cx.update(|cx| observed.upgrade().map(|v| v.read(cx).tray_voice())) else { break };
            if next == previous { continue; }
            if (next.connected, next.muted, next.blocked) != (previous.connected, previous.muted, previous.blocked) {
                next.apply(&mic, &leave);
            }
            let state = next.indicator();
            if state != previous.indicator() {
                ICON.with_borrow(|slot| {
                    if let Some(tray) = slot {
                        let _ = tray.set_icon(Some(icons[state as usize].clone()));
                        let _ = tray.set_tooltip(Some(state.tooltip()));
                    }
                });
            }
            previous = next;
        }
    }).detach();
    let click = tx.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if matches!(event, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
            let _ = click.unbounded_send(Action::Show);
        }
    }));
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        match event.id.0.as_str() {
            "phoenix-open" => { let _ = tx.unbounded_send(Action::Show); }
            "phoenix-mic" => { let _ = tx.unbounded_send(Action::Voice(VoiceAction::Toggle)); }
            "phoenix-leave" => { let _ = tx.unbounded_send(Action::Voice(VoiceAction::Disconnect)); }
            "phoenix-quit" => { let _ = tx.unbounded_send(Action::Quit); }
            _ => {}
        }
    })));
    cx.on_app_quit(|_| { ICON.with_borrow_mut(|i| i.take()); async {} }).detach();
}
