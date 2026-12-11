use std::{path::PathBuf, sync::Arc, time::Instant};

use gpui::{Entity, Pixels, Point, SharedString, Subscription};
use gpui_component::input::InputState;
use phoenix_backend::backend::Upload;
use phoenix_model::{Id, Message, Reaction, ThreadRef};
pub use phoenix_backend::file_types::{is_image_name};

pub const MAX_FILES: usize = phoenix_api::rest::uploads::MAX_ATTACHMENTS;
pub const QUICK_REACTIONS: [&str; 4] = ["👍", "❤️", "😂", "🔥"];

pub struct EditState {
    pub id: Id,
    pub channel: Id,
    pub input: Entity<gpui_component::input::TextareaState>,
    pub _sub: Subscription,
}

#[derive(Clone, Copy)]
pub struct MenuState {
    pub channel: Id,
    pub msg: Id,
    pub pos: Point<Pixels>,
}

pub struct PinsState {
    pub channel: Id,
    pub loading: bool,
    pub msgs: Vec<Message>,
}

pub struct ThreadPanel {
    pub thread: ThreadRef,
    pub input: Entity<InputState>,
    pub uploads: Vec<PendingFile>,
    pub _sub: Subscription,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tray {
    Chat,
    Thread,
}

#[derive(Clone)]
pub struct PendingFile {
    pub name: SharedString,
    pub bytes: Arc<Vec<u8>>,
    pub kind: crate::upload_preview::Kind,
    pub thumb: Option<Arc<gpui::RenderImage>>,
    pub spoiler: bool,
    pub blurred: Option<Arc<gpui::RenderImage>>,
    pub source: Option<(u32, u32)>,
    pub under: Option<[u8; 3]>,
    pub decode: std::cell::Cell<PreviewState>,
    pub description: String,
    pub pre: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PreviewState {
    Idle,
    Running,
    Done,
}

impl PendingFile {
    pub fn release(&self, cx: &mut gpui::App) {
        for i in [&self.thumb, &self.blurred].into_iter().flatten() {
            cx.drop_image(i.clone(), None);
        }
    }
}

pub struct Sending {
    pub key: u64,
    pub channel: Id,
    pub label: SharedString,
    pub icon_class: &'static str,
    pub size: u64,
    pub started: Instant,
    pub sent: Arc<std::sync::atomic::AtomicU64>,
    pub cancel: Arc<std::sync::atomic::AtomicBool>,
    pub nonce: Option<u64>,
}

impl Sending {
    pub fn fraction(&self) -> f32 {
        if self.size == 0 {
            return 1.;
        }
        (self.sent.load(std::sync::atomic::Ordering::Relaxed) as f64 / self.size as f64).clamp(0., 1.) as f32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmojiTarget {
    Reaction { channel: Id, msg: Id },
    Composer,
    Edit,
}

pub const FLASH_HOLD: std::time::Duration = std::time::Duration::from_millis(2600);
pub const JUMP_MAX_PAGES: u32 = 10;
pub const CENTER_TRIES: u8 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewMessages {
    pub count: u32,
    pub since: i64,
    pub estimated: bool,
}

pub fn unread_since(msgs: &[Message], last: Id) -> Option<NewMessages> {
    let oldest = msgs.iter().find(|m| m.id > last)?;
    let count = msgs.iter().filter(|m| m.id > last).count() as u32;
    let estimated = !msgs.iter().any(|m| m.id <= last);
    Some(NewMessages { count, since: oldest.timestamp, estimated })
}

pub struct ChatState {
    pub style_gen: u32,
    pub edit: Option<EditState>,
    pub reply_mention: bool,
    pub menu: Option<MenuState>,
    pub confirm_delete: Option<(Id, Id)>,
    pub confirm_pin: Option<(Id, Message)>,
    pub confirm_suppress: Option<(Id, Id)>,
    pub search_menu_msg: Option<Message>,
    pub pins: Option<PinsState>,
    pub thread: Option<ThreadPanel>,
    pub create_thread: Option<CreateThread>,
    pub uploads: Vec<PendingFile>,
    pub stale_previews: std::cell::RefCell<Vec<Arc<gpui::RenderImage>>>,
    pub sending: Vec<Sending>,
    pub attach_menu: bool,
    pub new_messages: Option<NewMessages>,
    pub at_bottom: bool,
    pub more_after: bool,
    pub reply_return: Option<(Id, Id)>,
    pub unread_marker: Option<(Id, Id)>,
    pub emoji_target: Option<EmojiTarget>,
    pub error: Option<SharedString>,
    pub shift_held: bool,
    pub flash: Option<Id>,
    pub pending_jump: Option<(Id, Id)>,
    pub center_jump: Option<(Id, Id, u8)>,
    pub hidden_open: std::collections::HashSet<Id>,
    pub quick_reactions: Option<Vec<QuickReaction>>,
    pub next_key: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuickReaction {
    pub emoji: SharedString,
    pub id: Option<Id>,
    pub guild: Option<Id>,
}

impl ChatState {
    pub fn quick_reactions_for(&self, guild: Option<Id>, premium: bool, n: usize) -> Vec<QuickReaction> {
        match &self.quick_reactions {
            Some(q) => q.iter().filter(|r| premium || r.guild.is_none() || r.guild == guild).take(n).cloned().collect(),
            None => QUICK_REACTIONS.iter().take(n).map(|e| QuickReaction { emoji: (*e).into(), id: None, guild: None }).collect(),
        }
    }
}

impl Default for ChatState {
    fn default() -> Self {
        Self {
            style_gen: 0,
            edit: None,
            reply_mention: true,
            menu: None,
            confirm_delete: None,
            confirm_pin: None,
            confirm_suppress: None,
            search_menu_msg: None,
            pins: None,
            thread: None,
            create_thread: None,
            uploads: Vec::new(),
            stale_previews: Default::default(),
            sending: Vec::new(),
            attach_menu: false,
            new_messages: None,
            at_bottom: true,
            more_after: false,
            reply_return: None,
            unread_marker: None,
            emoji_target: None,
            error: None,
            shift_held: false,
            flash: None,
            pending_jump: None,
            center_jump: None,
            hidden_open: Default::default(),
            quick_reactions: None,
            next_key: 0,
        }
    }
}

pub fn apply_reaction(m: &mut Message, emoji: &str, emoji_id: Option<Id>, add: bool) -> bool {
    let same = |r: &Reaction| match (r.emoji_id, emoji_id) {
        (Some(a), Some(b)) => a == b,
        _ => r.emoji.as_ref() == emoji,
    };
    match m.reactions.iter().position(same) {
        Some(ix) => {
            let r = &mut m.reactions[ix];
            if r.me == add {
                return false;
            }
            r.me = add;
            if add {
                r.count += 1;
            } else {
                r.count = r.count.saturating_sub(1);
                if r.count == 0 && r.burst_count == 0 {
                    m.reactions.remove(ix);
                }
            }
            true
        }
        None if add => {
            m.reactions.push(Reaction { emoji: emoji.to_string().into(), count: 1, me: true, emoji_id, ..Default::default() });
            true
        }
        None => false,
    }
}

pub fn read_paths(paths: Vec<PathBuf>, max: u64) -> Vec<Result<(String, Vec<u8>), String>> {
    paths
        .into_iter()
        .filter(|p| p.is_file())
        .map(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
            let len = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            if len > max {
                return Err(phoenix_i18n::t!("chat.too_large", name = name, max = max >> 20).to_string());
            }
            std::fs::read(&p).map(|b| (name.clone(), b)).map_err(|e| format!("{name}: {e}"))
        })
        .collect()
}

pub fn check_direct(files: &[(String, Vec<u8>)]) -> Result<(), SharedString> {
    if files.len() > MAX_FILES {
        return Err(phoenix_i18n::t!("chat.max_files", n = MAX_FILES));
    }
    if let Some((name, _)) = files.iter().find(|(_, b)| b.is_empty()) {
        return Err(phoenix_i18n::t!("chat.empty_file", name = name));
    }
    let total: u64 = files.iter().map(|(_, b)| b.len() as u64).sum();
    if total > phoenix_api::rest::uploads::MAX_TOTAL_SIZE {
        return Err(phoenix_i18n::t!("chat.total_too_large", max = phoenix_api::rest::uploads::MAX_TOTAL_SIZE >> 20));
    }
    Ok(())
}

pub fn to_upload(f: PendingFile) -> Upload {
    Upload {
        hero: false,
        filename: f.name.to_string(),
        bytes: Arc::unwrap_or_clone(f.bytes),
        spoiler: f.spoiler,
        description: Some(f.description).filter(|d| !d.trim().is_empty()),
        pre: f.pre,
    }
}

pub fn pending_file(name: String, bytes: Vec<u8>) -> PendingFile {
    let kind = crate::upload_preview::kind(&name);
    let decode = std::cell::Cell::new(if kind.is_media() { PreviewState::Idle } else { PreviewState::Done });
    PendingFile {
        name: name.into(),
        bytes: Arc::new(bytes),
        kind,
        thumb: None,
        spoiler: false,
        blurred: None,
        source: None,
        under: None,
        decode,
        description: String::new(),
        pre: None,
    }
}


pub fn file_uris(text: &str) -> Option<Vec<PathBuf>> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let path = line.strip_prefix("file://")?;
        let path = path.strip_prefix("localhost").unwrap_or(path);
        if !path.starts_with('/') {
            return None;
        }
        out.push(PathBuf::from(percent_decode(path)?));
    }
    (!out.is_empty()).then_some(out)
}

pub fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub fn keeps_more_after(was: bool, bottom: bool, loaded: usize) -> bool {
    !bottom && (was || loaded > STORE_LIMIT)
}

pub struct CreateThread {
    pub channel: Id,
    pub name: Entity<InputState>,
    pub starter: Entity<InputState>,
    pub private: bool,
    pub source: Option<(Id, String)>,
    pub _subs: Vec<Subscription>,
}

pub const STORE_LIMIT: usize = 120;

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::rest::messages::reaction_name;

