use phoenix_ui_kit::a11y::A11yExt as _;
use std::cell::{Cell, RefCell};

use gpui::{AnyElement, Context, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*};
use serde_json::Value;

use phoenix_theme::{generated::idx, z};

use crate::discovery::*;
use crate::discovery_view::*;
use crate::host::DiscoveryHost;
use phoenix_backend::backend::Backend as _;
use phoenix_ui_kit::tag::Tag as _;
use phoenix_ui_kit::controls::{BtnKind, button};

#[derive(Default)]
struct Search {
    query: String,
    category: Option<i64>,
    results: SearchResults,
    loading: bool,
    done: bool,
    generation: u64,
}

#[derive(Default)]
struct State {
    category: Option<Category>,
    lists: std::collections::HashMap<Category, Option<Vec<DiscoverableGuild>>>,
    names: Option<std::collections::HashMap<i64, SharedString>>,
    names_requested: bool,
    search: Option<Search>,
    language: Option<&'static str>,
    language_open: bool,
}

thread_local! {
    static MAX_BOUNDS: RefCell<std::collections::HashMap<u64, gpui::Bounds<gpui::Pixels>>> = RefCell::new(Default::default());
    static OPEN: Cell<Option<Tab>> = const { Cell::new(None) };
    static CARD_MENU: Cell<Option<(u64, gpui::Point<gpui::Pixels>)>> = const { Cell::new(None) };
    static STATE: RefCell<State> = RefCell::new(State::default());
    static SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
    static INPUT: RefCell<Option<gpui::Entity<gpui_component::input::InputState>>> = const { RefCell::new(None) };
}

pub fn open(tab: Tab) {
    CARD_MENU.with(|m| m.set(None));
    SHOW_OPEN.with(|o| o.set(false));
    APP_CATS.with(|s| {
        let mut s = s.borrow_mut();
        let selected = s.selected;
        s.select(selected);
    });
    APPS.with(|a| a.borrow_mut().retry(&()));
    OPEN.with(|o| o.set(Some(tab)));
}

pub fn close() {
    CARD_MENU.with(|m| m.set(None));
    SHOW_OPEN.with(|o| o.set(false));
    OPEN.with(|o| o.set(None));
}

pub fn current() -> Option<Tab> {
    OPEN.with(|o| o.get())
}

pub fn category() -> Category {
    STATE.with(|s| s.borrow().category.unwrap_or(Category::Home))
}

#[derive(Default)]
struct AppCategories {
    list: Fetches<(), Vec<(u32, SharedString)>>,
    selected: u32,
    page: u32,
    apps: Fetches<(u32, u32), AppSearchResults>,
    known_pages: std::collections::HashMap<u32, u32>,
}

impl AppCategories {
    fn list(&self) -> Vec<(u32, SharedString)> {
        self.list.get(&()).cloned().unwrap_or_default()
    }

    fn list_loaded<E>(&mut self, reply: Result<Value, E>) {
        let list = reply.ok().map(|v| parse_app_categories(&v)).filter(|l| !l.is_empty());
        self.list.finish((), list);
    }

    fn key(&self) -> (u32, u32) {
        (self.selected, self.page.max(1))
    }

    fn apps_loaded<E>(&mut self, key: (u32, u32), reply: Result<Value, E>) {
        let res = search_reply(reply);
        if let Some(r) = &res {
            self.known_pages.insert(key.0, r.num_pages);
        }
        self.apps.finish(key, res);
    }

    fn failed(&self) -> bool {
        let key = self.key();
        !self.apps.pending(&key) && self.apps.get(&key).is_none()
    }

    fn num_pages(&self) -> u32 {
        let key = self.key();
        self.apps.get(&key).map(|r| r.num_pages).or_else(|| self.known_pages.get(&key.0).copied()).unwrap_or(0)
    }

    fn select(&mut self, id: u32) {
        self.selected = id;
        self.list.retry(&());
        self.go(1);
    }

    fn go(&mut self, page: u32) {
        self.page = page;
        let key = self.key();
        self.apps.retry(&key);
    }
}

fn search_reply<E>(reply: Result<Value, E>) -> Option<AppSearchResults> {
    reply.ok().filter(|v| v["results"].is_array()).map(|v| parse_app_search(&v))
}

thread_local! {
    static APP_CATS: RefCell<AppCategories> = RefCell::new(AppCategories::default());
}

pub fn set_category(c: Category) {
    CARD_MENU.with(|m| m.set(None));
    SHOW_OPEN.with(|o| o.set(false));
    if let Category::Apps(id) = c {
        APP_CATS.with(|s| s.borrow_mut().select(id));
        APP_SEARCH.with(|s| *s.borrow_mut() = None);
        APP_SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
        return;
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.category = Some(c);
        s.search = None;
    });
    SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
}

pub fn search_query() -> Option<String> {
    STATE.with(|s| s.borrow().search.as_ref().map(|x| x.query.clone()))
}

