use std::{path::PathBuf, sync::Arc};

use gpui::{AppContext, ClipboardEntry, ClipboardItem, Context, ImageFormat};
use phoenix_backend::backend::{Backend as _, UploadProgress};
use phoenix_host::AppHost;
use phoenix_model::Id;

use crate::state::{ChatState, MAX_FILES, PendingFile, PreviewState, Tray, file_uris, pending_file, read_paths};
use crate::upload_preview;

pub fn tray(chat: &ChatState, tray: Tray) -> &[PendingFile] {
    match tray {
        Tray::Chat => &chat.uploads,
        Tray::Thread => chat.thread.as_ref().map_or(&[], |t| t.uploads.as_slice()),
    }
}

pub fn tray_mut(chat: &mut ChatState, tray: Tray) -> Option<&mut Vec<PendingFile>> {
    match tray {
        Tray::Chat => Some(&mut chat.uploads),
        Tray::Thread => chat.thread.as_mut().map(|t| &mut t.uploads),
    }
}

pub fn upload_by_key<'a>(chat: &'a mut ChatState, key: &Arc<Vec<u8>>) -> Option<&'a mut PendingFile> {
    let thread = chat.thread.as_mut().map(|t| t.uploads.iter_mut()).into_iter().flatten();
    chat.uploads.iter_mut().chain(thread).find(|u| Arc::ptr_eq(&u.bytes, key))
}

pub fn clipboard_image_ext(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Gif => "gif",
        ImageFormat::Webp => "webp",
        ImageFormat::Bmp => "bmp",
        ImageFormat::Svg => "svg",
        _ => "png",
    }
}

pub fn clipboard_files(item: &ClipboardItem) -> (Vec<&gpui::Image>, Vec<PathBuf>) {
    let (mut images, mut paths) = (Vec::new(), Vec::new());
    for e in item.entries() {
        match e {
            ClipboardEntry::Image(img) => images.push(img),
            ClipboardEntry::ExternalPaths(p) => paths.extend(p.paths().iter().cloned()),
            ClipboardEntry::String(t) => paths.extend(file_uris(t.text()).unwrap_or_default()),
        }
    }
    paths.dedup();
    (images, paths)
}

pub trait ChatStateHost: AppHost<Chat = ChatState> + crate::composer_view::ChatSlices {
    fn cs_discard_local(&mut self, channel: Id, id: Id, cx: &mut Context<Self>);

    fn tray(&self, which: Tray) -> &[PendingFile] {
        tray(self.chat(), which)
    }

    fn tray_mut(&mut self, which: Tray) -> Option<&mut Vec<PendingFile>> {
        tray_mut(self.chat_mut(), which)
    }

    fn upload_by_key(&mut self, key: &Arc<Vec<u8>>) -> Option<&mut PendingFile> {
        upload_by_key(self.chat_mut(), key)
    }

    fn tray_channel(&self, which: Tray) -> Option<Id> {
        match which {
            Tray::Chat => self.selected_channel(),
            Tray::Thread => self.chat().thread.as_ref().map(|t| t.thread.id),
        }
    }

    fn upload_limit(&self) -> u64 {
        self.selected_channel().map_or(20 << 20, |ch| self.backend().max_upload_size(ch))
    }

    fn push_upload(&mut self, name: String, bytes: Vec<u8>) -> bool {
        self.push_upload_in(Tray::Chat, name, bytes)
    }

    fn push_upload_in(&mut self, which: Tray, name: String, bytes: Vec<u8>) -> bool {
        let Some(ch) = self.tray_channel(which) else { return false };
        let limit = self.backend().max_upload_size(ch);
        let err = if self.tray(which).len() >= MAX_FILES {
            Some(phoenix_i18n::t!("chat.max_files", n = MAX_FILES))
        } else if bytes.is_empty() {
            Some(phoenix_i18n::t!("chat.empty_file", name = name))
        } else if bytes.len() as u64 > limit {
            Some(phoenix_i18n::t!("chat.too_large", name = name, max = limit >> 20))
        } else if self.tray(which).iter().map(|u| u.bytes.len() as u64).sum::<u64>() + bytes.len() as u64
            > phoenix_api::rest::uploads::MAX_TOTAL_SIZE
        {
            Some(phoenix_i18n::t!("chat.total_too_large", max = phoenix_api::rest::uploads::MAX_TOTAL_SIZE >> 20))
        } else {
            None
        };
        if let Some(e) = err {
            self.chat_mut().error = Some(e);
            return false;
        }
        let mut file = pending_file(name, bytes);
        let key = self.chat().next_key;
        self.chat_mut().next_key += 1;
        self.backend().preupload(ch, key, file.name.to_string(), file.bytes.clone());
        file.pre = Some(key);
        if let Some(t) = self.tray_mut(which) {
            t.push(file);
        }
        true
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.add_paths_in(Tray::Chat, paths, cx);
    }

