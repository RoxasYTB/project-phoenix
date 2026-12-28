use std::sync::atomic::{AtomicU32, Ordering};

static VIEWPORT_W_CSS: AtomicU32 = AtomicU32::new(0);
static SCALE_FACTOR: AtomicU32 = AtomicU32::new(0);

pub fn viewport_w_css() -> f32 {
    f32::from_bits(VIEWPORT_W_CSS.load(Ordering::Relaxed))
}

pub fn set_viewport_w_css(w: f32) {
    VIEWPORT_W_CSS.store(w.to_bits(), Ordering::Relaxed);
}

pub fn set_scale_factor(s: f32) {
    SCALE_FACTOR.store(s.to_bits(), Ordering::Relaxed);
}

pub fn hairline_css() -> f32 {
    let sf = f32::from_bits(SCALE_FACTOR.load(Ordering::Relaxed));
    let s = phoenix_theme::zoom() * if sf > 0. { sf } else { 1. };
    s.floor().max(1.) / s
}
