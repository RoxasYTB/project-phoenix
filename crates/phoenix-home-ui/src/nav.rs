use phoenix_backend::state::{selection::Selection, side::SideState};
use phoenix_model::Id;

use crate::{
    prefs::NavPrefs,
    state::{HomeView, NavState, Overlay},
};

impl NavState {
    pub fn open_overlay(&mut self, ov: Overlay) {
        self.guild_menu = false;
        self.member_page = 0;
        self.member_search = None;
        self.member_search_sub = None;
        self.invite_friend_search = None;
        self.invite_friend_search_sub = None;
        self.overlay = Some(ov);
    }

    pub fn clear_overlay(&mut self) {
        self.overlay = None;
        self.member_page = 0;
        self.member_search = None;
        self.member_search_sub = None;
        self.invite_friend_search = None;
        self.invite_friend_search_sub = None;
        self.invite_input = None;
        self.invite_preview = None;
        self.invite_code = None;
        self.subs.clear();
        self.busy = false;
    }

    pub fn toggle_folder(&mut self, folder: u64) {
        if !self.expanded_folders.remove(&folder) {
            self.expanded_folders.insert(folder);
        }
    }

    pub fn home_target(&mut self, guild: Option<Id>, has_target: bool) {
        self.guild_menu = false;
        if guild.is_none() {
            self.home = if has_target { HomeView::Dm } else { HomeView::Friends };
        }
    }

    pub fn channel_selected(&mut self, guild: Option<Id>) {
        if guild.is_none() {
            self.home = HomeView::Dm;
        }
    }
}

pub fn apply_prefs(p: NavPrefs, sel: &mut Selection, side: &mut SideState, nav: &mut NavState, history: usize) {
    for (g, c) in p.last_channel {
        sel.last_channel.insert(g.map(Id), Id(c));
    }
    nav.scroll_positions.extend(p.scroll_positions);
    side.collapsed.extend(p.collapsed.into_iter().map(Id));
    nav.expanded_folders.extend(p.folders);
    nav.hide_muted.extend(p.hide_muted.into_iter().map(Id));
    nav.switcher_history = p.history.into_iter().map(Id).take(history).collect();
}

pub fn collect_prefs(sel: &Selection, side: &SideState, nav: &NavState, guild_known: impl Fn(Id) -> bool) -> NavPrefs {
    let mut last: Vec<(Option<u64>, u64)> =
        sel.last_channel.iter().filter(|(g, _)| g.is_none_or(&guild_known)).map(|(g, c)| (g.map(|g| g.0), c.0)).collect();
    last.sort();
    let mut collapsed: Vec<u64> = side.collapsed.iter().map(|i| i.0).collect();
    collapsed.sort();
    let mut folders: Vec<u64> = nav.expanded_folders.iter().copied().collect();
    folders.sort();
    let mut hide: Vec<u64> = nav.hide_muted.iter().map(|i| i.0).collect();
    hide.sort();
    let history = nav.switcher_history.iter().map(|i| i.0).collect();
    let mut scroll_positions: Vec<_> = nav.scroll_positions.iter().map(|(channel, position)| (*channel, *position)).collect();
    scroll_positions.sort_by_key(|(channel, _)| *channel);
    NavPrefs { last_channel: last, scroll_positions, collapsed, folders, hide_muted: hide, history }
}

pub fn place_dm(dms: &mut Vec<Id>, id: Id, key: impl Fn(Id) -> u64) {
    dms.retain(|d| *d != id);
    let own = key(id);
    let at = dms.iter().position(|d| key(*d) < own).unwrap_or(dms.len());
    dms.insert(at, id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_dm_keeps_newest_first() {
        let mut dms = vec![Id(9), Id(5), Id(1)];
        place_dm(&mut dms, Id(6), |d| d.0);
        assert_eq!(dms, vec![Id(9), Id(6), Id(5), Id(1)]);
        place_dm(&mut dms, Id(1), |d| if d == Id(1) { 10 } else { d.0 });
        assert_eq!(dms, vec![Id(1), Id(9), Id(6), Id(5)]);
    }

    #[test]
    fn prefs_round_trip_through_state() {
        let mut sel = Selection::default();
        let mut side = SideState::default();
        let mut nav = NavState::default();
        let p = NavPrefs { last_channel: vec![(None, 3), (Some(2), 4)], collapsed: vec![7], folders: vec![1], hide_muted: vec![8], history: vec![5, 6], ..Default::default() };
        apply_prefs(p, &mut sel, &mut side, &mut nav, 1);
        assert_eq!(nav.switcher_history, vec![Id(5)]);
        let out = collect_prefs(&sel, &side, &nav, |g| g == Id(2));
        assert_eq!(out.last_channel, vec![(None, 3), (Some(2), 4)]);
        assert_eq!(out.collapsed, vec![7]);
        assert!(collect_prefs(&sel, &side, &nav, |_| false).last_channel == vec![(None, 3)]);
    }
}
