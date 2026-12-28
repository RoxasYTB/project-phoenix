use crate::theme::z;
use gpui::{AnyElement, Context, SharedString, Window, px};
use phoenix_api::rest::search::{FilterKey, parse_search_with};

use crate::ui::search_query as sq;

use crate::{
    app::PhoenixApp,
    model::{ChannelKind, Id},
};
pub use phoenix_backend::types::search::{SearchRequest, SortOrder, SearchPage};
pub use phoenix_backend::rest::search::{PAGE};
pub use phoenix_search_ui::parts::{INDEX_RETRIES, MIN_SEARCH_DATE, group_digits, indexing_text, pager_with, results_width, strip_in};
pub use phoenix_search_ui::popout::{append_and_submit, on_key, open, submit};
pub use phoenix_search_ui::scope::{cross_dm, forget_all, in_dm, on_context_change};
use phoenix_search_ui::popout::options_popout;
pub use phoenix_search_ui::results::{
    Search, SearchHistory, SearchState, close, close_dm_menu, close_sort_menu, grouped_results, is_focused, is_open, live_bar, rerun, results_panel, results_shown, run, set_query,
};

pub(super) fn chat_width(window: &Window) -> gpui::Pixels {
    let navigation = z(crate::theme::m::SERVER_BAR_W + crate::ui::sidebar_resize::width());
    (window.viewport_size().width - navigation).max(px(0.))
}

fn dm_peer(app: &PhoenixApp, ch: Id) -> Option<&crate::model::User> {
    let c = app.channels.get(&ch)?;
    if c.guild.is_some() || crate::ui::dm_profile_panel::is_group_dm(app, ch) {
        return None;
    }
    c.voice_users.first().and_then(|u| app.users.get(u))
}

pub fn dm_tag(app: &PhoenixApp, ch: Id) -> SharedString {
    dm_peer(app, ch).map(|u| u.name.clone()).or_else(|| app.channels.get(&ch).map(|c| c.name.clone())).unwrap_or_default()
}

pub(crate) fn dm_label(app: &PhoenixApp, ch: Id) -> SharedString {
    dm_peer(app, ch).map(|u| u.display_name.clone()).or_else(|| app.channels.get(&ch).map(|c| c.name.clone())).unwrap_or_default()
}

pub fn build_request(app: &PhoenixApp, text: &str) -> Result<SearchRequest, String> {
    let p = parse_search_with(text, &sq::keys());
    let all_dms = in_dm(app) && cross_dm(app);
    let mut req = SearchRequest {
        guild: app.sel.guild,
        channel: if app.sel.guild.is_none() && !all_dms { app.sel.channel } else { None },
        all_dms,
        content: (!p.content.trim().is_empty()).then(|| p.content.trim().to_owned()),
        has: p.has.iter().map(|h| h.as_str().to_owned()).collect(),
        pinned: p.pinned,
        author_types: p.author_types.clone(),
        attachment_extensions: p.file_types.clone(),
        attachment_filenames: p.file_names.clone(),
        link_hostnames: p.link_from.clone(),
        report_indexing: true,
        ..Default::default()
    };
    if req.guild.is_none() && req.channel.is_none() && !req.all_dms {
        return Err(crate::t!("search.need_scope").into());
    }
    let find_user = |name: &str| -> Result<Id, String> {
        let n = name.to_lowercase();
        let mut best: Option<(u8, Id)> = None;
        for u in app.users.values() {
            for cand in [u.name.to_lowercase(), u.display_name.to_lowercase()] {
                let s = if cand == n { 0 } else if cand.starts_with(&n) { 1 } else { continue };
                if best.is_none_or(|(b, _)| s < b) {
                    best = Some((s, u.id));
                }
            }
        }
        best.map(|(_, id)| id).ok_or_else(|| crate::t!("search.no_user", name = name).to_string())
    };
    for f in &p.from {
        req.authors.push(find_user(f)?);
    }
    for f in &p.mentions {
        req.mentions.push(find_user(f)?);
    }
    for name in &p.in_channels {
        let n = name.to_lowercase();
        if req.all_dms {
            let ch = app
                .dms
                .iter()
                .copied()
                .find(|d| dm_tag(app, *d).to_lowercase() == n || dm_label(app, *d).to_lowercase() == n)
                .ok_or_else(|| crate::t!("search.no_channel", name = name).to_string())?;
            req.channels.push(ch);
            continue;
        }
        let ch = app
            .guild_channels
            .get(&req.guild.unwrap_or_default())
            .into_iter()
            .flatten()
            .filter_map(|id| app.channels.get(id))
            .find(|c| c.kind != ChannelKind::Category && c.name.to_lowercase() == n)
            .ok_or_else(|| crate::t!("search.no_channel", name = name).to_string())?;
        req.channels.push(ch.id);
    }
    let words = sq::DateWords::current();
    let today = chrono::Local::now().date_naive();
    let range = |d: &str| sq::date_range(d, today, &words).ok_or_else(|| crate::t!("search.bad_date", d = d).to_string());
    if let Some(d) = &p.before {
        req.max_id = Some(Id(sq::local_snowflake(range(d)?.0)));
    }
    if let Some(d) = &p.after {
        req.min_id = Some(Id(sq::local_snowflake(range(d)?.1)));
    }
    if let Some(d) = &p.during {
        let (a, b) = range(d)?;
        req.min_id = Some(Id(sq::local_snowflake(a)));
        req.max_id = Some(Id(sq::local_snowflake(b)));
    }
    let empty = req.content.is_none()
        && req.authors.is_empty()
        && req.mentions.is_empty()
        && req.channels.is_empty()
        && req.has.is_empty()
        && req.min_id.is_none()
        && req.max_id.is_none()
        && req.pinned.is_none()
        && req.author_types.is_empty()
        && req.attachment_extensions.is_empty()
        && req.attachment_filenames.is_empty()
        && req.link_hostnames.is_empty();
    if empty {
        return Err(String::new());
    }
    Ok(req)
}