fn ensure_loaded<H: DiscoveryHost>(app: &H, cat: Category, cx: &mut Context<H>) {
    let go = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.lists.contains_key(&cat) {
            return false;
        }
        s.lists.insert(cat, None);
        true
    });
    if go && cat != Category::Hubs {
        let fut = app.backend().discoverable_guilds(match cat {
            Category::Id(c) => Some(c),
            _ => None,
        }, 0);
        cx.spawn(async move |this, cx| {
            let v = fut.await.unwrap_or(Value::Null);
            STATE.with(|s| s.borrow_mut().lists.insert(cat, Some(parse_guilds(&v))));
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    let names = STATE.with(|s| !std::mem::replace(&mut s.borrow_mut().names_requested, true));
    if names {
        let fut = app.backend().discovery_categories(phoenix_i18n::locale().to_string());
        cx.spawn(async move |this, cx| {
            let v = fut.await.unwrap_or(Value::Null);
            let map = parse_category_names(&v, phoenix_i18n::locale());
            STATE.with(|s| s.borrow_mut().names = Some(map));
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
}

pub fn start_search<H: DiscoveryHost>(app: &H, query: String, category: Option<i64>, with_counts: bool, cx: &mut Context<H>) {
    let query = query.trim().to_owned();
    if query.is_empty() {
        STATE.with(|s| s.borrow_mut().search = None);
        cx.notify();
        return;
    }
    let generation = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let generation = s.search.as_ref().map_or(0, |x| x.generation) + 1;
        let counts = s.search.as_ref().filter(|x| x.query == query).map(|x| x.results.counts.clone()).unwrap_or_default();
        let total = s.search.as_ref().filter(|x| x.query == query).map_or(0, |x| x.results.total);
        s.search = Some(Search { query: query.clone(), category, results: SearchResults { guilds: Vec::new(), total, counts }, loading: true, done: false, generation });
        generation
    });
    SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
    fetch_search_page(app, query, category, 0, generation, with_counts, cx);
}

fn fetch_search_page<H: DiscoveryHost>(app: &H, query: String, category: Option<i64>, offset: u32, generation: u64, with_counts: bool, cx: &mut Context<H>) {
    let language = STATE.with(|s| s.borrow().language);
    let fut = app.backend().directory_get(search_path(&query, offset, category, language, with_counts));
    cx.spawn(async move |this, cx| {
        let v = fut.await.unwrap_or(Value::Null);
        let page = parse_search(&v);
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let Some(st) = s.search.as_mut().filter(|x| x.generation == generation) else { return };
            st.loading = false;
            st.done = page.guilds.len() < SEARCH_LIMIT as usize;
            st.results.guilds.extend(page.guilds);
            if offset == 0 {
                st.results.total = page.total;
                if with_counts {
                    st.results.counts = page.counts;
                }
            }
        });
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn maybe_load_more<H: DiscoveryHost>(app: &H, cx: &mut Context<H>) {
    let near = SCROLL.with(|h| h.max_offset().y + h.offset().y < gpui::px(600.));
    if !near {
        return;
    }
    let next = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.search.as_mut()?;
        if st.loading || st.done {
            return None;
        }
        st.loading = true;
        Some((st.query.clone(), st.category, st.results.guilds.len() as u32, st.generation))
    });
    if let Some((q, c, off, g)) = next {
        fetch_search_page(app, q, c, off, g, false, cx);
    }
}

pub fn lurk<H: DiscoveryHost>(app: &mut H, id: u64, cx: &mut Context<H>) {
    let guild = phoenix_model::Id(id);
    if app.guilds().iter().any(|g| g.id == guild) {
        close();
        app.select_guild_from_discovery(Some(guild), cx);
        cx.notify();
        return;
    }
    let fut = app.backend().lurk_guild(guild);
    cx.spawn(async move |this, cx| {
        if fut.await.is_err() {
            return;
        }
        for _ in 0..40 {
            let found = this.update(cx, |a, cx| {
                if a.guilds().iter().any(|g| g.id == guild) {
                    close();
                    H::mark_lurking(guild);
                    a.select_guild_from_discovery(Some(guild), cx);
                    cx.notify();
                    true
                } else {
                    false
                }
            });
            if !matches!(found, Ok(false)) {
                break;
            }
            cx.background_executor().timer(std::time::Duration::from_millis(250)).await;
        }
    })
    .detach();
}

pub fn sidebar<H: DiscoveryHost>(cx: &mut Context<H>) -> AnyElement {
    let sel = current();
    let mut nav = div().p(z(8.)).flex_1().flex().flex_col().gap(z(2.));
    for t in TABS {
        let on = sel == Some(t);
        let col = if on { tk(idx::INTERACTIVE_TEXT_ACTIVE) } else { tk(idx::INTERACTIVE_TEXT_DEFAULT) };
        nav = nav.child(
            div()
                .id(("discovery-tab", t as usize))
                .h(z(48.))
                .px(z(10.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .gap(z(12.))
                .cursor_pointer()
                .text_color(col)
                .when(on, |d| d.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .when(!on, |d| d.hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)).text_color(tk(idx::INTERACTIVE_TEXT_HOVER))))
                .a11y_selected(gpui::Role::Tab, on, || crate::discovery_view::tab_label(t))
                .on_click(cx.listener(move |_, _, _, cx| {
                    open(t);
                    cx.notify();
                }))
                .child(gpui::svg().path(phoenix_theme::icons::path(tab_icon(t))).flex_none().size(z(24.)).text_color(col))
                .child(text(16., 20., FontWeight::MEDIUM, col, tab_label(t))),
        );
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
        .child(
            div()
                .flex_none()
                .h(z(HEADER_H))
                .p(z(16.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(tk(idx::BORDER_SUBTLE))
                .child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("discovery.title"))),
        )
        .child(nav)
        .into_any_element()
}

fn card_menu() -> Option<AnyElement> {
    use phoenix_ui_kit::context_menu::{Dismiss, MenuItem};
    let (guild, at) = CARD_MENU.with(|m| m.get())?;
    let copy = MenuItem::action(phoenix_i18n::t!("menu.copy_server_id"), Some(phoenix_theme::icons::path("id")), move |_, w, cx: &mut gpui::App| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(guild.to_string()));
        CARD_MENU.with(|m| m.set(None));
        w.refresh();
    });
    let dismiss: Dismiss = std::rc::Rc::new(|w: &mut Window, _: &mut gpui::App| {
        CARD_MENU.with(|m| m.set(None));
        w.refresh();
    });
    Some(phoenix_ui_kit::context_menu::render(at, vec![copy], dismiss))
}

fn card<H: DiscoveryHost>(g: &DiscoverableGuild, height: f32, counts: bool, cx: &mut Context<H>) -> AnyElement {
    let group: SharedString = format!("discovery-card-{}", g.id).into();
    let banner = div().absolute().top_0().left_0().w_full().h(z(BANNER_H)).overflow_hidden().bg(tk(idx::BACKGROUND_SURFACE_HIGH)).children(g.banner.clone().map(|b| img(b).size_full().object_fit(gpui::ObjectFit::Cover)));
    let maximize = div()
        .absolute()
        .top(z(8.))
        .right(z(8.))
        .size(z(32.))
        .rounded(z(4.))
        .bg(gpui::hsla(0., 0., 0., 0.72))
        .flex()
        .items_center()
        .justify_center()
        .opacity(0.)
        .group_hover(group.clone(), |s| s.opacity(1.))
        .id(("discovery-card-max", g.id))
        .cursor_pointer()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .a11y_button(|| phoenix_i18n::t!("a11y.expand"))
        .on_click({
            let gid = phoenix_model::Id(g.id);
            cx.listener(move |a, ev: &gpui::ClickEvent, w, cx| {
                cx.stop_propagation();
                let at = MAX_BOUNDS.with(|m| m.borrow().get(&gid.0).map(|b| b.origin)).unwrap_or_else(|| ev.position());
                a.open_discovery_popout(gid, at, w, cx);
            })
        })
        .child({
            let id = g.id;
            gpui::canvas(move |b, _, _| MAX_BOUNDS.with(|m| m.borrow_mut().insert(id, b)), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
        })
        .child(gpui::svg().path(phoenix_theme::icons::path("maximize")).size(z(16.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT)));
    let icon = div()
        .absolute()
        .left(z(12.))
        .top(z(BANNER_H - 32.))
        .size(z(56.))
        .p(z(4.))
        .child(phoenix_ui_kit::squircle::shape().absolute().top_0().left_0().size_full().text_color(tk(idx::BACKGROUND_BASE_LOW)).group_hover(group.clone(), |s| s.text_color(tk(idx::BACKGROUND_SURFACE_HIGH))))
        .child(match g.icon.clone() {
            Some(u) => phoenix_ui_kit::squircle::image(u, 48.).size_full().into_any_element(),
            None => div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(phoenix_ui_kit::squircle::shape().absolute().top_0().left_0().size_full().text_color(tk(idx::BACKGROUND_SURFACE_HIGH)))
                .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_DEFAULT), phoenix_model::acronym(&g.name)))
                .into_any_element(),
        });
    let dot = |col: Hsla| div().size(z(8.)).rounded_full().flex_none().bg(col);
    let count = |col: Hsla, label: SharedString| div().min_w_0().flex().items_center().gap(z(4.)).child(dot(col)).child(text(12., 16., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), label).overflow_hidden().text_ellipsis().whitespace_nowrap());
    let details = div()
        .flex_1()
        .min_h_0()
        .mt(z(BANNER_H))
        .pt(z(28.))
        .px(z(16.))
        .pb(z(16.))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .when(g.verified || g.partnered, |d| d.child(div().ml(z(-2.)).child(verified_badge(g.partnered && !g.verified))))
                .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), g.name.clone()).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap()),
        )
        .child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), g.description.clone()).mt(z(4.)).mb(z(16.)).overflow_hidden().text_ellipsis().line_clamp(3))
        .when(counts, |d| {
            d.child(
                div()
                    .flex_1()
                    .flex()
                    .items_end()
                    .gap(z(16.))
                    .child(count(tk(idx::GREEN_360), phoenix_i18n::t!("discovery.online", n = group_digits(g.online))))
                    .child(count(tk(idx::PRIMARY_300), phoenix_i18n::t!("discovery.members", n = group_digits(g.members)))),
            )
        });
    let id = g.id;
    div()
        .id(("discovery-card", g.id))
        .group(group)
        .relative()
        .h(z(height))
        .min_w_0()
        .flex()
        .flex_col()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .cursor_pointer()
        .hover(|s| s.bg(tk(idx::BACKGROUND_SURFACE_HIGH)).border_color(tk(idx::BORDER_STRONG)).shadow_sm())
        .a11y_button(|| g.name.clone())
        .on_click(cx.listener(move |a, _, _, cx| lurk(a, id, cx)))
        .on_mouse_down(gpui::MouseButton::Right, cx.listener(move |a, ev: &gpui::MouseDownEvent, _, cx| {
            if a.synced().developer_mode {
                CARD_MENU.with(|m| m.set(Some((id, ev.position))));
                cx.notify();
            }
        }))
        .child(banner)
        .child(maximize)
        .child(details)
        .child(icon)
        .node_opt("card", phoenix_ui_kit::tag::seq("discovery-card"))
        .into_any_element()
}

