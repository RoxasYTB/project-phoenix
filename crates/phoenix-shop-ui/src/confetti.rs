use std::cell::RefCell;
use std::time::{Duration, Instant};

use gpui::{AnyElement, IntoElement, Styled};

pub const BURST: usize = 100;
pub const LIFE: Duration = Duration::from_secs(2);
const MAX: usize = 3 * BURST;
pub const GLOW_END: Duration = Duration::from_secs(3);
const SPRING: f32 = 13.04;
const DRAG: f32 = 60. * 0.5 * 1.2041 * 0.001 * 0.166;
const COLOR: u32 = 0x51bc9d;

#[derive(Clone, Copy)]
pub struct Particle {
    born: Instant,
    origin: (f32, f32),
    velocity: (f32, f32),
    size: (f32, f32),
    angle: (f32, f32),
    spin: (f32, f32),
}

pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub opacity: f32,
}

impl Particle {
    pub fn at(&self, now: Instant) -> Option<Frame> {
        let age = now.saturating_duration_since(self.born);
        if age >= LIFE {
            return None;
        }
        let t = age.as_secs_f32();
        let travel = |v: f32| v.signum() * 10. * (DRAG * v.abs() * t).ln_1p() / DRAG;
        let flip = |angle: f32, spin: f32| (angle + spin * 10. * t).to_radians().cos().abs();
        Some(Frame {
            x: self.origin.0 + travel(self.velocity.0),
            y: self.origin.1 + travel(self.velocity.1),
            w: self.size.0 * flip(self.angle.1, self.spin.1),
            h: self.size.1 * flip(self.angle.0, self.spin.0),
            opacity: (2. - t).min(1.),
        })
    }
}

fn remaining(t: f32) -> f32 {
    (1. + SPRING * t) * (-SPRING * t).exp()
}

#[derive(Clone, Copy)]
struct Glow {
    born: Instant,
    from: f32,
}

impl Glow {
    fn at(&self, now: Instant) -> Option<f32> {
        let age = now.saturating_duration_since(self.born);
        if age >= GLOW_END {
            return None;
        }
        let t = age.as_secs_f32();
        let hold = LIFE.as_secs_f32();
        let rise = |t: f32| 1. - (1. - self.from) * remaining(t);
        Some(if t < hold { rise(t) } else { rise(hold) * remaining(t - hold) })
    }
}

#[derive(Default)]
pub struct Confetti {
    glow: Option<Glow>,
    particles: Vec<Particle>,
    celebrated: Option<u64>,
    seed: u64,
}

