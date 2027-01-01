use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

use gpui::{
    AnimationExt, AnyElement, Hsla, IntoElement, ParentElement, Rgba, SharedString, Styled, div,
};

use phoenix_theme::{c, generated::idx, tok, z};

pub const EMPHASIS: Duration = Duration::from_millis(1000);
pub const PROFILE_EMPHASIS: Duration = Duration::from_millis(2500);
pub const COLOR_FADE: Duration = Duration::from_millis(200);
pub const SHAKE: Duration = Duration::from_millis(300);
pub const SHAKE_INTENSITY: f32 = 1.4;
pub const SLIDE: Duration = Duration::from_millis(600);
pub const SLIDE_PX: f32 = 80.;
pub const NOTICE_IN: Duration = Duration::from_millis(700);
pub const NOTICE_OUT: Duration = Duration::from_millis(950);
pub const NOTICE_TRAVEL_PX: f32 = 111.;
const NOTICE_STIFFNESS: f32 = 302.6;
const NOTICE_DAMPING: f32 = 22.;
const NOTICE_LIFT: f32 = 1.3;
const NOTICE_STAGGER: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Settings,
    Profile,
}

impl Kind {
    pub fn emphasis(self) -> Duration {
        match self {
            Kind::Settings => EMPHASIS,
            Kind::Profile => PROFILE_EMPHASIS,
        }
    }
}

pub fn spring(p: f32) -> f32 {
    let w = (170f32).sqrt();
    let f = |t: f32| 1. - (1. + w * t) * (-w * t).exp();
    f(p * SLIDE.as_secs_f32()) / f(SLIDE.as_secs_f32())
}

fn notice_spring(from: f32, velocity: f32, to: f32, t: f32) -> (f32, f32) {
    let decay = NOTICE_DAMPING / 2.;
    let w = (NOTICE_STIFFNESS - decay * decay).sqrt();
    let a = from - to;
    let b = (velocity + decay * a) / w;
    let (sin, cos) = (w * t).sin_cos();
    let e = (-decay * t).exp();
    let x = e * (a * cos + b * sin);
    let v = e * w * (b * cos - a * sin) - decay * x;
    (to + x, v)
}

pub fn notice_enter(t: Duration) -> f32 {
    notice_spring(0., 0., 1., t.as_secs_f32()).0
}

pub fn notice_leave(t: Duration, reduced: bool) -> f32 {
    let t = t.as_secs_f32();
    if reduced {
        return notice_spring(1., 0., 0., t).0;
    }
    if t < NOTICE_STAGGER {
        return notice_spring(1., 0., NOTICE_LIFT, t).0;
    }
    let (from, velocity) = notice_spring(1., 0., NOTICE_LIFT, NOTICE_STAGGER);
    notice_spring(from, velocity, 0., t - NOTICE_STAGGER).0
}

fn notice_frame(value: f32, reduced: bool) -> (f32, f32) {
    let top = if reduced { 0. } else { NOTICE_TRAVEL_PX * (1. - value) };
    (top, value.clamp(0., 1.))
}

#[derive(Default)]
struct Guard {
    present: bool,
    seen: bool,
    shown: Option<Instant>,
    hidden: Option<Instant>,
    emphasis: Option<Instant>,
    serial: usize,
    message: Option<SharedString>,
    kind: Kind,
}

thread_local! {
    static GUARD: RefCell<Guard> = RefCell::new(Guard::default());
}

fn with<R>(f: impl FnOnce(&mut Guard) -> R) -> R {
    GUARD.with(|g| f(&mut g.borrow_mut()))
}

pub fn mark(message: SharedString) {
    mark_kind(message, Kind::Settings)
}

pub fn mark_kind(message: SharedString, kind: Kind) {
    with(|g| {
        g.kind = kind;
        if !g.present && !g.seen {
            g.shown = Some(Instant::now());
            g.hidden = None;
            g.serial += 1;
        }
        g.seen = true;
        g.message = Some(message);
    })
}

pub fn end() {
    with(|g| {
        let on = std::mem::take(&mut g.seen);
        if !on && g.present {
            g.hidden = Some(Instant::now());
            g.emphasis = None;
            g.serial += 1;
        }
        g.present = on;
    })
}

