use gpui::{Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div};
use phoenix_theme::z;

static VIEW_KEPT: std::sync::OnceLock<fn(gpui::EntityId) -> bool> = std::sync::OnceLock::new();

pub fn set_view_kept(f: fn(gpui::EntityId) -> bool) {
    let _ = VIEW_KEPT.set(f);
}

pub fn view_kept(view: gpui::EntityId) -> bool {
    VIEW_KEPT.get().is_none_or(|kept| kept(view))
}

pub fn hovered_keys() -> Vec<u64> {
    HOVER.with(|h| h.borrow().iter().filter(|(_, s)| s.0).map(|(k, _)| *k).collect())
}

thread_local! {
    static HOVER: std::cell::RefCell<std::collections::HashMap<u64, (bool, std::time::Instant)>> = Default::default();
    static TIP_CLICKED: std::cell::RefCell<std::collections::HashSet<u64>> = Default::default();
}

pub fn hide_tip_until_leave(key: u64) {
    TIP_CLICKED.with(|t| t.borrow_mut().insert(key));
}

pub fn tip_shown(key: u64) -> bool {
    hovered(key) && !TIP_CLICKED.with(|t| t.borrow().contains(&key))
}

pub fn hide_tip_on_click(el: gpui::Stateful<Div>, key: u64) -> gpui::Stateful<Div> {
    el.on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
        hide_tip_until_leave(key);
        redraw(key, window, cx);
    })
}

pub fn key(id: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut h);
    h.finish()
}

pub fn state(key: u64) -> Option<(bool, std::time::Instant)> {
    HOVER.with(|h| h.borrow().get(&key).copied())
}

pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> impl Fn(f32) -> f32 + Copy + 'static {
    move |t: f32| {
        let t = t.clamp(0., 1.);
        let bez = |p1: f32, p2: f32, s: f32| 3. * (1. - s) * (1. - s) * s * p1 + 3. * (1. - s) * s * s * p2 + s * s * s;
        let dx = |s: f32| 3. * (1. - s) * (1. - s) * x1 + 6. * (1. - s) * s * (x2 - x1) + 3. * s * s * (1. - x2);
        let mut s = t;
        for _ in 0..8 {
            let d = dx(s);
            if d.abs() < 1e-6 {
                break;
            }
            s = (s - (bez(x1, x2, s) - t) / d).clamp(0., 1.);
        }
        let (mut lo, mut hi) = (0f32, 1f32);
        if (bez(x1, x2, s) - t).abs() > 1e-4 {
            for _ in 0..30 {
                s = (lo + hi) / 2.;
                if bez(x1, x2, s) < t { lo = s } else { hi = s }
            }
        }
        bez(y1, y2, s)
    }
}

pub fn hovered(key: u64) -> bool {
    HOVER.with(|h| h.borrow().get(&key).is_some_and(|s| s.0))
}

pub fn set_hover(key: u64, over: bool) -> bool {
    HOVER.with(|h| {
        let mut h = h.borrow_mut();
        let prev = h.get(&key).is_some_and(|s| s.0);
        h.insert(key, (over, std::time::Instant::now()));
        if !over {
            TIP_CLICKED.with(|t| t.borrow_mut().remove(&key));
        }
        prev != over
    })
}

pub fn track(el: gpui::Stateful<Div>, key: u64) -> gpui::Stateful<Div> {
    el.child(hover_guard(key)).on_hover(move |over, window, cx| {
        if set_hover(key, *over) {
            redraw(key, window, cx);
        }
    })
}

thread_local! {
    static FRAME: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static PAINTED: std::cell::RefCell<std::collections::HashMap<u64, u64>> = Default::default();
    static PAINTED_IN: std::cell::RefCell<std::collections::HashMap<u64, gpui::EntityId>> = Default::default();
}

fn redraw(key: u64, window: &mut gpui::Window, cx: &mut gpui::App) {
    match PAINTED_IN.with(|p| p.borrow().get(&key).copied()).filter(|v| view_kept(*v)) {
        Some(view) => cx.notify(view),
        None => window.refresh(),
    }
}

fn mark_painted(key: u64) {
    let frame = FRAME.with(|f| f.get());
    PAINTED.with(|p| p.borrow_mut().insert(key, frame));
}

pub fn frame() -> u64 {
    FRAME.with(|f| f.get())
}

pub fn begin_frame() {
    let frame = FRAME.with(|f| {
        let n = f.get() + 1;
        f.set(n);
        n
    });
    let gone = sweep(frame);
    for key in gone {
        forget(key);
    }
}