fn tab_strip<H: DiscoveryHost>(items: Vec<TabItem>, cx: &mut Context<H>) -> gpui::Div {
    let mut tabs = div().h_full().flex().items_center().gap(z(20.));
    for (n, (id, label, on, target)) in items.into_iter().enumerate() {
        let spoken = label.clone();
        let mut t = div()
            .id(id)
            .h_full()
            .relative()
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(z(16.))
            .line_height(z(20.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { tk(idx::TEXT_STRONG) } else { tk(idx::TEXT_SUBTLE) })
            .hover(|s| s.text_color(tk(idx::TEXT_STRONG)))
            .child(label)
            .when(on, |d| d.child(div().absolute().left_0().right_0().bottom_0().h(z(2.)).bg(tk(idx::TEXT_DEFAULT))))
            .node("tab", move || format!("discovery-tab-{n}"));
        t = t.a11y_selected(gpui::Role::Tab, on, || spoken.clone());
        if let Some(c) = target {
            t = t.on_click(cx.listener(move |_, _, _, cx| {
                set_category(c);
                cx.notify();
            }));
        }
        tabs = tabs.child(t);
    }
    tabs
}

fn search_field<H: DiscoveryHost>(cx: &mut Context<H>) -> gpui::Div {
    let Some(input) = INPUT.with(|i| i.borrow().clone()) else { return static_search() };
    let filled = !input.read(cx).value().is_empty();
    search_shell()
        .when(filled, |d| d.border_color(tk(idx::INPUT_BORDER_ACTIVE)))
        .child(div().flex_1().min_w_0().text_size(z(14.)).child(gpui_component::input::Input::new(&input).appearance(false).bordered(false)))
        .when(filled, |d| {
            d.child(
                div()
                    .id("discovery-search-clear")
                    .flex_none()
                    .size(z(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .a11y_button(|| phoenix_i18n::t!("settings.search_clear"))
                    .on_click(cx.listener(|_, _, w, cx| {
                        clear_search(w, cx);
                    }))
                    .child(gpui::svg().path(phoenix_theme::icons::path("settings/circle-x")).size(z(16.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))),
            )
        })
}

fn clear_search<H: DiscoveryHost>(window: &mut Window, cx: &mut Context<H>) {
    if let Some(i) = INPUT.with(|i| i.borrow().clone()) {
        i.update(cx, |s, cx| s.set_value("", window, cx));
    }
    SHOW_OPEN.with(|o| o.set(false));
    STATE.with(|s| s.borrow_mut().search = None);
    cx.notify();
}

thread_local! {
    static SEARCH_BARS: Cell<[SearchBar; 2]> = const { Cell::new([SearchBar::Default; 2]) };
    static MORE_OPEN: Cell<Option<Tab>> = const { Cell::new(None) };
    static MORE_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
}

fn bar_slot(t: Tab) -> usize {
    match t {
        Tab::Apps => 0,
        Tab::Servers => 1,
    }
}

pub fn search_bar(t: Tab) -> SearchBar {
    SEARCH_BARS.with(|b| b.get()[bar_slot(t)])
}

pub fn set_search_bar(t: Tab, s: SearchBar) {
    SEARCH_BARS.with(|b| {
        let mut v = b.get();
        v[bar_slot(t)] = s;
        b.set(v);
    });
}

fn search_empty<H: DiscoveryHost>(kind: Tab, cx: &Context<H>) -> bool {
    match kind {
        Tab::Servers => INPUT.with(|i| i.borrow().as_ref().is_none_or(|i| i.read(cx).value().trim().is_empty())),
        Tab::Apps => APP_INPUT.with(|i| i.borrow().as_ref().is_none_or(|i| i.read(cx).value().trim().is_empty())),
    }
}

type TabItem = (gpui::ElementId, SharedString, bool, Option<Category>);

fn tab_header<H: DiscoveryHost>(kind: Tab, icon: &'static str, mut items: Vec<TabItem>, vw: f32, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    let widths: Vec<f32> = items.iter().map(|i| label_w(window, &i.1, 16., FontWeight::MEDIUM)).collect();
    let more_label = phoenix_i18n::t!("discovery.more");
    let overflow_w = label_w(window, &more_label, 14., FontWeight::SEMIBOLD) + 4. + 16.;
    let live = match kind {
        Tab::Servers => INPUT.with(|i| i.borrow().is_some()),
        Tab::Apps => APP_INPUT.with(|i| i.borrow().is_some()),
    };
    let empty = !live || search_empty(kind, cx);
    let state = settle_search_bar(search_bar(kind), vw, &widths, empty);
    set_search_bar(kind, state);
    let last = last_visible(&widths, tabs_container_width(vw, state), overflow_w);
    let hidden: Vec<TabItem> = if last + 1 < items.len() { items.split_off(last + 1) } else { Vec::new() };
    let hidden_selected = hidden.iter().any(|i| i.2);
    let mut tabs = tab_strip(items, cx);
    if !hidden.is_empty() {
        let menu: Vec<(SharedString, bool, Option<Category>)> = hidden.iter().map(|i| (i.1.clone(), i.2, i.3)).collect();
        tabs = tabs.child(more_tab(kind, more_label, hidden_selected, menu, cx));
    }
    let left = div()
        .w_full()
        .min_w_0()
        .h_full()
        .flex()
        .items_center()
        .gap(z(20.))
        .child(gpui::svg().path(phoenix_theme::icons::path(icon)).flex_none().size(z(24.)).text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE)))
        .child(div().flex_1().min_w_0().h_full().overflow_hidden().child(tabs));
    let field = (state != SearchBar::Collapsed).then(|| {
        if !live {
            static_search()
        } else if kind == Tab::Servers {
            search_field(cx)
        } else {
            app_search_field(cx)
        }
    });
    let scroll = match kind {
        Tab::Servers => SCROLL.with(|h| h.offset().y),
        Tab::Apps => APP_SCROLL.with(|h| h.offset().y),
    };
    let opaque = (-scroll > z(HERO_H - HEADER_H)).then_some(idx::BACKGROUND_BASE_LOWER);
    let el = match state {
        SearchBar::Default => bar(left.into_any_element(), field, opaque),
        SearchBar::Collapsed => bar(left.into_any_element(), Some(collapsed_search(kind, cx)), opaque),
        SearchBar::Floating => {
            let floating = div().absolute().top_0().bottom_0().right(z(16.)).flex().items_center().children(field);
            div().absolute().top_0().left_0().right_0().h(z(HEADER_H)).child(bar(left.into_any_element(), None, opaque)).child(floating).into_any_element()
        }
    };
    let menu = (MORE_OPEN.with(|m| m.get()) == Some(kind)).then(more_menu);
    div().absolute().top_0().left_0().right_0().h(z(HEADER_H)).child(el).children(menu.flatten()).into_any_element()
}

fn collapsed_search<H: DiscoveryHost>(kind: Tab, cx: &mut Context<H>) -> gpui::Div {
    div().flex_none().w(z(SEARCH_ICON_W)).flex().justify_end().child(
        div()
            .id("discovery-search-collapsed")
            .size(z(24.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .a11y_button(|| phoenix_i18n::t!("search.placeholder"))
            .on_click(cx.listener(move |_, _, w, cx| {
                set_search_bar(kind, SearchBar::Floating);
                let input = match kind {
                    Tab::Servers => INPUT.with(|i| i.borrow().clone()),
                    Tab::Apps => APP_INPUT.with(|i| i.borrow().clone()),
                };
                if let Some(i) = input {
                    i.update(cx, |s, cx| s.focus(w, cx));
                }
                cx.notify();
            }))
            .child(gpui::svg().path(phoenix_theme::icons::path("search")).size(z(18.)).text_color(tk(idx::ICON_STRONG))),
    )
}

thread_local! {
    static MORE_ITEMS: RefCell<Vec<(SharedString, bool, Option<Category>)>> = const { RefCell::new(Vec::new()) };
}

fn more_tab<H: DiscoveryHost>(kind: Tab, label: SharedString, selected: bool, menu: Vec<(SharedString, bool, Option<Category>)>, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let open = MORE_OPEN.with(|m| m.get()) == Some(kind);
    MORE_ITEMS.with(|m| *m.borrow_mut() = menu);
    let color = |hover: bool, icon: bool| {
        if hover {
            tk(idx::TEXT_STRONG)
        } else if selected {
            tk(idx::TEXT_BRAND)
        } else if icon {
            tk(idx::INTERACTIVE_TEXT_DEFAULT)
        } else {
            tk(idx::TEXT_DEFAULT)
        }
    };
    let chevron = if open { "chevron-up" } else { "chevron" };
    let spoken_more = label.clone();
    div()
        .id("discovery-cat-more")
        .group("discovery-cat-more")
        .h_full()
        .relative()
        .flex()
        .items_center()
        .gap(z(4.))
        .cursor_pointer()
        .child(gpui::canvas(|b, _, _| MORE_BOUNDS.with(|m| m.set(Some(b))), |_, _, _, _| {}).absolute().size_full())
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(false, false))
                .id("discovery-cat-more-label").group_hover("discovery-cat-more", |s| s.text_color(color(true, false)))
                .child(label),
        )
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path(chevron))
                .size(z(16.))
                .text_color(color(false, true))
                .group_hover("discovery-cat-more", |s| s.text_color(color(true, true))),
        )
        .a11y_button(|| spoken_more.clone())
        .on_click(cx.listener(move |_, _, _, cx| {
            MORE_OPEN.with(|m| m.set(if m.get() == Some(kind) { None } else { Some(kind) }));
            cx.notify();
        }))
}

