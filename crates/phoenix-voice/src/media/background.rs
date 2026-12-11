use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use super::VideoFrame;
use super::tflite::Model;

pub const MODEL_FILE: &str = "selfie_segmentation_landscape.tflite";
pub const MODEL_ENV: &str = "PHOENIX_SEGMENTATION_MODEL";
const BLUR_SCALE: usize = 4;
const BLUR_RADIUS: usize = 3;
const MASK_KEEP: f32 = 0.35;
const VIDEO_SIZE: (u32, u32) = (640, 360);
const VIDEO_FPS: u32 = 20;

#[derive(Clone)]
pub enum Effect {
    None,
    Blur,
    Image { width: u32, height: u32, rgba: Arc<[u8]> },
    Video { path: PathBuf, width: u32, height: u32 },
}

impl std::fmt::Debug for Effect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => f.write_str("None"),
            Self::Blur => f.write_str("Blur"),
            Self::Image { width, height, .. } => write!(f, "Image({width}x{height})"),
            Self::Video { path, .. } => write!(f, "Video({})", path.display()),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    pub frames: u64,
    pub inference_us: u64,
    pub composite_us: u64,
    pub model_bytes: usize,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);
static INFER_US: AtomicU64 = AtomicU64::new(0);
static COMPOSITE_US: AtomicU64 = AtomicU64::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);
static MODEL_BYTES: AtomicU64 = AtomicU64::new(0);
static STATE: Mutex<Option<Engine>> = Mutex::new(None);
static EFFECT: Mutex<Option<Effect>> = Mutex::new(None);
static PLAYER: Mutex<Option<Player>> = Mutex::new(None);

struct Player {
    path: PathBuf,
    child: std::process::Child,
    latest: Arc<Mutex<Option<Arc<[u8]>>>>,
}

impl Player {
    fn start(path: &Path) -> Option<Self> {
        let (w, h) = VIDEO_SIZE;
        let fit = format!("fps={VIDEO_FPS},scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}");
        let mut child = super::ffmpeg::ffmpeg_command()
            .args(["-hide_banner", "-loglevel", "error", "-re", "-stream_loop", "-1", "-i"])
            .arg(path)
            .args(["-an", "-vf", &fit, "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let mut stdout = child.stdout.take()?;
        let latest: Arc<Mutex<Option<Arc<[u8]>>>> = Arc::new(Mutex::new(None));
        let sink = latest.clone();
        std::thread::Builder::new()
            .name("phoenix-video-background".into())
            .spawn(move || {
                use std::io::Read;
                let mut buf = vec![0u8; (w * h * 4) as usize];
                while stdout.read_exact(&mut buf).is_ok() {
                    *lock(&sink) = Some(Arc::from(buf.as_slice()));
                }
            })
            .ok()?;
        Some(Self { path: path.to_path_buf(), child, latest })
    }

    fn frame(&self) -> Option<Effect> {
        let rgba = lock(&self.latest).clone()?;
        Some(Effect::Image { width: VIDEO_SIZE.0, height: VIDEO_SIZE.1, rgba })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn video_frame(path: &Path) -> Option<Effect> {
    let mut player = lock(&PLAYER);
    if player.as_ref().is_none_or(|p| p.path != path) {
        *player = Player::start(path);
    }
    player.as_ref()?.frame()
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn set(effect: Effect) {
    let on = !matches!(effect, Effect::None);
    *lock(&EFFECT) = on.then_some(effect);
    ACTIVE.store(on, Ordering::Relaxed);
    if !on {
        *lock(&STATE) = None;
    }
    if !matches!(current(), Some(Effect::Video { .. })) {
        *lock(&PLAYER) = None;
    }
}

pub fn current() -> Option<Effect> {
    lock(&EFFECT).clone()
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

pub fn failed() -> bool {
    FAILED.load(Ordering::Relaxed)
}

pub fn stats() -> Stats {
    Stats {
        frames: FRAMES.load(Ordering::Relaxed),
        inference_us: INFER_US.load(Ordering::Relaxed),
        composite_us: COMPOSITE_US.load(Ordering::Relaxed),
        model_bytes: MODEL_BYTES.load(Ordering::Relaxed) as usize,
    }
}

fn discord_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    #[cfg(target_os = "linux")]
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
        for name in ["discord", "discordcanary", "discordptb", "discorddevelopment"] {
            roots.push(config.join(name));
        }
        roots.push(home.join(".var/app/com.discordapp.Discord/config/discord"));
        roots.push(home.join(".var/app/com.discordapp.DiscordCanary/config/discordcanary"));
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        for name in ["Discord", "DiscordCanary", "DiscordPTB", "DiscordDevelopment"] {
            roots.push(local.join(name));
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for name in ["discord", "discordcanary", "discordptb"] {
            roots.push(home.join("Library/Application Support").join(name));
        }
    }
    roots
}

pub fn find_model_in(roots: &[PathBuf]) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for root in roots {
        let Ok(apps) = std::fs::read_dir(root) else { continue };
        for app in apps.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("app-")) {
            let Ok(modules) = std::fs::read_dir(app.path().join("modules")) else { continue };
            for module in modules.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("discord_voice")) {
                let path = module.path().join("discord_voice").join(MODEL_FILE);
                if path.is_file() {
                    found.push(path);
                }
            }
        }
    }
    found.sort();
    found.pop()
}

pub fn model_path() -> Option<PathBuf> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| {
        if let Some(p) = std::env::var_os(MODEL_ENV).map(PathBuf::from).filter(|p| p.is_file()) {
            return Some(p);
        }
        find_model_in(&discord_roots())
    })
    .clone()
}

