use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};

use super::dsp::{Resampler, convert_channels};

const IDLE_CLOSE: Duration = Duration::from_secs(3);
const ENGINE_FORMAT: (u32, u16) = (48_000, 2);

static ATTACHED: AtomicUsize = AtomicUsize::new(0);

pub struct EngineOutput(());

impl EngineOutput {
    pub fn attach() -> Self {
        if ATTACHED.fetch_add(1, Ordering::SeqCst) == 0 {
            lock().format = Some(ENGINE_FORMAT);
        }
        let _ = worker().send(Cmd::Wake);
        EngineOutput(())
    }

    pub fn mix_into(&self, out: &mut [f32]) {
        mix_voices(out, ENGINE_FORMAT);
    }
}

impl Drop for EngineOutput {
    fn drop(&mut self) {
        if ATTACHED.fetch_sub(1, Ordering::SeqCst) == 1 {
            lock().format = None;
            let _ = worker().send(Cmd::Wake);
        }
    }
}

fn attached() -> bool {
    ATTACHED.load(Ordering::SeqCst) > 0
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

impl Pcm {
    pub fn duration(&self) -> Duration {
        let frames = self.samples.len() / usize::from(self.channels.max(1));
        Duration::from_secs_f64(frames as f64 / f64::from(self.rate.max(1)))
    }

    pub fn adapt(&self, rate: u32, channels: u16) -> Vec<f32> {
        let mixed = convert_channels(&self.samples, usize::from(self.channels.max(1)), usize::from(channels.max(1)));
        let mut r = Resampler::new(self.rate, rate, usize::from(channels.max(1)));
        let mut out = Vec::with_capacity(mixed.len() * rate as usize / self.rate.max(1) as usize + 16);
        r.process(&mixed, &mut out);
        out
    }
}

#[derive(Clone, Debug)]
pub struct Handle {
    stopped: Arc<AtomicBool>,
    volume: Arc<AtomicU32>,
    paused: Arc<AtomicBool>,
}

impl Handle {
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
    pub fn set_volume(&self, v: f32) {
        self.volume.store(v.clamp(0., 1.).to_bits(), Ordering::Relaxed);
    }
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }
    pub fn set_paused(&self, p: bool) {
        self.paused.store(p, Ordering::Relaxed);
    }
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }
}

struct Voice {
    pcm: Arc<Pcm>,
    buf: Option<(u32, u16, Arc<Vec<f32>>)>,
    pos: usize,
    looped: bool,
    handle: Handle,
}

struct Shared {
    voices: Vec<Voice>,
    format: Option<(u32, u16)>,
}

enum Cmd {
    Wake,
}

fn shared() -> &'static Mutex<Shared> {
    static S: OnceLock<Mutex<Shared>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Shared { voices: Vec::new(), format: None }))
}

fn lock() -> std::sync::MutexGuard<'static, Shared> {
    shared().lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn worker() -> &'static mpsc::Sender<Cmd> {
    static TX: OnceLock<mpsc::Sender<Cmd>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new().name("sound-effects".into()).spawn(move || run(rx));
        tx
    })
}

impl Handle {
    pub fn new(volume: f32) -> Self {
        Handle { stopped: Arc::new(AtomicBool::new(false)), volume: Arc::new(AtomicU32::new(volume.clamp(0., 1.).to_bits())), paused: Arc::default() }
    }
}

pub fn start(handle: &Handle, pcm: Arc<Pcm>, looped: bool) {
    if handle.is_stopped() {
        return;
    }
    lock().voices.push(Voice { pcm, buf: None, pos: 0, looped, handle: handle.clone() });
    let _ = worker().send(Cmd::Wake);
}

pub fn play(pcm: Arc<Pcm>, volume: f32, looped: bool) -> Handle {
    let handle = Handle::new(volume);
    start(&handle, pcm, looped);
    handle
}

