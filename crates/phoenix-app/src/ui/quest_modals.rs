use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gpui::Context;
use phoenix_chat_ui::video_player::{self, State};

use crate::actions::guard::GuardedWrite;
use crate::app::PhoenixApp;
pub use phoenix_shop_ui::quest::*;
pub use phoenix_shop_ui::quest_modals::*;
use phoenix_shop_ui::quests::{Quest, Task, quest};

impl PhoenixApp {
    pub fn open_quest_video(&mut self, q: Quest, cx: &mut Context<Self>) {
        crate::ui::extra_menus::close();
        let id = q.id;
        let open = Rc::new(());
        let alive = Rc::downgrade(&open);
        let source = q.video_url.clone().filter(|_| video_player::supported());
        let task = q.task;
        let start = match task {
            Task::Video { seconds } if !q.completed => seconds as f64 * f64::from(q.progress),
            _ => 0.,
        };
        crate::ui::modals::simple((q, open), |_, (q, _), cx| render_video(&quest(q.id).unwrap_or_else(|| q.clone()), cx)).open(None);
        if let (Some(src), Task::Video { seconds }) = (source, task) {
            video_player::play_at(cx, &video_key(id), &src, start);
            follow_quest_video(id, Watch::new(seconds as f64, start), alive, cx);
        }
        cx.notify();
    }

    pub fn open_quest_disclosure(&mut self, q: Quest, cx: &mut Context<Self>) {
        crate::ui::extra_menus::close();
        crate::ui::modals::simple(q, |_, q, cx| render_disclosure(q, cx)).open(None);
        cx.notify();
    }
}

fn follow_quest_video(id: u64, watch: Watch, alive: Weak<()>, cx: &mut Context<PhoenixApp>) {
    let watch = Rc::new(RefCell::new(watch));
    cx.spawn(async move |this, cx| {
        let mut before = Instant::now();
        loop {
            cx.background_executor().timer(Duration::from_secs_f64(SAMPLE_SECS)).await;
            let closed = alive.upgrade().is_none();
            let elapsed = before.elapsed().as_secs_f64();
            before = Instant::now();
            let sent = this.update(cx, |app, cx| {
                let key = video_key(id);
                let playback = video_player::playback(cx, &key).filter(|_| !closed);
                let mut watch_now = watch.borrow_mut();
                let flush = match playback {
                    None => {
                        watch_now.hidden(elapsed);
                        false
                    }
                    Some(p) => match watch_now.resume_at(p.position, p.seeks) {
                        Some(at) => {
                            video_player::rewind(cx, &key, at);
                            false
                        }
                        None => {
                            let state = match p.state {
                                State::Playing => Play::Playing,
                                State::Paused => Play::Paused,
                                State::Ended => Play::Ended,
                            };
                            watch_now.sample(Sample { state, position: p.position, rate: p.rate, seeks: p.seeks }, elapsed)
                        }
                    },
                };
                drop(watch_now);
                app.report_quest_video(id, &watch, flush || closed, cx);
            });
            if sent.is_err() || (closed && watch.borrow().idle()) {
                break;
            }
        }
    })
    .detach();
}

impl PhoenixApp {
    fn report_quest_video(&mut self, id: u64, watch: &Rc<RefCell<Watch>>, flush: bool, cx: &mut Context<Self>) {
        let open = quest(id).is_some_and(|q| q.enrolled && !q.completed);
        let Some(value) = watch.borrow_mut().next_report(open, flush) else { return };
        let fut = self.backend.quest_write(GuardedWrite::quest_video_progress(id, value));
        let watch = watch.clone();
        cx.spawn(async move |this, cx| {
            let ok = fut.await.is_ok();
            if watch.borrow_mut().reported(ok) {
                let _ = this.update(cx, |app, cx| app.parity_toast(crate::t!("acct.blocked"), cx));
            }
        })
        .detach();
    }
}
