//! H.264 decoder using the Windows built-in Media Foundation transform
//! (CMSH264DecoderMFT). No external ffmpeg needed.
//!
//! Input is Annex-B access units (the same bytes the ffmpeg decoder takes).
//! Output is RGBA frames, delivered through `latest` and the sink, the same
//! way `FfmpegDecoder` delivers them.
//!
//! Written without a Windows compiler at hand: the Windows CI job is the first
//! real build of this file.

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Media::MediaFoundation::{
    CLSID_CMSH264DecoderMFT, IMFMediaBuffer, IMFMediaType, IMFSample, IMFTransform, MFCreateMediaType,
    MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Video, MFStartup, MFSetAttributeSize, MFVideoFormat_H264,
    MFVideoFormat_NV12, MFGetAttributeSize, MF_E_TRANSFORM_NEED_MORE_INPUT, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
    MF_MT_SUBTYPE, MF_VERSION, MFSTARTUP_FULL, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, MFT_MESSAGE_NOTIFY_START_OF_STREAM,
    MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

use super::nv12::nv12_to_rgba;
use super::{VideoFrame};
use crate::{Error, Result};

/// Same shape as the ffmpeg decoder's sink: receives each decoded frame.
pub type MfSink = Arc<dyn Fn(&VideoFrame, Vec<u8>) + Send + Sync>;

fn win_err(context: &str, e: windows::core::Error) -> Error {
    Error::Unsupported(format!("media foundation {context}: {e}"))
}

pub struct MfDecoder {
    mft: IMFTransform,
    width: u32,
    height: u32,
    frames: u64,
    decoded: AtomicU64,
    pub latest: Arc<Mutex<Option<VideoFrame>>>,
    sink: Arc<Mutex<Option<MfSink>>>,
}

// Media Foundation transforms are used from one thread at a time here; the
// decoder is owned by the call state behind a mutex, so it is safe to move.
unsafe impl Send for MfDecoder {}

impl MfDecoder {
    /// Create an H.264 decoder for frames up to `max` (width, height).
    pub fn spawn(max: (u32, u32)) -> Result<Self> {
        unsafe {
            // Ignore the result: S_FALSE / RPC_E_CHANGED_MODE just mean COM is already set up.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| win_err("startup", e))?;

            let mft: IMFTransform = CoCreateInstance(&CLSID_CMSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| win_err("create decoder", e))?;

            let input = MFCreateMediaType().map_err(|e| win_err("media type", e))?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| win_err("input major", e))?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).map_err(|e| win_err("input subtype", e))?;
            MFSetAttributeSize(&input, &MF_MT_FRAME_SIZE, max.0, max.1).map_err(|e| win_err("input size", e))?;
            mft.SetInputType(0, &input, 0).map_err(|e| win_err("set input type", e))?;

            // Pick NV12 among the decoder's offered output types.
            let mut chosen = None;
            for i in 0.. {
                match mft.GetOutputAvailableType(0, i) {
                    Ok(t) => {
                        if t.GetGUID(&MF_MT_SUBTYPE).ok() == Some(MFVideoFormat_NV12) {
                            chosen = Some(t);
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let output: IMFMediaType = chosen.ok_or_else(|| Error::Unsupported("media foundation: no NV12 output".into()))?;
            mft.SetOutputType(0, &output, 0).map_err(|e| win_err("set output type", e))?;

            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0).map_err(|e| win_err("begin", e))?;
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0).map_err(|e| win_err("start", e))?;

            let (mut w, mut h) = (0u32, 0u32);
            MFGetAttributeSize(&output, &MF_MT_FRAME_SIZE, &mut w, &mut h).map_err(|e| win_err("output size", e))?;

            Ok(Self {
                mft,
                width: w,
                height: h,
                frames: 0,
                decoded: AtomicU64::new(0),
                latest: Arc::new(Mutex::new(None)),
                sink: Arc::new(Mutex::new(None)),
            })
        }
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
        unsafe {
            let buffer: IMFMediaBuffer = MFCreateMemoryBuffer(au.len() as u32).map_err(|e| win_err("buffer", e))?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            buffer.Lock(&mut ptr, None, None).map_err(|e| win_err("lock", e))?;
            std::ptr::copy_nonoverlapping(au.as_ptr(), ptr, au.len());
            buffer.Unlock().map_err(|e| win_err("unlock", e))?;
            buffer.SetCurrentLength(au.len() as u32).map_err(|e| win_err("length", e))?;

            let sample: IMFSample = MFCreateSample().map_err(|e| win_err("sample", e))?;
            sample.AddBuffer(&buffer).map_err(|e| win_err("add buffer", e))?;
            // 100 ns units; a rough per-frame timestamp is enough for display ordering.
            sample.SetSampleTime(self.frames as i64 * 333_333).map_err(|e| win_err("time", e))?;
            self.frames += 1;

            self.mft.ProcessInput(0, &sample, 0).map_err(|e| win_err("process input", e))?;
            self.drain_output()
        }
    }

    unsafe fn drain_output(&mut self) -> Result<()> {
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
                Err(e) => return Err(win_err("process output", e)),
            }
        }
    }

    unsafe fn emit(&mut self, sample: &IMFSample) -> Result<()> {
        let buf = unsafe { sample.ConvertToContiguousBuffer() }.map_err(|e| win_err("contiguous", e))?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut len = 0u32;
        unsafe { buf.Lock(&mut ptr, None, Some(&mut len)) }.map_err(|e| win_err("lock out", e))?;
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) }.to_vec();
        let _ = unsafe { buf.Unlock() };

        let stride = self.width as usize; // NV12 luma stride; padded strides would need MF_MT_DEFAULT_STRIDE
        let Some(rgba) = nv12_to_rgba(&bytes, self.width as usize, self.height as usize, stride) else {
            return Ok(());
        };
        let pts_us = self.frames.saturating_mul(33_333);
        let frame = VideoFrame {
            width: self.width,
            height: self.height,
            pts_us,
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
