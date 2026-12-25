use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;

use super::AudioEncoder;
use super::opus::{FRAME_SAMPLES, OpusEncoder};
use crate::connection::AudioOut;
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Tone,
    Monitor,
}

pub const BITRATE: i32 = 128_000;

pub struct Soundshare {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

struct Parec(Child);

impl Drop for Parec {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn tone_frame(n: u64) -> Vec<i16> {
    let mut pcm = Vec::with_capacity(FRAME_SAMPLES * 2);
    for i in 0..FRAME_SAMPLES as u64 {
        let t = (n * FRAME_SAMPLES as u64 + i) as f32 / 48_000.;
        let s = ((t * 330. * std::f32::consts::TAU).sin() * 1200.) as i16;
        pcm.extend_from_slice(&[s, s]);
    }
    pcm
}

impl Soundshare {
    pub fn start(source: Source, out: UnboundedSender<AudioOut>) -> Result<Self> {
        let mut enc = OpusEncoder::new(true, BITRATE)?;
        let feed = match source {
            Source::Monitor => match Command::new("parec")
                .args(["--device=@DEFAULT_MONITOR@", "--format=s16le", "--rate=48000", "--channels=2", "--latency-msec=20"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(child) => Feed::Parec(Parec(child)),
                Err(e) => loopback_or(e)?,
            },
            Source::Tone => Feed::Tone,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let thread = std::thread::Builder::new()
            .name("phoenix-soundshare".into())
            .spawn(move || {
                let mut send = |pcm: &[i16]| {
                    let frame = if pcm.iter().all(|s| s.unsigned_abs() < 8) {
                        AudioOut::End
                    } else {
                        match enc.encode(pcm) {
                            Ok(f) => AudioOut::Frame(f),
                            Err(_) => return true,
                        }
                    };
                    out.send(frame).is_ok()
                };
                match feed {
                    Feed::Parec(mut parec) => {
                        let Some(mut stdout) = parec.0.stdout.take() else { return };
                        let mut buf = vec![0u8; FRAME_SAMPLES * 4];
                        while !s2.load(Ordering::Relaxed) {
                            if stdout.read_exact(&mut buf).is_err() {
                                break;
                            }
                            let pcm: Vec<i16> = buf.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
                            if !send(&pcm) {
                                break;
                            }
                        }
                        drop(parec);
                    }
                    Feed::Tone => {
                        let mut next = Instant::now();
                        let mut n = 0u64;
                        while !s2.load(Ordering::Relaxed) {
                            next += Duration::from_millis(20);
                            let now = Instant::now();
                            if next > now {
                                std::thread::sleep(next - now);
                            } else {
                                next = now;
                            }
                            if !send(&tone_frame(n)) {
                                break;
                            }
                            n += 1;
                        }
                    }
                    #[cfg(feature = "audio")]
                    Feed::Loopback => loopback_loop(&s2, &mut send),
                }
            })
            .map_err(Error::Io)?;
        Ok(Self { stop, thread: Some(thread) })
    }
}

enum Feed {
    Parec(Parec),
    Tone,
    #[cfg(feature = "audio")]
    Loopback,
}

#[cfg(feature = "audio")]
fn loopback_or(_: std::io::Error) -> Result<Feed> {
    Ok(Feed::Loopback)
}

#[cfg(not(feature = "audio"))]
fn loopback_or(e: std::io::Error) -> Result<Feed> {
    Err(Error::Encoder(format!("parec: {e}")))
}

#[cfg(any(test, all(windows, feature = "audio")))]
fn send_frames(pending: &mut Vec<i16>, pcm: &[i16], send: &mut dyn FnMut(&[i16]) -> bool) -> bool {
    pending.extend_from_slice(pcm);
    let whole = pending.len() - pending.len() % (FRAME_SAMPLES * 2);
    let go_on = pending[..whole].chunks(FRAME_SAMPLES * 2).all(send);
    pending.drain(..whole);
    go_on
}

#[cfg(feature = "audio")]
fn loopback_loop(stop: &AtomicBool, send: &mut dyn FnMut(&[i16]) -> bool) {
    use crate::audio::dsp::{Resampler, to_i16};
    #[cfg(windows)]
    {
        let mut pending = Vec::new();
        match super::app_loopback::capture(stop, &mut |pcm| send_frames(&mut pending, pcm, send)) {
            Ok(()) => return,
            Err(e) => tracing::warn!(error = %e, "stream sound without the app's own output unavailable, capturing the whole output"),
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let Some((stream, rate)) = crate::audio::device::open_loopback(tx) else {
        tracing::warn!("no output loopback for the stream sound");
        return;
    };
    let mut rs = Resampler::new(rate, 48_000, 2);
    let mut pending: Vec<f32> = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(chunk) => rs.process(&chunk, &mut pending),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        let mut sent = 0;
        while pending.len() - sent >= FRAME_SAMPLES * 2 {
            if !send(&to_i16(&pending[sent..sent + FRAME_SAMPLES * 2])) {
                drop(stream);
                return;
            }
            sent += FRAME_SAMPLES * 2;
        }
        pending.drain(..sent);
    }
    drop(stream);
}

impl Drop for Soundshare {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn packets_are_cut_into_whole_frames_and_stop_on_a_closed_sink() {
        let frame = super::FRAME_SAMPLES * 2;
        let (mut pending, mut sizes) = (Vec::new(), Vec::new());
        assert!(super::send_frames(&mut pending, &vec![1; frame - 2], &mut |f| { sizes.push(f.len()); true }));
        assert!(super::send_frames(&mut pending, &vec![1; frame + 4], &mut |f| { sizes.push(f.len()); true }));
        assert_eq!((sizes, pending.len()), (vec![frame, frame], 2));
        assert!(!super::send_frames(&mut pending, &vec![1; frame], &mut |_| false));
    }

    #[test]
    fn tone_frames_are_20ms_stereo() {
        let f = super::tone_frame(3);
        assert_eq!(f.len(), super::FRAME_SAMPLES * 2);
        assert!(f.iter().any(|s| *s != 0));
    }
}
