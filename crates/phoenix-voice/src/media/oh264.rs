//! H.264 through OpenH264 (Cisco's software codec, built from source into the app).
//! This is the preferred Windows path: no FFmpeg and no system codec needed.
//! Media Foundation stays behind it as a fallback.
//!
//! Written without a Windows compiler at hand: the Windows CI job is the first
//! real build of this file.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate, FrameType, UsageType};
use openh264::formats::{RgbaSliceU8, YUVBuffer, YUVSource};
use openh264::OpenH264API;

use super::mf::MfSink;
use super::{EncodedVideo, VideoEncoder, VideoFrame};
use crate::codec::{Codec, VideoEncoderConfig};
use crate::{Error, Result};

fn oh_err(context: &str, e: impl std::fmt::Display) -> Error {
    Error::Encoder(format!("openh264 {context}: {e}"))
}

fn build_encoder(config: &VideoEncoderConfig) -> Result<Encoder> {
    let settings = EncoderConfig::new()
        .bitrate(BitRate::from_bps(config.bitrate_bps.max(config.min_bitrate_bps)))
        .max_frame_rate(FrameRate::from_hz(config.fps.max(1) as f32))
        .usage_type(UsageType::ScreenContentRealTime);
    Encoder::with_api_config(OpenH264API::from_source(), settings).map_err(|e| oh_err("create encoder", e))
}

pub struct Oh264Encoder {
    encoder: Encoder,
    config: VideoEncoderConfig,
    frames: i64,
}

// Driven from one thread at a time: the encoder is owned by the call side and moved, never shared.
unsafe impl Send for Oh264Encoder {}

impl Oh264Encoder {
    pub fn spawn(config: &VideoEncoderConfig) -> Result<Self> {
        tracing::info!("video encoder started: H.264 via openh264 ({}x{} at {} fps)", config.width, config.height, config.fps);
        Ok(Self { encoder: build_encoder(config)?, config: config.clone(), frames: 0 })
    }
}

impl VideoEncoder for Oh264Encoder {
    fn codec(&self) -> Codec {
        Codec::H264
    }

    fn encode(&mut self, frame: &VideoFrame, force_keyframe: bool) -> Result<Option<EncodedVideo>> {
        if frame.width != self.config.width || frame.height != self.config.height {
            return Err(Error::Encoder("frame size changed".into()));
        }
        if force_keyframe {
            self.encoder.force_intra_frame();
        }
        let source = RgbaSliceU8::new(&frame.data, (frame.width as usize, frame.height as usize));
        let yuv = YUVBuffer::from_rgba8_source(source);
        let stream = self.encoder.encode(&yuv).map_err(|e| oh_err("encode", e))?;
        self.frames += 1;
        let data = stream.to_vec();
        if data.is_empty() {
            return Ok(None);
        }
        let keyframe = matches!(stream.frame_type(), FrameType::IDR | FrameType::I);
        Ok(Some(EncodedVideo { codec: Codec::H264, keyframe, data, pts_us: frame.pts_us }))
    }

    fn drain(&mut self) -> Vec<EncodedVideo> {
        // OpenH264 returns one access unit per input frame, so nothing is buffered.
        Vec::new()
    }

    fn set_bitrate(&mut self, bps: u32) -> Result<()> {
        // The encoder has no runtime bitrate call here, so rebuild it. The new encoder starts with an IDR frame.
        self.config.bitrate_bps = bps.max(self.config.min_bitrate_bps);
        self.encoder = build_encoder(&self.config)?;
        Ok(())
    }
}

pub struct Oh264Decoder {
    decoder: openh264::decoder::Decoder,
    frames: u64,
    decoded: AtomicU64,
    pub latest: Arc<Mutex<Option<VideoFrame>>>,
    sink: Arc<Mutex<Option<MfSink>>>,
}

// Used from one thread at a time, owned behind the call state's mutex.
unsafe impl Send for Oh264Decoder {}

impl Oh264Decoder {
    pub fn spawn(_max: (u32, u32)) -> Result<Self> {
        let decoder = openh264::decoder::Decoder::new().map_err(|e| oh_err("create decoder", e))?;
        Ok(Self {
            decoder,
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

    /// Feed one Annex-B access unit and deliver the frame it produces, if any.
    pub fn push(&mut self, au: &[u8]) -> Result<()> {
        let Some(yuv) = self.decoder.decode(au).map_err(|e| oh_err("decode", e))? else {
            return Ok(());
        };
        let (w, h) = yuv.dimensions();
        let mut rgba = vec![0u8; w * h * 4];
        yuv.write_rgba8(&mut rgba);
        self.frames += 1;
        let frame = VideoFrame {
            width: w as u32,
            height: h as u32,
            pts_us: (self.frames as i64 * 33_333) as u64,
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
