use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::RenderImage;
use image::{Rgba, RgbaImage};

pub const SPREAD: f32 = 36.;
const BLUR: f32 = 12.;
const RADIUS: f32 = 14.;
const STEP: f32 = 4.;
const STOPS: [u32; 7] = [0x5865f2, 0xb794ff, 0xff8ad1, 0x5865f2, 0x6ee7e0, 0x8b9aff, 0x5865f2];

pub fn conic(dx: f32, dy: f32) -> [f32; 3] {
    let turn = (dx.atan2(-dy).to_degrees() - 180.).rem_euclid(360.);
    let at = turn / 60.;
    let i = (at as usize).min(5);
    let f = at - i as f32;
    let channel = |c: u32, shift: u32| ((c >> shift) & 0xff) as f32;
    [16, 8, 0].map(|s| channel(STOPS[i], s) * (1. - f) + channel(STOPS[i + 1], s) * f)
}

pub fn pixels(w: f32, h: f32) -> RgbaImage {
    let (fw, fh) = (w + 2. * SPREAD, h + 2. * SPREAD);
    let (cols, rows) = ((fw / STEP).round() as u32, (fh / STEP).round() as u32);
    let (sx, sy) = (fw / cols as f32, fh / rows as f32);
    let sharp = RgbaImage::from_fn(cols, rows, |x, y| {
        let (dx, dy) = ((x as f32 + 0.5) * sx - fw / 2., (y as f32 + 0.5) * sy - fh / 2.);
        let (qx, qy) = (dx.abs() - (w / 2. - RADIUS), dy.abs() - (h / 2. - RADIUS));
        let distance = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - RADIUS;
        let cover = (0.5 - distance / STEP).clamp(0., 1.);
        let c = conic(dx, dy).map(|v| (v * cover).round() as u8);
        Rgba([c[0], c[1], c[2], (cover * 255.).round() as u8])
    });
    let mut out = image::imageops::fast_blur(&sharp, BLUR / STEP);
    for p in out.pixels_mut() {
        let a = p.0[3] as f32 / 255.;
        if a > 0. {
            for c in &mut p.0[..3] {
                *c = (*c as f32 / a).round().min(255.) as u8;
            }
        }
    }
    out
}

thread_local! {
    static CACHE: RefCell<HashMap<(u32, u32), Arc<RenderImage>>> = RefCell::new(HashMap::new());
}

const CACHED: usize = 8;

pub fn prune(cx: &mut gpui::App) {
    let stale = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() > CACHED { cache.drain().map(|(_, image)| image).collect() } else { Vec::new() }
    });
    phoenix_media::drop_images_after_draw(stale, cx);
}

pub fn image(w: f32, h: f32) -> Arc<RenderImage> {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache
            .entry((w.round() as u32, h.round() as u32))
            .or_insert_with(|| {
                let mut buf = pixels(w, h);
                for p in buf.pixels_mut() {
                    p.0.swap(0, 2);
                }
                Arc::new(RenderImage::new(vec![image::Frame::new(buf)]))
            })
            .clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glow_follows_the_conic_gradient_and_fades_out() {
        assert_eq!(conic(0., 1.), [88., 101., 242.]);
        assert_eq!(conic(0., -1.), [88., 101., 242.]);
        let g = pixels(320., 248.);
        assert_eq!(g.dimensions(), (98, 80));
        let at = |x: u32, y: u32| g.get_pixel(x, y).0;
        assert!(at(49, 40)[3] > 250);
        assert!(at(0, 0)[3] < 3);
        assert!((100..160).contains(&at(9, 40)[3]));
    }
}
