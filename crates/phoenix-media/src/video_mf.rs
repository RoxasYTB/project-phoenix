//! Video file playback without ffmpeg, through Windows Media Foundation.
//!
//! The readers write the same byte streams the ffmpeg path produces: RGBA frames
//! in PAM format for video and f32 little-endian PCM for audio. The player's
//! reader threads are shared, so only the producer differs. Playback speed is
//! fixed at 1x on this path, and an audio-only file has no picture.
//!
//! Written without a Windows compiler at hand: the Windows CI job is the first
//! real build of this file.

use std::io::Write;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::mpsc;
use std::time::Duration;

use windows::core::{GUID, HSTRING, PROPVARIANT};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFMediaType, IMFSample, IMFSourceReader, MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_DEFAULT_STRIDE,
    MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS,
    MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_PD_DURATION, MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READER_MEDIASOURCE,
    MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION, MFAudioFormat_Float, MFCreateAttributes, MFCreateMediaType,
    MFCreateSourceReaderFromURL, MFMediaType_Audio, MFMediaType_Video, MFStartup, MFSTARTUP_FULL,
    MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use super::video_file::Probe;

type Ready = std::result::Result<(), String>;
const OPEN_TIMEOUT: Duration = Duration::from_secs(15);

fn init_thread() -> windows::core::Result<()> {
    unsafe {
        // S_FALSE or RPC_E_CHANGED_MODE only mean COM was already set up here.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)
    }
}

fn reader_attributes() -> windows::core::Result<IMFAttributes> {
    let mut attrs: Option<IMFAttributes> = None;
    unsafe { MFCreateAttributes(&mut attrs, 1)? };
    let attrs = attrs.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
    unsafe { attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)? };
    Ok(attrs)
}

fn open_reader(path: &Path) -> windows::core::Result<IMFSourceReader> {
    let attrs = reader_attributes()?;
    let url = HSTRING::from(path.to_string_lossy().as_ref());
    unsafe { MFCreateSourceReaderFromURL(&url, &attrs) }
}

/// Seek to `secs` (100 ns units inside Media Foundation). Lands on a keyframe at or before it.
fn seek(reader: &IMFSourceReader, secs: f64) -> windows::core::Result<()> {
    let pos = PROPVARIANT::from((secs.max(0.) * 1e7) as i64);
    unsafe { reader.SetCurrentPosition(&GUID::from_u128(0), &pos) }
}

/// Media Foundation packs a pair of 32-bit values into one 64-bit attribute.
fn unpack(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

/// Largest even size that fits `max` while keeping the aspect ratio. Never upscales.
fn fit(w: u32, h: u32, max: (u32, u32)) -> (u32, u32) {
    let (w, h) = (w.max(2) as f64, h.max(2) as f64);
    let s = (max.0.max(2) as f64 / w).min(max.1.max(2) as f64 / h).min(1.);
    let even = |v: f64| ((v as u32).max(2)) & !1;
    (even(w * s), even(h * s))
}

fn read_probe(path: &Path) -> Option<Probe> {
    init_thread().ok()?;
    let reader = open_reader(path).ok()?;
    let duration = unsafe { reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION) }
        .ok()
        .and_then(|v| u64::try_from(&v).ok())
        .map(|d| d as f64 / 1e7);
    let video = unsafe { reader.GetNativeMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0) }.ok()?;
    let (width, height) = unpack(unsafe { video.GetUINT64(&MF_MT_FRAME_SIZE) }.ok()?);
    let fps = unsafe { video.GetUINT64(&MF_MT_FRAME_RATE) }
        .ok()
        .map(unpack)
        .filter(|(_, den)| *den > 0)
        .map_or(0., |(num, den)| f64::from(num) / f64::from(den));
    let audio = unsafe { reader.GetNativeMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, 0) }.is_ok();
    Some(Probe { duration, width, height, fps, audio, alpha_decoder: None })
}

/// Duration, size, frame rate and audio presence of a file, read with Media Foundation.
pub fn probe(path: &Path) -> Option<Probe> {
    std::thread::spawn({
        let path = path.to_path_buf();
        move || read_probe(&path)
    })
    .join()
    .ok()
    .flatten()
}

