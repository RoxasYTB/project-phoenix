use std::{cell::Cell, collections::HashMap, sync::Arc};

use gpui::{Entity, Pixels, Point, SharedString};
use gpui_component::input::InputState;

use crate::model::{Id, Presence};
pub use phoenix_backend::types::presence::{Activity, ActivityKind, Badge, BadgeCatalog, Connection, ListEntry, Profile};

pub use phoenix_backend::types::presence::{EMBEDDED_FLAG, XBOX_APPLICATION_ID};

pub use phoenix_profile_ui::status_picker::status_label;

pub use phoenix_backend::snowflake_time;
pub use crate::discord_backend::presence_parse::{s, asset_url, parse_activity, parse_activities, summary, status_str, list_rows, catalog_badge_id, apply_badge_catalog, connection_url, parse_connections, profile_from_api, sku_of, look_skus};
pub use crate::discord_backend::presence_parse::{iso_to_unix, ranges_for};

pub fn format_date(ts: i64) -> SharedString {
    chrono::DateTime::from_timestamp(ts, 0).map(|d| crate::i18n::medium_date(d.with_timezone(&chrono::Local).date_naive())).unwrap_or_default().into()
}

pub struct Popout {
    pub user: Id,
    pub guild: Option<Id>,
    pub at: Point<Pixels>,
    pub anchor: Option<gpui::Bounds<Pixels>>,
    pub beside: Option<gpui::Bounds<Pixels>>,
    pub note: Entity<InputState>,
    pub _sub: gpui::Subscription,
}

pub use phoenix_server_pages_ui::tag_popout::TagPopout;

#[derive(Clone, Copy)]
pub(crate) enum ProfileRequestState {
    Loading,
    Failed(std::time::Instant),
}

#[derive(Default)]
pub struct People {
    pub lists: HashMap<Id, Vec<ListEntry>>,
    pub activities: HashMap<Id, Vec<Activity>>,
    pub profiles: HashMap<Id, Profile>,
    pub(crate) profile_requests: std::cell::RefCell<HashMap<Id, ProfileRequestState>>,
    pub popout: Option<Popout>,
    pub tag_popout: Option<TagPopout>,
    pub modal: Option<Id>,
    pub status_picker: bool,
    pub custom_input: Option<Entity<InputState>>,
    pub custom_sub: Option<gpui::Subscription>,
    pub custom_status: Option<SharedString>,
    pub requested: Cell<(Id, usize)>,
    pub thread_lists: HashMap<Id, Vec<ListEntry>>,
    pub thread_requested: std::cell::RefCell<std::collections::HashSet<Id>>,
    pub feed_requested: std::cell::RefCell<std::collections::HashSet<(Id, Id)>>,
}

impl People {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn on_presence(&mut self, user: Id, p: Presence) -> bool {
        let mut changed = false;
        for rows in self.lists.values_mut() {
            for r in rows.iter_mut() {
                if let ListEntry::Member(m, _) = r
                    && m.user == user
                    && m.presence != p
                {
                    Arc::make_mut(m).presence = p;
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn relocalize(&mut self) {
        for rows in self.lists.values_mut() {
            for r in rows.iter_mut() {
                if let ListEntry::Member(m, _) = r
                    && let Some(acts) = self.activities.get(&m.user)
                {
                    let activity = summary(acts);
                    if m.activity != activity {
                        Arc::make_mut(m).activity = activity;
                    }
                }
            }
        }
    }

    pub fn on_activities(&mut self, user: Id, acts: Vec<Activity>) -> bool {
        let sum = summary(&acts);
        let mut changed = false;
        for rows in self.lists.values_mut() {
            for r in rows.iter_mut() {
                if let ListEntry::Member(m, _) = r
                    && m.user == user
                    && m.activity != sum
                {
                    Arc::make_mut(m).activity = sum.clone();
                    changed = true;
                }
            }
        }
        if acts.is_empty() {
            changed |= self.activities.remove(&user).is_some();
        } else if self.activities.get(&user) != Some(&acts) {
            self.activities.insert(user, acts);
            changed = true;
        }
        changed
    }

    pub fn any_overlay(&self) -> bool {
        self.popout.is_some() || self.modal.is_some() || self.status_picker
    }

    pub fn close_overlays(&mut self) {
        crate::ui::profile_toolbar::reset();
        self.popout = None;
        self.tag_popout = None;
        self.modal = None;
        self.status_picker = false;
        self.custom_sub = None;
        self.custom_input = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(format_date(1_420_070_400).as_ref(), "Jan 1, 2015");
    }
}
