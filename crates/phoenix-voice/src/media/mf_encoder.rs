//! H.264 encoder using the Windows built-in Media Foundation transform
//! (CMSH264EncoderMFT). Used for sending screen share and camera on Windows,
//! so no ffmpeg is needed to send.
//!
//! Input frames are RGBA, converted to NV12 here. Output is Annex-B H.264 with
//! a keyframe flag taken from the sample's clean-point attribute.
//!
//! Keyframe requests and bitrate changes go through the encoder's ICodecAPI.
//! Both are best effort: a failed call is logged and the stream keeps going.
//!
//! Written without a Windows compiler at hand: the Windows CI job is the first
//! real build of this file.

use std::collections::VecDeque;

use windows::Win32::Media::MediaFoundation::{
    CMSH264EncoderMFT, IMFMediaBuffer, IMFMediaType, IMFSample, IMFTransform, MF_E_TRANSFORM_NEED_MORE_INPUT,
    MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
    MF_MT_MPEG2_PROFILE, MF_MT_SUBTYPE, MF_VERSION, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
    MFMediaType_Video, MFSampleExtension_CleanPoint, MFStartup, MFSTARTUP_FULL, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
    MFT_MESSAGE_NOTIFY_START_OF_STREAM, MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES,
    MFVideoFormat_H264, MFVideoFormat_NV12, MFVideoInterlace_Progressive,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

use windows::core::{GUID, Interface, VARIANT};
use windows::Win32::Media::MediaFoundation::{
    CODECAPI_AVEncCommonMeanBitRate, CODECAPI_AVEncVideoForceKeyFrame, ICodecAPI,
};

use super::nv12::rgba_to_nv12;
use super::{EncodedVideo, VideoEncoder, VideoFrame};
use crate::codec::{Codec, H264Profile, VideoEncoderConfig};
use crate::{Error, Result};

fn win_err(context: &str, e: windows::core::Error) -> Error {
    Error::Encoder(format!("media foundation encoder {context}: {e}"))
}

fn pack_u64(hi: u32, lo: u32) -> u64 {
    (u64::from(hi) << 32) | u64::from(lo)
}

pub struct MfH264Encoder {
    mft: IMFTransform,
    config: VideoEncoderConfig,
    /// Presentation times of frames waiting for their output.
    pending_pts: VecDeque<u64>,
    /// Encoded access units ready to hand out.
    ready: VecDeque<EncodedVideo>,
    /// None when the encoder does not expose ICodecAPI.
    codec_api: Option<ICodecAPI>,
    frames: i64,
}

/// Set one UINT32 codec property (keyframe request, bitrate, ...).
fn set_u32(api: &ICodecAPI, key: &GUID, value: u32) -> windows::core::Result<()> {
    let v = VARIANT::from(value);
    unsafe { api.SetValue(key, &v) }
}

// The transform is driven from one thread at a time: the encoder is owned by a
// single call-side owner and moved, never shared.
unsafe impl Send for MfH264Encoder {}

impl MfH264Encoder {
    pub fn spawn(config: &VideoEncoderConfig) -> Result<Self> {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.map_err(|e| win_err("startup", e))?;

        let mft: IMFTransform = unsafe { CoCreateInstance(&CMSH264EncoderMFT, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| win_err("create encoder", e))?;

        // Output type first: the encoder needs its output chosen before its input.
        let output: IMFMediaType = unsafe { MFCreateMediaType() }.map_err(|e| win_err("output type", e))?;
        unsafe { output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video) }.map_err(|e| win_err("out major", e))?;
        unsafe { output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264) }.map_err(|e| win_err("out subtype", e))?;
        unsafe { output.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(config.width, config.height)) }
            .map_err(|e| win_err("out size", e))?;
        unsafe { output.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(config.fps.max(1), 1)) }
            .map_err(|e| win_err("out rate", e))?;
        unsafe { output.SetUINT32(&MF_MT_AVG_BITRATE, config.bitrate_bps) }.map_err(|e| win_err("out bitrate", e))?;
        unsafe { output.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32) }
            .map_err(|e| win_err("out interlace", e))?;
        let profile = match config.h264_profile.unwrap_or(H264Profile::ConstrainedBaseline) {
            H264Profile::ConstrainedBaseline => 66u32, // eAVEncH264VProfile_Base
            H264Profile::Main => 77,
            _ => 100,                                   // High
        };
        unsafe { output.SetUINT32(&MF_MT_MPEG2_PROFILE, profile) }.map_err(|e| win_err("out profile", e))?;
        unsafe { mft.SetOutputType(0, &output, 0) }.map_err(|e| win_err("set output type", e))?;

        let input: IMFMediaType = unsafe { MFCreateMediaType() }.map_err(|e| win_err("input type", e))?;
        unsafe { input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video) }.map_err(|e| win_err("in major", e))?;
        unsafe { input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12) }.map_err(|e| win_err("in subtype", e))?;
        unsafe { input.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(config.width, config.height)) }
            .map_err(|e| win_err("in size", e))?;
        unsafe { input.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(config.fps.max(1), 1)) }
            .map_err(|e| win_err("in rate", e))?;
        unsafe { input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32) }
            .map_err(|e| win_err("in interlace", e))?;
        unsafe { mft.SetInputType(0, &input, 0) }.map_err(|e| win_err("set input type", e))?;

        unsafe { mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0) }.map_err(|e| win_err("begin", e))?;
        unsafe { mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0) }.map_err(|e| win_err("start", e))?;

        let codec_api: Option<ICodecAPI> = mft.cast().ok();
        Ok(Self {
            mft,
            codec_api,
            config: config.clone(),
            pending_pts: VecDeque::new(),
            ready: VecDeque::new(),
            frames: 0,
        })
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
            let produced = unsafe { std::mem::ManuallyDrop::take(&mut out[0].pSample) };
            drop(unsafe { std::mem::ManuallyDrop::take(&mut out[0].pEvents) });

            match result {
                Ok(()) => {
                    if let Some(s) = produced {
                        self.take_sample(&s)?;
                    }
                }
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(e) => return Err(win_err("process output", e)),
            }
        }
    }

    fn take_sample(&mut self, sample: &IMFSample) -> Result<()> {
        let buf: IMFMediaBuffer =
            unsafe { sample.ConvertToContiguousBuffer() }.map_err(|e| win_err("contiguous", e))?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut len = 0u32;
        unsafe { buf.Lock(&mut ptr, None, Some(&mut len)) }.map_err(|e| win_err("lock out", e))?;
        let data = unsafe { std::slice::from_raw_parts(ptr, len as usize) }.to_vec();
        let _ = unsafe { buf.Unlock() };

        let keyframe = unsafe { sample.GetUINT32(&MFSampleExtension_CleanPoint) }.unwrap_or(0) != 0;
        let pts_us = self.pending_pts.pop_front().unwrap_or(0);
        self.ready.push_back(EncodedVideo { codec: Codec::H264, keyframe, data, pts_us });
        Ok(())
    }
}

