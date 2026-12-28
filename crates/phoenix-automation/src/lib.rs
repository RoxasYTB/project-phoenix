#[cfg(unix)]
pub mod tools;
#[cfg(unix)]
pub mod transport;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::{App, Bounds, Context, Entity, ListState, Pixels, Window};
use serde_json::Value;

pub use phoenix_api::rest::guard::AUTOMATION_ENV;

pub fn enabled() -> bool {
    phoenix_api::rest::guard::automation_session()
}

static ALLOWED: AtomicBool = AtomicBool::new(false);
static SERVING: AtomicBool = AtomicBool::new(false);

pub fn set_allowed(on: bool) {
    ALLOWED.store(on, Ordering::Relaxed);
    phoenix_api::rest::guard::set_automation_opt_in(on);
}

pub fn allowed() -> bool {
    enabled() || ALLOWED.load(Ordering::Relaxed)
}

pub fn serving() -> bool {
    SERVING.load(Ordering::Relaxed)
}

pub use phoenix_ui_kit::tag::{Tag, note_text, tags, text_of};

pub struct ListView<'a> {
    pub name: &'static str,
    pub role: &'static str,
    pub state: &'a ListState,
}

pub fn below_header<T>(rows: &[T], ix: usize) -> Option<&T> {
    rows.get(ix.checked_sub(1)?)
}

pub trait AutomationHost: Sized + 'static {
    fn lists(&self) -> [ListView<'_>; 4];
    fn row(&self, list: &str, ix: usize) -> Option<(&'static str, Option<String>)>;
    fn message_count(&self) -> usize;
    fn message_line(&self, ix: usize) -> Option<String>;
    fn message_index(&self, id: u64) -> Option<usize>;
    fn side_thread(&self) -> Option<u64> {
        None
    }
    fn thread_message_line(&self, _id: u64) -> Option<(usize, String)> {
        None
    }
    fn channel_name(&self, _id: u64) -> Option<String> {
        None
    }
    fn settings_bounds(&self) -> Option<Bounds<Pixels>>;
    fn main_covered(&self) -> bool {
        false
    }
    fn channel_allows_writes(&self) -> bool;
    fn enter_is_read_only(_this: &Entity<Self>, _window: &Window, _cx: &App) -> bool {
        false
    }
    fn attach_paths(&mut self, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>);
    fn go_home(&mut self, cx: &mut Context<Self>);
    fn open_settings(&mut self, cx: &mut Context<Self>);
    fn open_settings_page(&mut self, page: &str, cx: &mut Context<Self>) -> Result<String, String>;
    fn open_community(&mut self, guild: u64, browse: bool, cx: &mut Context<Self>);
    fn open_home_page(&mut self, page: &str, cx: &mut Context<Self>) -> Result<(), String>;
    fn channel_link(route: &str) -> Result<String, String>;
    fn open_link(&mut self, url: &str, cx: &mut Context<Self>);
    fn demo_available() -> Result<(), String>;
    fn demo_active() -> bool;
    fn enter_demo(&mut self, cx: &mut Context<Self>);
    fn state(this: &Entity<Self>, window: &mut Window, cx: &mut App) -> Value;
    fn log_lines(n: usize) -> Vec<String>;
}

pub fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

const FRAMES_KEPT: usize = 120;

static FRAMES: Mutex<Vec<Instant>> = Mutex::new(Vec::new());

pub fn frame() {
    if !allowed() {
        return;
    }
    phoenix_ui_kit::tag::clear();
    let mut f = FRAMES.lock().unwrap_or_else(|e| e.into_inner());
    if f.len() >= FRAMES_KEPT {
        f.remove(0);
    }
    f.push(Instant::now());
}

pub fn frame_stats() -> (Option<f64>, Option<f64>) {
    let f = FRAMES.lock().unwrap_or_else(|e| e.into_inner());
    let recent: Vec<&Instant> = f.iter().filter(|t| t.elapsed().as_secs_f64() < 2.).collect();
    let (Some(first), Some(last)) = (recent.first(), recent.last()) else { return (None, None) };
    let span = last.duration_since(**first).as_secs_f64();
    if recent.len() < 2 || span <= 0. {
        return (None, None);
    }
    let gaps = (recent.len() - 1) as f64;
    (Some(gaps / span), Some(span * 1000. / gaps))
}

#[cfg(unix)]
pub fn serve<H: AutomationHost>(win: gpui::AnyWindowHandle, app: Entity<H>, cx: &mut App) {
    if SERVING.swap(true, Ordering::Relaxed) {
        return;
    }
    let mut server = match transport::start(&format!("phoenix-{}", std::process::id())) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("automation server not started: {e}");
            SERVING.store(false, Ordering::Relaxed);
            return;
        }
    };
    let ctx = tools::Ctx { win, app, offline: false };
    cx.spawn(async move |cx| {
        while let Some(req) = server.next().await {
            phoenix_api::rest::guard::mark_automation_action();
            let plan = cx.update(|cx| tools::plan(&ctx, &req.tool, &req.args, cx));
            match plan {
                Ok(tools::Outcome::Done(v)) => req.reply(Ok(v)),
                Ok(tools::Outcome::Steps(steps, v)) => {
                    for step in steps {
                        phoenix_api::rest::guard::mark_automation_action();
                        cx.update(|cx| tools::apply(&ctx, step, cx));
                        cx.background_executor().timer(std::time::Duration::from_millis(16)).await;
                    }
                    cx.background_executor().timer(std::time::Duration::from_millis(120)).await;
                    phoenix_api::rest::guard::mark_automation_action();
                    req.reply(Ok(v));
                }
                Ok(tools::Outcome::Screenshot(_)) => {
                    req.reply(Err("screenshots need the offscreen host (example automation_host), the on-screen window cannot be read back".into()))
                }
                Err(e) => req.reply(Err(e)),
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_below_a_header_row_are_shifted_by_one() {
        let rows = ["Wumpus", "Clyde", "help"];
        assert_eq!(below_header(&rows, 0), None);
        assert_eq!(below_header(&rows, 1), Some(&"Wumpus"));
        assert_eq!(below_header(&rows, 2), Some(&"Clyde"));
        assert_eq!(below_header(&rows, 4), None);
    }

    #[test]
    fn automation_stays_off_without_the_variable() {
        if std::env::var_os(AUTOMATION_ENV).is_none() {
            assert!(!enabled());
            set_allowed(false);
            assert!(!allowed());
            frame();
            assert_eq!(frame_stats(), (None, None));
        }
    }
}
