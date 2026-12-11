use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use futures::AsyncReadExt;
use gpui::{App, AppContext as _, AsyncApp};
use phoenix_backend::types::local_prefs::LocalPrefs;
use phoenix_voice::media::background::{self, Effect};

use crate::voice_video::PRESETS;

pub const PREF: &str = "camera-background";
pub const NONE: usize = 0;
pub const BLUR: usize = 1;
pub const CUSTOM: usize = 2;
pub const FIRST_PRESET: usize = 3;

pub const VIDEOS: [&str; 4] = [
    "https://cdn.discordapp.com/assets/content/0f96e9ef2cf5c9d2eef831bd1e4155973a608f9662cb9a2bf91a2523b918c803.mp4",
    "https://cdn.discordapp.com/assets/content/52f91129995158682c465310f61e64cd61fbf227f0dc6b43313c5e8226818661.mp4",
    "https://cdn.discordapp.com/assets/content/67802e4ea1da5f87f7610d4143626979e6337d37d4e16c1eff2d45276dd70a89.mp4",
    "https://cdn.discordapp.com/assets/content/39743155a132962e7f660f16833725034975458ec167d30d9c6971f93b439422.mp4",
];

thread_local! {
    static LOADED: RefCell<HashMap<usize, Effect>> = RefCell::new(HashMap::new());
    static PENDING: RefCell<Option<usize>> = const { RefCell::new(None) };
}

pub fn choice(prefs: &LocalPrefs) -> usize {
    let i = prefs.pick(PREF, NONE);
    if i == CUSTOM || i >= FIRST_PRESET + PRESETS.len() { NONE } else { i }
}

pub fn source(i: usize) -> Option<&'static str> {
    let k = i.checked_sub(FIRST_PRESET)?;
    PRESETS.get(k)?.1.or_else(|| VIDEOS.get(k).copied())
}

pub fn selectable(i: usize) -> bool {
    i == NONE || i == BLUR || source(i).is_some()
}

pub fn supported() -> bool {
    background::available()
}

fn cover(img: image::RgbaImage, width: u32, height: u32) -> Effect {
    let (iw, ih) = img.dimensions();
    let scale = (width as f32 / iw.max(1) as f32).max(height as f32 / ih.max(1) as f32);
    let (cw, ch) = (((width as f32 / scale) as u32).clamp(1, iw), ((height as f32 / scale) as u32).clamp(1, ih));
    let crop = image::imageops::crop_imm(&img, (iw - cw) / 2, (ih - ch) / 2, cw, ch).to_image();
    let scaled = image::imageops::resize(&crop, width, height, image::imageops::FilterType::Triangle);
    Effect::Image { width, height, rgba: Arc::from(scaled.into_raw()) }
}

pub fn decode(bytes: &[u8], width: u32, height: u32) -> Option<Effect> {
    Some(cover(image::load_from_memory(bytes).ok()?.to_rgba8(), width, height))
}

pub fn apply(prefs: &LocalPrefs, cx: &mut App) {
    let i = choice(prefs);
    PENDING.with(|p| *p.borrow_mut() = Some(i));
    match i {
        NONE => background::set(Effect::None),
        BLUR => background::set(Effect::Blur),
        _ => {
            if let Some(effect) = LOADED.with(|l| l.borrow().get(&i).cloned()) {
                background::set(effect);
                return;
            }
            let Some(url) = source(i) else {
                background::set(Effect::None);
                return;
            };
            let video = url.ends_with(".mp4");
            let http = cx.http_client();
            cx.spawn(async move |cx: &mut AsyncApp| {
                let Ok(mut resp) = http.get(url, Default::default(), true).await else { return };
                let mut bytes = Vec::new();
                if resp.body_mut().read_to_end(&mut bytes).await.is_err() || !resp.status().is_success() {
                    return;
                }
                let (w, h, _) = phoenix_voice_session::call::CAMERA_SIZE;
                let effect = cx
                    .background_spawn(async move {
                        if video {
                            let dir = phoenix_base::paths::cache_dir()?.join("video-backgrounds");
                            std::fs::create_dir_all(&dir).ok()?;
                            let name = url.rsplit('/').next()?;
                            let path = dir.join(name);
                            if !path.is_file() {
                                std::fs::write(&path, &bytes).ok()?;
                            }
                            Some(Effect::Video { path, width: w, height: h })
                        } else {
                            decode(&bytes, w, h)
                        }
                    })
                    .await;
                let Some(effect) = effect else { return };
                let _ = cx.update(|_| {
                    LOADED.with(|l| l.borrow_mut().insert(i, effect.clone()));
                    if PENDING.with(|p| *p.borrow() == Some(i)) {
                        background::set(effect);
                    }
                });
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_skip_the_locked_custom_tile() {
        let mut p = LocalPrefs::default();
        assert_eq!(choice(&p), NONE);
        p.ui.insert(PREF.into(), CUSTOM as u64);
        assert_eq!(choice(&p), NONE);
        p.ui.insert(PREF.into(), BLUR as u64);
        assert_eq!(choice(&p), BLUR);
        p.ui.insert(PREF.into(), 99);
        assert_eq!(choice(&p), NONE);
        assert!(selectable(FIRST_PRESET + 4));
        assert!(source(FIRST_PRESET).is_some_and(|u| u.ends_with(".mp4")));
        assert!(source(FIRST_PRESET + 4).is_some_and(|u| u.ends_with(".png")));
        assert!(!selectable(CUSTOM));
    }

    #[test]
    fn a_background_image_is_cropped_to_cover_the_camera() {
        let img = image::RgbaImage::from_pixel(400, 100, image::Rgba([10, 20, 30, 255]));
        let Effect::Image { width, height, rgba } = cover(img, 160, 90) else { panic!() };
        assert_eq!((width, height), (160, 90));
        assert_eq!(rgba.len(), 160 * 90 * 4);
        assert_eq!(&rgba[..4], &[10, 20, 30, 255]);
    }
}