impl VideoEncoder for MfH264Encoder {
    fn codec(&self) -> Codec {
        Codec::H264
    }

    fn encode(&mut self, frame: &VideoFrame, force_keyframe: bool) -> Result<Option<EncodedVideo>> {
        if frame.width != self.config.width || frame.height != self.config.height {
            return Err(Error::Encoder("frame size changed".into()));
        }
        let nv12 = rgba_to_nv12(&frame.data, frame.width as usize, frame.height as usize)
            .ok_or_else(|| Error::Encoder("bad frame for NV12 conversion".into()))?;

        unsafe {
            let buffer: IMFMediaBuffer =
                MFCreateMemoryBuffer(nv12.len() as u32).map_err(|e| win_err("in buffer", e))?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            buffer.Lock(&mut ptr, None, None).map_err(|e| win_err("in lock", e))?;
            std::ptr::copy_nonoverlapping(nv12.as_ptr(), ptr, nv12.len());
            buffer.Unlock().map_err(|e| win_err("in unlock", e))?;
            buffer.SetCurrentLength(nv12.len() as u32).map_err(|e| win_err("in length", e))?;

            let sample: IMFSample = MFCreateSample().map_err(|e| win_err("in sample", e))?;
            sample.AddBuffer(&buffer).map_err(|e| win_err("in add", e))?;
            // Media Foundation times are in 100 ns units; the frame's pts is in microseconds.
            sample.SetSampleTime(frame.pts_us as i64 * 10).map_err(|e| win_err("in time", e))?;
            self.frames += 1;

            if force_keyframe {
                if let Some(api) = &self.codec_api {
                    if let Err(e) = set_u32(api, &CODECAPI_AVEncVideoForceKeyFrame, 1) {
                        tracing::warn!("media foundation keyframe request failed: {e}");
                    }
                }
            }
            self.pending_pts.push_back(frame.pts_us);
            self.mft.ProcessInput(0, &sample, 0).map_err(|e| win_err("process input", e))?;
        }
        self.drain_output()?;
        Ok(self.ready.pop_front())
    }

    fn drain(&mut self) -> Vec<EncodedVideo> {
        let _ = self.drain_output();
        self.ready.drain(..).collect()
    }

    fn set_bitrate(&mut self, bps: u32) -> Result<()> {
        self.config.bitrate_bps = bps.max(self.config.min_bitrate_bps);
        if let Some(api) = &self.codec_api {
            if let Err(e) = set_u32(api, &CODECAPI_AVEncCommonMeanBitRate, self.config.bitrate_bps) {
                tracing::warn!("media foundation bitrate change failed: {e}");
            }
        }
        Ok(())
    }
}
