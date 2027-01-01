use gpui::{AnyElement, Context, FontWeight, ImageSource, IntoElement, ParentElement, SharedString, Styled, div, img, prelude::*};
use phoenix_backend::types::account::activity_restricted;
use phoenix_backend::types::synced::SettingsPatch;
use phoenix_model::{Guild, Id, ImageRef};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::a11y::A11yExt as _;
use phoenix_ui_kit::controls;
use phoenix_ui_kit::tag::Tag as _;

use crate::blocks::{eid, save, tr};
use crate::pages::PagesHost;
use crate::sticky::Sticky;

const MENU: &str = "act-guild-sort";
const FIRST_SHOWN: usize = 10;
const SORTS: [&str; 4] = ["sp.at.guilds_sort_server", "sp.at.guilds_sort_recent", "sp.at.guilds_sort_on", "sp.at.guilds_sort_off"];

#[derive(Default)]
pub struct ActivityList {
    pub search: Option<gpui::Entity<gpui_component::input::InputState>>,
    pub sub: Option<gpui::Subscription>,
    pub sort: usize,
    pub order: Option<Vec<Id>>,
    pub expanded: bool,
    pub error: Option<SharedString>,
}

fn sorted(mut guilds: Vec<(Id, Option<i64>)>, restricted: &[u64], sort: usize) -> Vec<Id> {
    match sort {
        1 => guilds.sort_by_key(|g| (g.1.is_some(), std::cmp::Reverse(g.1))),
        2 => guilds.sort_by_key(|g| restricted.contains(&g.0.0)),
        3 => guilds.sort_by_key(|g| !restricted.contains(&g.0.0)),
        _ => {}
    }
    guilds.into_iter().map(|g| g.0).collect()
}

fn shown(total: usize, query: &str, expanded: bool) -> usize {
    if query.is_empty() && !expanded { total.min(FIRST_SHOWN) } else { total }
}

fn any_off(restricted: &[u64], guilds: &[Id]) -> bool {
    guilds.iter().any(|g| restricted.contains(&g.0))
}

fn toggle_all(restricted: &[u64], guilds: &[Id]) -> Vec<u64> {
    if any_off(restricted, guilds) { Vec::new() } else { guilds.iter().map(|g| g.0).collect() }
}

fn arranged(order: Option<&[Id]>, server: &[Id]) -> Vec<Id> {
    let Some(order) = order else { return server.to_vec() };
    let kept = order.iter().filter(|id| server.contains(id));
    let joined = server.iter().filter(|id| !order.contains(id));
    kept.chain(joined).copied().collect()
}

fn patched(mut list: Vec<u64>, patch: &SettingsPatch) -> Vec<u64> {
    match patch {
        SettingsPatch::GuildPrivacy { guild, activity: Some(allowed), .. } => {
            list.retain(|id| id != guild);
            if !allowed {
                list.push(*guild);
            }
            list
        }
        SettingsPatch::ActivityRestricted(ids) => ids.clone(),
        _ => list,
    }
}

pub(crate) struct Unsaved {
    confirmed: Vec<u64>,
    pending: Vec<(u64, SettingsPatch)>,
    next: u64,
}

impl Unsaved {
    const fn new() -> Self {
        Self { confirmed: Vec::new(), pending: Vec::new(), next: 0 }
    }

    pub(crate) fn begin(&mut self, current: Vec<u64>, patch: SettingsPatch) -> u64 {
        if self.pending.is_empty() {
            self.confirmed = current;
        }
        self.next += 1;
        self.pending.push((self.next, patch));
        self.next
    }

    pub(crate) fn settle(&mut self, seq: u64, saved: Option<Vec<u64>>) -> Option<Vec<u64>> {
        let at = self.pending.iter().position(|p| p.0 == seq)?;
        self.pending.remove(at);
        if let Some(list) = saved {
            self.confirmed = list;
        }
        Some(self.pending.iter().fold(self.confirmed.clone(), |list, p| patched(list, &p.1)))
    }

    pub(crate) fn clear(&mut self) {
        self.pending.clear();
    }
}

