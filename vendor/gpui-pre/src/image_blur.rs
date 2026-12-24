//! PHOENIX PATCH (blur): CSS `filter: blur(sigma) brightness(b) saturate(s)` for images,
//! computed once per source image, frame, display size and filter, then painted as an
//! ordinary image.
//!
//! The source is area-averaged down to a working size where the standard deviation is
//! between 2 and 4 texels, padded by three deviations of transparency (the blur bleeds
//! past the element like Chromium's), blurred with a separable gaussian in premultiplied
//! alpha, and drawn back over the padded bounds, where bilinear sampling upscales it.

use crate::RenderImage;
use image::{Frame, RgbaImage};
use parking_lot::Mutex;
use std::{collections::HashMap, sync::Arc};

const CAPACITY: usize = 48;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    image: usize,
    frame: usize,
    width: u32,
    height: u32,
    sigma: u32,
    brightness: u32,
    saturate: u32,
}

/// The CSS filter chain applied to an image: `blur(sigma) brightness(brightness)
/// saturate(saturate)`, in that order. `sigma` is in device pixels when it reaches
/// `blurred`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageFilter {
    /// Standard deviation of the gaussian.
    pub sigma: f32,
    /// `brightness()` factor, 1 for none.
    pub brightness: f32,
    /// `saturate()` factor, 1 for none.
    pub saturate: f32,
}

impl ImageFilter {
    /// `filter: blur(sigma)`.
    pub fn blur(sigma: f32) -> Self {
        Self {
            sigma,
            brightness: 1.0,
            saturate: 1.0,
        }
    }