fn mix(out: &mut [f32]) {
    out.fill(0.);
    if attached() {
        return;
    }
    let Some(format) = lock().format else { return };
    mix_voices(out, format);
}

fn mix_voices(out: &mut [f32], format: (u32, u16)) {
    let mut s = lock();
    if s.format != Some(format) {
        return;
    }
    let (rate, ch) = format;
    for v in &mut s.voices {
        if v.handle.is_stopped() || v.handle.is_paused() {
            continue;
        }
        let Some((_, _, buf)) = v.buf.clone().filter(|(r, c, _)| (*r, *c) == (rate, ch)) else { continue };
        if buf.is_empty() {
            v.handle.stop();
            continue;
        }
        let gain = f32::from_bits(v.handle.volume.load(Ordering::Relaxed));
        let mut i = 0;
        while i < out.len() {
            if v.pos >= buf.len() {
                if v.looped {
                    v.pos = 0;
                } else {
                    v.handle.stop();
                    break;
                }
            }
            let n = (out.len() - i).min(buf.len() - v.pos);
            for (o, x) in out[i..i + n].iter_mut().zip(&buf[v.pos..v.pos + n]) {
                *o += x * gain;
            }
            i += n;
            v.pos += n;
        }
    }
    s.voices.retain(|v| !v.handle.is_stopped());
    for o in out.iter_mut() {
        *o = o.clamp(-1., 1.);
    }
}

fn prepare() {
    let (fmt, todo): (Option<(u32, u16)>, Vec<Arc<Pcm>>) = {
        let s = lock();
        let f = s.format;
        (f, s.voices.iter().filter(|v| v.buf.as_ref().is_none_or(|(r, c, _)| Some((*r, *c)) != f)).map(|v| v.pcm.clone()).collect())
    };
    let Some((rate, ch)) = fmt else { return };
    let done: Vec<(Arc<Pcm>, Arc<Vec<f32>>)> = todo.into_iter().map(|p| {
        let b = Arc::new(p.adapt(rate, ch));
        (p, b)
    }).collect();
    let mut s = lock();
    for v in s.voices.iter_mut().filter(|v| v.buf.as_ref().is_none_or(|(r, c, _)| (*r, *c) != (rate, ch))) {
        if let Some((_, b)) = done.iter().find(|(p, _)| Arc::ptr_eq(p, &v.pcm)) {
            v.buf = Some((rate, ch, b.clone()));
            v.pos = 0;
        }
    }
}

fn output_config(dev: &cpal::Device) -> Option<cpal::SupportedStreamConfig> {
    use cpal::traits::DeviceTrait;
    let d = dev.default_output_config().ok()?;
    if matches!(d.sample_format(), cpal::SampleFormat::F32 | cpal::SampleFormat::I16) {
        return Some(d);
    }
    dev.supported_output_configs()
        .ok()?
        .find(|r| r.sample_format() == cpal::SampleFormat::F32 && r.channels() == d.channels() && r.contains_rate(d.sample_rate()))
        .map(|r| r.with_sample_rate(d.sample_rate()))
}

fn open() -> Option<Stream> {
    let dev = super::device::host().default_output_device()?;
    let cfg = output_config(&dev)?;
    let conf: StreamConfig = cfg.config();
    let (rate, ch) = (conf.sample_rate, conf.channels);
    let err = |e| tracing::warn!(error = %e, "sound effect output error");
    let stream = match cfg.sample_format() {
        SampleFormat::F32 => dev.build_output_stream(conf, move |d: &mut [f32], _| mix(d), err, None).ok()?,
        SampleFormat::I16 => {
            let mut tmp = Vec::new();
            dev.build_output_stream(
                conf,
                move |d: &mut [i16], _| {
                    tmp.resize(d.len(), 0.);
                    mix(&mut tmp);
                    for (o, x) in d.iter_mut().zip(&tmp) {
                        *o = (x * f32::from(i16::MAX)) as i16;
                    }
                },
                err,
                None,
            )
            .ok()?
        }
        f => {
            tracing::warn!(format = ?f, "unsupported output sample format for sound effects");
            return None;
        }
    };
    lock().format = Some((rate, ch));
    stream.play().ok()?;
    Some(stream)
}

