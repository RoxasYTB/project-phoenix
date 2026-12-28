use std::{sync::mpsc, thread, time::Duration};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LEFT, VK_LWIN, VK_MENU,
    VK_NEXT, VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};

type Keys = Vec<(String, String)>;

const POLL: Duration = Duration::from_millis(10);
const IDLE: Duration = Duration::from_secs(60);

pub const MOD_CTRL: u8 = 1;
pub const MOD_ALT: u8 = 2;
pub const MOD_SHIFT: u8 = 4;
pub const MOD_WIN: u8 = 8;

pub struct Worker(mpsc::Sender<Keys>);

struct Bound {
    id: String,
    modifiers: u8,
    key: u16,
    down: bool,
}

impl Worker {
    pub fn start(event: impl Fn(&str, bool) + Send + 'static, registered: impl Fn(Keys) + Send + 'static) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Keys>();
        thread::Builder::new().name("phoenix-global-keybinds".into()).spawn(move || {
            let mut active: Vec<Bound> = Vec::new();
            loop {
                match receiver.recv_timeout(if active.is_empty() { IDLE } else { POLL }) {
                    Ok(keys) => {
                        release(&mut active, &event);
                        let mut bound = Vec::new();
                        for (id, stroke) in keys {
                            let Some((modifiers, key)) = parse(&stroke) else { continue };
                            active.push(Bound { id: id.clone(), modifiers, key, down: false });
                            bound.push((id, stroke));
                        }
                        registered(bound);
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                let held = modifiers_down();
                for b in &mut active {
                    let now = pressed(b.modifiers, held, is_down(b.key));
                    if now != b.down {
                        b.down = now;
                        event(&b.id, now);
                    }
                }
            }
            release(&mut active, &event);
            registered(Vec::new());
        })?;
        Ok(Self(sender))
    }

    pub fn replace(&self, keys: Keys) -> bool {
        self.0.send(keys).is_ok()
    }
}

fn release(active: &mut Vec<Bound>, event: &impl Fn(&str, bool)) {
    for b in active.drain(..) {
        if b.down {
            event(&b.id, false);
        }
    }
}

fn is_down(vk: u16) -> bool {
    // SAFETY: GetAsyncKeyState only reads the global key state for a virtual-key code.
    unsafe { GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000 != 0 }
}

fn modifiers_down() -> u8 {
    let mut m = 0;
    for (vk, bit) in [(VK_CONTROL, MOD_CTRL), (VK_MENU, MOD_ALT), (VK_SHIFT, MOD_SHIFT), (VK_LWIN, MOD_WIN), (VK_RWIN, MOD_WIN)] {
        if is_down(vk) {
            m |= bit;
        }
    }
    m
}

pub fn pressed(required: u8, held: u8, key_down: bool) -> bool {
    key_down && held & required == required
}

pub fn parse(stroke: &str) -> Option<(u8, u16)> {
    let (mods, key) = crate::keystroke::split(stroke);
    let mut modifiers = 0;
    for part in mods.split('-').filter(|_| !mods.is_empty()) {
        modifiers |= match part {
            "alt" => MOD_ALT,
            "ctrl" => MOD_CTRL,
            "shift" => MOD_SHIFT,
            "cmd" | "win" | "platform" | "super" => MOD_WIN,
            _ => return None,
        };
    }
    let key = match key {
        "space" => VK_SPACE,
        "return" | "enter" => VK_RETURN,
        "escape" => VK_ESCAPE,
        "tab" => VK_TAB,
        "backspace" => VK_BACK,
        "delete" => VK_DELETE,
        "insert" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "capslock" => VK_CAPITAL,
        "grave" | "`" => VK_OEM_3,
        ";" => VK_OEM_1,
        "=" => VK_OEM_PLUS,
        "," => VK_OEM_COMMA,
        "-" => VK_OEM_MINUS,
        "." => VK_OEM_PERIOD,
        "/" => VK_OEM_2,
        "[" => VK_OEM_4,
        "\\" => VK_OEM_5,
        "]" => VK_OEM_6,
        "'" => VK_OEM_7,
        key if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() => u16::from(key.as_bytes()[0].to_ascii_uppercase()),
        function if function.len() > 1 && function.starts_with('f') => {
            let number: u16 = function[1..].parse().ok()?;
            if !(1..=24).contains(&number) {
                return None;
            }
            VK_F1 + number - 1
        }
        _ => return None,
    };
    Some((modifiers, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_keys_and_chords_parse_like_the_keybind_editor_writes_them() {
        assert_eq!(parse("f8"), Some((0, VK_F1 + 7)));
        assert_eq!(parse("`"), Some((0, VK_OEM_3)));
        assert_eq!(parse("m"), Some((0, u16::from(b'M'))));
        assert_eq!(parse("ctrl-shift-m"), Some((MOD_CTRL | MOD_SHIFT, u16::from(b'M'))));
        assert_eq!(parse("alt-f9"), Some((MOD_ALT, VK_F1 + 8)));
        assert_eq!(parse("super-space"), Some((MOD_WIN, VK_SPACE)));
        assert_eq!(parse("f"), Some((0, u16::from(b'F'))));
        assert_eq!(parse("f25"), None);
        assert_eq!(parse("-"), Some((0, VK_OEM_MINUS)));
        assert_eq!(parse("ctrl--"), Some((MOD_CTRL, VK_OEM_MINUS)));
        assert_eq!(parse("alt-;"), Some((MOD_ALT, VK_OEM_1)));
        assert_eq!(parse("shift-\\"), Some((MOD_SHIFT, VK_OEM_5)));
        assert_eq!(parse("ctrl-"), None);
        assert_eq!(parse("ctrl---"), None);
        assert_eq!(parse("hyper-m"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn a_bind_is_held_while_its_key_and_modifiers_are_down() {
        assert!(pressed(0, 0, true));
        assert!(pressed(0, MOD_SHIFT, true));
        assert!(!pressed(0, 0, false));
        assert!(pressed(MOD_CTRL, MOD_CTRL | MOD_SHIFT, true));
        assert!(!pressed(MOD_CTRL | MOD_SHIFT, MOD_CTRL, true));
        assert!(!pressed(MOD_CTRL, MOD_CTRL, false));
    }
}