    fn color_matrix(&self) -> Option<[[f32; 3]; 3]> {
        if self.brightness == 1.0 && self.saturate == 1.0 {
            return None;
        }
        let s = self.saturate;
        let b = self.brightness;
        let m = [
            [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s],
            [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
            [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s],
        ];
        Some(m.map(|row| row.map(|v| v * b)))
    }
}

struct Entry {
    image: Arc<RenderImage>,
    pad: f32,
    used: u64,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<Key, Entry>,
    tick: u64,
}

static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// A blurred copy of a source image.
pub struct BlurredImage {
    /// The padded, blurred picture.
    pub image: Arc<RenderImage>,
    /// How far the picture reaches past the source bounds on each side, in device pixels.
    pub pad: f32,
    /// Copies pushed out of the cache, whose atlas tiles can be freed.
    pub evicted: Vec<Arc<RenderImage>>,
}

/// The downscale factor and the working deviation for `sigma` device pixels.
pub fn working_scale(sigma: f32) -> (u32, f32) {
    let mut factor = 1u32;
    while factor < 16 && sigma / (factor * 2) as f32 >= 2.0 {
        factor *= 2;
    }
    (factor, sigma / factor as f32)
}

/// The blurred copy of `source` shown at `width` x `height` device pixels with a
/// deviation of `sigma` device pixels, from the cache when it was already made.
pub fn blurred(
    source: &Arc<RenderImage>,
    frame: usize,
    width: u32,
    height: u32,
    filter: ImageFilter,
) -> Option<BlurredImage> {
    blurred_frame(source, frame, None, width, height, filter)
}

pub(crate) fn blurred_frame(
    source: &Arc<RenderImage>,
    frame: usize,
    selected: Option<&Frame>,
    width: u32,
    height: u32,
    filter: ImageFilter,
) -> Option<BlurredImage> {
    if filter.sigma <= 0.0 || width == 0 || height == 0 {
        return None;
    }
    let key = Key {
        image: source.id.0,
        frame,
        width,
        height,
        sigma: filter.sigma.to_bits(),
        brightness: filter.brightness.to_bits(),
        saturate: filter.saturate.to_bits(),
    };
    let mut guard = CACHE.lock();
    let cache = guard.get_or_insert_with(Cache::default);
    cache.tick += 1;
    let tick = cache.tick;
    if let Some(entry) = cache.entries.get_mut(&key) {
        entry.used = tick;
        return Some(BlurredImage {
            image: entry.image.clone(),
            pad: entry.pad,
            evicted: Vec::new(),
        });
    }
    let (pixels, animated);
    let bytes = if let Some(frame) = selected {
        frame.buffer().as_raw().as_slice()
    } else if let Some(stream) = &source.animation {
        animated = stream.frame(frame)?;
        animated.buffer().as_raw().as_slice()
    } else {
        pixels = source.transient_pixels();
        pixels.get(frame)?.buffer().as_raw().as_slice()
    };
    let size = source.size(frame);
    let (image, pad) = blur_bgra(
        bytes,
        size.width.0.max(0) as u32,
        size.height.0.max(0) as u32,
        width,
        height,
        filter,
    )?;
    let image = Arc::new(image);
    let mut evicted = Vec::new();
    while cache.entries.len() >= CAPACITY {
        let Some(oldest) = cache.entries.iter().min_by_key(|(_, e)| e.used).map(|(k, _)| *k) else {
            break;
        };
        if let Some(entry) = cache.entries.remove(&oldest) {
            evicted.push(entry.image);
        }
    }
    cache.entries.insert(
        key,
        Entry {
            image: image.clone(),
            pad,
            used: tick,
        },
    );
    Some(BlurredImage { image, pad, evicted })
}

/// Filters straight-alpha BGRA pixels. Returns the padded image and its padding in
/// device pixels.
pub fn blur_bgra(
    bytes: &[u8],
    src_width: u32,
    src_height: u32,
    width: u32,
    height: u32,
    filter: ImageFilter,
) -> Option<(RenderImage, f32)> {
    let sigma = filter.sigma;
    let matrix = filter.color_matrix();
    if src_width == 0 || src_height == 0 || bytes.len() < (src_width * src_height * 4) as usize {
        return None;
    }
    let (factor, deviation) = working_scale(sigma);
    let inner_w = width.div_ceil(factor).max(1) as usize;
    let inner_h = height.div_ceil(factor).max(1) as usize;
    let pad = (deviation * 3.0).ceil() as usize;
    let out_w = inner_w + 2 * pad;
    let out_h = inner_h + 2 * pad;
    let mut buf = vec![[0f32; 4]; out_w * out_h];
    area_resample(bytes, src_width as usize, src_height as usize, inner_w, inner_h, |x, y, px| {
        buf[(y + pad) * out_w + x + pad] = px;
    });
    let kernel = gaussian_kernel(deviation, pad);
    let mut tmp = vec![[0f32; 4]; out_w * out_h];
    for y in 0..out_h {
        let row = &buf[y * out_w..(y + 1) * out_w];
        for x in 0..out_w {
            tmp[y * out_w + x] = convolve(&kernel, pad, |k| {
                let sx = x as isize + k;
                if sx < 0 || sx >= out_w as isize {
                    None
                } else {
                    Some(row[sx as usize])
                }
            });
        }
    }
    let mut out = RgbaImage::new(out_w as u32, out_h as u32);
    for x in 0..out_w {
        for y in 0..out_h {
            let p = convolve(&kernel, pad, |k| {
                let sy = y as isize + k;
                if sy < 0 || sy >= out_h as isize {
                    None
                } else {
                    Some(tmp[sy as usize * out_w + x])
                }
            });
            let a = p[3];
            let px = if a <= 1.0 / 512.0 {
                [0, 0, 0, 0]
            } else {
                let (b, g, r) = (p[0] / a, p[1] / a, p[2] / a);
                let (b, g, r) = match &matrix {
                    Some(m) => (
                        m[2][0] * r + m[2][1] * g + m[2][2] * b,
                        m[1][0] * r + m[1][1] * g + m[1][2] * b,
                        m[0][0] * r + m[0][1] * g + m[0][2] * b,
                    ),
                    None => (b, g, r),
                };
                let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
                [byte(b), byte(g), byte(r), byte(a)]
            };
            out.put_pixel(x as u32, y as u32, image::Rgba(px));
        }
    }
    Some((
        RenderImage::new([Frame::new(out)]),
        pad as f32 * factor as f32,
    ))
}

fn gaussian_kernel(deviation: f32, radius: usize) -> Vec<f32> {
    let two_var = 2.0 * deviation * deviation;
    let mut kernel: Vec<f32> = (0..=2 * radius)
        .map(|i| {
            let d = i as f32 - radius as f32;
            (-d * d / two_var).exp()
        })
        .collect();
    let sum: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|w| *w /= sum);
    kernel
}

fn convolve(kernel: &[f32], radius: usize, sample: impl Fn(isize) -> Option<[f32; 4]>) -> [f32; 4] {
    let mut acc = [0f32; 4];
    for (i, w) in kernel.iter().enumerate() {
        if let Some(p) = sample(i as isize - radius as isize) {
            for c in 0..4 {
                acc[c] += p[c] * w;
            }
        }
    }
    acc
}