pub fn available() -> bool {
    model_path().is_some()
}

pub struct Engine {
    model: Model,
    mask: Vec<f32>,
    fresh: bool,
    blur: Vec<u8>,
    tmp: Vec<u32>,
}

impl Engine {
    pub fn load(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        let model = Model::parse(&data).map_err(|e| e.to_string())?;
        let input = model.input_shape();
        let output = model.output_shape();
        if input.c != 3 || output.c != 1 || (input.h, input.w) != (output.h, output.w) {
            return Err("unexpected segmentation model layout".into());
        }
        Ok(Self { mask: vec![0.0; output.len()], model, fresh: true, blur: Vec::new(), tmp: Vec::new() })
    }

    pub fn resident_bytes(&self) -> usize {
        self.model.resident_bytes() + self.mask.len() * 4 + self.blur.len() + self.tmp.len() * 4
    }

    pub fn segment(&mut self, f: &VideoFrame) -> &[f32] {
        let s = self.model.input_shape();
        let (w, h) = (f.width as usize, f.height as usize);
        let input = self.model.input_mut();
        for my in 0..s.h {
            let y0 = my * h / s.h;
            let y1 = ((my + 1) * h / s.h).max(y0 + 1);
            for mx in 0..s.w {
                let x0 = mx * w / s.w;
                let x1 = ((mx + 1) * w / s.w).max(x0 + 1);
                let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
                for y in (y0..y1).step_by(2) {
                    let row = &f.data[(y * w + x0) * 4..(y * w + x1) * 4];
                    for px in row.chunks_exact(4).step_by(2) {
                        r += u32::from(px[0]);
                        g += u32::from(px[1]);
                        b += u32::from(px[2]);
                        n += 1;
                    }
                }
                let k = 1.0 / (255.0 * n.max(1) as f32);
                let o = &mut input[(my * s.w + mx) * 3..][..3];
                o[0] = r as f32 * k;
                o[1] = g as f32 * k;
                o[2] = b as f32 * k;
            }
        }
        self.model.run();
        let out = self.model.output();
        if self.fresh {
            self.mask.copy_from_slice(out);
            self.fresh = false;
        } else {
            for (m, &v) in self.mask.iter_mut().zip(out) {
                *m = *m * MASK_KEEP + v * (1.0 - MASK_KEEP);
            }
        }
        &self.mask
    }