pub(crate) static UNSAVED: parking_lot::Mutex<Unsaved> = parking_lot::Mutex::new(Unsaved::new());

fn counted(one: &'static str, other: &'static str, n: usize) -> SharedString {
    phoenix_i18n::t(if n == 1 { one } else { other }, &[("n", &phoenix_i18n::number(n as i64))])
}

fn in_server_order<H: PagesHost>(app: &H) -> Vec<&Guild> {
    app.guild_order().iter().filter_map(|id| app.guilds().iter().find(|g| g.id == *id)).collect()
}

fn muted(t: SharedString) -> gpui::Div {
    div().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(t)
}

fn name_line(t: SharedString) -> gpui::Div {
    div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).truncate().child(t)
}

fn svg(path: &'static str, size: f32, color: usize) -> gpui::Svg {
    gpui::svg().path(phoenix_theme::icons::path(path)).size(z(size)).flex_none().text_color(c(tok(color)))
}

fn icon(g: &Guild) -> gpui::Div {
    let frame = div().flex_none().size(z(48.)).rounded(z(14.4));
    match &g.icon {
        ImageRef::Url(u) => frame.child(img(ImageSource::from(u.clone())).size(z(48.)).rounded(z(14.4))),
        ImageRef::Default(_) => frame.bg(c(tok(idx::BACKGROUND_SURFACE_HIGH))).child(
            div()
                .size_full()
                .rounded(z(14.4))
                .bg(c(tok(idx::BACKGROUND_MOD_STRONG)))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_SUBTLE)))
                .child(g.acronym.clone()),
        ),
    }
}

fn stacked_icons(hidden: &[&Guild]) -> gpui::Div {
    div()
        .relative()
        .flex_none()
        .w(z(56.))
        .h(z(48.))
        .children(hidden.get(1).map(|g| div().absolute().left_0().top(z(4.)).opacity(0.6).child(icon(g))))
        .children(hidden.first().map(|g| div().absolute().right_0().top_0().child(icon(g))))
}

fn listed(mut names: Vec<String>) -> SharedString {
    let Some(last) = names.pop() else { return SharedString::default() };
    if names.is_empty() {
        return last.into();
    }
    let key = if names.len() == 1 { "sp.at.guilds_list_two" } else { "sp.at.guilds_list_last" };
    phoenix_i18n::t(key, &[("a", &names.join(", ")), ("b", &last)])
}

pub fn blurb<H: PagesHost>(_: &H, _: &mut Context<H>) -> AnyElement {
    let strong = gpui::HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
    let (plain, hl) = crate::widgets::bracket_runs(&tr("sp.at.guilds_blurb"), strong);
    div()
        .mt(z(10.))
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_MUTED)))
        .child(gpui::StyledText::new(plain).with_highlights(hl))
        .into_any_element()
}

