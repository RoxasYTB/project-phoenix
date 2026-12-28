use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use base64::Engine as _;
use gpui::{AnyElement, Context, RenderImage, Styled, div, img, prelude::*};
use serde_json::Value;

use crate::app::PhoenixApp;
use crate::model::Id;
use crate::theme::z;
use crate::voice::soundboard::Effect;

pub use phoenix_voice_ui::effects::*;

const RENDER_PX: u32 = 1280;

pub fn animations() -> &'static Vec<Value> {
    static A: OnceLock<Vec<Value>> = OnceLock::new();
    A.get_or_init(|| {
        for cache in crate::icons::discord_caches() {
            for (_, entry) in crate::icons::cache::js_entries(&cache).into_iter().filter(|(n, _)| n.starts_with("web.")).take(4) {
                if let Some(js) = crate::icons::cache::read_body(&entry) {
                    let found = extract(&js);
                    if !found.is_empty() {
                        return found;
                    }
                }
            }
        }
        Vec::new()
    })
}

pub fn prewarm() {
    static WARMING: AtomicBool = AtomicBool::new(false);
    if WARMING.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = std::thread::Builder::new().name("voice-effects-prewarm".into()).spawn(|| {
        let _ = animations();
    });
}

pub fn emoji_url(e: &Effect) -> Option<String> {
    if let Some(id) = e.emoji_id {
        return Some(format!("https://cdn.discordapp.com/emojis/{}.png?size=64", id.0));
    }
    e.emoji_name.as_ref().and_then(|n| crate::media::emoji::twemoji_url(n.as_ref())).map(|u| u.to_string())
}

fn fetch(url: &str) -> Option<Vec<u8>> {
    static EMOJI_CACHE: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();
    let cache = EMOJI_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(bytes) = guard.get(url)
    {
        return Some(bytes.clone());
    }
    if phoenix_api::offline::active() {
        return None;
    }
    let bytes = phoenix_base::net::get(url, Some(Duration::from_secs(15)))?;
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 32 {
            guard.clear();
        }
        guard.insert(url.to_owned(), bytes.clone());
    }
    Some(bytes)
}

struct Active {
    key: u64,
    user: Id,
    until: Instant,
    img: Option<Arc<RenderImage>>,
}

thread_local! {
    static ACTIVE: RefCell<Vec<Active>> = const { RefCell::new(Vec::new()) };
    static NEXT: RefCell<u64> = const { RefCell::new(0) };
}

pub fn start(app: &PhoenixApp, e: &Effect, cx: &mut Context<PhoenixApp>) {
    if cx.reduce_motion() || Some(e.channel) != app.vc.voice_channel {
        return;
    }
    let Some((kind, id)) = e.animation else { return };
    let Some(url) = emoji_url(e) else { return };
    if ACTIVE.with(|a| a.borrow().len()) >= MAX_ACTIVE {
        return;
    }
    let key = NEXT.with(|n| {
        let mut n = n.borrow_mut();
        *n += 1;
        *n
    });
    let user = e.user;
    let renderer = cx.svg_renderer();
    cx.spawn(async move |this, cx| {
        let made = cx
            .background_executor()
            .spawn(async move {
                let log = std::env::var_os("PHOENIX_SOUND_LOG").is_some();
                let t = Instant::now();
                let list = animations();
                let anim = pick(list, kind, id);
                if log {
                    eprintln!("phoenix-soundboard: effect animations={} picked={} after {:?}", list.len(), anim.is_some(), t.elapsed());
                }
                let anim = anim?;
                let bytes = fetch(&url);
                if log {
                    eprintln!("phoenix-soundboard: effect emoji {:?} bytes after {:?}", bytes.as_ref().map(Vec::len), t.elapsed());
                }
                let bytes = bytes?;
                let mime = if bytes.starts_with(b"\x89PNG") { "image/png" } else { "image/webp" };
                let uri = format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes));
                let v = with_image(anim, &uri);
                let speed = if kind == PREMIUM { 0.8 } else { 1. };
                let dur = crate::media::lottie::duration(&v).div_f64(speed);
                let img = crate::media::lottie::rasterize_speed(&v, &renderer, RENDER_PX, speed);
                if log {
                    eprintln!("phoenix-soundboard: effect frames {:?} after {:?}, lasts {dur:?}", img.as_ref().map(gpui::RenderImage::frame_count), t.elapsed());
                }
                Some((Arc::new(img?), dur))
            })
            .await;
        let Some((img, dur)) = made else { return };
        ACTIVE.with(|a| a.borrow_mut().push(Active { key, user, until: Instant::now() + dur, img: Some(img) }));
        let _ = this.update(cx, |_, cx| cx.notify());
        let (tx, rx) = futures::channel::oneshot::channel::<()>();
        std::thread::spawn(move || {
            std::thread::sleep(dur);
            let _ = tx.send(());
        });
        let _ = rx.await;
        ACTIVE.with(|a| a.borrow_mut().retain(|x| x.key != key));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

pub fn clear() {
    ACTIVE.with(|a| a.borrow_mut().clear());
}

pub fn has_effects() -> bool {
    ACTIVE.with(|a| !a.borrow().is_empty())
}

pub fn overlay(user: Id, w: f32, h: f32) -> Option<AnyElement> {
    let now = Instant::now();
    let imgs: Vec<Arc<RenderImage>> =
        ACTIVE.with(|a| a.borrow().iter().filter(|x| x.user == user && x.until > now).filter_map(|x| x.img.clone()).collect());
    if imgs.is_empty() {
        return None;
    }
    let (l, t, iw, ih) = geometry(w, h);
    Some(
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .children(imgs.into_iter().map(|i| img(i).absolute().left(z(l)).top(z(t)).w(z(iw)).h(z(ih))))
            .into_any_element(),
    )
}