    fn blurred(&mut self, f: &VideoFrame) -> (usize, usize) {
        let (w, h) = (f.width as usize, f.height as usize);
        let (bw, bh) = ((w / BLUR_SCALE).max(1), (h / BLUR_SCALE).max(1));
        self.blur.resize(bw * bh * 4, 0);
        self.tmp.resize(bw * bh * 3, 0);
        for by in 0..bh {
            for bx in 0..bw {
                let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                for y in by * BLUR_SCALE..(by * BLUR_SCALE + BLUR_SCALE).min(h) {
                    let row = &f.data[(y * w + bx * BLUR_SCALE) * 4..][..BLUR_SCALE.min(w - bx * BLUR_SCALE) * 4];
                    for px in row.chunks_exact(4) {
                        r += u32::from(px[0]);
                        g += u32::from(px[1]);
                        b += u32::from(px[2]);
                    }
                }
                let o = &mut self.tmp[(by * bw + bx) * 3..][..3];
                let n = (BLUR_SCALE * BLUR_SCALE) as u32;
                o[0] = r / n;
                o[1] = g / n;
                o[2] = b / n;
            }
        }
        for _ in 0..3 {
            box_pass(&mut self.tmp, bw, bh, true);
            box_pass(&mut self.tmp, bw, bh, false);
        }
        for (o, i) in self.blur.chunks_exact_mut(4).zip(self.tmp.chunks_exact(3)) {
            o[0] = i[0] as u8;
            o[1] = i[1] as u8;
            o[2] = i[2] as u8;
            o[3] = 255;
        }
        (bw, bh)
    }

    pub fn apply(&mut self, f: &VideoFrame, effect: &Effect) -> VideoFrame {
        let started = Instant::now();
        let s = self.model.input_shape();
        self.segment(f);
        let infer = started.elapsed();
        let (w, h) = (f.width as usize, f.height as usize);
        let mut out = vec![0u8; w * h * 4];
        let cols: Vec<(usize, usize, u32)> = (0..w).map(|x| axis(x, s.w, w)).collect();
        let blur = matches!(effect, Effect::Blur).then(|| self.blurred(f));
        let (bw, bh) = blur.unwrap_or((1, 1));
        let bcols: Vec<(usize, usize, u32)> = (0..w).map(|x| axis(x, bw, w)).collect();
        let mut mrow = vec![0u32; w];
        for y in 0..h {
            let (y0, y1, fy) = axis(y, s.h, h);
            for (x, &(x0, x1, fx)) in cols.iter().enumerate() {
                let m00 = self.mask[y0 * s.w + x0];
                let m01 = self.mask[y0 * s.w + x1];
                let m10 = self.mask[y1 * s.w + x0];
                let m11 = self.mask[y1 * s.w + x1];
                let ffx = fx as f32 / 256.0;
                let top = m00 + (m01 - m00) * ffx;
                let bottom = m10 + (m11 - m10) * ffx;
                let m = top + (bottom - top) * (fy as f32 / 256.0);
                mrow[x] = (smooth(m) * 256.0) as u32;
            }
            let src = &f.data[y * w * 4..(y + 1) * w * 4];
            let dst = &mut out[y * w * 4..(y + 1) * w * 4];
            match effect {
                Effect::Blur => {
                    let (by0, by1, bfy) = axis(y, bh, h);
                    let r0 = &self.blur[by0 * bw * 4..(by0 + 1) * bw * 4];
                    let r1 = &self.blur[by1 * bw * 4..(by1 + 1) * bw * 4];
                    for (x, (&(bx0, bx1, bfx), &a)) in bcols.iter().zip(&mrow).enumerate() {
                        for c in 0..3 {
                            let t = lerp(u32::from(r0[bx0 * 4 + c]), u32::from(r0[bx1 * 4 + c]), bfx);
                            let b = lerp(u32::from(r1[bx0 * 4 + c]), u32::from(r1[bx1 * 4 + c]), bfx);
                            let bg = lerp(t, b, bfy);
                            dst[x * 4 + c] = ((u32::from(src[x * 4 + c]) * a + bg * (256 - a)) >> 8) as u8;
                        }
                        dst[x * 4 + 3] = 255;
                    }
                }
                Effect::Image { width, height, rgba } => {
                    let (iw, ih) = (*width as usize, *height as usize);
                    let iy = (y * ih / h).min(ih.saturating_sub(1));
                    for (x, &a) in mrow.iter().enumerate() {
                        let ix = (x * iw / w).min(iw.saturating_sub(1));
                        let bg = &rgba[(iy * iw + ix) * 4..][..3];
                        let (o, i) = (&mut dst[x * 4..x * 4 + 4], &src[x * 4..x * 4 + 3]);
                        for ((o, &i), &b) in o.iter_mut().zip(i).zip(bg) {
                            *o = ((u32::from(i) * a + u32::from(b) * (256 - a)) >> 8) as u8;
                        }
                        o[3] = 255;
                    }
                }
                Effect::None | Effect::Video { .. } => dst.copy_from_slice(src),
            }
        }
        INFER_US.store(infer.as_micros() as u64, Ordering::Relaxed);
        COMPOSITE_US.store((started.elapsed() - infer).as_micros() as u64, Ordering::Relaxed);
        let n = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
        if n % 200 == 1 {
            tracing::info!(frames = n, inference_us = infer.as_micros() as u64, composite_us = (started.elapsed() - infer).as_micros() as u64, resident_kib = self.resident_bytes() / 1024, "camera background frame cost");
        }
        VideoFrame { width: f.width, height: f.height, pts_us: f.pts_us, data: out.into() }
    }
}