fn sweep(frame: u64) -> Vec<u64> {
    PAINTED.with(|p| {
        let mut p = p.borrow_mut();
        let gone: Vec<u64> = p.iter().filter(|(_, seen)| **seen + 1 < frame).map(|(k, _)| *k).collect();
        for k in &gone {
            p.remove(k);
        }
        PAINTED_IN.with(|v| v.borrow_mut().retain(|k, _| p.contains_key(k)));
        gone.into_iter().filter(|k| hovered(*k)).collect()
    })
}

pub fn mix(a: gpui::Hsla, b: gpui::Hsla, t: f32) -> gpui::Hsla {
    let (a, b): (gpui::Rgba, gpui::Rgba) = (a.into(), b.into());
    let l = |x: f32, y: f32| x + (y - x) * t;
    gpui::Rgba { r: l(a.r, b.r), g: l(a.g, b.g), b: l(a.b, b.b), a: l(a.a, b.a) }.into()
}

pub fn fade_layer(key: u64, rest: gpui::Hsla, hover: gpui::Hsla, ms: u64, curve: gpui::CubicBezier, radius: f32) -> gpui::AnyElement {
    fade_layer_pressed(key, rest, hover, None, ms, curve, radius)
}

pub fn fade_layer_pressed(
    key: u64,
    rest: gpui::Hsla,
    hover: gpui::Hsla,
    pressed: Option<(&'static str, gpui::Hsla)>,
    ms: u64,
    curve: gpui::CubicBezier,
    radius: f32,
) -> gpui::AnyElement {
    use gpui::{IntoElement, PresentTransitionExt};
    let state = HOVER.with(|h| h.borrow().get(&key).copied());
    let on = state.is_some_and(|s| s.0);
    let (from, to) = if on { (rest, hover) } else { (hover, rest) };
    let mut layer = div().absolute().top_0().left_0().size_full().rounded(z(radius)).id("fade-layer").bg(to);
    if let Some((group, col)) = pressed {
        layer = layer.group_active(group, move |s| s.bg(col));
    }
    let t = state.and_then(|(_, at)| {
        (at.elapsed().as_millis() < ms as u128)
            .then(|| gpui::Transition::ease(std::time::Duration::from_millis(ms), curve).start(at).background(from, to))
    });
    layer.present_transition(gpui::ElementId::NamedInteger("fade-pt".into(), key), t).into_any_element()
}

pub const EASE_OUT_QUAD: gpui::CubicBezier = gpui::CubicBezier(0.25, 0.46, 0.45, 0.94);

pub const EASE: gpui::CubicBezier = gpui::CubicBezier(0.25, 0.1, 0.25, 1.);

pub const EASE_OUT: gpui::CubicBezier = gpui::CubicBezier(0., 0., 0.58, 1.);

pub const EASE_IN_OUT: gpui::CubicBezier = gpui::CubicBezier(0.42, 0., 0.58, 1.);

pub fn eased_fade<E: gpui::IntoElement + 'static>(
    key: u64,
    ms: u64,
    curve: gpui::CubicBezier,
    el: E,
    animate: impl Fn(E, f32) -> E + 'static,
) -> gpui::AnyElement {
    use gpui::{AnimationExt, IntoElement};
    static BASE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let base = *BASE.get_or_init(std::time::Instant::now);
    match state(key) {
        Some((on, at)) if (at.elapsed().as_millis() as u64) < ms => {
            let elapsed = at.elapsed().as_millis() as u64;
            let done = elapsed as f32 / ms as f32;
            let ease = cubic_bezier(curve.0, curve.1, curve.2, curve.3);
            let start = at.saturating_duration_since(base).as_nanos() as u64;
            el.with_animation(
                gpui::ElementId::NamedInteger("eased-fade".into(), key ^ start),
                gpui::Animation::new(std::time::Duration::from_millis(ms - elapsed)),
                move |e, t| {
                    let y = ease(done + (1. - done) * t);
                    animate(e, if on { y } else { 1. - y })
                },
            )
            .into_any_element()
        }
        Some((on, _)) => animate(el, if on { 1. } else { 0. }).into_any_element(),
        None => animate(el, 0.).into_any_element(),
    }
}

