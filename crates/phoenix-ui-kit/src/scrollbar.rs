use std::{cell::RefCell, time::Duration};

use gpui::{
    AnyElement, Bounds, DispatchPhase, EntityId, HitboxBehavior, InteractiveElement, IntoElement, ListOffset, ListState, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, ScrollHandle, Styled, Window, canvas, div, point, px,
};

use phoenix_theme::{c, generated::idx, tok, z};

const PAGE_FRACTION: f32 = 0.875;
const REPEAT_DELAY: Duration = Duration::from_millis(250);
const REPEAT_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    Thin,
    ThinFade,
    Auto,
    AutoFade,
}

thread_local! {
    static HANDLES: std::cell::RefCell<std::collections::HashMap<(&'static str, u8), ScrollHandle>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static DRAG: RefCell<Option<Drag>> = const { RefCell::new(None) };
    static PRESS: RefCell<Option<Press>> = const { RefCell::new(None) };
    static ESTIMATES: RefCell<std::collections::HashMap<&'static str, Estimate>> = RefCell::new(std::collections::HashMap::new());
    static HELD: RefCell<std::collections::HashMap<&'static str, Held>> = RefCell::new(std::collections::HashMap::new());
    static SETTLE: RefCell<Settle> = RefCell::new(Settle::default());
}

const SETTLE_FRAMES: u8 = 2;
const SETTLE_LIMIT: u8 = 30;

#[derive(Clone, Copy, Default, PartialEq)]
struct Settle {
    scope: u64,
    n: usize,
    max: f32,
    stable: u8,
    frames: u8,
    done: bool,
}

impl Settle {
    fn pass(&mut self, scope: u64, n: usize, vh: f32, max: f32) -> bool {
        let reloaded = self.done && max > 0. && n != self.n && (max - self.max).abs() > vh;
        if scope != self.scope || reloaded {
            *self = Settle { scope, n, max, ..Settle::default() };
            return false;
        }
        if self.done {
            if max > 0. {
                self.n = n;
                self.max = max;
            }
            return true;
        }
        self.n = n;
        if self.done {
            return true;
        }
        self.frames = self.frames.saturating_add(1);
        if max > 0. && (max - self.max).abs() < 0.5 {
            self.stable += 1;
        } else {
            self.stable = 0;
        }
        self.max = max;
        self.done = self.stable >= SETTLE_FRAMES || self.frames >= SETTLE_LIMIT;
        self.done
    }
}

const HOLD_FRAMES: u8 = 3;

#[derive(Clone, Copy, Default)]
struct Held {
    n: usize,
    vh: f32,
    geom: Option<(f32, f32, f32)>,
    misses: u8,
}

impl Held {
    fn pass(&mut self, n: usize, vh: f32, now: Option<(f32, f32, f32)>) -> Option<(f32, f32, f32)> {
        let same = (vh - self.vh).abs() < 0.5;
        let out = match now {
            Some(g) => {
                self.misses = 0;
                self.geom = Some(g);
                Some(g)
            }
            None if same && self.misses < HOLD_FRAMES && self.geom.is_some() => {
                self.misses += 1;
                self.geom
            }
            None => {
                self.geom = None;
                None
            }
        };
        self.n = n;
        self.vh = vh;
        out
    }
}

fn held(key: &'static str, state: &ListState, now: Option<(f32, f32, f32)>) -> Option<(f32, f32, f32)> {
    let vh = f32::from(state.viewport_bounds().size.height);
    let n = state.item_count();
    HELD.with_borrow_mut(|all| all.entry(key).or_default().pass(n, vh, now))
}

#[derive(Default)]
struct Estimate {
    top: usize,
    heights: Vec<Option<f32>>,
    avg: Option<f32>,
}

impl Estimate {
    fn resize(&mut self, n: usize, top: usize) {
        let old = self.heights.len();
        if n != old {
            self.avg = None;
        }
        if n > old && old > 0 && top == self.top + (n - old) {
            let mut grown = vec![None; n - old];
            grown.append(&mut self.heights);
            self.heights = grown;
        } else if n >= old {
            self.heights.resize(n, None);
        } else {
            self.heights = vec![None; n];
        }
    }

    fn observe(&mut self, n: usize, top: usize, shown: impl IntoIterator<Item = (usize, f32)>) {
        self.resize(n, top);
        self.top = top;
        for (ix, h) in shown {
            if let Some(slot) = self.heights.get_mut(ix) {
                *slot = Some(h);
            }
        }
        if self.avg.is_none() {
            let (sum, k) = self.heights.iter().flatten().fold((0f32, 0usize), |(s, k), h| (s + h, k + 1));
            self.avg = (k > 0).then_some(sum / k as f32);
        }
    }

    fn geometry(&self, vh: f32, top: usize, in_item: f32, at_end: bool) -> Option<(f32, f32, f32)> {
        let avg = self.avg?;
        let max = (self.total(avg) - vh).max(0.);
        if max <= 0. {
            return None;
        }
        let off = if at_end { max } else { self.offset_of(top, avg) + in_item };
        Some((vh, max, off.clamp(0., max)))
    }

    fn height(&self, ix: usize, avg: f32) -> f32 {
        self.heights.get(ix).copied().flatten().unwrap_or(avg)
    }

    fn offset_of(&self, ix: usize, avg: f32) -> f32 {
        (0..ix.min(self.heights.len())).map(|i| self.height(i, avg)).sum()
    }

    fn total(&self, avg: f32) -> f32 {
        self.offset_of(self.heights.len(), avg)
    }

    fn list_offset(&self, off: f32) -> Option<ListOffset> {
        let avg = self.avg?;
        let mut y = 0.;
        for ix in 0..self.heights.len() {
            let h = self.height(ix, avg);
            if y + h > off {
                return Some(ListOffset { item_ix: ix, offset_in_item: px(off - y) });
            }
            y += h;
        }
        None
    }
}

fn estimated_geometry(key: &'static str, state: &ListState) -> Option<(f32, f32, f32)> {
    let vh = f32::from(state.viewport_bounds().size.height);
    let measured_max = f32::from(state.max_offset_for_scrollbar().y);
    if vh <= 0. || measured_max <= 0. {
        return None;
    }
    let n = state.item_count();
    let top = state.logical_scroll_top();
    ESTIMATES.with_borrow_mut(|all| {
        let e = all.entry(key).or_default();
        let mut shown = Vec::new();
        state.visit_item_heights(top.item_ix..n, |ix, h| h.map(|h| shown.push((ix, f32::from(h)))).is_some());
        let at_end = -f32::from(state.scroll_px_offset_for_scrollbar().y) >= measured_max - 0.5;
        e.observe(n, top.item_ix, shown);
        e.geometry(vh, top.item_ix, f32::from(top.offset_in_item), at_end)
    })
}

fn estimated_list_offset(key: &'static str, off: f32) -> Option<ListOffset> {
    ESTIMATES.with_borrow(|all| all.get(key)?.list_offset(off))
}

#[derive(Clone)]
enum Target {
    Handle(ScrollHandle),
    List(ListState),
    Estimated(ListState, &'static str, f32),
}

impl Target {
    fn set(&self, off: f32) {
        match self {
            Target::Handle(h) => h.set_offset(point(h.offset().x, px(-off))),
            Target::List(l) => l.set_offset_from_scrollbar(point(px(0.), px(-off))),
            Target::Estimated(l, key, max) => match estimated_list_offset(key, off).filter(|_| off < *max - 0.5) {
                Some(at) => l.scroll_to(at),
                None => l.set_offset_from_scrollbar(point(px(0.), -l.max_offset_for_scrollbar().y)),
            },
        }
    }

    fn page(&self, distance: f32, view: EntityId, window: &mut Window) {
        match self {
            Target::Handle(h) => h.smooth_scroll_by(point(px(0.), px(-distance)), view, window),
            Target::List(l) | Target::Estimated(l, ..) => l.smooth_scroll_by(px(distance), view, window),
        }
    }

    fn drag_started(&self) {
        if let Target::List(l) | Target::Estimated(l, ..) = self {
            l.scrollbar_drag_started();
        }
    }

    fn drag_ended(&self) {
        if let Target::List(l) | Target::Estimated(l, ..) = self {
            l.scrollbar_drag_ended();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Geom {
    vh: f32,
    track: f32,
    thumb: f32,
    top: f32,
    max: f32,
}

impl Geom {
    fn new(vh: f32, track: f32, max: f32, off: f32) -> Self {
        let off = off.clamp(0., max.max(0.));
        let thumb = (track * vh / (vh + max)).max(f32::from(z(40.))).min(track);
        let top = if max > 0. { (track - thumb) * off / max } else { 0. };
        Self { vh, track, thumb, top, max }
    }

    fn offset_for(&self, thumb_top: f32) -> f32 {
        let span = self.track - self.thumb;
        if span <= 0. { 0. } else { (thumb_top / span).clamp(0., 1.) * self.max }
    }

    fn side(&self, y: f32) -> Option<f32> {
        if y < self.top {
            Some(-1.)
        } else if y > self.top + self.thumb {
            Some(1.)
        } else {
            None
        }
    }
}

struct Drag {
    bar: Bounds<Pixels>,
    grab: f32,
    target: Target,
}

struct Press {
    bar: Bounds<Pixels>,
    y: f32,
    dir: f32,
    geom: Geom,
    target: Target,
    view: EntityId,
}

fn interact(target: Target, geom: Geom) -> AnyElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bar, hitbox, window, _| {
            let view = window.current_view();
            PRESS.with(|p| {
                if let Some(p) = p.borrow_mut().as_mut().filter(|p| p.bar == bar) {
                    p.geom = geom;
                }
            });
            let down_target = target.clone();
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || e.button != MouseButton::Left || !hitbox.is_hovered(window) {
                    return;
                }
                cx.stop_propagation();
                if geom.max <= 0. {
                    return;
                }
                let y = f32::from(e.position.y - bar.origin.y);
                match geom.side(y) {
                    None => {
                        down_target.drag_started();
                        DRAG.with(|d| *d.borrow_mut() = Some(Drag { bar, grab: y - geom.top, target: down_target.clone() }));
                    }
                    Some(dir) => {
                        down_target.page(dir * PAGE_FRACTION * geom.vh, view, window);
                        PRESS.with(|p| {
                            *p.borrow_mut() = Some(Press { bar, y, dir, geom, target: down_target.clone(), view })
                        });
                        repeat(bar, window, cx);
                    }
                }
                window.refresh();
            });
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, _| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let y = f32::from(e.position.y - bar.origin.y);
                PRESS.with(|p| {
                    if let Some(p) = p.borrow_mut().as_mut().filter(|p| p.bar == bar) {
                        p.y = y;
                    }
                });
                let target = DRAG.with(|d| d.borrow().as_ref().filter(|d| d.bar == bar).map(|d| (d.grab, d.target.clone())));
                if let Some((grab, target)) = target {
                    target.set(geom.offset_for(y - grab));
                    window.refresh();
                }
            });
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, _| {
                if phase != DispatchPhase::Bubble || e.button != MouseButton::Left {
                    return;
                }
                PRESS.with(|p| p.borrow_mut().take());
                if let Some(d) = DRAG.with(|d| d.borrow_mut().take()) {
                    d.target.drag_ended();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

fn repeat(bar: Bounds<Pixels>, window: &mut Window, cx: &mut gpui::App) {
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(REPEAT_DELAY).await;
            loop {
                let step = PRESS.with(|p| {
                    let p = p.borrow();
                    let p = p.as_ref().filter(|p| p.bar == bar)?;
                    (p.geom.side(p.y) == Some(p.dir)).then(|| (p.target.clone(), p.dir * PAGE_FRACTION * p.geom.vh, p.view))
                });
                let Some((target, distance, view)) = step else { break };
                if cx.update(|window, _| target.page(distance, view, window)).is_err() {
                    break;
                }
                cx.background_executor().timer(REPEAT_INTERVAL).await;
            }
        })
        .detach();
}

pub fn handle(key: &'static str) -> ScrollHandle {
    handle_n(key, 0)
}

pub fn handle_n(key: &'static str, part: u8) -> ScrollHandle {
    HANDLES.with(|h| h.borrow_mut().entry((key, part)).or_default().clone())
}

pub fn bar_for(key: &'static str, bar: Bar) -> Option<AnyElement> {
    bar_for_n(key, 0, bar)
}

pub fn bar_for_n(key: &'static str, part: u8, bar: Bar) -> Option<AnyElement> {
    let h = handle_n(key, part);
    match bar {
        Bar::Thin => thin_scrollbar_div(&h),
        Bar::ThinFade => thin_fade_scrollbar_div(&h),
        Bar::Auto => auto_scrollbar_div(&h),
        Bar::AutoFade => auto_fade_scrollbar_div(&h),
    }
}

pub fn host(bar: Bar) -> gpui::Div {
    let d = div().relative().flex().flex_col();
    match bar {
        Bar::ThinFade => d.group(THIN_FADE_GROUP),
        Bar::AutoFade => d.group(AUTO_FADE_GROUP),
        _ => d,
    }
}

pub fn auto_scrollbar(state: &ListState, scope: u64) -> Option<AnyElement> {
    let vh = f32::from(state.viewport_bounds().size.height);
    let max = f32::from(state.max_offset_for_scrollbar().y);
    let off = -f32::from(state.scroll_px_offset_for_scrollbar().y);
    let now = (vh > 0. && max > 0.).then_some((vh, max, off));
    let (vh, max, off) = held("auto-list", state, now).unwrap_or((vh, max, off));
    let settled = SETTLE.with_borrow_mut(|s| s.pass(scope, state.item_count(), vh, max));
    auto(Target::List(state.clone()), vh, if settled { max } else { 0. }, off, f32::from(z(36.)))
}

pub fn auto_thumb(state: &ListState) -> f32 {
    let vh = f32::from(state.viewport_bounds().size.height);
    let max = f32::from(state.max_offset_for_scrollbar().y);
    if vh <= 0. || max <= 0. {
        return 0.;
    }
    Geom::new(vh, (vh - f32::from(z(36.))).max(0.), max, 0.).thumb
}

pub const AUTO_FADE_GROUP: &str = "auto-fade-scroller";

pub fn auto_fade_scrollbar_div(scroll: &ScrollHandle) -> Option<AnyElement> {
    let bar = auto_scrollbar_div(scroll)?;
    Some(div().absolute().top_0().right_0().bottom_0().w(z(16.)).opacity(0.).group_hover(AUTO_FADE_GROUP, |s| s.opacity(1.)).child(bar).into_any_element())
}

pub fn auto_scrollbar_div(scroll: &ScrollHandle) -> Option<AnyElement> {
    auto(
        Target::Handle(scroll.clone()),
        f32::from(scroll.bounds().size.height),
        f32::from(scroll.max_offset().y),
        -f32::from(scroll.offset().y),
        0.,
    )
}

fn trace(kind: &str, target: &Target, vh: f32, max: f32, off: f32, geom: Option<Geom>) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("PHX_SCROLLBAR_TRACE").is_some()) {
        return;
    }
    let at = match target {
        Target::Handle(h) => h.bounds().origin,
        Target::List(l) | Target::Estimated(l, ..) => l.viewport_bounds().origin,
    };
    let key: &str = if let Target::Estimated(_, key, _) = target { key } else { "-" };
    match geom {
        Some(g) => eprintln!("scrollbar {kind} {key} at={:.0},{:.0} vh={vh:.1} max={max:.1} off={off:.1} thumb={:.0} top={:.0}", f32::from(at.x), f32::from(at.y), g.thumb.round(), g.top.round()),
        None => eprintln!("scrollbar {kind} {key} at={:.0},{:.0} vh={vh:.1} max={max:.1} off={off:.1} hidden", f32::from(at.x), f32::from(at.y)),
    }
}

