use std::{cell::RefCell, rc::Rc};

use gpui::{App, AppContext as _, Entity, Focusable as _, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Subscription, Window, div};
use gpui_component::input::{Input, InputEvent, InputState};
use phoenix_backend::{slash::search_score, types::commands::SlashCommand};
use phoenix_i18n::t;
use phoenix_model::Id;
use phoenix_ui_kit::context_menu::{self, MenuItem};

use crate::slash::app_icon;

const FREQUENT: usize = 5;

pub type RunCommand = Rc<dyn Fn(&SlashCommand, &mut Window, &mut App)>;

thread_local! {
    static QUERY: RefCell<(u64, String)> = const { RefCell::new((0, String::new())) };
    static ASKED: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

pub fn first_ask() -> bool {
    let menu = context_menu::generation();
    ASKED.with(|a| a.replace(Some(menu)) != Some(menu))
}

pub fn query() -> String {
    QUERY.with(|q| {
        let q = q.borrow();
        if q.0 == context_menu::generation() { q.1.clone() } else { String::new() }
    })
}

pub fn set_query(value: &str) {
    QUERY.with(|q| *q.borrow_mut() = (context_menu::generation(), value.to_owned()));
}

struct Field {
    input: Entity<InputState>,
    _changes: Subscription,
}

#[derive(gpui::IntoElement)]
struct SearchField;

impl RenderOnce for SearchField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let field = window.use_keyed_state("apps-menu-search", cx, |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("gs2.search_commands")).default_value(query()));
            let changes = cx.subscribe(&input, |_, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    set_query(&input.read(cx).value());
                    context_menu::close_nested();
                    cx.refresh_windows();
                }
            });
            Field { input, _changes: changes }
        });
        let input = field.read(cx).input.clone();
        context_menu::text_field(input.focus_handle(cx));
        div().w_full().child(Input::new(&input))
    }
}

fn command_row(cmd: &SlashCommand, run: &RunCommand) -> MenuItem {
    let (c, run) = (cmd.clone(), run.clone());
    MenuItem::Leading {
        label: cmd.name.clone().into(),
        leading: app_icon(cmd, 20.),
        subtext: None,
        trailing: Some(phoenix_theme::icons::path("send-message")),
        on_click: Some(Rc::new(move |_, w, cx| run(&c, w, cx))),
    }
}

fn rank(cmd: &SlashCommand, ranked: &[String], guild: Option<Id>) -> usize {
    let key = match guild {
        Some(g) if cmd.guild_scoped => format!("{}:{}", cmd.id, g.0),
        _ => cmd.id.clone(),
    };
    ranked.iter().position(|k| *k == key).unwrap_or(usize::MAX)
}

fn used(cmd: &SlashCommand, ranked: &[String], guild: Option<Id>) -> bool {
    ranked.iter().any(|k| match k.split_once(':') {
        Some((id, g)) => id == cmd.id && guild.is_some_and(|x| x.0.to_string() == g),
        None => *k == cmd.id,
    })
}

fn matching<'a>(commands: &'a [SlashCommand], ranked: &[String], guild: Option<Id>, query: &str) -> Vec<&'a SlashCommand> {
    let mut hits: Vec<(u8, usize, String, &SlashCommand)> = commands
        .iter()
        .filter_map(|c| search_score(c, query).map(|s| (s, rank(c, ranked, guild), c.name.to_lowercase(), c)))
        .collect();
    hits.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    hits.into_iter().map(|h| h.3).collect()
}