impl Confetti {
    fn random(&mut self, min: f32, max: f32) -> f32 {
        self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        min + (max - min) * ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn burst(&mut self, now: Instant, area: (f32, f32, f32), reduced: bool) {
        if reduced {
            return;
        }
        self.prune(now);
        self.glow = Some(Glow { born: now, from: self.glow(now, false) });
        let (left, top, side) = area;
        for _ in 0..BURST {
            let p = Particle {
                born: now,
                origin: (self.random(left, left + side), self.random(top, top + side)),
                velocity: (self.random(-20., 20.), self.random(-20., 20.)),
                size: (self.random(2., 3.), self.random(2., 3.)),
                angle: (self.random(0., 360.), self.random(0., 360.)),
                spin: (self.random(-25., 25.), self.random(-25., 25.)),
            };
            self.particles.push(p);
        }
        let extra = self.particles.len().saturating_sub(MAX);
        self.particles.drain(..extra);
    }

    pub fn celebrate(&mut self, quest: u64, completed: bool, now: Instant, area: (f32, f32, f32), reduced: bool) {
        if !completed {
            if self.celebrated == Some(quest) {
                self.celebrated = None;
            }
        } else if self.celebrated != Some(quest) {
            self.celebrated = Some(quest);
            self.burst(now, area, reduced);
        }
    }

    pub fn prune(&mut self, now: Instant) {
        self.particles.retain(|p| p.at(now).is_some());
        if self.particles.is_empty() {
            self.particles = Vec::new();
        }
    }

    pub fn glow(&self, now: Instant, reduced: bool) -> f32 {
        if reduced {
            return 0.;
        }
        self.glow.and_then(|g| g.at(now)).unwrap_or(0.)
    }

    pub fn running(&self, now: Instant) -> bool {
        !self.particles.is_empty() || self.glow.is_some_and(|g| g.at(now).is_some())
    }

    pub fn frames(&mut self, now: Instant, reduced: bool) -> Vec<Frame> {
        if reduced {
            self.particles = Vec::new();
            self.glow = None;
        }
        self.prune(now);
        self.particles.iter().filter_map(|p| p.at(now)).collect()
    }
}

thread_local! {
    static STATE: RefCell<Confetti> = RefCell::new(Confetti::default());
}

pub fn burst(area: (f32, f32, f32)) {
    STATE.with(|s| s.borrow_mut().burst(Instant::now(), area, phoenix_base::prefs::reduced_motion()));
}

pub fn celebrate(quest: u64, completed: bool, area: (f32, f32, f32)) {
    STATE.with(|s| s.borrow_mut().celebrate(quest, completed, Instant::now(), area, phoenix_base::prefs::reduced_motion()));
}

pub fn glow() -> f32 {
    STATE.with(|s| s.borrow().glow(Instant::now(), phoenix_base::prefs::reduced_motion()))
}

pub fn layer() -> AnyElement {
    gpui::canvas(
        |_, _, _| {},
        |b, _, window, _| {
            let now = Instant::now();
            let (frames, running) = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let frames = s.frames(now, phoenix_base::prefs::reduced_motion());
                (frames, s.running(now))
            });
            if !running {
                return;
            }
            let k = phoenix_theme::zoom();
            for f in frames {
                let origin = gpui::point(b.origin.x + gpui::px(f.x * k), b.origin.y + gpui::px(f.y * k));
                let size = gpui::size(gpui::px(f.w * k), gpui::px(f.h * k));
                window.paint_quad(gpui::fill(gpui::Bounds::new(origin, size), phoenix_theme::c(COLOR).opacity(f.opacity)));
            }
            window.request_animation_frame();
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: (f32, f32, f32) = (12., 22., 42.);

    #[test]
    fn a_completed_quest_bursts_once_from_the_ring_then_frees_the_particles() {
        let mut c = Confetti::default();
        let t0 = Instant::now();
        c.celebrate(1, true, t0, AREA, false);
        c.celebrate(1, true, t0, AREA, false);
        let start = c.frames(t0, false);
        assert_eq!(start.len(), BURST);
        assert!(start.iter().all(|f| (12.0..=54.0).contains(&f.x) && (22.0..=64.0).contains(&f.y) && f.opacity == 1.));
        let late = c.frames(t0 + Duration::from_millis(1500), false);
        assert!(late.iter().all(|f| (f.opacity - 0.5).abs() < 1e-3));
        assert!(late.iter().zip(&start).any(|(a, b)| (a.x - b.x).abs() > 100.));
        assert!(c.frames(t0 + LIFE, false).is_empty());
        assert_eq!(c.particles.capacity(), 0);
        c.celebrate(1, false, t0, AREA, false);
        c.celebrate(1, true, t0, AREA, false);
        assert_eq!(c.frames(t0, false).len(), BURST);
    }

    #[test]
    fn reduced_motion_draws_nothing_and_drops_a_running_burst() {
        let mut c = Confetti::default();
        let t0 = Instant::now();
        c.celebrate(1, true, t0, AREA, true);
        assert!(c.frames(t0, false).is_empty());
        c.burst(t0, AREA, false);
        assert!(c.frames(t0, true).is_empty());
        assert_eq!(c.particles.capacity(), 0);
    }

    #[test]
    fn the_glow_comes_and_goes_with_the_burst() {
        let mut c = Confetti::default();
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        assert_eq!(c.glow(t0, false), 0.);
        c.celebrate(1, true, t0, AREA, false);
        assert_eq!(c.glow(t0, false), 0.);
        assert!(c.glow(ms(100), false) > 0.3);
        assert!(c.glow(ms(1000), false) > 0.99);
        c.frames(ms(2100), false);
        assert!(c.running(ms(2100)));
        assert!((0.3..0.9).contains(&c.glow(ms(2100), false)));
        assert_eq!(c.glow(ms(3000), false), 0.);
        assert!(!c.running(ms(3000)));
        c.burst(ms(4000), AREA, false);
        c.burst(ms(5000), AREA, false);
        assert!(c.glow(ms(5000), false) > 0.99);
        assert!(c.glow(ms(6500), false) > 0.99);
        assert_eq!(c.glow(ms(5000), true), 0.);
        c.frames(ms(5000), true);
        assert!(!c.running(ms(5000)));
    }

    #[test]
    fn repeated_hovers_stay_bounded() {
        let mut c = Confetti::default();
        let t0 = Instant::now();
        for _ in 0..10 {
            c.burst(t0, AREA, false);
        }
        assert_eq!(c.frames(t0, false).len(), MAX);
    }
}