fn auto(target: Target, vh: f32, max: f32, off: f32, track_margin_bottom: f32) -> Option<AnyElement> {
    if vh <= 0. {
        return None;
    }
    let track = (vh - track_margin_bottom).max(0.);
    let border = f32::from(z(4.));
    let bar = div()
        .absolute()
        .top_0()
        .right_0()
        .bottom_0()
        .w(z(16.))
        .child(
            div()
                .absolute()
                .top(px(border))
                .h(px((track - 2. * border).max(0.)))
                .left(z(4.))
                .w(z(8.))
                .rounded(z(4.))
                .bg(c(tok(idx::SCROLLBAR_AUTO_TRACK))),
        );
    if max <= 0. {
        trace("auto", &target, vh, max, off, None);
        return Some(bar.into_any_element());
    }
    let geom = Geom::new(vh, track, max, off);
    trace("auto", &target, vh, max, off, Some(geom));
    let thumb_el = div()
        .absolute()
        .top(px(geom.top.round() + border))
        .h(px((geom.thumb.round() - 2. * border).max(0.)))
        .left(z(4.))
        .w(z(8.))
        .rounded(z(4.))
        .bg(c(tok(idx::SCROLLBAR_AUTO_THUMB)));
    Some(bar.child(thumb_el).child(interact(target, geom)).into_any_element())
}