fn more_menu() -> Option<AnyElement> {
    use phoenix_ui_kit::context_menu::{Dismiss, Handler, MenuItem};
    let b = MORE_BOUNDS.with(|m| m.get())?;
    let items: Vec<MenuItem> = MORE_ITEMS.with(|m| m.borrow().clone())
        .into_iter()
        .map(|(label, on, target)| {
            let on_click: Handler = std::rc::Rc::new(move |_: &gpui::ClickEvent, w: &mut Window, _: &mut gpui::App| {
                if let Some(c) = target {
                    set_category(c);
                }
                MORE_OPEN.with(|m| m.set(None));
                w.refresh();
            });
            MenuItem::Action { label, icon: on.then_some(SharedString::new_static("circle-check")), subtext: None, danger: false, trailing: None, on_click }
        })
        .collect();
    let dismiss: Dismiss = std::rc::Rc::new(|w: &mut Window, _: &mut gpui::App| {
        MORE_OPEN.with(|m| m.set(None));
        w.refresh();
    });
    Some(phoenix_ui_kit::context_menu::render_anchored(gpui::point(b.left(), b.bottom() + z(8.)), gpui::Anchor::TopLeft, items, dismiss))
}

fn ensure_input<H: DiscoveryHost>(app: &H, window: &mut Window, cx: &mut Context<H>) {
    if INPUT.with(|i| i.borrow().is_some()) {
        return;
    }
    let _ = app;
    let q = search_query().unwrap_or_default();
    let input = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder(phoenix_i18n::t!("discovery.search")).default_value(q));
    cx.subscribe(&input, |a: &mut H, i, ev: &gpui_component::input::InputEvent, cx| match ev {
        gpui_component::input::InputEvent::PressEnter { .. } => {
            let q = i.read(cx).value().to_string();
            let cat = STATE.with(|s| s.borrow().search.as_ref().and_then(|x| x.category));
            start_search(a, q, cat, true, cx);
        }
        gpui_component::input::InputEvent::Change => cx.notify(),
        gpui_component::input::InputEvent::Blur if search_bar(Tab::Servers) == SearchBar::Floating && i.read(cx).value().trim().is_empty() => {
            set_search_bar(Tab::Servers, SearchBar::Collapsed);
            cx.notify();
        }
        _ => {}
    })
    .detach();
    INPUT.with(|i| *i.borrow_mut() = Some(input));
}

fn guild_grid<H: DiscoveryHost>(list: Option<&Vec<DiscoverableGuild>>, cols: usize, cx: &mut Context<H>) -> gpui::Div {
    let mut grid = div().grid().grid_cols(cols as u16).gap_x(z(GRID_GAP)).gap_y(z(GRID_GAP_Y));
    match list {
        Some(list) => {
            for g in list.iter() {
                grid = grid.child(card(g, CARD_H, true, cx));
            }
        }
        None => {
            for _ in 0..6 {
                grid = grid.child(div().h(z(CARD_H)).rounded(z(8.)).bg(tk(idx::BACKGROUND_BASE_LOW)));
            }
        }
    }
    grid
}

const HUB_CARD_H: f32 = CARD_H;

fn join_hub_card<H: DiscoveryHost>(has_hub: bool, cx: &mut Context<H>) -> AnyElement {
    let (title, desc, label, kind) = if has_hub {
        ("discovery.hub.other_title", "discovery.hub.other_desc", "discovery.hub.other", BtnKind::Secondary)
    } else {
        ("discovery.hub.join_title", "discovery.hub.join_desc", "discovery.hub.join", BtnKind::Active)
    };
    div()
        .h(z(HUB_CARD_H))
        .p(z(16.))
        .flex()
        .flex_col()
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::CARD_BACKGROUND_DEFAULT))
        .child(
            div()
                .size(z(48.))
                .mb(z(16.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(tk(idx::GREEN_360))
                .child(gpui::svg().path(phoenix_theme::icons::path("server/hub")).size(z(24.)).text_color(gpui::white())),
        )
        .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!(title)).mb(z(16.)))
        .child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!(desc)))
        .child(div().flex_1())
        .child(button("discovery-hub-join", phoenix_i18n::t!(label), kind).w_full().debug_selector(|| "discovery-hub-join".into()).on_click(cx.listener(|a, _, window, cx| a.open_hub_join(window, cx))))
        .into_any_element()
}

fn hubs<H: DiscoveryHost>(app: &H, vw: f32, cx: &mut Context<H>) -> gpui::Div {
    let mine = app.hub_guilds();
    let has_hub = !mine.is_empty();
    let mut grid = div().px(z(16.)).py(z(12.)).grid().grid_cols((((vw - 20.) / 292.).floor() as u16).max(1)).gap(z(12.));
    for g in &mine {
        grid = grid.child(card(g, HUB_CARD_H, false, cx));
    }
    grid = grid.child(join_hub_card(has_hub, cx));
    div()
        .flex()
        .flex_col()
        .when(has_hub, |d| d.child(div().pt(z(24.)).pl(z(32.)).child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("discovery.hub.yours")))))
        .child(grid)
        .child(div().h(z(1.)).bg(tk(idx::BORDER_SUBTLE)))
        .child(
            div()
                .px(z(32.))
                .py(z(24.))
                .flex()
                .flex_col()
                .gap(z(4.))
                .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!("discovery.hub.disclaimer")).max_w(z(400.)))
                .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!("discovery.hub.note")).max_w(z(400.))),
        )
}

pub fn page<H: DiscoveryHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    if current() == Some(Tab::Apps) {
        if let Some(id) = H::app_profile_current() {
            return app.app_profile_page(id, window, cx);
        }
        ensure_app_input(window, cx);
        if let Some(i) = APP_INPUT.with(|i| i.borrow().clone()) {
            H::keep_placeholder(&i, "discovery.search", window, cx);
        }
        if APP_SEARCH.with(|s| s.borrow().is_some()) {
            return app_search_page(app, window, cx);
        }
        return apps_page(app, window, cx);
    }
    ensure_input(app, window, cx);
    if let Some(i) = INPUT.with(|i| i.borrow().clone()) {
        H::keep_placeholder(&i, "discovery.search", window, cx);
    }
    let cat = category();
    ensure_loaded(app, cat, cx);
    let vw = f32::from(window.viewport_size().width) / phoenix_theme::zoom() - H::sidebar_width() - 72.;
    if STATE.with(|s| s.borrow().search.is_some()) {
        maybe_load_more(app, cx);
        return div().size_full().child(search_page(vw, cx)).children(card_menu()).into_any_element();
    }
    let guilds = STATE.with(|s| s.borrow().lists.get(&cat).cloned().flatten());
    let cols = columns(vw);
    let texts = category_text(cat);
    let mut body = div().id("discovery-scroll").size_full().overflow_y_scroll().pr(z(8.));
    body = SCROLL.with(|s| body.track_scroll(s));
    body = body.child(hero(&[phoenix_i18n::t!(texts.title)], phoenix_i18n::t!(texts.desc)));
    if let Some(sec) = texts.section {
        body = body
            .child(div().pt(z(24.)).pl(z(32.)).h(z(48.)).child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!(sec))).node("heading", || "discovery-section-title".into()))
            .child(guild_grid(guilds.as_ref(), cols, cx).px(z(GRID_PAD_X)).pt(z(16.)).pb(z(GRID_GAP_Y)));
    }
    if cat == Category::Hubs {
        body = body.child(hubs(app, vw, cx));
    }
    let items = CATEGORIES.iter().enumerate().map(|(n, c)| (gpui::ElementId::from(("discovery-cat", n)), phoenix_i18n::t!(category_text(*c).tab), *c == cat, Some(*c))).collect();
    let header = tab_header(Tab::Servers, "server/server", items, vw, window, cx);
    div().size_full().relative().bg(tk(idx::BACKGROUND_BASE_LOWER)).child(body).child(header).children(card_menu()).into_any_element()
}