fn search_box(state: &ActivityList) -> gpui::Div {
    let field = match &state.search {
        Some(input) => div()
            .flex_1()
            .min_w_0()
            .child(gpui_component::input::Input::new(input).aria_label(tr("sp.at.guilds_search")).appearance(false).bordered(false).px_0().text_size(z(16.)))
            .into_any_element(),
        None => div().flex_1().text_color(c(tok(idx::INPUT_PLACEHOLDER_TEXT_DEFAULT))).child(tr("sp.at.guilds_search")).into_any_element(),
    };
    div()
        .h(z(40.))
        .px(z(12.))
        .flex()
        .items_center()
        .gap(z(10.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::INPUT_BORDER_DEFAULT)))
        .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
        .text_size(z(16.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(svg("search", 16., idx::INPUT_ICON_DEFAULT))
        .child(field)
}

fn sort_menu<H: PagesHost>(app: &H, sort: usize, cx: &mut Context<H>) -> gpui::Div {
    let open = app.settings().is_some_and(|s| s.open_select == Some(MENU));
    let current = tr(SORTS[sort]);
    let spoken = current.clone();
    let field = div()
        .id(MENU)
        .tag(|| MENU.into())
        .a11y_combo(|| tr("sp.at.guilds_sort"), move || spoken.clone())
        .flex()
        .items_center()
        .gap(z(4.))
        .cursor_pointer()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::TEXT_SUBTLE)))
        .child(current)
        .child(svg("chevron", 16., idx::TEXT_SUBTLE))
        .on_click(cx.listener(|a, _, _, cx| {
            if let Some(s) = a.settings_mut() {
                s.open_select = if s.open_select == Some(MENU) { None } else { Some(MENU) };
            }
            cx.notify();
        }));
    div().relative().child(field).when(open, |d| {
        let list = div()
            .id("act-guild-sort-list")
            .absolute()
            .top(z(26.))
            .left_0()
            .p(z(8.))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
            .shadow(phoenix_ui_kit::shadow::shadow_high())
            .occlude()
            .children(SORTS.iter().enumerate().map(|(i, key)| {
                div()
                    .id(("act-guild-sort-pick", i))
                    .tag(move || format!("act-guild-sort-pick-{i}"))
                    .a11y_selected(gpui::Role::ListBoxOption, i == sort, || tr(key))
                    .h(z(36.))
                    .px(z(8.))
                    .rounded(z(4.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(z(10.))
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                    .text_size(z(14.))
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .child(tr(key))
                    .child(controls::radio_indicator(i == sort))
                    .on_click(cx.listener(move |a, _, _, cx| {
                        let guilds = in_server_order(a).iter().map(|g| (g.id, g.joined_at)).collect();
                        let order = sorted(guilds, &activity_restricted(), i);
                        if let Some(s) = a.settings_mut() {
                            s.activity.sort = i;
                            s.activity.order = Some(order);
                            s.open_select = None;
                        }
                        cx.notify();
                    }))
            }));
        d.child(gpui::deferred(list).with_priority(2))
    })
}

fn guild_row<H: PagesHost>(g: &Guild, on: bool, cx: &mut Context<H>) -> AnyElement {
    let guild = g.id.0;
    let name: SharedString = g.name.clone();
    let spoken = name.clone();
    let members = counted("sp.at.guilds_member_one", "sp.at.guilds_member_other", g.member_count.unwrap_or(0) as usize);
    div()
        .id(eid(format!("act-guild-{guild}")))
        .a11y_toggle(gpui::Role::Switch, on, move || spoken.clone())
        .group(controls::SWITCH_ROW)
        .flex()
        .items_center()
        .gap(z(16.))
        .cursor_pointer()
        .child(icon(g))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_start()
                .gap(z(16.))
                .child(div().flex_1().min_w_0().flex().flex_col().gap(z(4.)).child(name_line(name)).child(muted(members)))
                .child(div().flex_none().child(controls::switch(eid(format!("act-guild-switch-{guild}")), on))),
        )
        .on_click(cx.listener(move |a, _, _, cx| {
            let allowed = activity_restricted().contains(&guild);
            save(a, SettingsPatch::GuildPrivacy { guild, dms: None, activity: Some(allowed) }, cx);
        }))
        .into_any_element()
}

fn overflow_row<H: PagesHost>(hidden: &[&Guild], expanded: bool, cx: &mut Context<H>) -> AnyElement {
    let n = hidden.len();
    let title = if expanded { tr("sp.at.guilds_show_less") } else { counted("sp.at.guilds_show_one", "sp.at.guilds_show_other", n) };
    let spoken = title.clone();
    let mut text = div().flex_1().min_w_0().flex().flex_col().gap(z(4.)).child(name_line(title).font_weight(FontWeight::SEMIBOLD));
    let mut row = div()
        .id("act-guild-more")
        .tag(|| "act-guild-more".into())
        .a11y_button(move || spoken.clone())
        .flex()
        .items_center()
        .gap(z(16.))
        .cursor_pointer();
    if !expanded {
        let mut names: Vec<String> = hidden.iter().take(3).map(|g| g.name.to_string()).collect();
        if n > 3 {
            names.push(counted("sp.at.guilds_more_one", "sp.at.guilds_more_other", n - 3).to_string());
        }
        text = text.child(muted(listed(names)).truncate());
        row = row.child(stacked_icons(hidden));
    }
    row.child(text)
        .child(
            div()
                .flex_none()
                .size(z(32.))
                .rounded(z(8.))
                .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
                .flex()
                .items_center()
                .justify_center()
                .child(svg(if expanded { "chevron-up" } else { "chevron" }, 16., idx::ICON_DEFAULT)),
        )
        .on_click(cx.listener(|a, _, _, cx| {
            if let Some(s) = a.settings_mut() {
                s.activity.expanded = !s.activity.expanded;
            }
            cx.notify();
        }))
        .into_any_element()
}