fn run(rx: mpsc::Receiver<Cmd>) {
    let mut stream: Option<Stream> = None;
    loop {
        if attached() {
            if stream.take().is_some() {
                lock().format = Some(ENGINE_FORMAT);
            }
            prepare();
            if let Err(mpsc::RecvTimeoutError::Disconnected) = rx.recv_timeout(Duration::from_millis(250)) {
                return;
            }
            continue;
        }
        let busy = !lock().voices.is_empty();
        if busy && stream.is_none() {
            stream = open();
            if stream.is_none() {
                lock().voices.clear();
            }
        }
        prepare();
        let wait = if stream.is_some() { Duration::from_millis(250) } else { Duration::from_secs(3600) };
        match rx.recv_timeout(wait) {
            Ok(Cmd::Wake) => continue,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        if stream.is_some() && lock().voices.is_empty() {
            if let Ok(Cmd::Wake) = rx.recv_timeout(IDLE_CLOSE) {
                continue;
            }
            if lock().voices.is_empty() {
                stream = None;
                lock().format = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adapt_and_mix_with_gain_and_end() {
        let pcm = Pcm { rate: 24_000, channels: 1, samples: vec![0.5; 240] };
        assert_eq!(pcm.duration(), Duration::from_millis(10));
        let a = pcm.adapt(48_000, 2);
        assert!((a.len() as i64 - 960).abs() <= 4, "{}", a.len());
        let h = Handle::new(0.4);
        {
            let mut s = lock();
            s.format = Some((48_000, 2));
            s.voices.push(Voice { pcm: Arc::new(pcm.clone()), buf: None, pos: 0, looped: false, handle: h.clone() });
        }
        prepare();
        let mut out = vec![0.; 2000];
        mix(&mut out);
        assert!((out[100] - 0.2).abs() < 1e-3);
        assert_eq!(out[1990], 0.);
        assert!(h.is_stopped());
        lock().format = None;

        let engine = EngineOutput::attach();
        let h = Handle::new(0.5);
        let stereo = Pcm { rate: 48_000, channels: 2, samples: vec![0.4; 960 * 2] };
        lock().voices.push(Voice { pcm: Arc::new(stereo), buf: None, pos: 0, looped: false, handle: h.clone() });
        prepare();
        let mut own = vec![1.; 64];
        mix(&mut own);
        assert!(own.iter().all(|x| *x == 0.), "the effects stream kept playing while the call engine mixes");
        let mut call = vec![0.1; 960];
        engine.mix_into(&mut call);
        assert!((call[10] - 0.3).abs() < 1e-3, "{}", call[10]);
        let mut rest = vec![0.; 960];
        engine.mix_into(&mut rest);
        assert!((rest[959] - 0.2).abs() < 1e-3);
        lock().voices.clear();

        let h = Handle::new(1.);
        let ramp = Pcm { rate: 48_000, channels: 2, samples: (0..64).map(|i| i as f32 / 128.).collect() };
        lock().voices.push(Voice { pcm: Arc::new(ramp), buf: None, pos: 0, looped: false, handle: h.clone() });
        prepare();
        let mut head = vec![0.; 16];
        engine.mix_into(&mut head);
        h.set_paused(true);
        let mut held = vec![0.; 16];
        engine.mix_into(&mut held);
        assert!(held.iter().all(|x| *x == 0.));
        h.set_paused(false);
        let mut tail = vec![0.; 16];
        engine.mix_into(&mut tail);
        assert_eq!((head[15], tail[0]), (15. / 128., 16. / 128.));
        lock().voices.clear();
        drop(engine);
        assert_eq!(lock().format, None);
    }
}
