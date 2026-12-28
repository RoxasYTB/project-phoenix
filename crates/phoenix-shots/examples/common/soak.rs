use std::io::Write;
use std::time::{Duration, Instant};

use gpui::{AnyWindowHandle, Entity, HeadlessAppContext, point, px};
use phoenix_app::{
    app::PhoenixApp,
    model::{ChannelKind, Id},
};

fn rss_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()))
        .unwrap_or(0)
}

fn draw(cx: &mut HeadlessAppContext, win: AnyWindowHandle) {
    cx.update_window(win, |_, w, _| w.refresh()).ok();
    cx.run_until_parked();
    cx.simulate_frame_request(win);
    cx.run_until_parked();
}

fn frames(cx: &mut HeadlessAppContext, win: AnyWindowHandle, ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(16));
        draw(cx, win);
    }
}

fn targets(a: &PhoenixApp, per_guild: usize, guilds: usize, dms: usize) -> Vec<Id> {
    let read = |c: &Id| a.channels.get(c).is_some_and(|ch| !ch.unread && ch.mentions == 0) && !a.is_trap_channel(*c);
    let mut out = Vec::new();
    for g in a.guilds.iter().filter(|g| a.guild_channels.contains_key(&g.id)).take(guilds) {
        let list = a.guild_channels.get(&g.id).into_iter().flatten().copied();
        out.extend(
            list.filter(|c| read(c) && a.channels.get(c).is_some_and(|ch| matches!(ch.kind, ChannelKind::Text | ChannelKind::Announcement)))
                .take(per_guild),
        );
    }
    out.extend(a.dms.iter().copied().filter(|d| read(d)).take(dms));
    out
}

pub fn run(cx: &mut HeadlessAppContext, win: AnyWindowHandle, v: &Entity<PhoenixApp>, heap: fn() -> i64, steps: usize) {
    let every: usize = std::env::var("PHX_SOAK_EVERY").ok().and_then(|x| x.parse().ok()).unwrap_or(5);
    let per_guild: usize = std::env::var("PHX_SOAK_PER_GUILD").ok().and_then(|x| x.parse().ok()).unwrap_or(4);
    let guilds: usize = std::env::var("PHX_SOAK_GUILDS").ok().and_then(|x| x.parse().ok()).unwrap_or(12);
    let dms: usize = std::env::var("PHX_SOAK_DMS").ok().and_then(|x| x.parse().ok()).unwrap_or(12);
    let csv_path = std::env::var("PHX_SOAK_CSV").unwrap_or_else(|_| "soak.csv".into());
    let mut csv = std::fs::File::create(&csv_path).expect("soak csv");
    let _ = writeln!(csv, "step,secs,rss_kib,heap_kib,cached_channels,cached_msgs,users,members,presences,profiles,channel,img_shown_kib,img_left_kib,img_packed_kib");
    let plan = cx.update(|cx| targets(v.read(cx), per_guild, guilds, dms));
    println!("soak targets={} steps={steps}", plan.len());
    if plan.is_empty() {
        return;
    }
    let track = std::env::var_os("PHX_SOAK_SITES").is_some();
    let t0 = Instant::now();
    for step in 0..=steps {
        let from = std::env::var("PHX_SOAK_SITES_FROM").ok().and_then(|x| x.parse().ok()).unwrap_or(plan.len().min(steps));
        if track && step == from {
            sites::start();
        }
        if step > 0 {
            let id = plan[(step - 1) % plan.len()];
            cx.update(|cx| {
                v.update(cx, |a, cx| {
                    let g = a.channels.get(&id).and_then(|c| c.guild);
                    if a.sel.guild != g {
                        a.select_guild(g, cx);
                    }
                    a.select_channel(id, cx);
                })
            });
            let wait = Instant::now();
            while wait.elapsed() < Duration::from_secs(6)
                && !cx.update(|cx| v.read(cx).messages.get(&id).is_some_and(|e| e.loaded_once))
            {
                std::thread::sleep(Duration::from_millis(20));
                draw(cx, win);
            }
            frames(cx, win, 300);
            for _ in 0..4 {
                cx.update(|cx| v.read(cx).lists.message_list.scroll_by(px(-500.)));
                frames(cx, win, 120);
            }
            let (author, image) = cx.update(|cx| {
                let a = v.read(cx);
                let msgs = a.messages.get(&id).map(|e| e.msgs.as_slice()).unwrap_or_default();
                let author = msgs.iter().rev().map(|m| m.author).find(|u| *u != a.me.id);
                let image = msgs.iter().rev().flat_map(|m| m.attachments.iter()).find(|x| x.is_image && !x.spoiler).cloned();
                (author, image)
            });
            if let Some(u) = author {
                cx.update_window(win, |_, window, cx| {
                    v.update(cx, |a, cx| {
                        let g = a.sel.guild;
                        a.open_profile(u, g, point(px(400.), px(300.)), window, cx)
                    })
                })
                .ok();
                frames(cx, win, 400);
                cx.update(|cx| v.update(cx, |a, cx| {
                    a.people.popout = None;
                    cx.notify();
                }));
            }
            if let Some(x) = image {
                cx.update(|cx| {
                    phoenix_app::media::open_viewer(
                        phoenix_app::media::ViewerImage {
                            url: x.url.clone(),
                            original: x.original.clone(),
                            filename: x.filename.clone(),
                            width: x.width,
                            height: x.height,
                            author: None,
                            video: None,
                        },
                        cx,
                    )
                });
                frames(cx, win, 500);
                cx.update(phoenix_app::media::close_viewer);
            }
            cx.update(|cx| v.read(cx).lists.message_list.scroll_to_end());
            frames(cx, win, 150);
        }
        if step % every == 0 {
            let stats = cx.update(|cx| {
                let a = v.read(cx);
                (
                    a.messages.len(),
                    a.messages.values().map(|e| e.msgs.len()).sum::<usize>(),
                    a.users.len(),
                    a.members.values().map(Vec::len).sum::<usize>(),
                    a.presences.len(),
                    a.people.profiles.len(),
                    a.sel.channel.map_or(0, |c| c.0),
                )
            });
            let (rss, hp) = (rss_kib(), heap() / 1024);
            let img = cx.update(|cx| phoenix_app::media::lru::chat().map_or((0, 0, 0), |c| c.read(cx).footprint()));
            let line = format!(
                "{step},{:.1},{rss},{hp},{},{},{},{},{},{},{},{},{},{}",
                t0.elapsed().as_secs_f32(),
                stats.0,
                stats.1,
                stats.2,
                stats.3,
                stats.4,
                stats.5,
                stats.6,
                img.0 / 1024,
                img.1 / 1024,
                img.2 / 1024
            );
            println!("soak {line}");
            let _ = writeln!(csv, "{line}");
        }
    }
    let idle_min: u64 = std::env::var("PHX_SOAK_IDLE_MIN").ok().and_then(|x| x.parse().ok()).unwrap_or(0);
    if idle_min > 0 {
        if track {
            sites::report("nav");
            sites::start();
        }
        let idle = Instant::now();
        let mut next = Duration::ZERO;
        while idle.elapsed() < Duration::from_secs(idle_min * 60) {
            frames(cx, win, 1000);
            if idle.elapsed() >= next {
                next += Duration::from_secs(60);
                let line = format!("idle,{:.1},{},{}", t0.elapsed().as_secs_f32(), rss_kib(), heap() / 1024);
                println!("soak {line}");
                let _ = writeln!(csv, "{line}");
            }
        }
    }
    if track {
        sites::report("end");
    }
}

