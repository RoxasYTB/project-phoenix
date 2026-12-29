use crate::types::events::GuildEvent;
use serde_json::Value;
use crate::backend::ReadyData;
use phoenix_model::Id;
use phoenix_model::Message;

#[derive(Clone, Debug, Default)]
pub struct SlashCommand {
    pub name: String,
    pub description: String,
    pub app_name: String,
    pub app_description: String,
    pub app_icon: Option<String>,
    pub raw: Value,
    pub id: String,
    pub app_id: Option<Id>,
    pub bot_id: Option<Id>,
    pub kind: u8,
    pub path: Vec<(u64, String)>,
    pub leaf: Value,
    pub guild_scoped: bool,
    pub nsfw: bool,
}

impl SlashCommand {
    pub fn options(&self) -> &[Value] {
        self.leaf.get("options").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn builtin(&self) -> bool {
        self.id.starts_with('-')
    }
}

#[derive(Clone, Debug)]
pub struct ForumPost {
    pub thread: Id,
    pub title: String,
    pub tags: Vec<Id>,
    pub message_count: u32,
    pub first_message: Option<Message>,
    pub owner: Option<Id>,
    pub last_message: Option<Id>,
    pub member_ids_preview: Vec<Id>,
    pub member_count: u32,
    pub pinned: bool,
    pub archived: bool,
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ForumTag {
    pub id: Id,
    pub name: gpui::SharedString,
    pub emoji: Option<String>,
    pub moderated: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FolderSync {
    pub id: Option<u64>,
    pub name: Option<String>,
    pub color: Option<u32>,
    pub guilds: Vec<Id>,
}

#[derive(Clone, Debug)]
pub enum ModAction {
    Timeout(u64),
    Kick,
    Ban(u32),
    Unban,
}

pub type PollAnswerDraft = (String, Option<(Option<Id>, String)>);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ForumSettings {
    pub sort_created: bool,
    pub gallery: bool,
    pub require_tag: bool,
    pub match_all: bool,
    pub reaction: Option<(Option<Id>, String)>,
    pub guidelines: Option<String>,
}

impl ForumSettings {
    pub fn from_channel(c: &phoenix_api::models::Channel) -> Self {
        Self {
            sort_created: c.default_sort_order == Some(1),
            gallery: c.default_forum_layout == Some(2),
            require_tag: c.flags & (1 << 4) != 0,
            match_all: c.default_tag_setting.as_deref() == Some("match_all"),
            reaction: c
                .default_reaction_emoji
                .as_ref()
                .filter(|r| r.emoji_id.is_some() || r.emoji_name.is_some())
                .map(|r| (r.emoji_id.map(|e| Id(e.0)), r.emoji_name.clone().unwrap_or_default())),
            guidelines: c.topic.clone().filter(|t| !t.trim().is_empty()),
        }
    }

    pub fn can_post(&self, tags: &[Id]) -> bool {
        !self.require_tag || !tags.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PostFile {
    pub path: std::path::PathBuf,
    pub name: Option<String>,
    pub description: String,
    pub spoiler: bool,
}

impl PostFile {
    pub fn new(path: std::path::PathBuf) -> Self {
        Self { path, ..Default::default() }
    }

    pub fn filename(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into()))
    }
}

#[derive(Clone, Debug)]
pub enum ParityRequest {
    Commands { guild: Option<Id>, channel: Id },
    RunCommand { guild: Option<Id>, channel: Id, command: Value, options: Value, nonce: u64 },
    Autocomplete { guild: Option<Id>, channel: Id, command: Value, options: Value, nonce: u64 },
    ContextCommand { guild: Option<Id>, channel: Id, command: Value, target: Id, nonce: u64 },
    Component {
        guild: Option<Id>,
        channel: Id,
        message: Id,
        app: Id,
        flags: u64,
        custom_id: String,
        kind: u8,
        values: Option<Vec<String>>,
    },
    ModalSubmit { guild: Option<Id>, channel: Id, app: Id, modal: Id, custom_id: String, fields: Vec<(String, String)> },
    Mentions { before: Option<Id>, guild: Option<Id>, everyone: bool, roles: bool },
    DismissMention(Id),
    RefreshAttachmentUrl(String),
    SavedMessages,
    ScheduledMessages,
    ContentInventory,
    SetSaved { channel: Id, message: Id, saved: bool },
    VotePoll { channel: Id, message: Id, answers: Vec<u32> },
    CreatePoll { channel: Id, question: String, answers: Vec<PollAnswerDraft>, hours: u32, multi: bool },
    EndPoll { channel: Id, message: Id },
    ForumPosts { forum: Id, tags: Vec<Id>, offset: u32, by_creation: bool, archived: bool, match_all: bool },
    CreatePost { forum: Id, title: String, content: String, tags: Vec<Id>, files: Vec<PostFile> },
    Moderate { guild: Id, user: Id, action: ModAction, reason: Option<String> },
    BulkDelete { channel: Id, messages: Vec<Id> },
    CreateGroupDm(Vec<Id>),
    GuildFolders(Vec<FolderSync>),
    ArchivedThreads { channel: Id },
    ScheduledEvents { guild: Id },
    Onboarding { guild: Id },
    ServerGuide { guild: Id },
    FetchThread { id: Id },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnboardingPrompt {
    pub id: Id,
    pub title: String,
    pub single_select: bool,
    pub is_new: bool,
    pub options: Vec<OnboardingOption>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnboardingOption {
    pub id: Id,
    pub title: String,
    pub description: String,
    pub emoji_id: Option<Id>,
    pub emoji_name: Option<String>,
    pub animated: bool,
    pub unseen: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct InventoryEntry {
    pub id: Id,
    pub author: Id,
    pub app: Option<Id>,
    pub game: Option<String>,
    pub content_type: u64,
    pub first_time: bool,
    pub resurrected: bool,
    pub trending: bool,
    pub streak_days: Option<u64>,
    pub icon: Option<gpui::SharedString>,
    pub live: bool,
    pub started_ms: Option<i64>,
    pub expires_ms: Option<i64>,
    pub count: Option<u64>,
}

#[derive(Clone, Debug)]
pub enum ParityReply {
    Done,
    Commands(Vec<SlashCommand>),
    Messages(Vec<Message>),
    ForumPosts { posts: Vec<ForumPost>, has_more: bool },
    Channel(Id),
    Inventory(Vec<InventoryEntry>),
    Events(Vec<GuildEvent>),
    Onboarding(Vec<OnboardingPrompt>),
    Guide(Box<crate::types::guide::GuildGuide>),
    Thread(phoenix_model::Channel),
    Url(String),
}

pub struct Resync(pub ReadyData);

impl std::fmt::Debug for Resync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Resync")
    }
}
