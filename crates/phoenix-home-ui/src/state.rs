use std::collections::{HashMap, HashSet};

use gpui::SharedString;
use phoenix_backend::types::home::{ChannelExtra, GuildFolder, InvitePreview, InviteSettings, NavEvent, Relationship, RelationshipKind};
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
    pub sending: HashSet<Id>,
    pub sent: HashSet<Id>,
    pub send_error: Option<SharedString>,
    pub settings: InviteSettings,
    pub draft: Option<InviteSettings>,
    pub open_field: Option<InviteField>,
    pub generating: bool,
    pub manual_approval: bool,
    pub guest_toggle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InviteField {
    MaxAge,
    MaxUses,
    Roles,
}

impl InviteDialog {
    pub fn new(guild: Id, channel: Option<Id>, request: u64, error: Option<SharedString>) -> Self {
        Self {
            guild,
            channel,
            request,
            link: error.map(Err),
            copied: false,
            sending: Default::default(),
            sent: Default::default(),
            send_error: None,
            settings: Default::default(),
            draft: None,
            open_field: None,
            generating: channel.is_some(),
            manual_approval: false,
            guest_toggle: false,
        }
    }

    pub fn ready_link(&self) -> Option<&SharedString> {
        match &self.link {
            Some(Ok(link)) if !self.generating => Some(link),
            _ => None,
        }
    }

    pub fn edit_settings(&mut self) {
        if self.ready_link().is_some() {
            self.draft = Some(self.settings.clone());
            self.open_field = None;
            self.send_error = None;
        }
    }

    pub fn cancel_settings(&mut self) {
        self.draft = None;
        self.open_field = None;
    }

    pub fn toggle_field(&mut self, field: InviteField) {
        self.open_field = (self.open_field != Some(field)).then_some(field);
    }

    pub fn choose(&mut self, value: u32) {
        let Some(draft) = &mut self.draft else { return };
        match self.open_field.take() {
            Some(InviteField::MaxAge) => draft.max_age = value,
            Some(InviteField::MaxUses) => draft.max_uses = value,
            Some(InviteField::Roles) | None => {}
        }
    }

    pub fn toggle_temporary(&mut self) {
        if let Some(draft) = &mut self.draft
            && draft.role_ids.is_empty()
        {
            draft.temporary = !draft.temporary;
        }
    }

    pub fn hides_temporary(&self) -> bool {
        self.manual_approval || self.guest_toggle
    }

    pub fn toggle_role(&mut self, role: Id) {
        let hidden = self.hides_temporary();
        if let Some(draft) = &mut self.draft
            && (hidden || !draft.temporary)
        {
            match draft.role_ids.iter().position(|r| *r == role) {
                Some(i) => {
                    draft.role_ids.remove(i);
                }
                None => draft.role_ids.push(role),
            }
        }
    }

    pub fn toggle_guest(&mut self) {
        if self.guest_toggle
            && let Some(draft) = &mut self.draft
        {
            draft.flags ^= InviteSettings::GUEST_FLAG;
        }
    }

    pub fn retain_roles(&mut self, assignable: &[Id]) {
        if let Some(draft) = &mut self.draft {
            draft.role_ids.retain(|r| assignable.contains(r));
        }
    }

    pub fn begin_generate(&mut self, assignable: &[Id]) -> Option<(Id, InviteSettings)> {
        let channel = self.channel?;
        self.retain_roles(assignable);
        let mut settings = self.draft.take()?;
        settings.temporary &= !self.hides_temporary();
        self.open_field = None;
        self.generating = true;
        Some((channel, settings))
    }