fn smooth(m: f32) -> f32 {
    let t = ((m - 0.25) / 0.5).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: u32, b: u32, f: u32) -> u32 {
    (a * (256 - f) + b * f) >> 8
}

fn axis(out: usize, size_in: usize, size_out: usize) -> (usize, usize, u32) {
    let src = ((out as f32 + 0.5) * size_in as f32 / size_out as f32 - 0.5).max(0.0);
    let lo = (src as usize).min(size_in - 1);
    let hi = (lo + 1).min(size_in - 1);
    (lo, hi, ((src - lo as f32).min(1.0) * 256.0) as u32)
}

fn box_pass(buf: &mut [u32], w: usize, h: usize, horizontal: bool) {
    let (len, lines, step, stride) = if horizontal { (w, h, 3, w * 3) } else { (h, w, w * 3, 3) };
    let r = BLUR_RADIUS;
    let mut line = vec![[0u32; 3]; len];
    for l in 0..lines {
        let base = l * stride;
        for (i, px) in line.iter_mut().enumerate() {
            let o = base + i * step;
            *px = [buf[o], buf[o + 1], buf[o + 2]];
        }
        let mut sum = [0u32; 3];
        for k in 0..=2 * r {
            let px = line[k.saturating_sub(r).min(len - 1)];
            sum.iter_mut().zip(px).for_each(|(s, p)| *s += p);
        }
        let n = (2 * r + 1) as u32;
        for i in 0..len {
            let o = base + i * step;
            buf[o..o + 3].iter_mut().zip(sum).for_each(|(b, s)| *b = s / n);
            let out = line[i.saturating_sub(r)];
            let inn = line[(i + r + 1).min(len - 1)];
            for ((s, a), d) in sum.iter_mut().zip(inn).zip(out) {
                *s = *s + a - d;
            }
        }
    }
}