/// Start a picture stream: RGBA PAM frames at `fps`, scaled to fit `max`.
pub fn spawn_video(path: &Path, start: f64, fps: f64, max: (u32, u32), looped: bool) -> Option<std::io::PipeReader> {
    let (reader_end, writer) = std::io::pipe().ok()?;
    let (ready_tx, ready_rx) = mpsc::channel::<Ready>();
    let path = path.to_path_buf();
    std::thread::Builder::new()
        .name("phoenix-mf-video".into())
        .spawn(move || run_video(path, start, fps, max, looped, ready_tx, writer))
        .ok()?;
    match ready_rx.recv_timeout(OPEN_TIMEOUT) {
        Ok(Ok(())) => Some(reader_end),
        _ => None,
    }
}

/// Start an audio stream: interleaved f32 PCM at the device's rate and channel count.
pub fn spawn_audio(path: &Path, start: f64, out: (u32, u16)) -> Option<std::io::PipeReader> {
    let (reader_end, writer) = std::io::pipe().ok()?;
    let (ready_tx, ready_rx) = mpsc::channel::<Ready>();
    let path = path.to_path_buf();
    std::thread::Builder::new()
        .name("phoenix-mf-audio".into())
        .spawn(move || run_audio(path, start, out, ready_tx, writer))
        .ok()?;
    match ready_rx.recv_timeout(OPEN_TIMEOUT) {
        Ok(Ok(())) => Some(reader_end),
        _ => None,
    }
}

fn open_video(path: &Path, max: (u32, u32)) -> std::result::Result<(IMFSourceReader, u32, u32, i32), String> {
    init_thread().map_err(|e| format!("media foundation: {e}"))?;
    let reader = open_reader(path).map_err(|e| format!("open video: {e}"))?;
    unsafe {
        reader
            .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
            .map_err(|e| format!("video select: {e}"))?;
        reader
            .SetStreamSelection(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, true)
            .map_err(|e| format!("video select: {e}"))?;
        let native = reader
            .GetNativeMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0)
            .map_err(|e| format!("video info: {e}"))?;
        let (w, h) = unpack(native.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|e| format!("video size: {e}"))?);
        let (w, h) = fit(w, h, max);

        let wanted: IMFMediaType = MFCreateMediaType().map_err(|e| format!("video format: {e}"))?;
        wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| format!("video format: {e}"))?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| format!("video format: {e}"))?;
        wanted
            .SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(w) << 32) | u64::from(h))
            .map_err(|e| format!("video format: {e}"))?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        reader
            .SetCurrentMediaType(stream, None, &wanted)
            .map_err(|e| format!("video format {w}x{h}: {e}"))?;
        let current = reader.GetCurrentMediaType(stream).map_err(|e| format!("video format: {e}"))?;
        let stride = current
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map(|s| s as i32)
            .unwrap_or(-((w * 4) as i32));
        Ok((reader, w, h, stride))
    }
}

fn run_video(
    path: std::path::PathBuf,
    start: f64,
    fps: f64,
    max: (u32, u32),
    looped: bool,
    ready: mpsc::Sender<Ready>,
    mut out: std::io::PipeWriter,
) {
    let (reader, w, h, stride) = match open_video(&path, max) {
        Ok(v) => v,
        Err(msg) => {
            let _ = ready.send(Err(msg));
            return;
        }
    };
    if start > 0. {
        let _ = seek(&reader, start);
    }
    let _ = ready.send(Ok(()));

    let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    let interval = (10_000_000. / fps.max(1.)) as i64;
    let mut next = (start.max(0.) * 1e7) as i64;
    let mut rgba = vec![0u8; w as usize * h as usize * 4];
    loop {
        let mut flags = 0u32;
        let mut time = 0i64;
        let mut sample: Option<IMFSample> = None;
        let read = unsafe {
            reader.ReadSample(
                stream,
                0,
                None,
                Some(&mut flags as *mut u32),
                Some(&mut time as *mut i64),
                Some(&mut sample as *mut Option<IMFSample>),
            )
        };
        if read.is_err() {
            break;
        }
        if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            if !looped || seek(&reader, 0.).is_err() {
                break;
            }
            next = 0;
            continue;
        }
        let Some(sample) = sample else { continue };
        // The source can run faster than `fps`: keep one frame per interval.
        if time < next {
            continue;
        }
        next += interval;
        if next < time {
            next = time + interval;
        }
        if !to_rgba(&sample, w, h, stride, &mut rgba) {
            continue;
        }
        let mut msg = format!(
            "P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
        )
        .into_bytes();
        msg.extend_from_slice(&rgba);
        if out.write_all(&msg).is_err() {
            break;
        }
    }
}