    #[test]
    fn jump_bar_needs_the_store_to_drop_newer_messages() {
        assert!(!keeps_more_after(false, false, 120));
        assert!(keeps_more_after(false, false, 121));
        assert!(keeps_more_after(true, false, 50));
        assert!(!keeps_more_after(true, true, 500));
    }

    #[test]
    fn pasted_file_uris() {
        assert_eq!(
            file_uris("file:///home/me/a%20b.png\r\nfile:///tmp/c.txt\n"),
            Some(vec![PathBuf::from("/home/me/a b.png"), PathBuf::from("/tmp/c.txt")])
        );
        assert_eq!(file_uris("hello"), None);
        assert_eq!(file_uris("file:///a.png\nhttps://x.y/z"), None);
        assert_eq!(file_uris("  "), None);
    }

    #[test]
    fn reaction_names() {
        assert_eq!(reaction_name("👍"), "👍");
        assert_eq!(reaction_name("<:blob:123>"), "blob");
        assert_eq!(reaction_name("<a:party:42>"), "party");
        assert_eq!(reaction_name(":old:"), "old");
    }

    #[test]
    fn reaction_toggle_counts() {
        let mut m = Message::default();
        assert!(apply_reaction(&mut m, "👍", None, true));
        assert_eq!((m.reactions[0].count, m.reactions[0].me), (1, true));
        assert!(!apply_reaction(&mut m, "👍", None, true));
        m.reactions[0].count = 3;
        assert!(apply_reaction(&mut m, "👍", None, false));
        assert_eq!((m.reactions[0].count, m.reactions[0].me), (2, false));
        m.reactions[0].count = 1;
        m.reactions[0].me = true;
        assert!(apply_reaction(&mut m, "👍", None, false));
        assert!(m.reactions.is_empty());
    }