pub fn thin_scrollbar_div(scroll: &ScrollHandle) -> Option<AnyElement> {
    thin(
        Target::Handle(scroll.clone()),
        f32::from(scroll.bounds().size.height),
        f32::from(scroll.max_offset().y),
        -f32::from(scroll.offset().y),
        false,
    )
}

pub const THIN_FADE_GROUP: &str = "thin-fade-scroller";

pub fn thin_fade_scrollbar(key: &'static str, state: &ListState) -> Option<AnyElement> {
    thin_estimated(key, state, true)
}

pub fn thin_list_scrollbar(key: &'static str, state: &ListState) -> Option<AnyElement> {
    thin_estimated(key, state, false)
}

fn thin_estimated(key: &'static str, state: &ListState, fade: bool) -> Option<AnyElement> {
    let Some((vh, max, off)) = held(key, state, estimated_geometry(key, state)) else {
        trace("thin", &Target::Estimated(state.clone(), key, 0.), f32::from(state.viewport_bounds().size.height), f32::from(state.max_offset_for_scrollbar().y), 0., None);
        return None;
    };
    thin(Target::Estimated(state.clone(), key, max), vh, max, off, fade)
}

pub fn thin_fade_scrollbar_div(scroll: &ScrollHandle) -> Option<AnyElement> {
    thin(
        Target::Handle(scroll.clone()),
        f32::from(scroll.bounds().size.height),
        f32::from(scroll.max_offset().y),
        -f32::from(scroll.offset().y),
        true,
    )
}

