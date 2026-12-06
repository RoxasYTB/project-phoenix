use super::{VideoEncoder, VideoEncoderFactory};
use crate::codec::{Codec, VideoEncoderConfig};
use crate::{Error, Result};

/// True when this machine can encode H.264 for sending without ffmpeg.
/// On Windows the built-in Media Foundation encoder is always present.
pub fn h264_encoder_available() -> bool {
    cfg!(windows) || super::ffmpeg::available()
}

pub fn probe_capabilities() -> crate::codec::LocalCapabilities {
    let ffmpeg = super::ffmpeg::available();
    crate::codec::LocalCapabilities {
        hw_av1_encoder: false,
        h264_encoder: h264_encoder_available(),
        vp8_encoder: false,
        decoders: if ffmpeg { super::ffmpeg::decoder_support().codecs.clone() } else { Vec::new() },
    }
}

#[derive(Default)]
pub struct SystemEncoderFactory;

impl VideoEncoderFactory for SystemEncoderFactory {
    fn create(&self, config: &VideoEncoderConfig) -> Result<Box<dyn VideoEncoder>> {
        if !config.codec.sendable() {
            return Err(Error::Unsupported(format!("{} is never used for sending", config.codec.name())));
        }
        match config.codec {
            #[cfg(windows)]
            Codec::H264 => match super::oh264::Oh264Encoder::spawn(config) {
                Ok(enc) => Ok(Box::new(enc)),
                Err(e) => {
                    tracing::warn!("openh264 encoder unavailable ({e}); trying media foundation");
                    match super::mf_encoder::MfH264Encoder::spawn(config) {
                        Ok(enc) => Ok(Box::new(enc)),
                        Err(e) if super::ffmpeg::available() => {
                            tracing::warn!("media foundation H.264 encoder failed ({e}); using ffmpeg");
                            Ok(Box::new(super::ffmpeg::FfmpegH264::spawn(config)?))
                        }
                        Err(e) => Err(e),
                    }
                }
            },
            #[cfg(not(windows))]
            Codec::H264 if super::ffmpeg::available() => Ok(Box::new(super::ffmpeg::FfmpegH264::spawn(config)?)),
            c => Err(Error::Unsupported(format!("no {} encoder available", c.name()))),
        }
    }
}
