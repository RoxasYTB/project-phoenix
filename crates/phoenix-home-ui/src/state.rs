use std::collections::{HashMap, HashSet};

use gpui::SharedString;
use phoenix_backend::types::home::{ChannelExtra, GuildFolder, InvitePreview, NavEvent, Relationship, RelationshipKind};
use phoenix_model::{Channel, Id};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FriendsTab {
    #[default]
    Online,
    All,
    Pending,
    Blocked,
    AddFriend,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HomeView {
    #[default]
    Friends,
    MessageRequests,
    Dm,
    Shop,
    Nitro,
    Quests,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InviteDialog {
    pub guild: Id,
    pub channel: Option<Id>,
    pub request: u64,
    pub link: Option<Result<SharedString, SharedString>>,
    pub copied: bool,
    pub generating: bool,
    pub options: (u32, u32, bool),
    pub editing: Option<(u32, u32, bool)>,
    pub sending: HashSet<Id>,
    pub sent: HashSet<Id>,
    pub send_error: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    JoinServer,
    GuildTemplate,
    InviteLink(InviteDialog),
    Members(Id),
    LeaveGuild(Id),
    Stub(SharedString),
    Topic(Id),
}

#[derive(Default)]
pub struct NavState {
    pub scroll_positions: HashMap<Id, ScrollPosition>,
    pub relationships: Vec<Relationship>,
    pub relationship_revision: u64,
    pub pending_friend_actions: HashSet<Id>,
    pub waves_pending: HashSet<Id>,
    pub game_requests: Vec<(Id, Id)>,
    pub folders: Vec<GuildFolder>,
    pub sounds_seen: HashMap<Id, u64>,
    pub quest_onboarding_dismissed: bool,
    pub expanded_folders: HashSet<u64>,
    pub threads: HashMap<Id, Vec<Channel>>,
    pub other_threads: HashMap<Id, Vec<Channel>>,
    pub extras: HashMap<Id, ChannelExtra>,
    pub activities: HashMap<Id, SharedString>,
    pub message_requests: Vec<Id>,
    pub spam_requests: Vec<Id>,
    pub requests_spam_tab: bool,
    pub request_previews: HashMap<Id, Option<phoenix_model::Message>>,
    pub request_previews_loading: HashSet<Id>,
    pub request_previews_failed: HashSet<Id>,
    pub request_panel: Option<Id>,
    pub home: HomeView,
    pub friends_tab: FriendsTab,
    pub guild_menu: bool,
    pub invite_request: u64,
    pub member_page: usize,
    pub member_search: Option<gpui::Entity<gpui_component::input::InputState>>,
    pub member_search_sub: Option<gpui::Subscription>,
    pub invite_friend_search: Option<gpui::Entity<gpui_component::input::InputState>>,
    pub invite_friend_search_sub: Option<gpui::Subscription>,
    pub hide_muted: HashSet<Id>,
    pub switcher_history: Vec<Id>,
    pub overlay: Option<Overlay>,
    pub invite_input: Option<gpui::Entity<gpui_component::input::InputState>>,
    pub add_friend_input: Option<gpui::Entity<gpui_component::input::InputState>>,
    pub friends_search: Option<gpui::Entity<gpui_component::input::InputState>>,
    pub invite_preview: Option<Result<InvitePreview, SharedString>>,
    pub invite_code: Option<String>,
    pub add_friend: crate::add_friend::FormState,
    pub add_friend_note: Option<gpui::Entity<gpui_component::input::TextareaState>>,
    pub add_friend_reset: bool,
    pub revealed_notes: HashSet<Id>,
    pub tab_initialized: bool,
    pub add_friend_success_tag: Option<SharedString>,
    pub busy: bool,
    pub dragging: Option<Id>,
    pub prefs_loaded: bool,
    pub subs: Vec<gpui::Subscription>,
    pub banners: HashMap<Id, String>,
}

impl NavState {
    pub fn relationship(&self, user: Id) -> Option<&Relationship> {
        self.relationships.iter().find(|r| r.user == user)
    }

    pub fn is_blocked(&self, user: Id) -> bool {
        self.relationship(user).is_some_and(|r| r.kind == RelationshipKind::Blocked)
    }

    pub fn is_ignored(&self, user: Id) -> bool {
        self.relationship(user).is_some_and(|r| r.ignored && r.kind != RelationshipKind::Blocked)
    }

    pub fn pending_requests(&self) -> u32 {
        let skipped = |u: Id| self.relationships.iter().any(|r| r.user == u && (r.spam || r.ignored));
        let games = self.game_requests.iter().filter(|(u, _)| !skipped(*u)).count();
        (pending_badge(&self.relationships) + games) as u32
    }

    pub fn count(&self, kind: RelationshipKind) -> usize {
        self.relationships.iter().filter(|r| r.kind == kind).count()
    }

    pub fn thread_parent(&self, id: Id) -> Option<Id> {
        self.threads.iter().chain(self.other_threads.iter()).find(|(_, v)| v.iter().any(|t| t.id == id)).map(|(p, _)| *p)
    }

    pub fn find_thread(&self, id: Id) -> Option<&Channel> {
        self.threads.values().chain(self.other_threads.values()).flatten().find(|t| t.id == id)
    }

    pub fn replace_relationships(&mut self, relationships: Vec<Relationship>) {
        self.relationships = relationships;
        self.relationship_revision = self.relationship_revision.wrapping_add(1);
    }

    pub fn apply(&mut self, ev: NavEvent) {
        match ev {
            NavEvent::Snapshot { relationships, folders, threads, extras, message_requests, spam_requests } => {
                self.spam_requests = spam_requests;
                self.replace_relationships(relationships);
                self.folders = folders;
                self.threads.clear();
                self.other_threads.clear();
                for t in threads {
                    self.upsert_thread(t);
                }
                self.extras = extras.into_iter().collect();
                self.message_requests = message_requests;
                if !self.tab_initialized {
                    self.tab_initialized = true;
                    self.friends_tab = initial_tab(&self.relationships);
                }
            }
            NavEvent::RelationshipUpsert(r) => {
                self.relationships.retain(|x| x.user != r.user);
                self.relationships.push(r);
                self.relationship_revision = self.relationship_revision.wrapping_add(1);
            }
            NavEvent::RelationshipRemove(u) => {
                self.relationships.retain(|x| x.user != u);
                self.relationship_revision = self.relationship_revision.wrapping_add(1);
            }
            NavEvent::GameRequests(g) => self.game_requests = g,
            NavEvent::GameRequest { user, app, incoming } => {
                self.game_requests.retain(|k| *k != (user, app));
                if incoming {
                    self.game_requests.push((user, app));
                }
            }
            NavEvent::Activity { user, activity } => match activity {
                Some(a) => {
                    self.activities.insert(user, a);
                }
                None => {
                    self.activities.remove(&user);
                }
            },
            NavEvent::ThreadUpsert(t) => self.upsert_thread(t),
            NavEvent::ThreadActive(t) => self.add_other_thread(t),
            NavEvent::Folders(f) => self.folders = f,
            NavEvent::SoundsSeen(s) => self.sounds_seen.extend(s),
            NavEvent::QuestOnboardingDismissed(d) => self.quest_onboarding_dismissed = d,
            NavEvent::ThreadDelete(id) => {
                for v in self.threads.values_mut().chain(self.other_threads.values_mut()) {
                    v.retain(|t| t.id != id);
                }
            }
            NavEvent::Extras(e) => self.extras.extend(e),
            NavEvent::Banners(b) => {
                for (g, h) in b {
                    match h {
                        Some(h) => {
                            self.banners.insert(g, h);
                        }
                        None => {
                            self.banners.remove(&g);
                        }
                    }
                }
            }
        }
    }

    fn add_other_thread(&mut self, t: Channel) {
        if self.threads.values().flatten().any(|x| x.id == t.id) {
            return;
        }
        for v in self.other_threads.values_mut() {
            v.retain(|x| x.id != t.id);
        }
        if let Some(p) = t.parent {
            self.other_threads.entry(p).or_default().push(t);
        }
    }

    fn upsert_thread(&mut self, t: Channel) {
        for v in self.threads.values_mut().chain(self.other_threads.values_mut()) {
            v.retain(|x| x.id != t.id);
        }
        if let Some(p) = t.parent {
            let v = self.threads.entry(p).or_default();
            v.push(t);
            v.sort_by_key(|x| std::cmp::Reverse(x.id));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollPosition {
    pub message: Id,
    pub offset: u32,
}

pub fn initial_tab(rels: &[Relationship]) -> FriendsTab {
    let n = |k| rels.iter().filter(|r| r.kind == k).count();
    if n(RelationshipKind::Friend) > 0 {
        FriendsTab::Online
    } else if n(RelationshipKind::Incoming) > 0 {
        FriendsTab::Pending
    } else {
        FriendsTab::AddFriend
    }
}

pub fn pending_badge(rels: &[Relationship]) -> usize {
    rels.iter().filter(|r| r.kind == RelationshipKind::Incoming && !r.spam && !r.ignored).count()
}