fn language_select<H: DiscoveryHost>(query: String, category: Option<i64>, cx: &mut Context<H>) -> AnyElement {
    let (chosen, open) = STATE.with(|s| {
        let s = s.borrow();
        (s.language, s.language_open)
    });
    let current = chosen.unwrap_or_else(|| default_search_language(phoenix_i18n::locale()));
    let list = search_languages();
    let selected = list.iter().position(|l| l.code == current).unwrap_or(0);
    let options: Vec<SharedString> = list.iter().map(|l| language_name(l.code)).collect();
    let toggle: std::rc::Rc<dyn Fn(&mut gpui::App)> = std::rc::Rc::new(|_| STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.language_open = !s.language_open;
    }));
    let e = cx.entity();
    let pick: phoenix_modals_ui::settings_form::OnPick = std::rc::Rc::new(move |k, _, cx| {
        let Some(code) = search_languages().get(k).map(|l| l.code) else { return };
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.language = Some(code);
            s.language_open = false;
        });
        let q = query.clone();
        e.update(cx, |a, cx| start_search(a, q, category, false, cx));
    });
    phoenix_modals_ui::settings_form::dropdown("discovery-search-lang", phoenix_i18n::t!("a11y.language"), options, selected, open, toggle, pick, cx)
}
type ShowItem = (SharedString, bool, std::rc::Rc<dyn Fn(&mut gpui::App)>);

thread_local! {
    static SHOW_OPEN: Cell<bool> = const { Cell::new(false) };
    static SHOW_BOUNDS: Cell<Option<gpui::Bounds<gpui::Pixels>>> = const { Cell::new(None) };
    static SHOW_ITEMS: RefCell<Vec<ShowItem>> = const { RefCell::new(Vec::new()) };
}

fn show_select<H: DiscoveryHost>(id: &'static str, current: SharedString, items: Vec<ShowItem>, cx: &mut Context<H>) -> gpui::Div {
    SHOW_ITEMS.with(|m| *m.borrow_mut() = items);
    let spoken = current.clone();
    div()
        .flex()
        .items_center()
        .gap(z(8.))
        .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_SUBTLE), phoenix_i18n::t!("discovery.search_show")))
        .child(
            div()
                .id(id)
                .relative()
                .h(z(26.))
                .px(z(8.))
                .rounded(z(4.))
                .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
                .flex()
                .items_center()
                .gap(z(8.))
                .cursor_pointer()
                .a11y_button(move || spoken.clone())
                .on_click(cx.listener(|_, _, _, cx| {
                    SHOW_OPEN.with(|o| o.set(!o.get()));
                    cx.notify();
                }))
                .child(gpui::canvas(|b, _, _| SHOW_BOUNDS.with(|m| m.set(Some(b))), |_, _, _, _| {}).absolute().size_full())
                .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), current))
                .child(gpui::svg().path(phoenix_theme::icons::path("chevron")).flex_none().size(z(16.)).text_color(tk(idx::TEXT_DEFAULT))),
        )
}

fn show_menu() -> Option<AnyElement> {
    use phoenix_ui_kit::context_menu::{Dismiss, Handler, MenuItem};
    if !SHOW_OPEN.with(|o| o.get()) {
        return None;
    }
    let b = SHOW_BOUNDS.with(|m| m.get())?;
    let items: Vec<MenuItem> = SHOW_ITEMS
        .with(|m| m.borrow().clone())
        .into_iter()
        .map(|(label, on, pick)| {
            let on_click: Handler = std::rc::Rc::new(move |_: &gpui::ClickEvent, w: &mut Window, cx: &mut gpui::App| {
                SHOW_OPEN.with(|o| o.set(false));
                pick(cx);
                w.refresh();
            });
            MenuItem::Action { label, icon: on.then_some(SharedString::new_static("circle-check")), subtext: None, danger: false, trailing: None, on_click }
        })
        .collect();
    let dismiss: Dismiss = std::rc::Rc::new(|w: &mut Window, _: &mut gpui::App| {
        SHOW_OPEN.with(|o| o.set(false));
        w.refresh();
    });
    Some(phoenix_ui_kit::context_menu::render_anchored(gpui::point(b.left(), b.bottom() + z(8.)), gpui::Anchor::TopLeft, items, dismiss))
}

fn search_page<H: DiscoveryHost>(vw: f32, cx: &mut Context<H>) -> AnyElement {
    let (query, cat, res, loading) = STATE.with(|s| {
        let s = s.borrow();
        let st = s.search.as_ref().expect("search");
        (st.query.clone(), st.category, st.results.clone(), st.loading)
    });
    let names = STATE.with(|s| s.borrow().names.clone()).unwrap_or_default();
    let cols = search_columns(vw);
    let wide = vw > SEARCH_WIDE;
    let grid = guild_grid(if res.guilds.is_empty() && loading { None } else { Some(&res.guilds) }, cols, cx)
        .pl(z(32.))
        .pr(z(if wide { SEARCH_SIDEBAR_W + 24. } else { 32. }))
        .pb(z(30.))
        .when(wide, |d| d.pt(z(32.)));
    let label = |id: i64| -> SharedString { if id < 0 { phoenix_i18n::t!("discovery.search_all") } else { names.get(&id).cloned().unwrap_or_default() } };
    let selected = cat.unwrap_or(-1);
    let mut cats = div().flex().flex_col().gap(z(2.));
    for (n, (id, count)) in res.counts.iter().take(SEARCH_SIDEBAR_ROWS).enumerate() {
        let id = *id;
        let on = selected == id;
        let label = label(id);
        let q = query.clone();
        let spoken = label.clone();
        cats = cats.child(
            div()
                .id(("discovery-search-cat", n))
                .p(z(8.))
                .rounded(z(4.))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .when(on, |d| d.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .when(!on, |d| d.hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .a11y_button(|| spoken.clone())
                .on_click(cx.listener(move |a, _, _, cx| start_search(a, q.clone(), (id >= 0).then_some(id), false, cx)))
                .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_STRONG), label).flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap())
                .child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_MUTED), group_digits(*count)).ml(z(8.))),
        );
    }
    let narrow_bar = (!wide).then(|| {
        let e = cx.entity();
        let items: Vec<ShowItem> = res
            .counts
            .iter()
            .take(SEARCH_SIDEBAR_ROWS)
            .map(|&(id, count)| {
                let (e, q) = (e.clone(), query.clone());
                let pick: std::rc::Rc<dyn Fn(&mut gpui::App)> = std::rc::Rc::new(move |cx| e.update(cx, |a, cx| start_search(a, q.clone(), (id >= 0).then_some(id), false, cx)));
                (format!("{} ({})", label(id), group_digits(count)).into(), selected == id, pick)
            })
            .collect();
        div()
            .pt(z(24.))
            .pb(z(20.))
            .px(z(32.))
            .flex()
            .items_center()
            .justify_between()
            .child(show_select("discovery-search-show", label(selected), items, cx))
            .child(div().w(z(180.)).child(language_select(query.clone(), cat, cx)))
    });
    let lang = wide.then(|| {
        div().h(z(50.)).mb(z(18.)).flex().items_center().justify_end().child(div().w_full().child(language_select(query.clone(), cat, cx)))
    });
    let sidebar = wide.then(|| div().absolute().top_0().right_0().w(z(SEARCH_SIDEBAR_W + 8.)).pr(z(16.)).children(lang).child(cats));
    let mut body = div().id("discovery-scroll").size_full().overflow_y_scroll().pt(z(HEADER_H));
    body = SCROLL.with(|s| body.track_scroll(s));
    body = body.children(narrow_bar).child(div().relative().w_full().child(grid).children(sidebar));
    let back = div()
        .id("discovery-search-back")
        .flex_none()
        .size(z(32.))
        .rounded(z(4.))
        .bg(gpui::hsla(240. / 360., 0.04, 0.61, 0.12))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .a11y_button(|| phoenix_i18n::t!("common.back"))
        .on_click(cx.listener(|_, _, w, cx| clear_search(w, cx)))
        .child(gpui::svg().path(phoenix_theme::icons::path("nav/back")).size(z(18.)).text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE)));
    let left = div()
        .h_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(z(20.))
        .child(back)
        .child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("discovery.search_results", query = query)).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap());
    div().size_full().relative().bg(tk(idx::BACKGROUND_BASE_LOW)).child(body).child(bar(left.into_any_element(), Some(search_field(cx)), Some(idx::BACKGROUND_BASE_LOW))).children(show_menu()).into_any_element()
}

thread_local! {
    static APPS: RefCell<Fetches<(), Vec<Collection>>> = RefCell::new(Fetches::default());
}