pub fn opacity_fade(key: u64, ms: u64, el: Div) -> gpui::AnyElement {
    use gpui::{IntoElement, PresentTransitionExt};
    let state = state(key);
    let on = state.is_some_and(|s| s.0);
    let t = state.and_then(|(_, at)| {
        let (from, to) = if on { (0., 1.) } else { (1., 0.) };
        (at.elapsed().as_millis() < ms as u128)
            .then(|| gpui::Transition::ease(phoenix_base::prefs::motion(ms), EASE).start(at).opacity(from, to))
    });
    let shown = on || t.is_some();
    el.opacity(if shown { 1. } else { 0. }).id("opacity-fade").present_transition(gpui::ElementId::NamedInteger("opacity-pt".into(), key), t).into_any_element()
}

pub fn ease_out(t: f32) -> f32 {
    1. - (1. - t) * (1. - t)
}

pub fn fade_to(key: u64, on: bool, rest: gpui::Hsla, hover: gpui::Hsla, ms: u64, curve: gpui::CubicBezier, radius: f32) -> gpui::AnyElement {
    HOVER.with(|h| {
        let mut h = h.borrow_mut();
        match h.get(&key) {
            Some(s) if s.0 == on => {}
            None => {
                h.insert(key, (on, std::time::Instant::now() - std::time::Duration::from_secs(1)));
            }
            Some(_) => {
                h.insert(key, (on, std::time::Instant::now()));
            }
        }
    });
    fade_layer(key, rest, hover, ms, curve, radius)
}

pub fn tip_transition(origin: (f32, f32)) -> gpui::Transition {
    gpui::Transition::ease(phoenix_base::prefs::motion(100), EASE_OUT_QUAD).origin(origin.0, origin.1).scale(0.95, 1.)
}

pub fn tip_zoom(id: &'static str, origin: (f32, f32), el: impl gpui::IntoElement + 'static) -> gpui::AnyElement {
    use gpui::{IntoElement, PresentTransitionExt};
    el.present_transition(id, Some(tip_transition(origin))).into_any_element()
}

pub fn forget(key: u64) {
    HOVER.with(|h| {
        let mut h = h.borrow_mut();
        if h.get(&key).is_none_or(|s| s.0) {
            h.insert(key, (false, std::time::Instant::now() - std::time::Duration::from_secs(1)));
        }
    });
}

pub fn hover_guard(key: u64) -> gpui::AnyElement {
    use gpui::IntoElement;
    gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            mark_painted(key);
            let view = window.current_view();
            PAINTED_IN.with(|p| p.borrow_mut().insert(key, view));
            if hovered(key) && !hitbox.is_hovered(window) {
                forget(key);
                window.refresh();
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

pub fn blur_all() {
    crate::deco::clear();
    phoenix_media::clear_hover();
    for key in hovered_keys() {
        forget(key);
    }
}

#[cfg(test)]
mod sweep_tests {
    use super::*;

    #[test]
    fn hover_of_an_anchor_that_stopped_painting_is_dropped() {
        let (kept, gone) = (key("sweep-kept"), key("sweep-gone"));
        set_hover(kept, true);
        set_hover(gone, true);
        FRAME.with(|f| f.set(10));
        mark_painted(kept);
        mark_painted(gone);
        begin_frame();
        mark_painted(kept);
        begin_frame();
        assert!(hovered(kept));
        assert!(!hovered(gone));
    }

    #[test]
    fn window_blur_clears_every_hover() {
        let k = key("blur-all");
        set_hover(k, true);
        blur_all();
        assert!(!hovered(k));
    }

    #[test]
    fn blur_resets_the_hovered_avatar_so_refocus_shows_the_first_frame() {
        let url: gpui::SharedString = "https://cdn.discordapp.com/avatars/1/a_ff.gif?size=64".into();
        phoenix_media::HOVERED_AVATAR.with(|h| *h.borrow_mut() = Some(url.clone()));
        assert!(phoenix_media::avatar_hovered(&url));
        blur_all();
        assert!(!phoenix_media::avatar_hovered(&url));
        phoenix_media::HOVERED_GIF.with(|h| assert!(h.borrow().is_none()));
    }
}

#[cfg(test)]
mod tip_tests {
    use super::*;

    #[test]
    fn header_tooltip_hides_on_click_until_the_pointer_leaves() {
        let k = key(("hdr-btn", "pin-test"));
        set_hover(k, true);
        assert!(tip_shown(k));
        hide_tip_until_leave(k);
        assert!(!tip_shown(k), "the tooltip stays over the opened popout");
        set_hover(k, false);
        set_hover(k, true);
        assert!(tip_shown(k), "hovering again shows the tooltip");
    }
}
