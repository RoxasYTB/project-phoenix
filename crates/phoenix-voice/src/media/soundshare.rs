use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;

use super::AudioEncoder;
use super::opus::{FRAME_SAMPLES, OpusEncoder};
#[cfg(any(test, all(windows, feature = "audio")))]
use crate::capture_guard::InputRoute;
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
            Source::Monitor => monitor_feed()?,
            Source::Tone => Feed::Tone,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let detached = !matches!(feed, Feed::Tone) && cfg!(target_os = "linux");
        let thread = std::thread::Builder::new()
            .name("phoenix-soundshare".into())
            .spawn(move || {
                let mut send = |pcm: &[i16]| {
                    if s2.load(Ordering::SeqCst) {
                        return false;
                    }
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
                    #[cfg(all(target_os = "linux", feature = "audio"))]
                    Feed::Pulse => capture::run(&s2, &mut send),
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
                    #[cfg(all(any(windows, target_os = "macos"), feature = "audio"))]
                    Feed::Loopback => loopback_loop(&s2, &mut send),
                }
            })
            .map_err(Error::Io)?;
        Ok(Self { stop, thread: (!detached).then_some(thread) })
    }

    pub fn finished(&self) -> bool {
        self.thread.as_ref().is_some_and(JoinHandle::is_finished)
    }
}

enum Feed {
    Tone,
    #[cfg(all(target_os = "linux", feature = "audio"))]
    Pulse,
    #[cfg(all(any(windows, target_os = "macos"), feature = "audio"))]
    Loopback,
}

#[cfg(all(target_os = "linux", feature = "audio"))]
fn monitor_feed() -> Result<Feed> {
    Ok(Feed::Pulse)
}

#[cfg(all(any(windows, target_os = "macos"), feature = "audio"))]
fn monitor_feed() -> Result<Feed> {
    Ok(Feed::Loopback)
}

#[cfg(not(all(any(target_os = "linux", windows, target_os = "macos"), feature = "audio")))]
fn monitor_feed() -> Result<Feed> {
    Err(Error::Unsupported("system sound capture".into()))
}

#[cfg(any(test, all(windows, feature = "audio")))]
fn send_frames(pending: &mut Vec<i16>, pcm: &[i16], send: &mut dyn FnMut(&[i16]) -> bool) -> bool {
    pending.extend_from_slice(pcm);
    let whole = pending.len() - pending.len() % (FRAME_SAMPLES * 2);
    let go_on = pending[..whole].chunks(FRAME_SAMPLES * 2).all(send);
    pending.drain(..whole);
    go_on
}

#[cfg(any(test, all(windows, feature = "audio")))]
#[derive(Debug, PartialEq, Eq)]
enum Sound<C> {
    Forbidden,
    WithoutOwnOutput(C),
    WholeOutput,
}

#[cfg(any(test, all(windows, feature = "audio")))]
fn choose_sound<C, E: std::fmt::Display>(route: InputRoute, start: impl FnOnce() -> std::result::Result<C, E>) -> Sound<C> {
    if route != InputRoute::Devices {
        return Sound::Forbidden;
    }
    match start() {
        Ok(capture) => Sound::WithoutOwnOutput(capture),
        Err(e) => {
            tracing::warn!(error = %e, "stream sound without the app's own output unavailable, capturing the whole output");
            Sound::WholeOutput
        }
    }
}

