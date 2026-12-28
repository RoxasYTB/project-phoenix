pub fn lin(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

pub fn unlin(v: f32) -> f32 {
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }
}

pub fn luminance(rgb: u32) -> f32 {
    let ch = |s: u32| lin(((rgb >> s) & 0xff) as f32 / 255.);
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}

pub fn lab_shift(rgb: u32, d: f32) -> u32 {
    let ch = |s: u32| lin(((rgb >> s) & 0xff) as f32 / 255.);
    let (r, g, b) = (ch(16), ch(8), ch(0));
    let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
    let y = 0.2126729 * r + 0.7151522 * g + 0.072175 * b;
    let zz = (0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883;
    let f = |t: f32| if t > 0.008856452 { t.cbrt() } else { t / 0.12841855 + 0.137_931_03 };
    let (fx, fy, fz) = (f(x), f(y), f(zz));
    let (l, a, bb) = (116. * fy - 16. + d, 500. * (fx - fy), 200. * (fy - fz));
    let fy = (l + 16.) / 116.;
    let inv = |t: f32| if t > 0.206_896_55 { t * t * t } else { 0.12841855 * (t - 0.137_931_03) };
    let (x, y, zz) = (0.95047 * inv(fy + a / 500.), inv(fy), 1.08883 * inv(fy - bb / 200.));
    let r = 3.2404542 * x - 1.5371385 * y - 0.4985314 * zz;
    let g = -0.969266 * x + 1.8760108 * y + 0.041556 * zz;
    let b = 0.0556434 * x - 0.2040259 * y + 1.0572252 * zz;
    let q = |v: f32| (unlin(v).clamp(0., 1.) * 255.).round() as u32;
    (q(r) << 16) | (q(g) << 8) | q(b)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

pub fn hex_to_rgb(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

pub fn rgb_to_hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub fn rgb_to_hsv(c: [u8; 3]) -> Hsv {
    let [r, g, b] = c.map(|x| x as f32 / 255.);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0. {
        0.
    } else if max == r {
        60. * (((g - b) / d).rem_euclid(6.))
    } else if max == g {
        60. * ((b - r) / d + 2.)
    } else {
        60. * ((r - g) / d + 4.)
    };
    Hsv { h, s: if max == 0. { 0. } else { d / max }, v: max }
}

pub fn hsv_to_rgb(c: Hsv) -> [u8; 3] {
    let h = c.h.rem_euclid(360.) / 60.;
    let ch = c.v * c.s;
    let x = ch * (1. - (h % 2. - 1.).abs());
    let (r, g, b) = match h as u32 {
        0 => (ch, x, 0.),
        1 => (x, ch, 0.),
        2 => (0., ch, x),
        3 => (0., x, ch),
        4 => (x, 0., ch),
        _ => (ch, 0., x),
    };
    let m = c.v - ch;
    [r, g, b].map(|v| ((v + m) * 255.).round().clamp(0., 255.) as u8)
}

pub fn parse_hex_input(v: &str) -> Option<[u8; 3]> {
    let v = v.trim().trim_start_matches('#');
    (v.len() == 6).then(|| hex_to_rgb(&format!("#{v}"))).flatten()
}


pub fn portal_rgb(color: (f64, f64, f64)) -> [u8; 3] {
    let ch = |v: f64| (v.clamp(0., 1.) * 255.).round() as u8;
    [ch(color.0), ch(color.1), ch(color.2)]
}

#[cfg(target_os = "linux")]
async fn pick_screen_color_async() -> Option<[u8; 3]> {
    use futures::StreamExt;
    use zbus::zvariant::Value;
    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    let conn = zbus::Connection::session().await.ok()?;
    let token = format!("phoenix_pick_{}", std::process::id());
    let sender = conn.unique_name()?.as_str().trim_start_matches(':').replace('.', "_");
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let request = zbus::Proxy::new(&conn, PORTAL, path.as_str(), "org.freedesktop.portal.Request").await.ok()?;
    let mut responses = request.receive_signal("Response").await.ok()?;
    let screenshot = zbus::Proxy::new(&conn, PORTAL, "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Screenshot").await.ok()?;
    let mut options: std::collections::HashMap<&str, Value<'_>> = std::collections::HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    let _: zbus::zvariant::OwnedObjectPath = screenshot.call("PickColor", &("", options)).await.ok()?;
    let msg = responses.next().await?;
    let body = msg.body();
    let (code, results): (u32, std::collections::HashMap<String, Value<'_>>) = body.deserialize().ok()?;
    if code != 0 {
        return None;
    }
    let Some(Value::Structure(s)) = results.get("color") else { return None };
    let f: Vec<f64> = s.fields().iter().filter_map(|v| if let Value::F64(x) = v { Some(*x) } else { None }).collect();
    (f.len() == 3).then(|| portal_rgb((f[0], f[1], f[2])))
}

#[cfg(not(target_os = "linux"))]
async fn pick_screen_color_async() -> Option<[u8; 3]> {
    None
}

#[cfg(target_os = "linux")]
fn block_on<F: std::future::Future>(f: F) -> F::Output {
    zbus::block_on(f)
}

#[cfg(not(target_os = "linux"))]
fn block_on<F: std::future::Future>(f: F) -> F::Output {
    futures::executor::block_on(f)
}

pub fn pick_screen_color() -> Option<[u8; 3]> {
    block_on(pick_screen_color_async())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_hsv_round_trip() {
        for hex in ["#ff1c90", "#ff7fc0", "#222222", "#cccccc", "#00ff00", "#123456"] {
            let rgb = hex_to_rgb(hex).unwrap();
            assert_eq!(rgb_to_hex(hsv_to_rgb(rgb_to_hsv(rgb))), hex);
        }
        assert_eq!(hex_to_rgb("12345"), None);
        assert_eq!(hex_to_rgb("#zzzzzz"), None);
    }
}
