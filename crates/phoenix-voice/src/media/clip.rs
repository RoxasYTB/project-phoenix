use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::EncodedVideo;
use crate::codec::Codec;

pub const AUDIO_RATE: u32 = 48_000;
const MAX_VIDEO_BYTES: usize = 96 * 1024 * 1024;
const SLACK: Duration = Duration::from_secs(2);

static ENABLED: AtomicBool = AtomicBool::new(false);
static SECONDS: AtomicU64 = AtomicU64::new(30);
static BUFFER: Mutex<Option<Buffer>> = Mutex::new(None);

struct Group {
    at: Instant,
    frames: Vec<Arc<[u8]>>,
    bytes: usize,
}

#[derive(Default)]
struct Buffer {
    groups: VecDeque<Group>,
    bytes: usize,
    audio: VecDeque<(Instant, Vec<i16>)>,
}

fn buffer() -> MutexGuard<'static, Option<Buffer>> {
    BUFFER.lock().unwrap_or_else(PoisonError::into_inner)
}

fn window() -> Duration {
    Duration::from_secs(SECONDS.load(Ordering::Relaxed)) + SLACK
}

pub fn configure(enabled: bool, seconds: u64) {
    SECONDS.store(seconds.max(1), Ordering::Relaxed);
    ENABLED.store(enabled, Ordering::Relaxed);
    if !enabled {
        *buffer() = None;
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn begin() {
    if enabled() {
        *buffer() = Some(Buffer::default());
    }
}

pub fn end() {
    *buffer() = None;
}

pub fn recording() -> bool {
    enabled() && buffer().as_ref().is_some_and(|b| !b.groups.is_empty())
}

pub fn buffered_bytes() -> usize {
    buffer().as_ref().map_or(0, |b| b.bytes + b.audio.iter().map(|(_, s)| s.len() * 2).sum::<usize>())
}

pub fn push_video(e: &EncodedVideo) {
    if !enabled() || e.codec != Codec::H264 {
        return;
    }
    let mut slot = buffer();
    let Some(b) = slot.as_mut() else { return };
    let now = Instant::now();
    if e.keyframe {
        b.groups.push_back(Group { at: now, frames: Vec::new(), bytes: 0 });
    }
    let Some(group) = b.groups.back_mut() else { return };
    group.bytes += e.data.len();
    group.frames.push(Arc::from(e.data.as_slice()));
    b.bytes += e.data.len();
    let keep = window();
    while b.groups.len() > 1 && (b.groups.get(1).is_some_and(|g| now.duration_since(g.at) > keep) || b.bytes > MAX_VIDEO_BYTES) {
        if let Some(old) = b.groups.pop_front() {
            b.bytes -= old.bytes;
        }
    }
}

pub fn push_audio(stereo: &[f32]) {
    if !enabled() {
        return;
    }
    let mut slot = buffer();
    let Some(b) = slot.as_mut() else { return };
    let now = Instant::now();
    b.audio.push_back((now, stereo.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect()));
    let keep = window();
    while b.audio.front().is_some_and(|(at, _)| now.duration_since(*at) > keep) {
        b.audio.pop_front();
    }
}

struct Snapshot {
    frames: Vec<Arc<[u8]>>,
    audio: Vec<i16>,
    fps: f64,
}

fn snapshot(length: Duration) -> Option<Snapshot> {
    let slot = buffer();
    let b = slot.as_ref()?;
    let now = Instant::now();
    let limit = now.checked_sub(length);
    let first = b.groups.iter().rposition(|g| limit.is_some_and(|l| g.at <= l)).unwrap_or(0);
    let start = b.groups.get(first)?.at;
    let frames: Vec<Arc<[u8]>> = b.groups.iter().skip(first).flat_map(|g| g.frames.iter().cloned()).collect();
    let seconds = now.duration_since(start).as_secs_f64().max(0.5);
    let fps = (frames.len() as f64 / seconds).clamp(1.0, 120.0);
    let audio = b.audio.iter().filter(|(at, _)| *at >= start).flat_map(|(_, s)| s.iter().copied()).collect();
    Some(Snapshot { frames, audio, fps })
}

pub fn export(path: &Path, length: Duration) -> Result<PathBuf, String> {
    let snap = snapshot(length).ok_or("The clip buffer is still empty.")?;
    if snap.frames.is_empty() {
        return Err("The clip buffer is still empty.".into());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let audio_path = path.with_extension("pcm");
    let has_audio = !snap.audio.is_empty();
    if has_audio {
        let bytes: Vec<u8> = snap.audio.iter().flat_map(|s| s.to_le_bytes()).collect();
        std::fs::write(&audio_path, bytes).map_err(|e| e.to_string())?;
    }
    let result = mux(path, &audio_path, has_audio, &snap);
    let _ = std::fs::remove_file(&audio_path);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result.map(|()| path.to_path_buf())
}

fn mux(path: &Path, audio_path: &Path, has_audio: bool, snap: &Snapshot) -> Result<(), String> {
    let mut cmd = super::ffmpeg::ffmpeg_command();
    cmd.args(["-hide_banner", "-loglevel", "error", "-r"]).arg(format!("{:.3}", snap.fps)).args(["-f", "h264", "-i", "pipe:0"]);
    if has_audio {
        cmd.args(["-f", "s16le", "-ar"]).arg(AUDIO_RATE.to_string()).args(["-ac", "2", "-i"]).arg(audio_path);
        cmd.args(["-c:a", "aac", "-b:a", "128k", "-shortest"]);
    }
    let mut process = cmd
        .args(["-c:v", "copy", "-movflags", "+faststart", "-y"])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let written = {
        let Some(mut input) = process.stdin.take() else {
            return Err("FFmpeg input is unavailable.".into());
        };
        snap.frames.iter().try_for_each(|f| input.write_all(f))
    };
    let status = process.wait().map_err(|e| e.to_string())?;
    written.map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("FFmpeg could not export the clip.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(keyframe: bool) -> EncodedVideo {
        EncodedVideo { codec: Codec::H264, keyframe, data: vec![0u8; 1000], pts_us: 0 }
    }

    #[test]
    fn the_buffer_only_fills_while_enabled_and_streaming() {
        configure(false, 30);
        begin();
        push_video(&frame(true));
        assert!(!recording());
        configure(true, 30);
        push_video(&frame(true));
        assert!(!recording());
        begin();
        push_video(&frame(false));
        assert!(!recording());
        push_video(&frame(true));
        push_video(&frame(false));
        push_audio(&[0.5; 1920]);
        assert!(recording());
        assert_eq!(buffered_bytes(), 2000 + 3840);
        let snap = snapshot(Duration::from_secs(30)).unwrap();
        assert_eq!(snap.frames.len(), 2);
        assert_eq!(snap.audio.len(), 1920);
        assert_eq!(snap.audio[0], 16383);
        end();
        assert!(!recording());
        configure(false, 30);
    }
}