fn ensure_apps<H: DiscoveryHost>(app: &H, cx: &mut Context<H>) {
    if !APPS.with(|a| a.borrow_mut().begin(())) {
        return;
    }
    let fut = app.backend().app_directory_collections(phoenix_i18n::locale().to_string());
    cx.spawn(async move |this, cx| {
        let v = fut.await.unwrap_or(Value::Null);
        APPS.with(|a| a.borrow_mut().finish((), v.is_array().then(|| parse_collections(&v))));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

#[derive(Clone, Copy)]
struct AppCard {
    banner_h: f32,
    category: bool,
    lines: usize,
}

fn app_card<H: DiscoveryHost>(a: &DirectoryApp, style: AppCard, cx: &mut Context<H>) -> AnyElement {
    let banner = div()
        .relative()
        .w_full()
        .flex_none()
        .h(z(style.banner_h))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .children(a.banner.clone().map(|b| img(b).size_full().object_fit(gpui::ObjectFit::Cover)));
    let icon = div()
        .absolute()
        .left(z(12.))
        .top(z(style.banner_h - 28.))
        .size(z(56.))
        .p(z(4.))
        .rounded(z(12.))
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .child(match a.icon.clone() {
            Some(u) => img(u).size_full().rounded(z(8.)).into_any_element(),
            None => div().size_full().rounded(z(8.)).bg(tk(idx::BACKGROUND_BASE_LOWEST)).into_any_element(),
        });
    let mut info = div().mt(z(4.)).flex().gap(z(4.));
    let has_info = style.category && (a.category.is_some() || a.promoted);
    if let Some(c) = a.category.clone() {
        info = info.child(text(12., 16., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), c));
    }
    if a.category.is_some() && a.promoted {
        info = info.child(text(12., 16., FontWeight::MEDIUM, tk(idx::TEXT_SUBTLE), "\u{2022}"));
    }
    if a.promoted {
        info = info.child(text(12., 16., FontWeight::MEDIUM, tk(idx::TEXT_SUBTLE), phoenix_i18n::t!("discovery.promoted")));
    }
    let id = a.id;
    div()
        .id(("discovery-app", a.id))
        .a11y_button(|| a.name.clone())
        .on_click(cx.listener(move |_, _, _, cx| {
            H::open_app_profile(id);
            cx.notify();
        }))
        .relative()
        .min_w_0()
        .h(z(style.banner_h + if style.category { APP_CARD_INFO_H } else { APP_CATEGORY_CARD_INFO_H }))
        .flex()
        .flex_col()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .cursor_pointer()
        .hover(|s| s.bg(tk(idx::BACKGROUND_SURFACE_HIGH)).border_color(tk(idx::BORDER_STRONG)).shadow_sm())
        .child(banner)
        .child(div().h(z(28.)))
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .pt(z(4.))
                .px(z(16.))
                .pb(z(16.))
                .flex()
                .flex_col()
                .child(text(16., 20., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), a.name.clone()).overflow_hidden().text_ellipsis().whitespace_nowrap())
                .when(has_info, |d| d.child(info))
                .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_DEFAULT), a.description.clone()).mt(z(8.)).overflow_hidden().text_ellipsis().line_clamp(style.lines)),
        )
        .node_opt("card", phoenix_ui_kit::tag::seq("discovery-app"))
        .into_any_element()
}

fn apps_page<H: DiscoveryHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    ensure_apps(app, cx);
    ensure_categories(app, cx);
    let cols = app_columns(f32::from(window.viewport_size().width) / phoenix_theme::zoom());
    let vw = f32::from(window.viewport_size().width) / phoenix_theme::zoom() - H::sidebar_width() - 72.;
    let (colls, failed) = APPS.with(|a| {
        let a = a.borrow();
        (a.get(&()).cloned(), !a.pending(&()) && a.get(&()).is_none())
    });
    let selected = APP_CATS.with(|s| s.borrow().selected);
    let (title, desc, body) = if selected == 0 {
        let mut body = div().flex().flex_col().pb(z(32.));
        let inner = vw - SCROLLBAR_W - 2. * APP_PAD_X;
        let style = AppCard { banner_h: app_banner_h(inner, cols), category: true, lines: 2 };
        for (n, c) in colls.unwrap_or_default().iter().enumerate() {
            body = body.child(div().pt(z(if n == 0 { 24. } else { 16. })).pl(z(32.)).child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), c.title.clone())));
            let mut grid = div().px(z(32.)).pt(z(16.)).pb(z(GRID_GAP_Y)).grid().grid_cols(cols as u16).gap_x(z(GRID_GAP)).gap_y(z(GRID_GAP_Y));
            for a in &c.apps {
                grid = grid.child(app_card(a, style, cx));
            }
            body = body.child(grid.id(("discovery-collection", n)));
        }
        if failed {
            body = body.child(load_error());
        } else {
            body = body.child(apps_help(cx));
        }
        (vec![phoenix_i18n::t!("discovery.apps_title1"), phoenix_i18n::t!("discovery.apps_title2")], phoenix_i18n::t!("discovery.apps_desc"), body)
    } else {
        ensure_category_apps(app, cx);
        let (name, page, res, num_pages, failed) = APP_CATS.with(|s| {
            let s = s.borrow();
            (s.list().into_iter().find(|c| c.0 == selected).map(|c| c.1).unwrap_or_default(), s.key().1, s.apps.get(&s.key()).cloned(), s.num_pages(), s.failed())
        });
        let res = res.unwrap_or_default();
        let cols = app_category_columns(vw);
        let style = AppCard { banner_h: app_banner_h(vw - SCROLLBAR_W - 2. * APP_PAD_X, cols), category: false, lines: 3 };
        let mut grid = div().px(z(APP_PAD_X)).pt(z(16.)).pb(z(if num_pages > 1 { 29. } else { GRID_GAP_Y })).grid().grid_cols(cols as u16).gap_x(z(GRID_GAP)).gap_y(z(GRID_GAP_Y));
        for a in &res.apps {
            grid = grid.child(app_card(a, style, cx));
        }
        let go: phoenix_search_ui::parts::GoPage<H> = std::rc::Rc::new(|_, p, cx| {
            APP_CATS.with(|s| s.borrow_mut().go(p));
            APP_SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
            cx.notify();
        });
        let pager = app_pager(page, num_pages, go, cx);
        let content = if failed { load_error() } else { grid.into_any_element() };
        let body = div().flex().flex_col().pb(z(16.)).child(content).children(pager);
        (vec![name], app_category_desc(selected).map(|k| phoenix_i18n::t!(k)).unwrap_or_default(), body)
    };
    let scroll = APP_SCROLL.with(|s| {
        div()
            .id("discovery-apps-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(s)
            .pr(z(8.))
            .child(hero(&title, desc))
            .child(body)
    });
    let header = tab_header(Tab::Apps, "apps", app_tabs(selected), vw, window, cx);
    div().size_full().relative().bg(tk(idx::BACKGROUND_BASE_LOWER)).child(scroll).child(header).into_any_element()
}

fn apps_help<H: DiscoveryHost>(cx: &mut Context<H>) -> AnyElement {
    div()
        .mx(z(APP_PAD_X))
        .mt(z(17.))
        .h(z(72.))
        .px(z(16.))
        .rounded(z(16.))
        .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
        .flex()
        .items_center()
        .justify_between()
        .gap(z(16.))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("discovery.questions")))
                .child(text(12., 16., FontWeight::NORMAL, tk(idx::TEXT_DEFAULT), phoenix_i18n::t!("discovery.questions_desc"))),
        )
        .child(button("discovery-apps-help", phoenix_i18n::t!("discovery.learn_more"), BtnKind::Primary).on_click(cx.listener(|_, _, _, cx| cx.open_url(&apps_help_url(phoenix_i18n::locale())))))
        .into_any_element()
}

fn apps_help_url(locale: &str) -> String {
    format!("https://support-apps.discord.com/hc/{}/articles/26592957841303-How-to-Discover-and-Add-Apps", locale.to_lowercase())
}

fn app_tabs(selected: u32) -> Vec<TabItem> {
    let featured = (0, phoenix_i18n::t!("discovery.apps_cat.featured"));
    std::iter::once(featured)
        .chain(APP_CATS.with(|s| s.borrow().list()))
        .enumerate()
        .map(|(n, (id, label))| (gpui::ElementId::from(("discovery-cat", n)), label, id == selected, Some(Category::Apps(id))))
        .collect()
}

