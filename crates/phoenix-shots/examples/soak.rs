//! Long-run memory soak on the mock backend.
//!
//! Each cycle sends a message, scrolls the message list, and every few cycles
//! switches to a DM and back. RSS is sampled every `sample_every` cycles so a
//! steady climb shows up as a growing trend rather than a single number.
//!
//! Usage: `soak [cycles] [sample_every]` (defaults: 2000 cycles, sample every 100)

use std::{
    rc::Rc,
    sync::Arc,
    cell::RefCell,
    time::Duration,
};

use gpui::{AppContext, Entity, HeadlessAppContext, px, size};
use gpui_component::Root;
use phoenix_app::{app::PhoenixApp, assets::Assets, mock::MockBackend};

fn rss_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()))
        .unwrap_or(0)
}

fn main() -> anyhow::Result<()> {
    phoenix_shots::isolate_prefs();
    let mut args = std::env::args().skip(1);
    let cycles: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(2000);
    let sample_every: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(100).max(1);

    let text = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), gpui_platform::current_headless_renderer);
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = [
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Medium.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ]
    .iter()
    .filter_map(|p| std::fs::read(p).ok().map(Into::into))
    .collect();
    cx.update(|cx| {
        let _ = cx.text_system().add_fonts(fonts);
        phoenix_app::init(cx);
    });

    let view: Rc<RefCell<Option<Entity<PhoenixApp>>>> = Rc::default();
    let v2 = view.clone();
    let win = cx.open_window(size(px(1280.), px(800.)), move |window, cx| {
        let v = cx.new(|cx| PhoenixApp::new(Arc::new(MockBackend::new()), window, cx));
        *v2.borrow_mut() = Some(v.clone());
        cx.new(|cx| Root::new(v, window, cx))
    })?;
    let v = view.borrow().clone().expect("view");
    let pump = |cx: &mut HeadlessAppContext| {
        cx.update_window(win.into(), |_, window, _| window.refresh()).ok();
        cx.run_until_parked();
        cx.advance_clock(Duration::from_millis(16));
    };
    pump(&mut cx);

    cx.update_window(win.into(), |_, window, cx| {
        v.update(cx, |app, cx| {
            app.login.with_token = true;
            app.login.token.update(cx, |s, cx| s.set_value("mock-token", window, cx));
            app.submit_login(window, cx);
        });
    })?;
    let t0 = std::time::Instant::now();
    while v.read_with(&cx, |a, _| a.sel.channel.is_none()) && t0.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(10));
        pump(&mut cx);
    }
    let home = v.read_with(&cx, |a, _| a.sel.channel).expect("home channel after login");
    let dm = phoenix_app::mock::wave_dm();
    println!("cycles={cycles} sample_every={sample_every} home={home:?} dm={dm:?}");
    println!("cycle,rss_kib");

    let mut samples: Vec<(usize, u64)> = Vec::new();
    // SOAK_NO_SEND=1 is the control run: same scrolling and channel switches, no new messages.
    let send = std::env::var_os("SOAK_NO_SEND").is_none();
    println!("send={send}");
    for i in 0..cycles {
        if send {
            cx.update_window(win.into(), |_, window, cx| {
                v.update(cx, |app, cx| {
                    app.composer.update(cx, |s, cx| s.set_value(format!("soak message {i}"), window, cx));
                    app.submit_composer(window, cx);
                });
            })
            .ok();
        }
        for step in 0..6 {
            let delta = if step % 2 == 0 { px(-400.) } else { px(400.) };
            cx.update(|cx| v.read(cx).lists.message_list.scroll_by(delta));
            pump(&mut cx);
        }
        if i % 10 == 9 {
            cx.update_window(win.into(), |_, _, cx| v.update(cx, |app, cx| app.select_channel(dm, cx))).ok();
            pump(&mut cx);
            cx.update_window(win.into(), |_, _, cx| v.update(cx, |app, cx| app.select_channel(home, cx))).ok();
            pump(&mut cx);
        }
        if i % sample_every == 0 || i + 1 == cycles {
            let rss = rss_kib();
            samples.push((i, rss));
            println!("{i},{rss}");
        }
    }

    // Trend over the second half of the run: KiB per cycle, least squares.
    let tail: Vec<(f64, f64)> = samples.iter().filter(|(c, _)| *c >= cycles / 2).map(|(c, r)| (*c as f64, *r as f64)).collect();
    if tail.len() >= 2 {
        let n = tail.len() as f64;
        let mx = tail.iter().map(|p| p.0).sum::<f64>() / n;
        let my = tail.iter().map(|p| p.1).sum::<f64>() / n;
        let num: f64 = tail.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
        let den: f64 = tail.iter().map(|p| (p.0 - mx).powi(2)).sum();
        println!("slope_kib_per_cycle_second_half={:.3}", num / den);
    }
    println!("final_rss_kib={}", rss_kib());
    Ok(())
}