pub fn clear() {
    with(|g| {
        *g = Guard {
            serial: g.serial + 1,
            ..Guard::default()
        }
    })
}

pub fn block() -> bool {
    with(|g| {
        if g.present {
            g.emphasis = Some(Instant::now());
            g.serial += 1;
        }
        g.present
    })
}

#[cfg(test)]
fn emphasized_at(now: Instant) -> bool {
    with(|g| g.present && g.emphasis.is_some_and(|t| now.duration_since(t) < g.kind.emphasis()))
}

fn reduced() -> bool {
    phoenix_base::prefs::reduced_motion()
}

pub fn shake_offset(frame: u32, intensity: f32) -> (f32, f32) {
    if frame.is_multiple_of(2) {
        return (0., 0.);
    }
    let dir = if (frame / 2).is_multiple_of(2) { 1. } else { -1. };
    let h = frame.wrapping_mul(2_654_435_761).rotate_left(13) as f32 / u32::MAX as f32;
    (dir * intensity, (h * 2. - 1.) * intensity)
}

pub fn emphasis_mix(elapsed: Duration, hold: Duration) -> f32 {
    let fade = COLOR_FADE.as_secs_f32();
    let e = elapsed.as_secs_f32();
    let total = hold.as_secs_f32();
    if e >= total + fade {
        0.
    } else if e >= total {
        1. - (e - total) / fade
    } else {
        (e / fade).min(1.)
    }
}

fn lerp(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b): (Rgba, Rgba) = (a.into(), b.into());
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
    .into()
}

pub struct Palette {
    pub bg: Hsla,
    pub border: Hsla,
    pub text: Hsla,
}

pub fn palette(t: f32, critical_text: bool, kind: Kind) -> Palette {
    let base = c(tok(idx::BACKGROUND_SURFACE_HIGHEST));
    match kind {
        Kind::Settings => Palette {
            bg: lerp(base, c(tok(idx::NOTICE_BACKGROUND_CRITICAL)), t),
            border: lerp(c(tok(idx::BORDER_SUBTLE)), c(tok(idx::BORDER_FEEDBACK_CRITICAL)), t),
            text: lerp(c(tok(if critical_text { idx::TEXT_FEEDBACK_CRITICAL } else { idx::WHITE })), c(tok(idx::NOTICE_TEXT_CRITICAL)), t),
        },
        Kind::Profile => {
            let overlay = c(tok(idx::BACKGROUND_FEEDBACK_MOD_CRITICAL));
            let over = lerp(base, Hsla { a: 1., ..overlay }, overlay.a);
            Palette {
                bg: lerp(base, over, t),
                border: lerp(c(tok(idx::BORDER_SUBTLE)), c(tok(idx::BORDER_FEEDBACK_CRITICAL)), t),
                text: lerp(c(tok(if critical_text { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_STRONG })), c(tok(idx::TEXT_FEEDBACK_CRITICAL)), t),
            }
        }
    }
}

pub type Paint = std::rc::Rc<dyn Fn(Palette) -> AnyElement>;

pub fn animate(paint: Paint, critical_text: bool) -> AnyElement {
    let (serial, shown, emphasis, kind) = with(|g| (g.serial, g.shown, g.emphasis, g.kind));
    let now = Instant::now();
    let reduced = reduced();
    let hold = kind.emphasis();
    let length = match kind {
        Kind::Settings => NOTICE_IN,
        Kind::Profile => SLIDE,
    };
    let slide = shown.filter(|t| (!reduced || kind == Kind::Settings) && now.duration_since(*t) < length);
    let emphasis = emphasis.filter(|t| now.duration_since(*t) < hold + COLOR_FADE);
    match (emphasis, slide) {
        (Some(start), _) => div()
            .relative()
            .with_animation(("unsaved-emphasis", serial), gpui::Animation::new(hold + COLOR_FADE), move |d, _| {
                let el = start.elapsed();
                let (x, y) = if reduced || el >= SHAKE { (0., 0.) } else { shake_offset((el.as_millis() / 16) as u32, SHAKE_INTENSITY) };
                d.left(z(x)).top(z(y)).child(paint(palette(emphasis_mix(el, hold), critical_text, kind)))
            })
            .into_any_element(),
        (None, Some(_)) => div()
            .relative()
            .with_animation(("unsaved-enter", serial), gpui::Animation::new(length), move |d, t| {
                let (top, opacity) = match kind {
                    Kind::Settings => notice_frame(notice_enter(NOTICE_IN.mul_f32(t)), reduced),
                    Kind::Profile => (SLIDE_PX * (1. - spring(t)), spring(t)),
                };
                d.top(z(top)).opacity(opacity).child(paint(palette(0., critical_text, kind)))
            })
            .into_any_element(),
        (None, None) => paint(palette(0., critical_text, kind)),
    }
}