    fn add_paths_in(&mut self, which: Tray, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(ch) = self.tray_channel(which) else { return };
        let max = self.backend().max_upload_size(ch);
        let task = cx.background_spawn(async move { read_paths(paths, max) });
        cx.spawn(async move |this, cx| {
            let files = task.await;
            let _ = this.update(cx, |this, cx| {
                for f in files {
                    match f {
                        Ok((name, bytes)) => {
                            if this.tray_channel(which) == Some(ch) {
                                this.push_upload_in(which, name, bytes);
                            }
                        }
                        Err(e) => this.chat_mut().error = Some(e.into()),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn paste_clipboard(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        if self.selected_channel().is_none() {
            return false;
        }
        let (images, paths) = clipboard_files(item);
        let took = !images.is_empty() || !paths.is_empty();
        if !paths.is_empty() {
            self.add_paths(paths, cx);
        } else {
            for img in images {
                self.push_upload(format!("image.{}", clipboard_image_ext(img.format)), img.bytes.clone());
            }
        }
        if took {
            cx.notify();
        }
        took
    }

    fn remove_upload(&mut self, which: Tray, ix: usize, cx: &mut Context<Self>) {
        if let Some(t) = self.tray_mut(which).filter(|t| ix < t.len()) {
            let f = t.remove(ix);
            f.release(cx);
            if let Some(k) = f.pre {
                self.backend().drop_preupload(k);
            }
        }
        cx.notify();
    }

    fn toggle_upload_spoiler(&mut self, which: Tray, ix: usize, cx: &mut Context<Self>) {
        if let Some(u) = self.tray_mut(which).and_then(|t| t.get_mut(ix)) {
            u.spoiler = !u.spoiler;
            if u.spoiler
                && u.blurred.is_none()
                && let Some(thumb) = u.thumb.clone()
            {
                let key = u.bytes.clone();
                let task = cx.background_spawn(async move { upload_preview::blur_render(&thumb) });
                cx.spawn(async move |this, cx| {
                    let img = task.await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(u) = this.upload_by_key(&key) {
                            u.blurred = img;
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn start_upload_previews(&self, cx: &mut Context<Self>) {
        phoenix_media::drop_images_after_draw(self.chat().stale_previews.take().into_iter().collect(), cx);
        for f in self.tray(Tray::Chat).iter().chain(self.tray(Tray::Thread)).filter(|f| f.decode.get() == PreviewState::Idle) {
            f.decode.set(PreviewState::Running);
            let (kind, name, bytes, spoiler) = (f.kind, f.name.to_string(), f.bytes.clone(), f.spoiler);
            let task = cx.background_spawn(async move { upload_preview::decode(kind, &name, &bytes, spoiler) });
            let key = f.bytes.clone();
            cx.spawn(async move |this, cx| {
                let out = task.await;
                let _ = this.update(cx, |this, cx| {
                    let Some(u) = this.upload_by_key(&key) else {
                        if let Some(d) = out {
                            cx.drop_image(d.image, None);
                        }
                        return;
                    };
                    u.decode.set(PreviewState::Done);
                    if let Some(d) = out {
                        if u.spoiler && d.blurred.is_none() {
                            u.blurred = upload_preview::blur_render(&d.image);
                        } else {
                            u.blurred = d.blurred;
                        }
                        u.thumb = Some(d.image);
                        u.source = Some(d.source);
                        u.under = d.under;
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn drop_thread_panel(&mut self) {
        if let Some(t) = self.chat_mut().thread.take() {
            for f in t.uploads {
                self.chat_mut().stale_previews.get_mut().extend([f.thumb.clone(), f.blurred.clone()].into_iter().flatten());
                if let Some(k) = f.pre {
                    self.backend().drop_preupload(k);
                }
            }
        }
    }

    fn upload_progress(&mut self, key: u64, cx: &mut Context<Self>) -> Option<UploadProgress> {
        let s = self.chat().sending.iter().find(|s| s.key == key)?;
        let (sent, cancel) = (s.sent.clone(), s.cancel.clone());
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            let alive = this
                .update(cx, |this, cx| {
                    let alive = this.chat().sending.iter().any(|s| s.key == key);
                    if alive {
                        cx.notify();
                    }
                    alive
                })
                .unwrap_or(false);
            if !alive {
                break;
            }
        })
        .detach();
        Some(Arc::new(move |n: u64, _total: u64| {
            sent.store(n, std::sync::atomic::Ordering::Relaxed);
            !cancel.load(std::sync::atomic::Ordering::Relaxed)
        }))
    }

    fn cancel_upload(&mut self, key: u64, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(ix) = self.chat().sending.iter().position(|s| s.key == key) else { return };
        let s = self.chat_mut().sending.remove(ix);
        s.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(n) = s.nonce {
            let content = self.messages().get(&s.channel).and_then(|e| e.index_of(Id(n)).map(|i| e.msgs[i].content.clone()));
            self.cs_discard_local(s.channel, Id(n), cx);
            if let Some(text) = content.filter(|t| !t.is_empty())
                && self.selected_channel() == Some(s.channel)
                && self.composer().read(cx).value().is_empty()
            {
                let composer = self.composer().clone();
                composer.update(cx, |c, cx| crate::rich_input::set_value_at_end(c, text.to_string(), window, cx));
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_images_keep_their_extension() {
        assert_eq!(clipboard_image_ext(ImageFormat::Jpeg), "jpg");
        assert_eq!(clipboard_image_ext(ImageFormat::Png), "png");
        assert_eq!(clipboard_image_ext(ImageFormat::Tiff), "png");
    }

    #[test]
    fn a_screenshot_saved_to_disk_is_pasted_once() {
        let img = gpui::Image::from_bytes(ImageFormat::Png, vec![1, 2, 3]);
        let item = ClipboardItem { entries: vec![ClipboardEntry::Image(img), ClipboardEntry::String(gpui::ClipboardString::new("file:///tmp/shot.png".into()))] };
        let (images, paths) = clipboard_files(&item);
        assert_eq!(images.len(), 1);
        assert_eq!(paths, vec![PathBuf::from("/tmp/shot.png")]);
    }
}