fn area_resample(
    bytes: &[u8],
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
    mut put: impl FnMut(usize, usize, [f32; 4]),
) {
    let sx = src_w as f32 / dst_w as f32;
    let sy = src_h as f32 / dst_h as f32;
    for y in 0..dst_h {
        let y0 = (y as f32 * sy).floor() as usize;
        let y1 = (((y + 1) as f32 * sy).ceil() as usize).clamp(y0 + 1, src_h);
        for x in 0..dst_w {
            let x0 = (x as f32 * sx).floor() as usize;
            let x1 = (((x + 1) as f32 * sx).ceil() as usize).clamp(x0 + 1, src_w);
            let mut acc = [0f32; 4];
            for row in y0.min(src_h - 1)..y1 {
                for col in x0.min(src_w - 1)..x1 {
                    let i = (row * src_w + col) * 4;
                    let a = bytes[i + 3] as f32 / 255.0;
                    acc[0] += bytes[i] as f32 / 255.0 * a;
                    acc[1] += bytes[i + 1] as f32 / 255.0 * a;
                    acc[2] += bytes[i + 2] as f32 / 255.0 * a;
                    acc[3] += a;
                }
            }
            let n = ((y1 - y0.min(src_h - 1)) * (x1 - x0.min(src_w - 1))) as f32;
            put(x, y, acc.map(|v| v / n));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn working_scale_keeps_the_deviation_small() {
        assert_eq!(working_scale(1.0), (1, 1.0));
        assert_eq!(working_scale(4.0), (2, 2.0));
        assert_eq!(working_scale(24.0), (8, 3.0));
        assert_eq!(working_scale(200.0), (16, 12.5));
    }

    #[test]
    fn blur_spreads_a_square_and_keeps_its_mass() {
        let (w, h) = (16u32, 16u32);
        let mut bytes = vec![0u8; (w * h * 4) as usize];
        for y in 4..12 {
            for x in 4..12 {
                let i = ((y * w + x) * 4) as usize;
                bytes[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        let (img, pad) = blur_bgra(&bytes, w, h, w, h, ImageFilter::blur(2.0)).unwrap();
        let size = img.size(0);
        assert_eq!(pad, 6.0);
        assert_eq!((size.width.0, size.height.0), (28, 28));
        let data = img.as_bytes(0).unwrap();
        let alpha = |x: usize, y: usize| data[(y * 28 + x) * 4 + 3] as f32;
        assert!(alpha(14, 14) > 200.0);
        assert!(alpha(6 + 2, 14) > 10.0 && alpha(6 + 2, 14) < 128.0);
        assert_eq!(alpha(0, 0), 0.0);
        let mass: f32 = (0..28).flat_map(|y| (0..28).map(move |x| (x, y))).map(|(x, y)| alpha(x, y)).sum();
        assert!((mass / 255.0 - 64.0).abs() < 1.0, "{mass}");
        assert_eq!(data[(14 * 28 + 14) * 4], 255);
    }

    #[test]
    fn cache_returns_the_same_copy() {
        let mut frame = RgbaImage::new(8, 8);
        frame.pixels_mut().for_each(|p| *p = image::Rgba([10, 20, 30, 255]));
        let source = Arc::new(RenderImage::new([Frame::new(frame)]));
        let a = blurred(&source, 0, 8, 8, ImageFilter::blur(3.0)).unwrap();
        let b = blurred(&source, 0, 8, 8, ImageFilter::blur(3.0)).unwrap();
        assert_eq!(a.image.id, b.image.id);
        assert_ne!(blurred(&source, 0, 8, 8, ImageFilter::blur(4.0)).unwrap().image.id, a.image.id);
    }

    #[test]
    fn brightness_and_saturate_follow_the_css_matrices() {
        let mut frame = RgbaImage::new(4, 4);
        frame.pixels_mut().for_each(|p| *p = image::Rgba([40, 120, 200, 255]));
        let bytes = frame.as_raw().clone();
        let filter = ImageFilter { sigma: 1.0, brightness: 0.5, saturate: 1.2 };
        let (img, pad) = blur_bgra(&bytes, 4, 4, 4, 4, filter).unwrap();
        let w = 4 + 2 * pad as usize;
        let i = (pad as usize * w + pad as usize + 1) * 4;
        let px = &img.as_bytes(0).unwrap()[i..i + 4];
        let (b, g, r) = (40.0 / 255.0, 120.0 / 255.0, 200.0 / 255.0);
        let s = 1.2;
        let r2 = ((0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b) * 0.5;
        let b2 = ((0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b) * 0.5;
        assert!((px[2] as f32 - r2 * 255.0).abs() <= 2.0, "{px:?}");
        assert!((px[0] as f32 - b2 * 255.0).abs() <= 2.0, "{px:?}");
    }
}
