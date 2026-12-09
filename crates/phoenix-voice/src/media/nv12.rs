//! NV12 (Y plane followed by interleaved UV) to RGBA, BT.601 limited range.
//!
//! Platform-independent so it can be unit-tested anywhere. The Media Foundation
//! decoder (Windows only) hands its output to this.

/// Convert one NV12 frame to tightly packed RGBA.
///
/// `stride` is the byte distance between rows of the Y plane (the UV plane uses
/// the same stride). `width` and `height` are the visible size; both must be even.
/// Returns `None` when `data` is too short for the given geometry.
pub fn nv12_to_rgba(data: &[u8], width: usize, height: usize, stride: usize) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width % 2 != 0 || height % 2 != 0 || stride < width {
        return None;
    }
    let y_len = stride * height;
    let uv_len = stride * (height / 2);
    if data.len() < y_len + uv_len {
        return None;
    }
    let (y_plane, uv_plane) = data.split_at(y_len);

    let mut out = vec![0u8; width * height * 4];
    for row in 0..height {
        let uv_row = &uv_plane[(row / 2) * stride..];
        let y_row = &y_plane[row * stride..];
        let out_row = &mut out[row * width * 4..(row + 1) * width * 4];
        for col in 0..width {
            let y = f32::from(y_row[col]) - 16.0;
            let u = f32::from(uv_row[(col / 2) * 2]) - 128.0;
            let v = f32::from(uv_row[(col / 2) * 2 + 1]) - 128.0;

            let r = 1.164 * y + 1.596 * v;
            let g = 1.164 * y - 0.392 * u - 0.813 * v;
            let b = 1.164 * y + 2.017 * u;

            let px = &mut out_row[col * 4..col * 4 + 4];
            px[0] = r.round().clamp(0.0, 255.0) as u8;
            px[1] = g.round().clamp(0.0, 255.0) as u8;
            px[2] = b.round().clamp(0.0, 255.0) as u8;
            px[3] = 255;
        }
    }
    Some(out)
}

/// Convert tightly packed RGBA to NV12 (BT.601 limited range), with the
/// chroma of each 2x2 block averaged. `width` and `height` must be even.
/// Returns `None` when `rgba` is the wrong length for the geometry.
pub fn rgba_to_nv12(rgba: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width % 2 != 0 || height % 2 != 0 || rgba.len() != width * height * 4 {
        return None;
    }
    let mut out = vec![0u8; width * height * 3 / 2];
    let (y_plane, uv_plane) = out.split_at_mut(width * height);

    let luma = |p: &[u8]| {
        let (r, g, b) = (f32::from(p[0]), f32::from(p[1]), f32::from(p[2]));
        (0.257 * r + 0.504 * g + 0.098 * b + 16.0).round().clamp(0.0, 255.0) as u8
    };
    let chroma = |p: &[u8]| {
        let (r, g, b) = (f32::from(p[0]), f32::from(p[1]), f32::from(p[2]));
        let u = -0.148 * r - 0.291 * g + 0.439 * b + 128.0;
        let v = 0.439 * r - 0.368 * g - 0.071 * b + 128.0;
        (u, v)
    };

    for row in 0..height {
        for col in 0..width {
            let i = (row * width + col) * 4;
            y_plane[row * width + col] = luma(&rgba[i..i + 4]);
        }
    }
    for by in 0..height / 2 {
        for bx in 0..width / 2 {
            let (mut su, mut sv) = (0.0f32, 0.0f32);
            for dy in 0..2 {
                for dx in 0..2 {
                    let i = ((by * 2 + dy) * width + bx * 2 + dx) * 4;
                    let (u, v) = chroma(&rgba[i..i + 4]);
                    su += u;
                    sv += v;
                }
            }
            let o = by * width + bx * 2;
            uv_plane[o] = (su / 4.0).round().clamp(0.0, 255.0) as u8;
            uv_plane[o + 1] = (sv / 4.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Y=16,U=V=128 is black; Y=235,U=V=128 is white.
    #[test]
    fn black_and_white_round_trip() {
        let black = [16u8, 16, 16, 16, 128, 128];
        let rgba = nv12_to_rgba(&black, 2, 2, 2).unwrap();
        assert!(rgba.chunks(4).all(|p| p[..3] == [0, 0, 0] && p[3] == 255));

        let white = [235u8, 235, 235, 235, 128, 128];
        let rgba = nv12_to_rgba(&white, 2, 2, 2).unwrap();
        assert!(rgba.chunks(4).all(|p| p[..3] == [255, 255, 255]));
    }

    #[test]
    fn pure_red_has_high_red_low_green_and_blue() {
        // BT.601 limited-range red is roughly Y=82, U=90, V=240.
        let red = [82u8, 82, 82, 82, 90, 240];
        let rgba = nv12_to_rgba(&red, 2, 2, 2).unwrap();
        let p = &rgba[0..4];
        assert!(p[0] > 240, "red was {}", p[0]);
        assert!(p[1] < 16, "green was {}", p[1]);
        assert!(p[2] < 16, "blue was {}", p[2]);
    }

    #[test]
    fn stride_larger_than_width_is_respected() {
        // width 2, stride 4: the padding bytes must be ignored.
        let black = [16u8, 16, 99, 99, 16, 16, 99, 99, 128, 128, 99, 99];
        let rgba = nv12_to_rgba(&black, 2, 2, 4).unwrap();
        assert!(rgba.chunks(4).all(|p| p[..3] == [0, 0, 0]));
    }

    #[test]
    fn rgba_round_trips_through_nv12() {
        // A flat mid-grey survives the round trip within a rounding step.
        let grey = vec![128u8; 4 * 4 * 4];
        let nv12 = rgba_to_nv12(&grey, 4, 4).unwrap();
        let back = nv12_to_rgba(&nv12, 4, 4, 4).unwrap();
        for (a, b) in grey.chunks(4).zip(back.chunks(4)) {
            for c in 0..3 {
                assert!((i32::from(a[c]) - i32::from(b[c])).abs() <= 4, "{} vs {}", a[c], b[c]);
            }
        }
    }

    #[test]
    fn rgba_to_nv12_rejects_bad_length() {
        assert!(rgba_to_nv12(&[0u8; 10], 2, 2).is_none());
        assert!(rgba_to_nv12(&[0u8; 16], 3, 2).is_none());
    }

    #[test]
    fn rejects_short_or_odd_input() {
        assert!(nv12_to_rgba(&[16; 4], 2, 2, 2).is_none());
        assert!(nv12_to_rgba(&[16; 9], 3, 2, 3).is_none());
        assert!(nv12_to_rgba(&[16; 16], 0, 2, 2).is_none());
    }
}