#[cfg(all(any(windows, target_os = "macos"), feature = "audio"))]
fn loopback_loop(stop: &AtomicBool, send: &mut dyn FnMut(&[i16]) -> bool) {
    use crate::audio::dsp::{Resampler, to_i16};
    #[cfg(windows)]
    match choose_sound(crate::capture_guard::input_route(), super::app_loopback::Capture::start) {
        Sound::Forbidden => {
            tracing::info!("capture devices are forbidden in this session, the stream has no sound");
            return;
        }
        Sound::WithoutOwnOutput(capture) => {
            let mut pending = Vec::new();
            if let Err(e) = capture.run(stop, &mut |pcm| send_frames(&mut pending, pcm, send)) {
                tracing::warn!(error = %e, "stream sound capture stopped");
            }
            return;
        }
        Sound::WholeOutput => {}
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
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(all(target_os = "linux", feature = "audio"))]
mod capture {
    use std::collections::{HashMap, HashSet, VecDeque};
    use std::ffi::CString;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use futures_util::FutureExt;
    use pulseaudio::protocol;
    use serde_json::Value;

    use super::FRAME_SAMPLES;
    use crate::audio::lock;
    use crate::audio::pulse::{STREAM_SOUND_NAME, default_sink, monitor_of};
    use crate::audio::qa_capture::{Refusal, check_outputs, named, pactl_list};
    use crate::capture_guard::{InputRoute, input_route};

    const FRAME: usize = FRAME_SAMPLES * 2;
    const FRAME_BYTES: usize = FRAME * 2;
    const PRIMED: usize = FRAME * 2;
    const MAX_QUEUED: usize = FRAME * 5;
    const MAX_APPLICATIONS: usize = 16;
    const MIX_PERIOD: Duration = Duration::from_millis(20);
    const CONFIRM_PERIOD: Duration = Duration::from_millis(100);
    const CONFIRM_DEADLINE: Duration = Duration::from_secs(2);
    const WATCH_PERIOD: Duration = Duration::from_millis(250);
    const OUTPUT_LIFETIME: Duration = Duration::from_secs(2);
    const RETRY_DELAY: Duration = Duration::from_secs(1);

    #[derive(Default)]
    struct Queue {
        samples: VecDeque<i16>,
        primed: bool,
    }

    #[derive(Default)]
    struct Track {
        confirmed: AtomicBool,
        queue: Mutex<Queue>,
    }

    impl Track {
        fn push(&self, samples: impl Iterator<Item = i16>) {
            if !self.confirmed.load(Ordering::SeqCst) {
                return;
            }
            let mut queue = lock(&self.queue);
            queue.samples.extend(samples);
            let excess = queue.samples.len().saturating_sub(MAX_QUEUED);
            queue.samples.drain(..excess.next_multiple_of(2));
        }

        fn mix_into(&self, frame: &mut [i16; FRAME]) {
            if !self.confirmed.load(Ordering::SeqCst) {
                return;
            }
            let mut queue = lock(&self.queue);
            queue.primed = queue.samples.len() >= if queue.primed { FRAME } else { PRIMED };
            if !queue.primed {
                return;
            }
            for (out, sample) in frame.iter_mut().zip(queue.samples.drain(..FRAME)) {
                *out = out.saturating_add(sample);
            }
        }
    }

    type Tracks = Mutex<HashMap<u32, Arc<Track>>>;

    struct Recorder {
        client: pulseaudio::Client,
        stream: Option<pulseaudio::RecordStream>,
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            match self.stream.take() {
                Some(stream) => drop(stream),
                None => drop(self.client.server_info().now_or_never()),
            }
        }
    }

    struct Capture {
        _recorder: Recorder,
        track: Arc<Track>,
        name: String,
        opened: Instant,
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            self.track.confirmed.store(false, Ordering::SeqCst);
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Output {
        sink: String,
        sink_index: u32,
        monitor_index: u32,
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Step {
        Confirm,
        Wait,
        Cut,
    }

    fn judge(confirmed: bool, waited: Duration, found: &Result<(), Refusal>) -> Step {
        match found {
            Ok(()) => Step::Confirm,
            Err(Refusal::NoOutput(_)) if !confirmed && waited < CONFIRM_DEADLINE => Step::Wait,
            Err(_) => Step::Cut,
        }
    }

    fn record_params(monitor: u32, input: u32, name: CString) -> protocol::RecordStreamParams {
        let mut props = protocol::Props::new();
        props.set(protocol::Prop::MediaName, name);
        for key in [c"node.dont-reconnect", c"node.dont-fallback", c"node.dont-move"] {
            props.set_bytes(key, c"true".to_bytes_with_nul());
        }
        protocol::RecordStreamParams {
            sample_spec: protocol::SampleSpec { format: protocol::SampleFormat::S16Le, channels: 2, sample_rate: 48_000 },
            channel_map: protocol::ChannelMap::stereo(),
            source_index: Some(monitor),
            source_name: None,
            direct_on_input_index: Some(input),
            buffer_attr: protocol::stream::BufferAttr { fragment_size: FRAME_BYTES as u32, ..Default::default() },
            flags: protocol::stream::StreamFlags { no_move: true, adjust_latency: true, ..Default::default() },
            props,
            ..Default::default()
        }
    }

    fn number(v: &Value) -> Option<u32> {
        v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()).and_then(|n| u32::try_from(n).ok())
    }

    fn descends_from(pid: u32, ancestor: u32, parent: impl Fn(u32) -> Option<u32>) -> bool {
        let mut current = pid;
        for _ in 0..64 {
            if current == ancestor {
                return true;
            }
            match parent(current) {
                Some(next) if next > 1 => current = next,
                _ => return false,
            }
        }
        false
    }

    fn parent_of(pid: u32) -> Option<u32> {
        let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
        String::from_utf8_lossy(&stat).rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
    }

    fn targets(inputs: &Value, sink_index: u32, is_ours: impl Fn(u32) -> bool) -> Vec<u32> {
        inputs
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i.get("sink").and_then(number) == Some(sink_index))
            .filter(|i| i.pointer("/properties/node.link-group").is_none())
            .filter(|i| i.pointer("/properties/application.process.id").and_then(number).is_some_and(|pid| !is_ours(pid)))
            .filter_map(|i| i.get("index").and_then(number))
            .collect()
    }

    fn outputs_named(outputs: &Value, name: &str) -> Value {
        outputs.as_array().into_iter().flatten().filter(|o| o.pointer("/properties/media.name").and_then(Value::as_str) == Some(name)).cloned().collect()
    }

    fn check_binding(outputs: &Value, pid: u32, monitor: u32, input: u32) -> Result<(), Refusal> {
        let ours = || outputs.as_array().into_iter().flatten();
        if !ours().any(|o| o.pointer("/properties/client.api").is_some()) {
            return check_outputs(outputs, pid, monitor);
        }
        check_outputs(outputs, pid, u32::MAX)?;
        let input = input.to_string();
        if ours().all(|o| o.pointer("/properties/target.object").and_then(Value::as_str) == Some(input.as_str())) {
            Ok(())
        } else {
            Err(Refusal::Unavailable("the record stream is not bound to its application".into()))
        }
    }

    fn read_output(sink: String) -> Result<Output, Refusal> {
        let missing = || Refusal::Missing(sink.clone());
        let sink_index = named(&pactl_list("sinks")?, &sink).and_then(|s| s.get("index").and_then(number)).ok_or_else(missing)?;
        let (_, monitor_index) = monitor_of(&sink, &pactl_list("sources")?).ok_or_else(missing)?;
        Ok(Output { sink, sink_index, monitor_index })
    }

    #[derive(Default)]
    struct Supervisor {
        open: HashMap<u32, Capture>,
        output: Option<(Output, Instant)>,
        retry: HashMap<u32, Instant>,
        warned: HashSet<String>,
    }

    impl Supervisor {
        fn warn(&mut self, cause: String) {
            if self.warned.insert(cause.clone()) {
                tracing::warn!(reason = %cause, "no system sound for the stream");
            }
        }

        fn output(&mut self) -> Result<Output, Refusal> {
            let sink = default_sink()?;
            if let Some((output, read)) = &self.output
                && output.sink == sink
                && read.elapsed() < OUTPUT_LIFETIME
            {
                return Ok(output.clone());
            }
            let output = read_output(sink)?;
            if self.output.as_ref().is_none_or(|(old, _)| *old != output) {
                self.open.clear();
                self.retry.clear();
            }
            self.output = Some((output.clone(), Instant::now()));
            Ok(output)
        }

        fn tick(&mut self) -> Result<(), Refusal> {
            let output = self.output()?;
            let me = std::process::id();
            let wanted = targets(&pactl_list("sink-inputs")?, output.sink_index, |pid| descends_from(pid, me, parent_of));
            self.open.retain(|input, _| wanted.contains(input));
            self.verify(me, output.monitor_index)?;
            for input in wanted {
                if self.open.len() >= MAX_APPLICATIONS {
                    break;
                }
                if self.open.contains_key(&input) || self.retry.get(&input).is_some_and(|at| Instant::now() < *at) {
                    continue;
                }
                match Self::start(output.monitor_index, input) {
                    Ok(capture) => {
                        self.open.insert(input, capture);
                    }
                    Err(e) => {
                        self.retry.insert(input, Instant::now() + RETRY_DELAY);
                        self.warn(e.to_string());
                    }
                }
            }
            Ok(())
        }

        fn verify(&mut self, pid: u32, monitor: u32) -> Result<(), Refusal> {
            if self.open.is_empty() {
                return Ok(());
            }
            let outputs = pactl_list("source-outputs")?;
            let mut cut = Vec::new();
            for (&input, capture) in &self.open {
                let found = check_binding(&outputs_named(&outputs, &capture.name), pid, monitor, input);
                match judge(capture.track.confirmed.load(Ordering::SeqCst), capture.opened.elapsed(), &found) {
                    Step::Confirm => capture.track.confirmed.store(true, Ordering::SeqCst),
                    Step::Wait => {}
                    Step::Cut => cut.push((input, found.err().map(|e| e.to_string()).unwrap_or_default())),
                }
            }
            for (input, cause) in cut {
                self.open.remove(&input);
                self.retry.insert(input, Instant::now() + RETRY_DELAY);
                self.warn(cause);
            }
            Ok(())
        }

        fn start(monitor: u32, input: u32) -> Result<Capture, Refusal> {
            static SEQUENCE: AtomicU64 = AtomicU64::new(0);
            let unavailable = |e: &dyn std::fmt::Display| Refusal::Unavailable(e.to_string());
            let name = format!("{STREAM_SOUND_NAME}-{}", SEQUENCE.fetch_add(1, Ordering::Relaxed));
            let media_name = CString::new(name.clone()).map_err(|e| unavailable(&e))?;
            let client = pulseaudio::Client::from_env(c"phoenix-stream-sound").map_err(|e| unavailable(&e))?;
            let mut recorder = Recorder { client, stream: None };
            let track = Arc::new(Track::default());
            let feed = track.clone();
            let mut carry = Vec::new();
            let sink = move |buf: &[u8]| {
                carry.extend_from_slice(buf);
                let (samples, _) = carry.as_chunks::<2>();
                let whole = samples.len() * 2;
                feed.push(samples.iter().map(|b| i16::from_le_bytes(*b)));
                carry.drain(..whole);
            };
            let stream = futures_executor::block_on(recorder.client.create_record_stream(record_params(monitor, input, media_name), sink)).map_err(|e| unavailable(&e))?;
            recorder.stream = Some(stream);
            Ok(Capture { _recorder: recorder, track, name, opened: Instant::now() })
        }

        fn run(mut self, done: &AtomicBool, tracks: &Tracks) {
            while !done.load(Ordering::SeqCst) {
                if let Err(e) = self.tick() {
                    self.open.clear();
                    self.output = None;
                    self.warn(e.to_string());
                }
                *lock(tracks) = self.open.iter().map(|(&input, c)| (input, c.track.clone())).collect();
                let confirming = self.open.values().any(|c| !c.track.confirmed.load(Ordering::SeqCst));
                std::thread::sleep(if confirming { CONFIRM_PERIOD } else { WATCH_PERIOD });
            }
        }
    }

    pub(super) fn run(stop: &AtomicBool, send: &mut dyn FnMut(&[i16]) -> bool) {
        if input_route() != InputRoute::Devices {
            tracing::info!("capture devices are forbidden in this session, the stream has no sound");
            return;
        }
        let done = Arc::new(AtomicBool::new(false));
        let tracks = Arc::new(Tracks::default());
        let (d2, t2) = (done.clone(), tracks.clone());
        if let Err(e) = std::thread::Builder::new().name("phoenix-soundshare-watch".into()).spawn(move || Supervisor::default().run(&d2, &t2)) {
            tracing::warn!(reason = %e, "no system sound for the stream");
            return;
        }
        let mut next = Instant::now();
        while !stop.load(Ordering::SeqCst) {
            next += MIX_PERIOD;
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else {
                next = now;
            }
            let mut frame = [0i16; FRAME];
            lock(&tracks).values().for_each(|t| t.mix_into(&mut frame));
            if !send(&frame) {
                break;
            }
        }
        done.store(true, Ordering::SeqCst);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::json;

        #[test]
        fn the_record_stream_is_bound_to_one_application_on_the_monitor() {
            let p = record_params(52, 81, c"phoenix-stream-sound-0".into());
            assert_eq!((p.source_index, p.direct_on_input_index), (Some(52), Some(81)));
            assert_eq!(p.source_name, None);
            assert!(p.flags.no_move);
            assert_eq!(p.props.get_bytes(c"node.dont-reconnect"), Some(&b"true\0"[..]));
            assert_eq!(p.buffer_attr.fragment_size as usize, FRAME_BYTES);
        }

        #[test]
        fn the_watcher_confirms_waits_then_cuts() {
            let none = Err(Refusal::NoOutput(1));
            let moved = Err(Refusal::Moved { expected: 4, found: 3 });
            let early = Duration::from_millis(100);
            assert_eq!(judge(false, early, &Ok(())), Step::Confirm);
            assert_eq!(judge(false, early, &none), Step::Wait);
            assert_eq!(judge(false, CONFIRM_DEADLINE, &none), Step::Cut);
            assert_eq!(judge(true, early, &none), Step::Cut);
            assert_eq!(judge(false, early, &moved), Step::Cut);
            assert_eq!(judge(true, early, &moved), Step::Cut);
        }

        #[test]
        fn only_other_applications_of_the_default_output_are_captured() {
            let input = |index: u32, sink: u32, pid: &str| json!({ "index": index, "sink": sink, "properties": { "application.process.id": pid } });
            let v = json!([
                input(1, 5, "100"),
                input(2, 6, "100"),
                input(3, 5, "7"),
                input(4, 5, "8"),
                { "index": 5, "sink": 5, "properties": {} },
                { "index": 6, "sink": 5, "properties": { "application.process.id": "100", "node.link-group": "loopback-1" } }
            ]);
            assert_eq!(targets(&v, 5, |pid| pid == 7 || pid == 8), [1]);
        }

        #[test]
        fn descendants_of_the_application_are_its_own() {
            let parent = |pid| match pid {
                30 => Some(20),
                20 => Some(10),
                10 => Some(1),
                40 => Some(40),
                _ => None,
            };
            assert!(descends_from(10, 10, parent));
            assert!(descends_from(30, 10, parent));
            assert!(!descends_from(10, 30, parent));
            assert!(!descends_from(40, 10, parent));
            assert!(!descends_from(99, 10, parent));
            assert_eq!(parent_of(std::process::id()), Some(std::os::unix::process::parent_id()));
        }

        #[test]
        fn only_a_stream_bound_to_its_application_is_accepted() {
            let pulse = json!([{ "source": 52, "properties": { "application.process.id": "7" } }]);
            assert_eq!(check_binding(&pulse, 7, 52, 81), Ok(()));
            assert!(check_binding(&pulse, 7, 53, 81).is_err());
            let pipewire = |source: u32, target: &str| json!([{ "source": source, "properties": { "application.process.id": "7", "client.api": "pipewire-pulse", "target.object": target } }]);
            assert_eq!(check_binding(&pipewire(u32::MAX, "81"), 7, 52, 81), Ok(()));
            for refused in [pipewire(52, "81"), pipewire(66, "81"), pipewire(u32::MAX, "82")] {
                assert!(check_binding(&refused, 7, 52, 81).is_err(), "{refused}");
            }
            assert_eq!(check_binding(&json!([]), 7, 52, 81), Err(Refusal::NoOutput(7)));
        }

        #[test]
        fn only_our_record_stream_is_checked_among_those_of_the_process() {
            let v = json!([
                { "source": 66, "properties": { "application.process.id": "7", "media.name": "mic" } },
                { "source": 52, "properties": { "application.process.id": "7", "media.name": "phoenix-stream-sound-1" } }
            ]);
            assert_eq!(check_binding(&outputs_named(&v, "phoenix-stream-sound-1"), 7, 52, 1), Ok(()));
            assert_eq!(check_binding(&outputs_named(&v, "phoenix-stream-sound-2"), 7, 52, 1), Err(Refusal::NoOutput(7)));
        }

        #[test]
        fn confirmed_applications_are_mixed_with_a_bounded_queue() {
            let (a, b) = (Track::default(), Track::default());
            let mut frame = [0i16; FRAME];
            a.push(std::iter::repeat_n(1, PRIMED));
            assert!(lock(&a.queue).samples.is_empty());
            for t in [&a, &b] {
                t.confirmed.store(true, Ordering::SeqCst);
            }
            a.push(std::iter::repeat_n(30_000, FRAME));
            a.mix_into(&mut frame);
            assert_eq!(frame[0], 0);
            a.push(std::iter::repeat_n(30_000, MAX_QUEUED));
            assert_eq!(lock(&a.queue).samples.len(), MAX_QUEUED);
            b.push(std::iter::repeat_n(10_000, PRIMED));
            a.mix_into(&mut frame);
            b.mix_into(&mut frame);
            assert_eq!(frame, [i16::MAX; FRAME]);
            b.confirmed.store(false, Ordering::SeqCst);
            let mut frame = [0i16; FRAME];
            b.mix_into(&mut frame);
            assert_eq!(frame[0], 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::capture_guard::InputRoute;

    #[test]
    fn packets_are_cut_into_whole_frames_and_stop_on_a_closed_sink() {
        let frame = super::FRAME_SAMPLES * 2;
        let (mut pending, mut sizes) = (Vec::new(), Vec::new());
        let mut keep = |f: &[i16]| {
            sizes.push(f.len());
            true
        };
        assert!(super::send_frames(&mut pending, &vec![1; frame - 2], &mut keep));
        assert!(super::send_frames(&mut pending, &vec![1; frame + 4], &mut keep));
        assert_eq!((sizes, pending.len()), (vec![frame, frame], 2));
        assert!(!super::send_frames(&mut pending, &vec![1; frame], &mut |_| false));
    }

    #[test]
    fn the_whole_output_is_captured_only_when_the_capture_cannot_start() {
        use super::{Sound, choose_sound};
        assert_eq!(choose_sound(InputRoute::Devices, || Err::<u8, _>("unsupported")), Sound::WholeOutput);
        assert_eq!(choose_sound(InputRoute::Devices, || Ok::<_, &str>(7)), Sound::WithoutOwnOutput(7));
    }

    #[test]
    fn nothing_is_captured_when_devices_are_forbidden() {
        for route in [InputRoute::Denied, InputRoute::QaNodeOnly] {
            let start = || -> Result<(), &str> { panic!("a capture was started in a session without devices") };
            assert_eq!(super::choose_sound(route, start), super::Sound::Forbidden);
        }
    }

    #[test]
    fn tone_frames_are_20ms_stereo() {
        let f = super::tone_frame(3);
        assert_eq!(f.len(), super::FRAME_SAMPLES * 2);
        assert!(f.iter().any(|s| *s != 0));
    }
}
