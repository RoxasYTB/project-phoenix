use std::{
    collections::HashMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

static START: OnceLock<Instant> = OnceLock::new();
static ENABLED: OnceLock<bool> = OnceLock::new();
static PENDING: Mutex<Option<HashMap<u64, Instant>>> = Mutex::new(None);
static HAS_PENDING: AtomicBool = AtomicBool::new(false);

fn lock() -> std::sync::MutexGuard<'static, Option<HashMap<u64, Instant>>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn start() {
    START.get_or_init(Instant::now);
}

pub fn enabled() -> bool {
    *ENABLED.get_or_init(|| std::env::var_os("PHX_TIMINGS").is_some_and(|v| !v.is_empty() && v != "0"))
}

fn since_start_ms() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

#[cfg(target_os = "linux")]
fn thread_cpu_ms() -> f64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime only writes the timespec it is given.
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) } != 0 {
        return 0.0;
    }
    ts.tv_sec as f64 * 1000.0 + ts.tv_nsec as f64 / 1_000_000.0
}

#[cfg(not(target_os = "linux"))]
fn thread_cpu_ms() -> f64 {
    0.0
}

pub fn mark(what: &str) {
    if enabled() {
        eprintln!("PHX_TIMING t={:.1} {what} cpu={:.1}", since_start_ms(), thread_cpu_ms());
    }
}

pub fn span(what: &str, from: Instant) {
    if enabled() {
        eprintln!("PHX_TIMING t={:.1} {what} {:.1}ms cpu={:.1}", since_start_ms(), from.elapsed().as_secs_f64() * 1000.0, thread_cpu_ms());
    }
}

pub fn channel_opened(channel: u64) {
    if enabled() {
        lock().get_or_insert_with(HashMap::new).insert(channel, Instant::now());
    }
}

pub fn channel_messages_ready(channel: u64, source: &str) {
    if !enabled() {
        return;
    }
    if let Some(t) = lock().as_ref().and_then(|m| m.get(&channel)) {
        span(&format!("channel_messages_ready[{source}]"), *t);
        HAS_PENDING.store(true, Ordering::Relaxed);
    }
}

static FIRST_CHANNEL_FRAME: AtomicBool = AtomicBool::new(false);

pub fn on_render(selected: Option<u64>, has_messages: bool) {
    if has_messages && selected.is_some() && enabled() && !FIRST_CHANNEL_FRAME.swap(true, Ordering::Relaxed) {
        mark("first_channel_frame");
    }
    if !HAS_PENDING.load(Ordering::Relaxed) || !has_messages {
        return;
    }
    let Some(ch) = selected else { return };
    let mut g = lock();
    if let Some(t) = g.as_mut().and_then(|m| m.remove(&ch)) {
        span("channel_switch_frame", t);
    }
    if g.as_ref().is_none_or(|m| m.is_empty()) {
        HAS_PENDING.store(false, Ordering::Relaxed);
    }
}

static HISTS: Mutex<Option<HashMap<&'static str, Vec<f64>>>> = Mutex::new(None);
static FRAME_WAIT: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
static HAS_FRAME_WAIT: AtomicBool = AtomicBool::new(false);

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

pub fn sample(metric: &'static str, ms: f64, every: usize) {
    if !enabled() {
        return;
    }
    let mut g = HISTS.lock().unwrap_or_else(|e| e.into_inner());
    let v = g.get_or_insert_with(HashMap::new).entry(metric).or_default();
    v.push(ms);
    if v.len() >= every {
        let mut s = std::mem::take(v);
        drop(g);
        s.sort_by(f64::total_cmp);
        eprintln!(
            "PHX_TIMING t={:.1} {metric} n={} p50={:.3}ms p95={:.3}ms max={:.3}ms",
            since_start_ms(),
            s.len(),
            percentile(&s, 0.5),
            percentile(&s, 0.95),
            s[s.len() - 1]
        );
    }
}

pub fn stamp() -> Option<Instant> {
    enabled().then(Instant::now)
}

pub fn event_handled(at: Option<Instant>) {
    let Some(at) = at else { return };
    sample("gateway_event_to_ui", at.elapsed().as_secs_f64() * 1000.0, 500);
    FRAME_WAIT.lock().unwrap_or_else(|e| e.into_inner()).push(at);
    HAS_FRAME_WAIT.store(true, Ordering::Relaxed);
}

pub fn frame_painted() {
    if !HAS_FRAME_WAIT.swap(false, Ordering::Relaxed) {
        return;
    }
    let waiting = std::mem::take(&mut *FRAME_WAIT.lock().unwrap_or_else(|e| e.into_inner()));
    for at in waiting {
        sample("gateway_event_to_frame", at.elapsed().as_secs_f64() * 1000.0, 500);
    }
}