fn thin(target: Target, vh: f32, max: f32, off: f32, fade: bool) -> Option<AnyElement> {
    if vh <= 0. || max <= 0. {
        if vh > 0. {
            trace("thin", &target, vh, max, off, None);
        }
        return None;
    }
    let geom = Geom::new(vh, vh, max, off);
    trace("thin", &target, vh, max, off, Some(geom));
    let bar = div().absolute().top_0().right_0().bottom_0().w(z(8.)).bg(c(tok(idx::SCROLLBAR_THIN_TRACK)));
    let bar = if fade { bar.opacity(0.).group_hover(THIN_FADE_GROUP, |s| s.opacity(1.)) } else { bar };
    Some(
        bar.child(
            div()
                .absolute()
                .top(px(geom.top.round()) + z(2.))
                .h(px(geom.thumb.round()) - z(4.))
                .left(z(2.))
                .w(z(4.))
                .rounded(z(2.))
                .bg(c(tok(idx::SCROLLBAR_THIN_THUMB))),
        )
        .child(interact(target, geom))
        .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::{Estimate, Geom, HOLD_FRAMES, Held, SETTLE_LIMIT, Settle};

    fn row_height(ix: usize) -> f32 {
        if ix.is_multiple_of(9) { 40. } else if ix.is_multiple_of(5) { 92. } else { 44. }
    }

    #[test]
    fn the_thin_thumb_keeps_its_size_while_rows_get_measured() {
        let (n, vh) = (150usize, 700.);
        let mut e = Estimate::default();
        let mut thumbs = Vec::new();
        for frame in 0..120 {
            let top = frame;
            let mut y = 0.;
            let shown: Vec<(usize, f32)> = (top..n)
                .take_while(|ix| {
                    let keep = y < vh + 300.;
                    y += row_height(*ix);
                    keep
                })
                .map(|ix| (ix, row_height(ix)))
                .collect();
            e.observe(n, top, shown);
            let (vh, max, off) = e.geometry(vh, top, 0., false).expect("the list overflows");
            let g = Geom::new(vh, vh, max, off);
            thumbs.push((g.thumb, g.top));
        }
        for (i, w) in thumbs.windows(2).enumerate().skip(1) {
            assert!((w[1].0 - w[0].0).abs() < 0.5, "frame {i}: the thumb went from {} to {} px", w[0].0, w[1].0);
            assert!(w[1].1 >= w[0].1 - 0.01, "frame {i}: the thumb moved back from {} to {} while scrolling down", w[0].1, w[1].1);
        }
    }

    #[test]
    fn the_chat_thumb_waits_for_the_opened_channel_to_be_measured() {
        let mut s = Settle::default();
        assert!(!s.pass(7, 50, 550., 9000.));
        assert!(!s.pass(7, 50, 550., 8600.));
        assert!(!s.pass(7, 50, 550., 8200.));
        assert!(!s.pass(7, 50, 550., 8200.));
        assert!(s.pass(7, 50, 550., 8200.));
        assert!(s.pass(7, 51, 550., 8260.));
        assert!(s.pass(7, 51, 550., 8000.));
        assert!(s.pass(7, 0, 550., 0.));
        assert!(!s.pass(7, 100, 550., 36818.));
        assert!(!s.pass(8, 50, 550., 3000.));
        let mut grow = Settle::default();
        let shown = (0..40).map(|i| grow.pass(1, 50, 550., 1000. + i as f32 * 10.)).position(|v| v);
        assert_eq!(shown, Some(SETTLE_LIMIT as usize));
    }

    #[test]
    fn a_reset_list_keeps_its_bar_until_it_is_measured_again() {
        let mut h = Held::default();
        let g = (572., 3248.7, 0.);
        assert_eq!(h.pass(80, 572., Some(g)), Some(g));
        for _ in 0..HOLD_FRAMES {
            assert_eq!(h.pass(80, 572., None), Some(g));
        }
        assert_eq!(h.pass(80, 572., None), None);
        assert_eq!(h.pass(80, 572., Some(g)), Some(g));
        assert_eq!(h.pass(81, 572., None), Some(g));
        assert_eq!(h.pass(81, 600., None), None);
    }

    #[test]
    fn rows_prepended_above_keep_the_known_heights() {
        let mut e = Estimate::default();
        e.observe(3, 0, [(0, 10.), (1, 20.), (2, 30.)]);
        e.observe(5, 2, [(2, 10.)]);
        assert_eq!(e.heights, vec![None, None, Some(10.), Some(20.), Some(30.)]);
        let at = e.list_offset(45.).expect("inside the list");
        assert_eq!(at.item_ix, 2);
        assert!((f32::from(at.offset_in_item) - 5.).abs() < 1e-3);
    }

    #[test]
    fn thumb_follows_the_offset_and_maps_back_linearly() {
        let g = Geom::new(560., 560., 17307., 8000.);
        assert!((g.thumb - 40.).abs() < 1e-3);
        assert!((g.top - 520. * 8000. / 17307.).abs() < 1e-2);
        assert!((g.offset_for(g.top + 66.7) - 8000. - 66.7 * 17307. / 520.).abs() < 1.);
        assert_eq!(g.offset_for(-10.), 0.);
        assert_eq!(g.offset_for(10_000.), 17307.);
    }

    #[test]
    fn a_click_above_or_below_the_thumb_pages_toward_it() {
        let g = Geom::new(400., 400., 400., 200.);
        assert_eq!(g.thumb, 200.);
        assert_eq!(g.top, 100.);
        assert_eq!(g.side(50.), Some(-1.));
        assert_eq!(g.side(150.), None);
        assert_eq!(g.side(350.), Some(1.));
    }
}