    pub fn finish_generate(&mut self, settings: InviteSettings, result: Result<(SharedString, bool), SharedString>) {
        self.generating = false;
        match result {
            Ok((link, manual_approval)) => {
                self.link = Some(Ok(link));
                self.settings = settings;
                self.manual_approval = manual_approval;
                self.copied = false;
                self.sent.clear();
                self.send_error = None;
            }
            Err(error) if matches!(self.link, Some(Ok(_))) => self.send_error = Some(error),
            Err(error) => self.link = Some(Err(error)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    JoinServer,
    GuildTemplate,
    InviteLink(Box<InviteDialog>),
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

#[cfg(test)]
mod invite_dialog_tests {
    use super::*;

    fn ready() -> InviteDialog {
        let mut dialog = InviteDialog::new(Id(1), Some(Id(2)), 1, None);
        dialog.finish_generate(Default::default(), Ok(("https://discord.gg/first".into(), false)));
        dialog
    }

    #[test]
    fn a_double_click_creates_a_single_invite() {
        let mut dialog = ready();
        dialog.sent.insert(Id(3));
        dialog.edit_settings();
        dialog.toggle_field(InviteField::MaxAge);
        dialog.choose(3600);
        dialog.toggle_field(InviteField::MaxUses);
        dialog.choose(5);
        dialog.toggle_temporary();
        let wanted = InviteSettings { max_age: 3600, max_uses: 5, temporary: true, ..Default::default() };
        assert_eq!(dialog.begin_generate(&[]), Some((Id(2), wanted.clone())));
        assert_eq!(dialog.begin_generate(&[]), None);
        assert_eq!(dialog.ready_link(), None);
        dialog.edit_settings();
        assert_eq!(dialog.begin_generate(&[]), None);
        dialog.finish_generate(wanted.clone(), Ok(("https://discord.gg/second".into(), false)));
        assert_eq!(dialog.ready_link().map(|l| l.as_ref()), Some("https://discord.gg/second"));
        assert_eq!(dialog.settings, wanted);
        assert!(dialog.sent.is_empty());
    }

    #[test]
    fn cancel_and_failure_keep_the_current_link() {
        let mut dialog = ready();
        dialog.edit_settings();
        dialog.toggle_temporary();
        dialog.cancel_settings();
        assert_eq!(dialog.begin_generate(&[]), None);
        dialog.edit_settings();
        dialog.toggle_temporary();
        let (_, settings) = dialog.begin_generate(&[]).unwrap();
        dialog.finish_generate(settings, Err("refused".into()));
        assert_eq!(dialog.ready_link().map(|l| l.as_ref()), Some("https://discord.gg/first"));
        assert_eq!(dialog.settings, InviteSettings::default());
        assert_eq!(dialog.send_error.as_deref(), Some("refused"));
    }

    #[test]
    fn manual_approval_servers_never_ask_for_temporary_membership() {
        let mut dialog = ready();
        dialog.manual_approval = true;
        dialog.edit_settings();
        dialog.toggle_temporary();
        assert!(!dialog.begin_generate(&[]).unwrap().1.temporary);
    }

    #[test]
    fn roles_and_temporary_membership_exclude_each_other() {
        let mut dialog = ready();
        dialog.edit_settings();
        dialog.toggle_role(Id(5));
        dialog.toggle_role(Id(6));
        dialog.toggle_role(Id(5));
        dialog.toggle_temporary();
        dialog.toggle_guest();
        let settings = dialog.begin_generate(&[Id(5), Id(6)]).unwrap().1;
        assert_eq!((settings.role_ids, settings.temporary, settings.flags), (vec![Id(6)], false, 0));
        let mut dialog = ready();
        dialog.edit_settings();
        dialog.toggle_temporary();
        dialog.toggle_role(Id(5));
        assert!(dialog.begin_generate(&[Id(5), Id(6)]).unwrap().1.role_ids.is_empty());
        let mut dialog = ready();
        dialog.guest_toggle = true;
        dialog.edit_settings();
        dialog.toggle_temporary();
        dialog.toggle_guest();
        let settings = dialog.begin_generate(&[Id(5), Id(6)]).unwrap().1;
        assert_eq!((settings.temporary, settings.flags), (false, InviteSettings::GUEST_FLAG));
    }

    #[test]
    fn a_role_that_became_forbidden_is_not_sent() {
        let mut dialog = ready();
        dialog.edit_settings();
        dialog.toggle_role(Id(5));
        dialog.toggle_role(Id(6));
        assert_eq!(dialog.begin_generate(&[Id(6)]).unwrap().1.role_ids, vec![Id(6)]);
        let mut dialog = ready();
        dialog.edit_settings();
        dialog.toggle_role(Id(5));
        dialog.retain_roles(&[]);
        dialog.toggle_temporary();
        assert!(dialog.begin_generate(&[]).unwrap().1.temporary);
    }
}