pub mod sites {
    use std::backtrace::Backtrace;
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

    const EVERY: i64 = 256 * 1024;
    static ON: AtomicBool = AtomicBool::new(false);
    static BUDGET: AtomicI64 = AtomicI64::new(EVERY);
    static LIVE: Mutex<Option<HashMap<usize, Backtrace>>> = Mutex::new(None);

    thread_local! {
        static BUSY: Cell<bool> = const { Cell::new(false) };
    }

    fn guarded(f: impl FnOnce()) {
        let _ = BUSY.try_with(|b| {
            if b.replace(true) {
                return;
            }
            f();
            b.set(false);
        });
    }

    pub fn start() {
        guarded(|| {
            if let Ok(mut m) = LIVE.lock() {
                *m = Some(HashMap::new());
            }
        });
        ON.store(true, Ordering::Release);
    }

    pub fn on_alloc(p: *mut u8, size: usize) {
        if p.is_null() || !ON.load(Ordering::Relaxed) {
            return;
        }
        if BUDGET.fetch_sub(size as i64, Ordering::Relaxed) - size as i64 > 0 {
            return;
        }
        BUDGET.store(EVERY, Ordering::Relaxed);
        guarded(|| {
            let bt = Backtrace::force_capture();
            if let Ok(mut m) = LIVE.lock()
                && let Some(m) = m.as_mut()
            {
                m.insert(p as usize, bt);
            }
        });
    }

    pub fn on_free(p: *mut u8) {
        if !ON.load(Ordering::Relaxed) {
            return;
        }
        guarded(|| {
            if let Ok(mut m) = LIVE.lock()
                && let Some(m) = m.as_mut()
            {
                m.remove(&(p as usize));
            }
        });
    }

    fn key(bt: &Backtrace) -> String {
        let text = format!("{bt}");
        let mut frames: Vec<&str> = Vec::new();
        for line in text.lines().map(str::trim) {
            let Some((_, name)) = line.split_once(": ") else { continue };
            if !line.starts_with(|c: char| c.is_ascii_digit()) {
                continue;
            }
            let skip = ["std::", "core::", "alloc::", "real_shots::soak", "<real_shots::LiveHeap", "__rust", "hashbrown::", "<alloc::", "<core::", "<std::"];
            if skip.iter().any(|s| name.starts_with(s)) {
                continue;
            }
            frames.push(name);
            if frames.len() == 7 {
                break;
            }
        }
        frames.join(" <- ")
    }

    pub fn report(label: &str) {
        guarded(|| {
            let snapshot: Vec<String> = match LIVE.lock() {
                Ok(m) => m.as_ref().map(|m| m.values().map(key).collect()).unwrap_or_default(),
                Err(_) => return,
            };
            let mut by: HashMap<String, i64> = HashMap::new();
            for k in snapshot {
                *by.entry(k).or_default() += EVERY;
            }
            let mut v: Vec<(String, i64)> = by.into_iter().collect();
            v.sort_by_key(|b| std::cmp::Reverse(b.1));
            println!("sites {label} total_mib={:.1}", v.iter().map(|x| x.1).sum::<i64>() as f64 / 1048576.);
            for (k, b) in v.iter().take(40) {
                println!("site {label} {:.1}MiB {k}", *b as f64 / 1048576.);
            }
        });
    }
}
