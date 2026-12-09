//! H.264 decoder using the Windows built-in Media Foundation transform
//! (CMSH264DecoderMFT). No external ffmpeg needed.
//!
//! Input is Annex-B access units (the same bytes the ffmpeg decoder takes).
//! Output is RGBA frames, delivered through `latest` and the sink, the same
//! way `FfmpegDecoder` delivers them.
//!
//! Written without a Windows compiler at hand: the Windows CI job is the first
//! real build of this file.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Media::MediaFoundation::{
    CMSH264DecoderMFT, IMFMediaBuffer, IMFMediaType, IMFSample, IMFTransform, MF_E_TRANSFORM_NEED_MORE_INPUT,
    MF_E_TRANSFORM_STREAM_CHANGE,
    MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_VERSION, MFCreateMediaType, MFCreateMemoryBuffer,
    MFCreateSample, MFMediaType_Video, MFStartup, MFSTARTUP_FULL, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MF_MT_DEFAULT_STRIDE, MFVideoFormat_H264, MFVideoFormat_NV12,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

use super::VideoFrame;
use super::nv12::nv12_to_rgba;
use crate::{Error, Result};

/// Same shape as the ffmpeg decoder's sink: receives each decoded frame.
pub type MfSink = Arc<dyn Fn(&VideoFrame, Vec<u8>) + Send + Sync>;

fn win_err(context: &str, e: windows::core::Error) -> Error {
    Error::Unsupported(format!("media foundation {context}: {e}"))
}

/// Media Foundation packs a frame size into one 64-bit value: width in the high 32 bits.
fn pack_size(w: u32, h: u32) -> u64 {
    (u64::from(w) << 32) | u64::from(h)
}

