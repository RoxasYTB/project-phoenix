use gpui::App;
use phoenix_backend::{state::Slices, types::synced_map::get_pick};

use phoenix_backend::types::search::SearchRequest;
use phoenix_model::Id;

use crate::results::{Search, SearchState};

pub fn cross_dm<H: Slices>(app: &H) -> bool {
    get_pick(&app.synced().proto, "dm-search") == 1
}

pub fn in_dm<H: Slices>(app: &H) -> bool {
    app.sel().guild.is_none() && app.sel().channel.is_some()
}

pub const KEPT_MAX: usize = 16;

#[derive(Default)]
pub struct Kept(pub Vec<SearchState>);

impl gpui::Global for Kept {}

pub fn matches(req: &SearchRequest, guild: Option<Id>, channel: Option<Id>) -> bool {
    if req.all_dms {
        guild.is_none() && channel.is_some()
    } else if req.guild.is_some() {
        req.guild == guild
    } else {
        guild.is_none() && req.channel == channel
    }
}

pub fn kept_state_mut(cx: &mut App, seq: u64) -> Option<&mut SearchState> {
    cx.try_global::<Kept>()?;
    cx.global_mut::<Kept>().0.iter_mut().find(|s| s.seq == seq)
}

pub fn on_context_change<H: Slices>(app: &H, cx: &mut App) {
    let (guild, channel) = (app.sel().guild, app.sel().channel);
    let current = cx.try_global::<Search>().and_then(|s| s.0.as_ref()).map(|s| s.request.as_ref().map(|r| matches(r, guild, channel)));
    if matches!(current, Some(None | Some(true))) {
        return;
    }
    let kept = cx.try_global::<Kept>().and_then(|k| k.0.iter().position(|s| s.request.as_ref().is_some_and(|r| matches(r, guild, channel))));
    if current.is_none() && kept.is_none() {
        return;
    }
    let restored = kept.map(|i| cx.default_global::<Kept>().0.remove(i));
    let old = std::mem::replace(&mut cx.default_global::<Search>().0, restored);
    if let Some(old) = old {
        let list = &mut cx.default_global::<Kept>().0;
        list.insert(0, old);
        list.truncate(KEPT_MAX);
    }
    cx.refresh_windows();
}

pub fn forget_all(cx: &mut App) {
    if cx.has_global::<Kept>() {
        cx.global_mut::<Kept>().0.clear();
    }
    if cx.has_global::<Search>() {
        cx.global_mut::<Search>().0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(guild: Option<u64>, channel: Option<u64>, all_dms: bool) -> SearchRequest {
        SearchRequest { guild: guild.map(Id), channel: channel.map(Id), all_dms, ..Default::default() }
    }

    #[test]
    fn search_scope_matches_guild_dm_and_cross_dm() {
        assert!(matches(&req(Some(1), None, false), Some(Id(1)), Some(Id(5))));
        assert!(!matches(&req(Some(1), None, false), Some(Id(2)), Some(Id(5))));
        assert!(matches(&req(None, Some(7), false), None, Some(Id(7))));
        assert!(!matches(&req(None, Some(7), false), None, Some(Id(8))));
        assert!(!matches(&req(None, Some(7), false), Some(Id(1)), Some(Id(7))));
        assert!(matches(&req(None, None, true), None, Some(Id(9))));
        assert!(!matches(&req(None, None, true), Some(Id(1)), Some(Id(9))));
    }
}