pub fn ghost(paint_ghost: impl Fn(SharedString, Palette) -> AnyElement + 'static) -> Option<AnyElement> {
    let (serial, hidden, message, kind) = with(|g| (g.serial, g.hidden, g.message.clone(), g.kind));
    let length = match kind {
        Kind::Settings => NOTICE_OUT,
        Kind::Profile => SLIDE,
    };
    hidden.filter(|t| t.elapsed() < length)?;
    let reduced = reduced();
    if reduced && kind == Kind::Profile {
        return None;
    }
    let message = message.unwrap_or_else(|| phoenix_i18n::t!("admin.unsaved"));
    Some(
        div()
            .relative()
            .with_animation(("unsaved-leave", serial), gpui::Animation::new(length), move |d, t| {
                let (top, opacity) = match kind {
                    Kind::Settings => notice_frame(notice_leave(NOTICE_OUT.mul_f32(t), reduced), reduced),
                    Kind::Profile => (SLIDE_PX * spring(t), 1. - spring(t)),
                };
                d.top(z(top)).opacity(opacity).child(paint_ghost(message.clone(), palette(0., false, kind)))
            })
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_only_when_present() {
        clear();
        assert!(!block());
        mark("x".into());
        end();
        assert!(block());
        assert!(emphasized_at(Instant::now()));
        end();
        assert!(!block());
        assert!(!emphasized_at(Instant::now()));
        clear();
    }

    #[test]
    fn emphasis_holds_one_second_then_fades() {
        assert_eq!(emphasis_mix(Duration::ZERO, EMPHASIS), 0.);
        assert_eq!(emphasis_mix(Duration::from_millis(200), EMPHASIS), 1.);
        assert_eq!(emphasis_mix(Duration::from_millis(999), EMPHASIS), 1.);
        assert!(emphasis_mix(Duration::from_millis(1100), EMPHASIS) < 0.6);
        assert_eq!(emphasis_mix(Duration::from_millis(1300), EMPHASIS), 0.);
    }

    #[test]
    fn profile_bar_stays_red_longer_and_springs_in() {
        assert_eq!(emphasis_mix(Duration::from_millis(2400), PROFILE_EMPHASIS), 1.);
        assert_eq!(emphasis_mix(Duration::from_millis(2800), PROFILE_EMPHASIS), 0.);
        assert_eq!(spring(0.), 0.);
        assert!((spring(1.) - 1.).abs() < 1e-6);
        assert!(spring(0.4) > 0.8);
    }

    #[test]
    fn settings_notice_follows_the_client_spring() {
        let ms = Duration::from_millis;
        assert_eq!(notice_enter(Duration::ZERO), 0.);
        assert!(notice_enter(ms(240)) > 1.05);
        assert!((notice_enter(NOTICE_IN) - 1.).abs() < 0.005);
        assert!((notice_leave(Duration::ZERO, false) - 1.).abs() < 1e-5);
        assert!(notice_leave(ms(200), false) > 1.25);
        assert!((notice_leave(ms(249), false) - notice_leave(ms(251), false)).abs() < 0.01);
        assert!(notice_leave(NOTICE_OUT, false).abs() < 0.005);
        assert!(notice_leave(ms(200), true) < 0.2);
        assert!(notice_frame(notice_leave(ms(200), false), false).0 < -25.);
        assert_eq!(notice_frame(0.5, true), (0., 0.5));
    }

    #[test]
    fn shake_moves_on_odd_frames_within_intensity() {
        assert_eq!(shake_offset(0, 1.4), (0., 0.));
        let (x1, y1) = shake_offset(1, 1.4);
        let (x3, _) = shake_offset(3, 1.4);
        assert_eq!(x1.abs(), 1.4);
        assert_eq!(x1, -x3);
        assert!(y1.abs() <= 1.4);
    }
}