pub fn items(commands: &[SlashCommand], ranked: &[String], guild: Option<Id>, query: &str, run: RunCommand) -> Vec<MenuItem> {
    if commands.is_empty() {
        return Vec::new();
    }
    let mut out = vec![MenuItem::Field(SearchField.into_any_element())];
    if !query.is_empty() {
        out.push(MenuItem::Separator);
        let hits = matching(commands, ranked, guild, query);
        if hits.is_empty() {
            out.push(MenuItem::disabled(t!("menu.apps_none"), None));
        }
        out.extend(hits.into_iter().map(|c| command_row(c, &run)));
        return out;
    }
    let mut sorted: Vec<&SlashCommand> = commands.iter().collect();
    sorted.sort_by_cached_key(|c| (c.app_name.to_lowercase(), c.app_id.map(|a| a.0), c.name.to_lowercase()));
    let mut frequent: Vec<&SlashCommand> = sorted.iter().copied().filter(|c| used(c, ranked, guild)).collect();
    frequent.sort_by_key(|c| rank(c, ranked, guild));
    frequent.truncate(FREQUENT);
    if !frequent.is_empty() {
        out.push(MenuItem::Label(t!("menu.apps_frequent")));
        out.extend(frequent.into_iter().map(|c| command_row(c, &run)));
    }
    out.push(MenuItem::Label(t!("menu.apps")));
    for group in sorted.chunk_by(|a, b| a.app_id == b.app_id && a.app_name == b.app_name) {
        let rows = group
            .iter()
            .map(|&cmd| {
                let (c, run) = (cmd.clone(), run.clone());
                MenuItem::action(SharedString::from(cmd.name.clone()), None, move |_, w, cx| run(&c, w, cx)).with_trailing("send-message")
            })
            .collect();
        out.push(MenuItem::LeadingSubmenu { label: group[0].app_name.clone().into(), leading: app_icon(group[0], 20.), items: rows });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(id: &str, name: &str, app: &str) -> SlashCommand {
        SlashCommand {
            name: name.into(),
            description: String::new(),
            app_name: app.into(),
            app_description: String::new(),
            app_icon: None,
            raw: serde_json::Value::Null,
            id: id.into(),
            app_id: None,
            bot_id: None,
            kind: 3,
            path: Vec::new(),
            leaf: serde_json::Value::Null,
            guild_scoped: false,
            nsfw: false,
        }
    }

    fn shape(items: &[MenuItem]) -> Vec<String> {
        items
            .iter()
            .map(|i| match i {
                MenuItem::Field(_) => "search".into(),
                MenuItem::Separator => "-".into(),
                MenuItem::Label(_) => "label".into(),
                MenuItem::Disabled { .. } => "empty".into(),
                MenuItem::Leading { label, .. } => format!("row {label}"),
                MenuItem::LeadingSubmenu { label, items, .. } => format!("app {label} {}", items.len()),
                _ => "?".into(),
            })
            .collect()
    }

    #[test]
    fn the_frecency_is_asked_once_per_menu() {
        context_menu::reset_state();
        assert!(first_ask());
        assert!(!first_ask());
        context_menu::reset_state();
        assert!(first_ask());
        assert!(!first_ask());
    }

    use gpui::InteractiveElement as _;

    struct RealMenu {
        composer: gpui::FocusHandle,
        open: Rc<std::cell::Cell<bool>>,
    }

    impl gpui::Render for RealMenu {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            let commands = [command("1", "Quote", "Alpha")];
            let apps = items(&commands, &[], None, &query(), Rc::new(|_, _, _| {}));
            let open = self.open.clone();
            let menu = self.open.get().then(|| {
                context_menu::render(gpui::point(gpui::px(40.), gpui::px(40.)), vec![MenuItem::submenu("Apps", apps)], Rc::new(move |_, _| open.set(false)))
            });
            div().size_full().child(div().track_focus(&self.composer)).children(menu)
        }
    }

    #[gpui::test]
    fn the_real_search_input_takes_the_text_and_gives_the_focus_back(cx: &mut gpui::TestAppContext) {
        phoenix_ui_kit::tag::set_enabled(|| true);
        context_menu::reset_state();
        cx.update(gpui_component::init);
        let open = Rc::new(std::cell::Cell::new(true));
        let shown = open.clone();
        let (view, cx) = cx.add_window_view(move |window, cx| {
            let composer = cx.focus_handle();
            composer.focus(window, cx);
            RealMenu { composer, open: shown }
        });
        cx.update(|_, cx| {
            cx.intercept_keystrokes(|ev, w, cx| {
                if context_menu::on_key(&ev.keystroke, w, cx) {
                    cx.stop_propagation();
                }
            })
            .detach();
        });
        let redraw = |cx: &mut gpui::VisualTestContext| {
            phoenix_ui_kit::tag::clear();
            cx.update(|w, _| w.refresh());
            cx.run_until_parked();
        };
        redraw(cx);
        context_menu::debug_open_submenu(0);
        redraw(cx);
        redraw(cx);
        let panel = phoenix_ui_kit::tag::nodes().into_iter().rev().find(|n| n.id == "menu-sub").expect("no submenu").bounds;
        cx.simulate_click(gpui::point(panel.center().x, panel.top() + gpui::px(28.)), gpui::Modifiers::default());
        redraw(cx);
        cx.simulate_input("quo te");
        redraw(cx);
        assert_eq!(query(), "quo te");
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert!(open.get());
        assert!(cx.update(|w, cx| view.read(cx).composer.is_focused(w)));
        context_menu::reset_state();
    }

    #[gpui::test]
    fn commands_are_grouped_by_app_and_searchable(_: &mut gpui::TestAppContext) {
        let commands = [command("2", "Quote", "Alpha"), command("1", "pin it", "Alpha"), command("3", "Translate", "beta")];
        let sent = Rc::new(std::cell::Cell::new(0));
        let count = sent.clone();
        let run: RunCommand = Rc::new(move |_, _, _| count.set(count.get() + 1));
        let show = |ranked: &[&str], query: &str| {
            let ranked: Vec<String> = ranked.iter().map(|s| (*s).to_owned()).collect();
            shape(&items(&commands, &ranked, Some(Id(7)), query, run.clone()))
        };
        assert_eq!(show(&[], ""), ["search", "label", "app Alpha 2", "app beta 1"]);
        assert_eq!(show(&["3:7", "9", "1:8"], "")[..4], ["search", "label", "row Translate", "label"]);
        assert_eq!(show(&[], "trnslt"), ["search", "-", "row Translate"]);
        assert_eq!(show(&[], "alpha"), ["search", "-", "row pin it", "row Quote"]);
        assert_eq!(show(&["2"], "alpha"), ["search", "-", "row Quote", "row pin it"]);
        assert_eq!(show(&[], "t"), ["search", "-", "row Translate", "row pin it", "row Quote"]);
        assert_eq!(show(&[], "zzz"), ["search", "-", "empty"]);
        assert!(items(&[], &[], None, "", run.clone()).is_empty());
        assert_eq!(sent.get(), 0);
    }
}