    #[test]
    fn custom_reaction_matches_by_id() {
        let mut m = Message::default();
        m.reactions.push(Reaction { emoji: "<:a:7>".into(), count: 2, me: false, emoji_id: Some(Id(7)), ..Default::default() });
        assert!(apply_reaction(&mut m, "<:renamed:7>", Some(Id(7)), true));
        assert_eq!(m.reactions.len(), 1);
        assert_eq!(m.reactions[0].count, 3);
    }
}

#[cfg(test)]
mod unread_tests {
    use super::*;

    #[test]
    fn new_messages_bar_counts_like_the_read_state() {
        let mk = |id, author, ts| Message { id: Id(id), author: Id(author), timestamp: ts, ..Default::default() };
        let msgs = [mk(10, 5, 100), mk(11, 1, 110), mk(12, 5, 120)];
        let n = unread_since(&msgs, Id(10)).unwrap();
        assert_eq!((n.count, n.since, n.estimated), (2, 110, false));
        let n = unread_since(&msgs, Id(3)).unwrap();
        assert_eq!((n.count, n.since, n.estimated), (3, 100, true));
        assert!(unread_since(&msgs, Id(12)).is_none());
    }
}

pub fn quick_reactions(customs: &[phoenix_backend::types::pickers::GuildEmoji], f: &phoenix_backend::types::pickers::Frecency, tone: u8) -> Vec<QuickReaction> {
    use phoenix_text::emoji_table as emoji;
    let mut out: Vec<QuickReaction> = Vec::new();
    for key in f.favorite_emojis.iter().chain(f.reactions.iter()) {
        let q = match key.parse::<u64>() {
            Ok(id) => match customs.iter().find(|e| e.id.0 == id && e.available) {
                Some(e) => QuickReaction { emoji: e.token().into(), id: Some(e.id), guild: Some(e.guild) },
                None => continue,
            },
            Err(_) => match emoji::by_shortcode(key).or_else(|| emoji::index_of(key)) {
                Some(ix) => QuickReaction { emoji: emoji::toned(ix, tone).into(), id: None, guild: None },
                None => continue,
            },
        };
        if !out.contains(&q) {
            out.push(q);
        }
        if out.len() >= 12 {
            break;
        }
    }
    out
}