fn open_audio(path: &Path, start: f64, out: (u32, u16)) -> std::result::Result<IMFSourceReader, String> {
    init_thread().map_err(|e| format!("media foundation: {e}"))?;
    let reader = open_reader(path).map_err(|e| format!("open audio: {e}"))?;
    let stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    unsafe {
        reader
            .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
            .map_err(|e| format!("audio select: {e}"))?;
        reader.SetStreamSelection(stream, true).map_err(|e| format!("audio select: {e}"))?;
        let (rate_hz, channels) = (out.0, u32::from(out.1));
        let wanted: IMFMediaType = MFCreateMediaType().map_err(|e| format!("audio format: {e}"))?;
        wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(|e| format!("audio format: {e}"))?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).map_err(|e| format!("audio format: {e}"))?;
        wanted.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate_hz).map_err(|e| format!("audio format: {e}"))?;
        wanted.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels).map_err(|e| format!("audio format: {e}"))?;
        wanted.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32).map_err(|e| format!("audio format: {e}"))?;
        wanted
            .SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, channels * 4)
            .map_err(|e| format!("audio format: {e}"))?;
        wanted
            .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate_hz * channels * 4)
            .map_err(|e| format!("audio format: {e}"))?;
        reader.SetCurrentMediaType(stream, None, &wanted).map_err(|e| format!("audio format: {e}"))?;
    }
    if start > 0. {
        let _ = seek(&reader, start);
    }
    Ok(reader)
}

fn run_audio(path: std::path::PathBuf, start: f64, out: (u32, u16), ready: mpsc::Sender<Ready>, mut pipe: std::io::PipeWriter) {
    let reader = match open_audio(&path, start, out) {
        Ok(r) => r,
        Err(msg) => {
            let _ = ready.send(Err(msg));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    let stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    loop {
        let mut flags = 0u32;
        let mut sample: Option<IMFSample> = None;
        let read = unsafe {
            reader.ReadSample(
                stream,
                0,
                None,
                Some(&mut flags as *mut u32),
                None,
                Some(&mut sample as *mut Option<IMFSample>),
            )
        };
        if read.is_err() || flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            break;
        }
        let Some(sample) = sample else { continue };
        let Some(bytes) = sample_bytes(&sample) else { continue };
        if pipe.write_all(&bytes).is_err() {
            break;
        }
    }
}

/// The raw bytes of one sample. None when the buffer cannot be read.
fn sample_bytes(sample: &IMFSample) -> Option<Vec<u8>> {
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer().ok()?;
        let mut ptr: *mut u8 = null_mut();
        let mut len = 0u32;
        buffer.Lock(&mut ptr, None, Some(&mut len)).ok()?;
        let bytes = std::slice::from_raw_parts(ptr, len as usize).to_vec();
        let _ = buffer.Unlock();
        Some(bytes)
    }
}

/// Copy one RGB32 sample into `out` as RGBA. Returns false when the sample is unusable.
fn to_rgba(sample: &IMFSample, width: u32, height: u32, stride: i32, out: &mut [u8]) -> bool {
    unsafe {
        let Ok(buffer) = sample.ConvertToContiguousBuffer() else { return false };
        let mut ptr: *mut u8 = null_mut();
        let mut len = 0u32;
        if buffer.Lock(&mut ptr, None, Some(&mut len)).is_err() {
            return false;
        }
        let src = std::slice::from_raw_parts(ptr, len as usize);
        let row = stride.unsigned_abs() as usize;
        let (w, h) = (width as usize, height as usize);
        let mut ok = true;
        for y in 0..h {
            let sy = if stride < 0 { h - 1 - y } else { y };
            let Some(s) = src.get(sy * row..sy * row + w * 4) else {
                ok = false;
                break;
            };
            let d = &mut out[y * w * 4..(y + 1) * w * 4];
            // RGB32 is stored B, G, R, X.
            for (dp, sp) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
                dp[0] = sp[2];
                dp[1] = sp[1];
                dp[2] = sp[0];
                dp[3] = 255;
            }
        }
        let _ = buffer.Unlock();
        ok
    }
}