fn unpack_size(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

pub struct MfDecoder {
    mft: IMFTransform,
    width: u32,
    height: u32,
    /// Bytes per row of the Y plane as the decoder reports it.
    stride: usize,
    frames: u64,
    decoded: AtomicU64,
    pub latest: Arc<Mutex<Option<VideoFrame>>>,
    sink: Arc<Mutex<Option<MfSink>>>,
}

// The transform is used from one thread at a time; the decoder is owned by the
// call state behind a mutex, so moving it between threads is fine.
unsafe impl Send for MfDecoder {}

impl MfDecoder {
    /// Create an H.264 decoder for frames up to `max` (width, height).
    pub fn spawn(max: (u32, u32)) -> Result<Self> {
        // Ignore the result: S_FALSE or RPC_E_CHANGED_MODE just mean COM is already set up.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.map_err(|e| win_err("startup", e))?;

        let mft: IMFTransform = unsafe { CoCreateInstance(&CMSH264DecoderMFT, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| win_err("create decoder", e))?;

        let input: IMFMediaType = unsafe { MFCreateMediaType() }.map_err(|e| win_err("media type", e))?;
        unsafe { input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video) }.map_err(|e| win_err("input major", e))?;
        unsafe { input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264) }.map_err(|e| win_err("input subtype", e))?;
        unsafe { input.SetUINT64(&MF_MT_FRAME_SIZE, pack_size(max.0, max.1)) }.map_err(|e| win_err("input size", e))?;
        unsafe { mft.SetInputType(0, &input, 0) }.map_err(|e| win_err("set input type", e))?;

        // Pick NV12 among the decoder's offered output types.
        let mut chosen: Option<IMFMediaType> = None;
        for i in 0.. {
            match unsafe { mft.GetOutputAvailableType(0, i) } {
                Ok(t) => {
                    if unsafe { t.GetGUID(&MF_MT_SUBTYPE) }.ok() == Some(MFVideoFormat_NV12) {
                        chosen = Some(t);
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let output = chosen.ok_or_else(|| Error::Unsupported("media foundation: no NV12 output".into()))?;
        unsafe { mft.SetOutputType(0, &output, 0) }.map_err(|e| win_err("set output type", e))?;

        unsafe { mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0) }.map_err(|e| win_err("begin", e))?;
        unsafe { mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0) }.map_err(|e| win_err("start", e))?;

        let packed = unsafe { output.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(|e| win_err("output size", e))?;
        let (width, height) = unpack_size(packed);
        let stride = unsafe { mft.GetOutputCurrentType(0) }
            .ok()
            .and_then(|t| unsafe { t.GetUINT32(&MF_MT_DEFAULT_STRIDE) }.ok())
            .map(|s| s as usize)
            .filter(|s| *s >= width as usize)
            .unwrap_or(width as usize);

        Ok(Self {
            mft,
            width,
            height,
            stride,
            frames: 0,
            decoded: AtomicU64::new(0),
            latest: Arc::new(Mutex::new(None)),
            sink: Arc::new(Mutex::new(None)),
        })
    }

    pub fn set_sink(&self, sink: MfSink) {
        if let Ok(mut s) = self.sink.lock() {
            *s = Some(sink);
        }
    }

    pub fn decoded(&self) -> u64 {
        self.decoded.load(Ordering::Relaxed)
    }

    /// Feed one Annex-B access unit and deliver any frames it produces.
    pub fn push(&mut self, au: &[u8]) -> Result<()> {
        let buffer: IMFMediaBuffer =
            unsafe { MFCreateMemoryBuffer(au.len() as u32) }.map_err(|e| win_err("buffer", e))?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        unsafe { buffer.Lock(&mut ptr, None, None) }.map_err(|e| win_err("lock", e))?;
        unsafe { std::ptr::copy_nonoverlapping(au.as_ptr(), ptr, au.len()) };
        unsafe { buffer.Unlock() }.map_err(|e| win_err("unlock", e))?;
        unsafe { buffer.SetCurrentLength(au.len() as u32) }.map_err(|e| win_err("length", e))?;

        let sample: IMFSample = unsafe { MFCreateSample() }.map_err(|e| win_err("sample", e))?;
        unsafe { sample.AddBuffer(&buffer) }.map_err(|e| win_err("add buffer", e))?;
        // 100 ns units; a rough per-frame timestamp is enough for display ordering.
        unsafe { sample.SetSampleTime(self.frames as i64 * 333_333) }.map_err(|e| win_err("time", e))?;
        self.frames += 1;

        unsafe { self.mft.ProcessInput(0, &sample, 0) }.map_err(|e| win_err("process input", e))?;
        self.drain_output()
    }

    /// After a stream change: choose NV12 again and update the frame geometry.
    fn renegotiate(&mut self) -> Result<()> {
        for i in 0.. {
            let Ok(t) = (unsafe { self.mft.GetOutputAvailableType(0, i) }) else { break };
            if unsafe { t.GetGUID(&MF_MT_SUBTYPE) }.ok() != Some(MFVideoFormat_NV12) {
                continue;
            }
            unsafe { self.mft.SetOutputType(0, &t, 0) }.map_err(|e| win_err("renegotiate output", e))?;
            let current = unsafe { self.mft.GetOutputCurrentType(0) }.map_err(|e| win_err("current output", e))?;
            let packed = unsafe { current.GetUINT64(&MF_MT_FRAME_SIZE) }.map_err(|e| win_err("renegotiate size", e))?;
            let (w, h) = unpack_size(packed);
            self.width = w;
            self.height = h;
            self.stride = unsafe { current.GetUINT32(&MF_MT_DEFAULT_STRIDE) }
                .map(|s| s as usize)
                .ok()
                .filter(|s| *s >= w as usize)
                .unwrap_or(w as usize);
            tracing::info!("media foundation decoder: stream is now {w}x{h}");
            return Ok(());
        }
        Err(Error::Unsupported("media foundation: no NV12 output after a stream change".into()))
    }

    fn drain_output(&mut self) -> Result<()> {
        loop {
            let info = unsafe { self.mft.GetOutputStreamInfo(0) }.map_err(|e| win_err("stream info", e))?;
            let provides = info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;

            let sample = if provides {
                None
            } else {
                let buf = unsafe { MFCreateMemoryBuffer(info.cbSize.max(1)) }.map_err(|e| win_err("out buffer", e))?;
                let s = unsafe { MFCreateSample() }.map_err(|e| win_err("out sample", e))?;
                unsafe { s.AddBuffer(&buf) }.map_err(|e| win_err("out add", e))?;
                Some(s)
            };

            let mut out = [MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
                pSample: std::mem::ManuallyDrop::new(sample),
                dwStatus: 0,
                pEvents: std::mem::ManuallyDrop::new(None),
            }];
            let mut status = 0u32;
            let result = unsafe { self.mft.ProcessOutput(0, &mut out, &mut status) };

            // Take the sample back so it is released exactly once.
            let produced = unsafe { std::mem::ManuallyDrop::take(&mut out[0].pSample) };
            drop(unsafe { std::mem::ManuallyDrop::take(&mut out[0].pEvents) });

            match result {
                Ok(()) => {
                    if let Some(s) = produced {
                        self.emit(&s)?;
                    }
                }
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                // The stream changed size mid-stream (for example a screen share resize):
                // pick the new output type and keep decoding instead of dropping the decoder.
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.renegotiate()?,
                Err(e) => return Err(win_err("process output", e)),
            }
        }
    }

    fn emit(&mut self, sample: &IMFSample) -> Result<()> {
        let buf = unsafe { sample.ConvertToContiguousBuffer() }.map_err(|e| win_err("contiguous", e))?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut len = 0u32;
        unsafe { buf.Lock(&mut ptr, None, Some(&mut len)) }.map_err(|e| win_err("lock out", e))?;
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) }.to_vec();
        let _ = unsafe { buf.Unlock() };

        let Some(rgba) = nv12_to_rgba(&bytes, self.width as usize, self.height as usize, self.stride) else {
            return Ok(());
        };
        let frame = VideoFrame {
            width: self.width,
            height: self.height,
            pts_us: self.frames.saturating_mul(33_333),
            data: Arc::from(rgba.as_slice()),
        };
        self.decoded.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut l) = self.latest.lock() {
            *l = Some(frame.clone());
        }
        if let Ok(s) = self.sink.lock()
            && let Some(sink) = s.as_ref()
        {
            sink(&frame, rgba);
        }
        Ok(())
    }
}