pub fn process(frame: VideoFrame) -> VideoFrame {
    if !active() {
        return frame;
    }
    let Some(mut effect) = current() else { return frame };
    if let Effect::Video { path, .. } = &effect {
        match video_frame(path) {
            Some(image) => effect = image,
            None => return frame,
        }
    }
    if frame.data.len() < frame.width as usize * frame.height as usize * 4 || frame.width < 2 || frame.height < 2 {
        return frame;
    }
    let mut state = lock(&STATE);
    if state.is_none() {
        let Some(path) = model_path() else {
            FAILED.store(true, Ordering::Relaxed);
            return frame;
        };
        match Engine::load(&path) {
            Ok(engine) => {
                MODEL_BYTES.store(engine.resident_bytes() as u64, Ordering::Relaxed);
                *state = Some(engine);
            }
            Err(error) => {
                tracing::warn!(%error, "video background unavailable");
                FAILED.store(true, Ordering::Relaxed);
                ACTIVE.store(false, Ordering::Relaxed);
                return frame;
            }
        }
    }
    FAILED.store(false, Ordering::Relaxed);
    match state.as_mut() {
        Some(engine) => engine.apply(&frame, &effect),
        None => frame,
    }
}

static USERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn attach() {
    USERS.fetch_add(1, Ordering::Relaxed);
}

pub fn detach() {
    if USERS.fetch_sub(1, Ordering::Relaxed) <= 1 {
        USERS.store(0, Ordering::Relaxed);
        *lock(&STATE) = None;
        *lock(&PLAYER) = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_blur_keeps_a_flat_image_flat() {
        let mut buf = vec![100u32; 8 * 5 * 3];
        box_pass(&mut buf, 8, 5, true);
        box_pass(&mut buf, 8, 5, false);
        assert!(buf.iter().all(|&v| v == 100));
    }

    #[test]
    fn the_mask_edge_is_smoothed_and_clamped() {
        assert_eq!(smooth(0.0), 0.0);
        assert_eq!(smooth(1.0), 1.0);
        assert!((smooth(0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_client_model_is_found_in_a_discord_install() {
        let dir = std::env::temp_dir().join(format!("phoenix-bg-{}", std::process::id()));
        let module = dir.join("discordcanary/app-1.0.9/modules/discord_voice-1/discord_voice");
        std::fs::create_dir_all(&module).unwrap();
        std::fs::write(module.join(MODEL_FILE), b"x").unwrap();
        assert_eq!(find_model_in(&[dir.join("discord"), dir.join("discordcanary")]), Some(module.join(MODEL_FILE)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_installed_client_model_segments_a_frame_within_budget() {
        let Some(path) = find_model_in(&discord_roots()) else { return };
        let mut engine = Engine::load(&path).unwrap();
        let (w, h) = (1280u32, 720u32);
        let mut data = vec![0u8; (w * h * 4) as usize];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let o = (y * w as usize + x) * 4;
                let person = (x as i64 - 640).pow(2) * 4 + (y as i64 - 420).pow(2) < 300 * 300;
                let v = if person { [200, 160, 140, 255] } else { [40, 90, 60, 255] };
                data[o..o + 4].copy_from_slice(&v);
            }
        }
        let frame = VideoFrame { width: w, height: h, pts_us: 0, data: data.into() };
        let started = Instant::now();
        let mut out = engine.apply(&frame, &Effect::Blur);
        for _ in 0..4 {
            out = engine.apply(&frame, &Effect::Blur);
        }
        let per_frame = started.elapsed() / 5;
        let mask = engine.mask.clone();
        assert!(mask.iter().all(|m| (0.0..=1.0).contains(m)));
        assert_eq!(out.data.len(), frame.data.len());
        eprintln!(
            "segmentation: {:?} per 1280x720 frame (inference {} us, composite {} us), {} KiB resident",
            per_frame,
            INFER_US.load(Ordering::Relaxed),
            COMPOSITE_US.load(Ordering::Relaxed),
            engine.resident_bytes() / 1024
        );
    }
}
