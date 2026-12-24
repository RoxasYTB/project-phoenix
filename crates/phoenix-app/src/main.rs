#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use phoenix_app::{assets::Assets, backend::Backend, discord_backend::DiscordBackend, mock::MockBackend};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(target_os = "linux")]
fn configure_memory() {
    // mimalloc v3's mi_option_purge_delay (mimalloc.h); the Rust bindings
    // expose the setter but not this option's name. Respect both env names.
    const PURGE_DELAY: libmimalloc_sys::mi_option_t = 15;
    if std::env::var_os("MIMALLOC_PURGE_DELAY").is_none() && std::env::var_os("MIMALLOC_RESET_DELAY").is_none() {
        // SAFETY: startup runs before spawning threads; the option takes milliseconds.
        unsafe { libmimalloc_sys::mi_option_set(PURGE_DELAY, 50) };
    }
    if std::env::var_os("MIMALLOC_ALLOW_THP").is_none() {
        // With THP=always, touching a small part of an arena faults in 2 MiB.
        // SAFETY: this process-local prctl takes four scalar arguments, no pointers.
        unsafe { libc::prctl(libc::PR_SET_THP_DISABLE, 1usize, 0usize, 0usize, 0usize) };
    }
}

fn collect_pages() {
    // SAFETY: mi_collect takes no pointers and operates on the calling thread's
    // default heap. A separate malloc_trim still handles native glibc allocations.
    unsafe { libmimalloc_sys::mi_collect(true) };
}

fn collect_network_pages() {
    // Parking can happen after every packet. Bound the frequency per worker.
    thread_local! {
        static LAST: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    }
    let now = std::time::Instant::now();
    if LAST.get().is_none_or(|last| now.duration_since(last) >= std::time::Duration::from_secs(2)) {
        LAST.set(Some(now));
        collect_pages();
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    configure_memory();
    let _ = gpui::RECLAIM_PAGES.set(collect_pages);
    let _ = phoenix_api::net::ON_WORKER_PARK.set(collect_network_pages);
    phoenix_app::perf::start();
    phoenix_app::logging::init();
    let restarted = phoenix_desktop::updater::wait_for_restarted_instance();
    phoenix_app::hwaccel::apply_at_startup();
    let prefs = phoenix_app::ui::settings::LocalPrefs::load();
    phoenix_app::automation::set_allowed(prefs.mcp_automation());
    phoenix_app::actions::guard::set_writes_enabled(prefs.protected_writes());
    phoenix_app::perf::mark("prefs_loaded");
    phoenix_app::autostart::refresh();
    let mock = std::env::var("PHOENIX_MOCK").is_ok_and(|v| !v.is_empty() && v != "0");
    if phoenix_api::rest::guard::env_agent_session() {
        phoenix_app::discord_backend::NO_ACKS.store(true, std::sync::atomic::Ordering::Relaxed);
    } else if !mock {
        phoenix_api::rest::science::set_released(true);
    }
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == phoenix_app::deeplink::REGISTER_FLAG) {
        if let Err(e) = phoenix_app::deeplink::register_protocol() {
            eprintln!("could not register discord:// links: {e}");
            std::process::exit(1);
        }
        return;
    }
    let link = phoenix_app::deeplink::Message { token: phoenix_app::deeplink::launch_token(), url: phoenix_app::deeplink::url_from_args(&args) };
    let single = !mock && !phoenix_app::deeplink::multi_instance(&args);
    if single && !restarted && phoenix_app::deeplink::ipc::forward(&link) {
        return;
    }
    if !mock {
        phoenix_app::discord_backend::snapshot::preload_once();
    }
    let (links, incoming) = phoenix_app::deeplink::channel();
    if single {
        phoenix_app::deeplink::ipc::listen(links.clone());
        if let Some(port) = phoenix_app::deeplink::rpc::listen(links.clone()) {
            tracing::info!("rpc server listening on {port}");
        }
    }
    if link.url.is_some() {
        let _ = links.unbounded_send(phoenix_app::deeplink::Message { token: None, url: link.url });
    }
    phoenix_desktop::splash::preload();
    phoenix_app::perf::mark("platform_start");
    let app = gpui_platform::application().with_assets(Assets);
    phoenix_app::perf::mark("platform_ready");
    app.on_open_urls(move |urls| {
        for url in urls {
            let _ = links.unbounded_send(phoenix_app::deeplink::Message { token: None, url: Some(url) });
        }
    });
    app.run(move |cx| {
        phoenix_app::init_deferred(cx);
        phoenix_app::deeplink::serve(incoming, cx);
        phoenix_app::ui::boot::enable();
        phoenix_app::sounds::init();
        phoenix_app::notifications::go_live();
        phoenix_app::perf::mark("services_started");
        let backend: Arc<dyn Backend> = if mock {
            phoenix_app::demo_account::start_offline();
            cx.set_http_client(phoenix_app::demo_media::client());
            Arc::new(MockBackend::new())
        } else {
            let b = DiscordBackend::new();
            cx.set_http_client(Arc::new(phoenix_app::media::cache::CachingHttpClient::new(b.http_client())));
            Arc::new(b)
        };
        phoenix_app::perf::mark("backend_created");
        let splash = phoenix_desktop::splash::open(cx);
        phoenix_app::perf::mark("splash_opened");
        cx.spawn(async move |cx| {
            let started = std::time::Instant::now();
            while !phoenix_app::fonts::fallback::ready() && started.elapsed() < SPLASH_MAX {
                cx.background_executor().timer(std::time::Duration::from_millis(16)).await;
            }
            cx.update(|cx| {
                if let Some(s) = splash {
                    phoenix_desktop::splash::set_status(s, phoenix_desktop::splash::Status::Starting, cx);
                }
                let main = phoenix_app::open_main_window(backend, cx);
                phoenix_app::perf::mark("main_window_opened");
                bench_hooks(main, cx);
                phoenix_app::automation::start(main, cx);
                if let Some(s) = splash {
                    phoenix_desktop::splash::close(s, cx);
                }
                cx.activate(true);
            });
        })
        .detach();
    });
}

const SPLASH_MAX: std::time::Duration = std::time::Duration::from_secs(3);

fn bench_hooks(main: Option<gpui::AnyWindowHandle>, cx: &mut gpui::App) {
    if (std::env::var_os("PHOENIX_BENCH").is_some() || phoenix_app::perf::enabled())
        && let Some(win) = main
    {
        let _ = win.update(cx, |_, window, _| {
            window.on_next_frame(|_, _| {
                phoenix_app::perf::mark("first_frame");
                let ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis());
                eprintln!("PHOENIX_BENCH first_frame_epoch_ms={ms}");
            });
        });
    }
    if let Some(ms) = std::env::var("PHOENIX_BENCH_EXIT_MS").ok().and_then(|v| v.parse::<u64>().ok()) {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(ms)).await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    }
}