pub fn render(app: &PhoenixApp, window: &mut Window, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    let s = cx.try_global::<Search>()?.0.as_ref()?;
    let input = s.input.clone();
    let loading = s.loading;
    let error = s.error.clone();
    let page = s.page.clone();
    let req = s.request.clone();
    let sort_menu = s.sort_menu;
    if s.idle && (page.is_none() || req.is_none()) && !gpui::Focusable::focus_handle(input.read(cx), cx).is_focused(window) {
        return None;
    }
    if (page.is_none() || req.is_none())
        && let Some(modal) = crate::ui::search_filters::render(app, window, cx)
    {
        return Some(modal);
    }
    let (Some(page), Some(req)) = (page, req) else {
        return Some(options_popout(app, input, error, loading, cx));
    };
    Some(results_panel(app, input, page, req, error, loading, sort_menu, std::rc::Rc::new(set_cross_dm), window, cx))
}

pub(crate) fn adopt_threads(app: &mut PhoenixApp, page: &SearchPage, cx: &mut Context<PhoenixApp>) {
    for t in &page.threads {
        app.channels.entry(t.id).or_insert_with(|| t.clone());
    }
    let mut missing: Vec<Id> = page.messages.iter().map(|m| m.channel).filter(|c| !app.channels.contains_key(c) && app.nav.find_thread(*c).is_none()).collect();
    missing.sort_unstable();
    missing.dedup();
    missing.truncate(5);
    for id in missing {
        app.parity_request(crate::commands::ParityRequest::FetchThread { id }, cx, move |a, r, cx| {
            if let Ok(crate::commands::ParityReply::Thread(ch)) = r {
                a.channels.entry(id).or_insert(ch);
                cx.notify();
            }
        });
    }
}

pub fn set_cross_dm(app: &mut PhoenixApp, on: bool, window: &mut Window, cx: &mut Context<PhoenixApp>) {
    close_dm_menu(cx);
    if cross_dm(app) == on {
        return;
    }
    crate::ui::settings::save(app, crate::ui::settings::SettingsPatch::Proto("dm-search", u64::from(on)), cx);
    let Some(input) = cx.global::<Search>().0.as_ref().map(|s| s.input.clone()) else { return };
    if !on {
        input.update(cx, |s, cx| {
            let v = strip_in(&s.value());
            s.set_value(v, window, cx);
        });
    }
    submit(app, cx);
}

impl phoenix_search_ui::host::SearchHost for PhoenixApp {
    fn build_search_request(&self, text: &str) -> Result<SearchRequest, String> {
        build_request(self, text)
    }

    fn dm_peer(&self, channel: Id) -> Option<&crate::model::User> {
        dm_peer(self, channel)
    }

    fn dm_tag(&self, channel: Id) -> SharedString {
        dm_tag(self, channel)
    }

    fn search_user_named(&self, lowercase: &str) -> Option<&crate::model::User> {
        self.users.values().find(|u| u.name.to_lowercase() == lowercase || u.display_name.to_lowercase() == lowercase)
    }

    fn search_answers(&self, key: FilterKey, partial: &str) -> Vec<sq::Answer> {
        sq::answers(self, key, partial)
    }

    fn search_cross_answers(&self, word: &str, skip_in: bool) -> Vec<(FilterKey, Vec<sq::Answer>)> {
        sq::cross_answers(self, word, skip_in)
    }
}
