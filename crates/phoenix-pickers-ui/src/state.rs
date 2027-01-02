use std::collections::{HashMap, HashSet};

use gpui::{AnyWeakEntity, Entity, ListAlignment, ListState, Pixels, Point, SharedString, Subscription, px};
use gpui_component::input::InputState;
use phoenix_backend::types::pickers::{Frecency, StickerData, StickerPackData};
use phoenix_model::{Id, SoundboardSound};
use phoenix_modals_ui::host::Field;

use crate::{grid::Grid, prefs::Prefs};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmojiTarget {
    Composer,
    Edit,
    Reaction { channel: Id, message: Id },
    Status,
    Field(Field),
    PollAnswer(usize),
    GuideTask,
    GuideAnswer,
    ExprUpload,
    ProfileReact,
    RoleIcon,
    ForumPost(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Gif,
    Sticker,
    Emoji,
}

pub struct OpenPicker {
    pub tab: Tab,
    pub target: EmojiTarget,
    pub input: Entity<InputState>,
    pub grid: Grid,
    pub list: ListState,
    pub selected: usize,
    pub hovered: Option<usize>,
    pub tone_open: bool,
    pub burst: bool,
    pub anchor: Option<Point<Pixels>>,
    pub _sub: Subscription,
}

#[derive(Default)]
pub struct StickerState {
    pub packs: Option<Vec<StickerPackData>>,
    pub loading: bool,
    pub inspected: Option<(StickerData, SharedString)>,
}

pub struct Pickers {
    pub app: AnyWeakEntity,
    pub open: Option<OpenPicker>,
    pub prefs: Prefs,
    pub stickers: StickerState,
    pub soundboard: SoundboardState,
    pub frecency: Option<Frecency>,
    pub frecency_loading: bool,
    pub top_emojis: std::collections::HashMap<Id, (std::time::Instant, Vec<Id>)>,
    pub top_loading: std::collections::HashSet<Id>,
}

impl gpui::Global for Pickers {}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Top(SharedString),
    Favorites,
    Frequent,
    Guild(Id),
    Defaults,
    Search,
}

#[derive(Clone, Debug)]
pub struct Section {
    pub kind: Kind,
    pub key: String,
    pub sounds: Vec<SoundboardSound>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Header(usize),
    Sounds { section: usize, start: usize },
}

pub struct SoundboardState {
    pub open: bool,
    pub defaults: Option<Vec<SoundboardSound>>,
    pub loading: bool,
    pub guild_sounds: HashMap<Id, Vec<SoundboardSound>>,
    pub requested_guilds: bool,
    pub top: HashMap<Id, Vec<Id>>,
    pub top_requested: HashSet<Id>,
    pub collapsed: HashSet<String>,
    pub sections: Vec<Section>,
    pub rows: Vec<Row>,
    pub list: ListState,
    pub input: Option<Entity<InputState>>,
    pub query: String,
    pub sub: Option<Subscription>,
}

impl Default for SoundboardState {
    fn default() -> Self {
        Self {
            open: false,
            defaults: None,
            loading: false,
            guild_sounds: HashMap::new(),
            requested_guilds: false,
            top: HashMap::new(),
            top_requested: HashSet::new(),
            collapsed: HashSet::new(),
            sections: Vec::new(),
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(400.)),
            input: None,
            query: String::new(),
            sub: None,
        }
    }
}

pub fn placeholder(tab: Tab, reaction: bool, burst: bool) -> SharedString {
    match tab {
        Tab::Gif => phoenix_i18n::t!("picker.search_klipy"),
        Tab::Sticker => phoenix_i18n::t!("picker.search_stickers"),
        Tab::Emoji => phoenix_i18n::t(placeholder_key(reaction, burst), &[]),
    }
}

pub fn placeholder_key(reaction: bool, burst: bool) -> &'static str {
    match (reaction, burst) {
        (true, true) => "picker.search_super_reaction",
        (true, false) => "picker.search_reaction",
        _ => "picker.search_emoji",
    }
}