pub fn list<H: PagesHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let Some(state) = app.settings().map(|s| &s.activity) else { return div().into_any_element() };
    let server = in_server_order(app);
    let all: Vec<Id> = server.iter().map(|g| g.id).collect();
    let ordered: Vec<&Guild> = arranged(state.order.as_deref(), &all).iter().filter_map(|id| server.iter().find(|g| g.id == *id).copied()).collect();
    let query = state.search.as_ref().map(|i| i.read(cx).value().to_lowercase()).unwrap_or_default();
    let found: Vec<&Guild> = ordered.into_iter().filter(|g| g.name.to_lowercase().contains(&query)).collect();
    let restricted = activity_restricted();
    let sharing = phoenix_backend::types::synced_map::get_bool(&app.prefs().synced.proto, "act-share");
    let (sort, expanded, error) = (state.sort, state.expanded, state.error.clone());

    let warning = div()
        .p(z(12.))
        .flex()
        .items_center()
        .gap(z(8.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::INLINENOTICE_BORDER_WARNING)))
        .bg(c(tok(idx::BACKGROUND_FEEDBACK_MOD_WARNING)))
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(svg("warning", 16., idx::ICON_FEEDBACK_WARNING))
        .child(div().flex_1().min_w_0().child(tr("sp.at.guilds_ignored")));
    let failed = error.map(|e| {
        div()
            .id("act-guild-error")
            .tag(|| "act-guild-error".into())
            .p(z(12.))
            .rounded(z(8.))
            .border_1()
            .border_color(c(tok(idx::INLINENOTICE_BORDER_CRITICAL)))
            .bg(c(tok(idx::BACKGROUND_FEEDBACK_MOD_CRITICAL)))
            .text_size(z(14.))
            .line_height(z(18.))
            .text_color(c(tok(idx::TEXT_DEFAULT)))
            .child(e)
    });
    let all_label = tr(if any_off(&restricted, &all) { "sp.at.guilds_all_on" } else { "sp.at.guilds_all_off" });
    let spoken = all_label.clone();
    let controls_row = div()
        .min_h(z(32.))
        .flex()
        .items_center()
        .justify_between()
        .child(sort_menu(app, sort, cx))
        .child(
            div()
                .id("act-guild-all")
                .tag(|| "act-guild-all".into())
                .a11y_button(move || spoken.clone())
                .cursor_pointer()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_BRAND)))
                .hover(|s| s.underline())
                .child(all_label)
                .on_click(cx.listener(move |a, _, _, cx| {
                    let ids = toggle_all(&activity_restricted(), &all);
                    save(a, SettingsPatch::ActivityRestricted(ids), cx);
                })),
        );

    let count = shown(found.len(), &query, expanded);
    let mut rows = div().mt(z(16.)).pb(z(24.)).flex().flex_col().gap(z(24.));
    if found.is_empty() {
        rows = rows.child(div().h(z(200.)).flex().items_center().justify_center().child(muted(tr("sp.at.guilds_none"))));
    }
    for g in &found[..count] {
        rows = rows.child(guild_row(g, !restricted.contains(&g.id.0), cx));
    }
    if query.is_empty() && found.len() > FIRST_SHOWN {
        rows = rows.child(overflow_row(&found[FIRST_SHOWN..], expanded, cx));
    }
    let head = div()
        .pt(z(16.))
        .flex()
        .flex_col()
        .gap(z(16.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .block_mouse_except_scroll()
        .child(search_box(state))
        .child(controls_row)
        .children(failed);
    div()
        .mt(z(-12.))
        .mb(z(7.))
        .flex()
        .flex_col()
        .when(!sharing, |d| d.child(warning))
        .child(Sticky::new(head, rows))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guilds() -> Vec<(Id, Option<i64>)> {
        vec![(Id(1), Some(10)), (Id(2), Some(30)), (Id(3), None), (Id(4), Some(20))]
    }

    fn ids(v: &[u64]) -> Vec<Id> {
        v.iter().copied().map(Id).collect()
    }

    #[test]
    fn sorts_like_the_client() {
        assert_eq!(sorted(guilds(), &[1, 4], 0), ids(&[1, 2, 3, 4]));
        assert_eq!(sorted(guilds(), &[1, 4], 1), ids(&[3, 2, 4, 1]));
        assert_eq!(sorted(guilds(), &[1, 4], 2), ids(&[2, 3, 1, 4]));
        assert_eq!(sorted(guilds(), &[1, 4], 3), ids(&[1, 4, 2, 3]));
    }

    #[test]
    fn the_switch_for_all_turns_everything_off_then_back_on() {
        assert_eq!(toggle_all(&[], &ids(&[1, 2])), vec![1, 2]);
        assert_eq!(toggle_all(&[2], &ids(&[1, 2])), Vec::<u64>::new());
    }

    fn off(guild: u64) -> SettingsPatch {
        SettingsPatch::GuildPrivacy { guild, dms: None, activity: Some(false) }
    }

    #[test]
    fn two_failed_saves_go_back_to_what_was_saved() {
        let mut unsaved = Unsaved::new();
        let first = unsaved.begin(vec![], off(1));
        let second = unsaved.begin(vec![1], off(2));
        assert_eq!(unsaved.settle(first, None), Some(vec![2]));
        assert_eq!(unsaved.settle(second, None), Some(vec![]));
    }

    #[test]
    fn a_saved_change_stays_when_a_later_or_earlier_one_fails() {
        let mut unsaved = Unsaved::new();
        let first = unsaved.begin(vec![], off(1));
        let second = unsaved.begin(vec![1], off(2));
        let third = unsaved.begin(vec![1, 2], off(3));
        assert_eq!(unsaved.settle(second, Some(vec![2])), Some(vec![2, 1, 3]));
        assert_eq!(unsaved.settle(first, None), Some(vec![2, 3]));
        assert_eq!(unsaved.settle(third, None), Some(vec![2]));
        assert_eq!(unsaved.settle(third, None), None);
    }

    #[test]
    fn a_saved_change_takes_the_list_of_the_server() {
        let mut unsaved = Unsaved::new();
        let first = unsaved.begin(vec![], off(1));
        assert_eq!(unsaved.settle(first, Some(vec![9, 1])), Some(vec![9, 1]));
    }

    #[test]
    fn a_server_joined_after_sorting_is_still_listed() {
        assert_eq!(arranged(Some(&ids(&[2, 9, 1])), &ids(&[3, 1, 2])), ids(&[2, 1, 3]));
        assert_eq!(arranged(None, &ids(&[3, 1])), ids(&[3, 1]));
    }

    #[test]
    fn a_left_server_does_not_count_for_the_switch_for_all() {
        assert!(!any_off(&[9], &ids(&[1, 2])));
        assert!(any_off(&[9, 2], &ids(&[1, 2])));
        assert_eq!(toggle_all(&[9], &ids(&[1, 2])), vec![1, 2]);
    }

    #[test]
    fn only_an_unfiltered_long_list_is_folded() {
        assert_eq!(shown(14, "", false), 10);
        assert_eq!(shown(14, "", true), 14);
        assert_eq!(shown(14, "a", false), 14);
        assert_eq!(shown(3, "", false), 3);
    }

    #[test]
    fn the_header_stays_at_the_top_until_the_list_ends() {
        use crate::sticky::pinned;
        assert_eq!(pinned(200., 104., 900., 90.), 0.);
        assert_eq!(pinned(-10., 104., 700., 90.), 100.);
        assert_eq!(pinned(-500., 104., 150., 90.), 546.);
    }
}