fn ensure_categories<H: DiscoveryHost>(app: &H, cx: &mut Context<H>) {
    if !APP_CATS.with(|s| s.borrow_mut().list.begin(())) {
        return;
    }
    let fut = app.backend().directory_get(format!("/application-directory-static/categories?locale={}", phoenix_i18n::locale()));
    cx.spawn(async move |this, cx| {
        let reply = fut.await;
        APP_CATS.with(|s| s.borrow_mut().list_loaded(reply));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn ensure_category_apps<H: DiscoveryHost>(app: &H, cx: &mut Context<H>) {
    let key = APP_CATS.with(|s| {
        let mut s = s.borrow_mut();
        let key = s.key();
        s.apps.begin(key).then_some(key)
    });
    let Some(key) = key else { return };
    let fut = app.backend().directory_get(app_search_path("", key.0, key.1, phoenix_i18n::locale()));
    cx.spawn(async move |this, cx| {
        let reply = fut.await;
        APP_CATS.with(|s| s.borrow_mut().apps_loaded(key, reply));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn app_pager<H: DiscoveryHost>(page: u32, pages: u32, go: phoenix_search_ui::parts::GoPage<H>, cx: &mut Context<H>) -> Option<gpui::Div> {
    (pages > 1).then(|| phoenix_search_ui::parts::pager_hiding_last(page, pages, go, cx))
}

thread_local! {
    static APP_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
}

#[derive(Default)]
struct AppSearch {
    query: String,
    generation: u64,
    category: u32,
    page: u32,
    counts: Option<(u64, Vec<(u32, u64)>)>,
    pages: Fetches<(u32, u32), AppSearchResults>,
    known_pages: std::collections::HashMap<u32, u32>,
}

impl AppSearch {
    fn new(query: String, generation: u64) -> Self {
        Self { query, generation, page: 1, ..Self::default() }
    }

    fn key(&self) -> (u32, u32) {
        (self.category, self.page)
    }

    fn go(&mut self, category: u32, page: u32) {
        self.category = category;
        self.page = page;
        self.pages.retry(&(category, page));
    }

    fn loaded<E>(&mut self, key: (u32, u32), reply: Result<Value, E>) {
        let res = search_reply(reply);
        if let (0, Some(r)) = (key.0, &res) {
            self.counts.get_or_insert_with(|| (r.total, r.counts.clone()));
        }
        if let Some(r) = &res {
            self.known_pages.insert(key.0, r.num_pages);
        }
        self.pages.finish(key, res);
    }

    fn num_pages(&self) -> u32 {
        self.pages.get(&self.key()).map(|r| r.num_pages).or_else(|| self.known_pages.get(&self.category).copied()).unwrap_or(0)
    }

    fn pending(&self) -> bool {
        self.pages.pending(&self.key())
    }

    fn empty(&self) -> bool {
        self.pages.get(&self.key()).is_some_and(|r| r.apps.is_empty())
    }
}

thread_local! {
    static APP_SEARCH: RefCell<Option<AppSearch>> = const { RefCell::new(None) };
    static APP_INPUT: RefCell<Option<gpui::Entity<gpui_component::input::InputState>>> = const { RefCell::new(None) };
}

pub fn app_search_query() -> Option<String> {
    APP_SEARCH.with(|s| s.borrow().as_ref().map(|x| x.query.clone()))
}

pub fn start_app_search<H: DiscoveryHost>(app: &H, query: String, cx: &mut Context<H>) {
    let query = query.trim().to_owned();
    if query.is_empty() {
        APP_SEARCH.with(|s| *s.borrow_mut() = None);
        cx.notify();
        return;
    }
    APP_SEARCH.with(|s| {
        let mut s = s.borrow_mut();
        let generation = s.as_ref().map_or(0, |x| x.generation) + 1;
        *s = Some(AppSearch::new(query, generation));
    });
    APP_SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
    ensure_app_search_page(app, cx);
    cx.notify();
}

fn ensure_app_search_page<H: DiscoveryHost>(app: &H, cx: &mut Context<H>) {
    let next = APP_SEARCH.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.as_mut()?;
        let key = st.key();
        st.pages.begin(key).then(|| (st.query.clone(), key, st.generation))
    });
    let Some((query, key, generation)) = next else { return };
    let fut = app.backend().directory_get(app_search_path(&query, key.0, key.1, phoenix_i18n::locale()));
    cx.spawn(async move |this, cx| {
        let reply = fut.await;
        APP_SEARCH.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut().filter(|x| x.generation == generation) {
                st.loaded(key, reply);
            }
        });
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn show_app_results<H: DiscoveryHost>(category: u32, page: u32, cx: &mut Context<H>) {
    APP_SEARCH.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.go(category, page);
        }
    });
    APP_SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
    cx.notify();
}

fn app_filter_sidebar<H: DiscoveryHost>(rows: &[(u32, SharedString, u64)], selected: u32, cx: &mut Context<H>) -> gpui::Div {
    let mut list = div().absolute().top(z(HEADER_H + 32.)).right_0().w(z(APP_FILTER_W + 16.)).pr(z(16.)).flex().flex_col().gap(z(2.));
    for (id, name, count) in rows.iter().cloned() {
        let spoken = name.clone();
        list = list.child(
            div()
                .id(("discovery-app-filter", id as usize))
                .p(z(8.))
                .flex()
                .items_center()
                .justify_between()
                .rounded(z(4.))
                .cursor_pointer()
                .when(id == selected, |d| d.bg(tk(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                .when(id != selected, |d| d.hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .a11y_button(move || spoken.clone())
                .on_click(cx.listener(move |_, _, _, cx| show_app_results(id, 1, cx)))
                .child(text(14., 18., FontWeight::MEDIUM, tk(idx::TEXT_STRONG), name).flex_1().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap())
                .child(text(14., 18., FontWeight::NORMAL, tk(idx::TEXT_MUTED), group_digits(count)).ml(z(8.))),
        );
    }
    list
}

fn app_filter_select<H: DiscoveryHost>(rows: Vec<(u32, SharedString, u64)>, selected: u32, cx: &mut Context<H>) -> gpui::Div {
    let e = cx.entity();
    let current = rows.iter().find(|r| r.0 == selected).map(|r| r.1.clone()).unwrap_or_default();
    let items: Vec<ShowItem> = rows
        .into_iter()
        .map(|(id, name, count)| {
            let e = e.clone();
            let pick: std::rc::Rc<dyn Fn(&mut gpui::App)> = std::rc::Rc::new(move |cx| e.update(cx, |_, cx| show_app_results(id, 1, cx)));
            (format!("{name} ({})", group_digits(count)).into(), id == selected, pick)
        })
        .collect();
    show_select("discovery-app-filter-select", current, items, cx).mb(z(16.))
}

fn ensure_app_input<H: DiscoveryHost>(window: &mut Window, cx: &mut Context<H>) {
    if APP_INPUT.with(|i| i.borrow().is_some()) {
        return;
    }
    let q = app_search_query().unwrap_or_default();
    let input = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder(phoenix_i18n::t!("discovery.search")).default_value(q));
    cx.subscribe(&input, |a: &mut H, i, ev: &gpui_component::input::InputEvent, cx| match ev {
        gpui_component::input::InputEvent::PressEnter { .. } => {
            let q = i.read(cx).value().to_string();
            start_app_search(a, q, cx);
        }
        gpui_component::input::InputEvent::Change => cx.notify(),
        _ => {}
    })
    .detach();
    APP_INPUT.with(|i| *i.borrow_mut() = Some(input));
}

fn app_search_field<H: DiscoveryHost>(cx: &mut Context<H>) -> gpui::Div {
    let Some(input) = APP_INPUT.with(|i| i.borrow().clone()) else { return static_search() };
    let filled = !input.read(cx).value().is_empty();
    search_shell()
        .when(filled, |d| d.border_color(tk(idx::INPUT_BORDER_ACTIVE)))
        .child(div().flex_1().min_w_0().text_size(z(14.)).child(gpui_component::input::Input::new(&input).appearance(false).bordered(false)))
        .when(filled, |d| {
            d.child(
                div()
                    .id("discovery-app-search-clear")
                    .flex_none()
                    .size(z(22.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .a11y_button(|| phoenix_i18n::t!("settings.search_clear"))
                    .on_click(cx.listener(|_, _, w, cx| {
                        clear_app_search(w, cx);
                    }))
                    .child(gpui::svg().path(phoenix_theme::icons::path("settings/circle-x")).size(z(16.)).text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))),
            )
        })
}

fn clear_app_search<H: DiscoveryHost>(window: &mut Window, cx: &mut Context<H>) {
    if let Some(i) = APP_INPUT.with(|i| i.borrow().clone()) {
        i.update(cx, |s, cx| s.set_value("", window, cx));
    }
    SHOW_OPEN.with(|o| o.set(false));
    APP_SEARCH.with(|s| *s.borrow_mut() = None);
    APP_SCROLL.with(|h| h.set_offset(gpui::point(gpui::px(0.), gpui::px(0.))));
    cx.notify();
}

fn app_search_page<H: DiscoveryHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    ensure_categories(app, cx);
    ensure_app_search_page(app, cx);
    let (query, category, page, res, counts, loading, num_pages, empty) = APP_SEARCH.with(|s| {
        let s = s.borrow();
        let st = s.as_ref().expect("app search");
        (st.query.clone(), st.category, st.page, st.pages.get(&st.key()).cloned(), st.counts.clone(), st.pending(), st.num_pages(), st.empty())
    });
    let res = res.unwrap_or_default();
    let window_w = f32::from(window.viewport_size().width) / phoenix_theme::zoom();
    let wide = window_w > APP_SEARCH_WIDE;
    let width = window_w - H::sidebar_width() - 72.;
    let cols = app_search_columns(width, wide);
    let style = AppCard { banner_h: app_banner_h(width - APP_PAD_X - app_search_right(wide), cols), category: true, lines: 2 };
    let rows = counts.map(|(total, counts)| {
        let categories = APP_CATS.with(|s| s.borrow().list());
        search_filter_rows(phoenix_i18n::t!("discovery.search_all"), &categories, total, &counts)
    });
    let mut grid = div().grid().grid_cols(cols as u16).gap_x(z(GRID_GAP)).gap_y(z(GRID_GAP_Y));
    if loading {
        for _ in 0..cols * 2 {
            grid = grid.child(div().h(z(style.banner_h + APP_CARD_INFO_H)).rounded(z(8.)).bg(tk(idx::BACKGROUND_BASE_LOW)).border_1().border_color(tk(idx::BORDER_SUBTLE)));
        }
    } else {
        for a in &res.apps {
            grid = grid.child(app_card(a, style, cx));
        }
    }
    let content = if empty {
        let name = APP_CATS.with(|s| s.borrow().list().into_iter().find(|c| c.0 == category).map(|c| c.1));
        let widen: phoenix_ui_kit::modal::Action = {
            let e = cx.entity();
            std::rc::Rc::new(move |_, cx| e.update(cx, |_, cx| show_app_results(0, 1, cx)))
        };
        no_app_results(name, widen)
    } else {
        grid.into_any_element()
    };
    let go: phoenix_search_ui::parts::GoPage<H> = std::rc::Rc::new(move |_, p, cx| show_app_results(category, p, cx));
    let select = rows.clone().filter(|_| !wide).map(|r| app_filter_select(r, category, cx));
    let inner = div()
        .flex()
        .flex_col()
        .pl(z(APP_PAD_X))
        .pr(z(app_search_right(wide)))
        .pt(z(if wide { 32. } else { 24. }))
        .pb(z(16.))
        .children(select)
        .child(content)
        .children(app_pager(page, num_pages, go, cx));
    let mut body = div().id("discovery-apps-scroll").size_full().overflow_y_scroll();
    body = APP_SCROLL.with(|s| body.track_scroll(s));
    body = body.child(inner);
    let body = div().size_full().pt(z(HEADER_H)).child(body);
    let sidebar = rows.filter(|_| wide).map(|r| app_filter_sidebar(&r, category, cx));
    let back = div()
        .id("discovery-app-search-back")
        .flex_none()
        .size(z(32.))
        .rounded(z(4.))
        .bg(gpui::hsla(240. / 360., 0.04, 0.61, 0.12))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .a11y_button(|| phoenix_i18n::t!("common.back"))
        .on_click(cx.listener(|_, _, w, cx| {
            clear_app_search(w, cx);
        }))
        .child(gpui::svg().path(phoenix_theme::icons::path("nav/back")).size(z(18.)).text_color(tk(idx::INTERACTIVE_TEXT_ACTIVE)));
    let left = div()
        .h_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(z(20.))
        .child(back)
        .child(text(20., 24., FontWeight::SEMIBOLD, tk(idx::TEXT_STRONG), phoenix_i18n::t!("discovery.search_results", query = query)).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap());
    div().size_full().relative().bg(tk(idx::BACKGROUND_BASE_LOWER)).child(body).children(sidebar).child(bar(left.into_any_element(), Some(app_search_field(cx)), Some(idx::BACKGROUND_BASE_LOW))).children(show_menu()).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_category_request_is_sent_once_until_the_user_comes_back() {
        let mut c = AppCategories::default();
        let mut sent = 0;
        for reply in [Err(()), Ok(serde_json::json!([])), Ok(Value::Null)] {
            c.select(0);
            for _ in 0..5 {
                if c.list.begin(()) {
                    sent += 1;
                    c.list_loaded(reply.clone());
                }
            }
        }
        assert_eq!(sent, 3);
        assert!(c.apps.begin((6, 1)));
        c.apps_loaded((6, 1), Err::<Value, ()>(()));
        assert!(!c.apps.begin((6, 1)));
        c.select(6);
        assert!(c.apps.begin((6, 1)));
        c.apps_loaded((6, 1), Ok::<_, ()>(serde_json::json!({"results": []})));
        c.select(6);
        assert!(!c.apps.begin((6, 1)));
        c.go(2);
        assert_eq!(c.key(), (6, 2));
        assert!(c.apps.begin((6, 2)));
    }

    #[test]
    fn a_failed_page_is_an_error_and_an_empty_one_is_no_result() {
        let mut c = AppCategories::default();
        c.select(6);
        assert!(c.apps.begin((6, 1)));
        assert!(!c.failed());
        c.apps_loaded((6, 1), Ok::<_, ()>(Value::Null));
        assert!(c.failed());
        let mut s = AppSearch::new("x".into(), 1);
        assert!(s.pages.begin(s.key()));
        s.loaded((0, 1), Err::<Value, ()>(()));
        assert!(!s.empty() && !s.pending());
        s.go(6, 1);
        assert!(s.pages.begin(s.key()));
        s.loaded((6, 1), Ok::<_, ()>(serde_json::json!({"results": []})));
        assert!(s.empty());
    }

    #[test]
    fn the_page_count_survives_a_loading_or_failed_page() {
        let page = serde_json::json!({"results": [], "num_pages": 4});
        let mut c = AppCategories::default();
        c.select(6);
        assert!(c.apps.begin(c.key()));
        assert_eq!(c.num_pages(), 0);
        c.apps_loaded((6, 1), Ok::<_, ()>(page.clone()));
        c.go(2);
        assert!(c.apps.begin((6, 2)));
        assert_eq!(c.num_pages(), 4);
        c.apps_loaded((6, 2), Err::<Value, ()>(()));
        assert_eq!(c.num_pages(), 4);
        assert!(!c.apps.begin((6, 2)));
        c.select(9);
        assert_eq!(c.num_pages(), 0);

        let mut s = AppSearch::new("x".into(), 1);
        assert!(s.pages.begin(s.key()));
        s.loaded((0, 1), Ok::<_, ()>(page));
        s.go(0, 2);
        assert!(s.pages.begin(s.key()));
        assert_eq!(s.num_pages(), 4);
        s.loaded((0, 2), Err::<Value, ()>(()));
        assert_eq!(s.num_pages(), 4);
        assert!(!s.pages.begin(s.key()));
        s.go(6, 1);
        assert_eq!(s.num_pages(), 0);
    }

    #[test]
    fn search_counts_come_from_the_unfiltered_results_and_failures_are_not_looped() {
        let mut s = AppSearch::new("x".into(), 1);
        assert!(s.pages.begin(s.key()));
        s.loaded((0, 1), Ok::<_, ()>(serde_json::json!({"results": [], "result_count": 9, "counts_by_category": {"6": 4}})));
        s.go(6, 1);
        assert!(s.pages.begin(s.key()));
        assert!(s.pending());
        s.loaded((6, 1), Ok::<_, ()>(serde_json::json!({"results": [], "result_count": 4})));
        assert_eq!(s.counts, Some((9, vec![(6, 4)])));
        s.go(6, 2);
        assert!(s.pages.begin(s.key()));
        s.loaded((6, 2), Err::<Value, ()>(()));
        assert!(!s.pages.begin(s.key()));
        assert!(!s.pending());
        s.go(6, 2);
        assert!(s.pages.begin(s.key()));
    }
}
