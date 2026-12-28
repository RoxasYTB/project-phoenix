use std::cell::RefCell;
use std::time::{Duration, Instant};

use gpui::{AnyElement, AppContext, Context, Div, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Subscription, Task, Window, div, img, prelude::*};
use gpui_component::input::{Input, InputState};
use phoenix_backend::backend::Backend;
use phoenix_backend::types::game_mention::GameHit;
use phoenix_backend::types::profile_games::{Game, excluded};
use phoenix_chat_ui::game_mention::{closest, normalize};
use phoenix_i18n::t;
use phoenix_theme::{c, generated::idx, icons, tok, z};
use serde_json::{Value, json};

use crate::board::{self, Board};
use crate::editor_view::EditorHost;

pub const SUGGESTED: usize = 6;

pub use phoenix_settings_ui::editor::{GameDraft, kind_of, kind_str};

struct Picker {
    slot: usize,
    input: Entity<InputState>,
    query: Option<String>,
    committed: Option<Instant>,
    debounce: Option<Task<()>>,
    _sub: Subscription,
}

thread_local! {
    static SUGGEST: RefCell<Option<Vec<Game>>> = const { RefCell::new(None) };
    static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
}

pub fn reset() {
    PICKER.with_borrow_mut(|p| *p = None);
}

pub fn close_picker() -> bool {
    PICKER.with_borrow_mut(|p| p.take().is_some())
}

pub fn suggestion_ids(recent: &[u64]) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    for id in recent {
        if *id != 0 && !out.contains(id) {
            out.push(*id);
        }
    }
    out
}

pub fn load_suggestions<H: EditorHost>(app: &H, ids: Vec<u64>, cx: &mut Context<H>) {
    if SUGGEST.with_borrow(Option::is_some) || ids.is_empty() {
        return;
    }
    SUGGEST.with_borrow_mut(|s| *s = Some(Vec::new()));
    let fut = app.backend().games(ids.clone());
    cx.spawn(async move |this, cx| {
        let Ok(mut games) = fut.await else { return };
        games.sort_by_key(|g| ids.iter().position(|i| *i == g.id).unwrap_or(usize::MAX));
        SUGGEST.with_borrow_mut(|s| *s = Some(games));
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

fn suggestions() -> Vec<Game> {
    SUGGEST.with_borrow(|s| s.clone().unwrap_or_default())
}

pub fn matches(games: &[Game], query: &str, taken: &[u64]) -> Vec<Game> {
    let q = query.trim().to_lowercase();
    games.iter().filter(|g| !taken.contains(&g.id) && (q.is_empty() || g.name.to_lowercase().contains(&q))).cloned().collect()
}

pub fn remote(hits: &[GameHit], taken: &[u64]) -> Vec<Game> {
    hits.iter()
        .filter(|h| !excluded(h.id) && !taken.contains(&h.id))
        .map(|h| Game { id: h.id, name: h.name.clone(), cover: None, icon: h.icon.clone() })
        .collect()
}

pub fn debounce(since_commit: Option<Duration>) -> Duration {
    let since = since_commit.map_or(u64::MAX, |d| d.as_millis() as u64);
    Duration::from_millis(500u64.saturating_sub(since).min(200))
}

fn commit(query: Option<String>) {
    PICKER.with_borrow_mut(|p| {
        if let Some(p) = p {
            p.query = query;
            p.committed = Some(Instant::now());
        }
    });
}

fn typed<H: EditorHost>(value: &str, cx: &mut Context<H>) {
    let next = normalize(value);
    let Some((prev, at)) = PICKER.with_borrow_mut(|p| {
        p.as_mut().map(|p| {
            p.debounce = None;
            (p.query.clone(), p.committed)
        })
    }) else {
        return;
    };
    if next == prev {
        return;
    }
    if next.is_none() || prev.is_none() {
        commit(next);
        return;
    }
    let wait = debounce(at.map(|t| t.elapsed()));
    let task = cx.spawn(async move |this, cx| {
        cx.background_executor().timer(wait).await;
        commit(next);
        let _ = this.update(cx, |_, cx| cx.notify());
    });
    PICKER.with_borrow_mut(|p| {
        if let Some(p) = p {
            p.debounce = Some(task);
        }
    });
}

fn hydrate<H: EditorHost>(app: &H, slot: usize, id: u64, cx: &mut Context<H>) {
    let fut = app.backend().games(vec![id]);
    cx.spawn(async move |this, cx| {
        let Ok(games) = fut.await else { return };
        let Some(full) = games.into_iter().find(|g| g.id == id) else { return };
        let _ = this.update(cx, |a, cx| {
            with_draft(a, slot, |d| {
                if let Some(g) = d.games.iter_mut().find(|g| g.id == id) {
                    *g = full;
                }
            });
            cx.notify();
        });
    })
    .detach();
}

pub fn add_game(d: &mut GameDraft, g: Game) {
    if d.games.len() < d.cap() && !d.games.iter().any(|x| x.id == g.id) {
        d.games.push(g);
    }
}

pub fn body(drafts: &[GameDraft], board: &Board) -> Value {
    let mut out: Vec<Value> = drafts
        .iter()
        .filter(|d| !d.games.is_empty())
        .map(|d| json!({ "data": { "type": d.kind, "games": d.games.iter().map(|g| json!({ "game_id": g.id.to_string() })).collect::<Vec<_>>() } }))
        .collect();
    out.extend(board::ordered(
        board,
        |w| json!({ "data": { "type": "application", "application_id": w.app_id.to_string() } }),
        |w| Some(json!({ "data": { "type": kind_str(w.kind), "games": w.games.iter().map(|g| json!({ "game_id": g.id.to_string() })).collect::<Vec<_>>() } })),
    ));
    Value::Array(out)
}

fn with_draft<H: EditorHost>(a: &mut H, slot: usize, f: impl FnOnce(&mut GameDraft)) {
    if let Some(d) = a.editor_mut().and_then(|e| e.game_drafts.get_mut(slot)) {
        f(d);
    }
}

fn open_picker<H: EditorHost>(slot: usize, window: &mut Window, cx: &mut Context<H>) {
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("pe.game_search")));
    let sub = cx.observe(&input, |_, input, cx| {
        let value = input.read(cx).value().to_string();
        typed(&value, cx);
        cx.notify();
    });
    input.update(cx, |i, cx| i.focus(window, cx));
    PICKER.with_borrow_mut(|p| *p = Some(Picker { slot, input, query: None, committed: None, debounce: None, _sub: sub }));
    cx.notify();
}

fn cover(g: &Game, w: f32, h: f32, radius: f32) -> Div {
    let url = g.cover.clone().or_else(|| g.icon.clone());
    div()
        .w(z(w))
        .h(z(h))
        .flex_none()
        .rounded(z(radius))
        .overflow_hidden()
        .children(url.map(|u| img(u).size_full().object_fit(gpui::ObjectFit::Cover)))
}

fn picker_popout<H: EditorHost>(app: &H, slot: usize, taken: &[u64], cx: &mut Context<H>) -> Option<AnyElement> {
    let (pslot, input, committed) = PICKER.with_borrow(|p| p.as_ref().map(|p| (p.slot, p.input.clone(), p.query.clone())))?;
    if pslot != slot {
        return None;
    }
    let raw = input.read(cx).value().to_string();
    let query = normalize(&raw);
    let (hits, loading) = match &query {
        None => (matches(&suggestions(), "", taken), false),
        Some(q) => {
            let shown = committed.as_deref().unwrap_or(q);
            let found = phoenix_chat_ui::game_mention::results(app, true, shown, |_, cx| cx.notify(), cx);
            let fresh = closest(shown).is_some_and(|(k, _)| k == shown);
            (remote(&found, taken), committed.as_deref() != Some(q.as_str()) || !fresh)
        }
    };
    let rows: Vec<AnyElement> = if hits.is_empty() && loading {
        Vec::new()
    } else if hits.is_empty() {
        vec![div().px(z(12.)).py(z(8.)).text_size(z(16.)).line_height(z(24.)).text_color(c(tok(idx::TEXT_MUTED))).child(t!("pe.game_none")).into_any_element()]
    } else {
        hits.into_iter()
            .enumerate()
            .map(|(i, g)| {
                let name = g.name.clone();
                div()
                    .id(("pe-game-row", i))
                    .h(z(40.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(z(12.))
                    .rounded(z(4.))
                    .text_size(z(16.))
                    .line_height(z(24.))
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .cursor_pointer()
                    .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).text_color(c(tok(idx::TEXT_STRONG))))
                    .active(|s| s.bg(c(tok(idx::BACKGROUND_MOD_NORMAL))))
                    .on_click(cx.listener(move |a, _, _, cx| {
                        let g = g.clone();
                        let bare = g.cover.is_none().then_some(g.id);
                        with_draft(a, slot, |d| add_game(d, g));
                        close_picker();
                        if let Some(id) = bare {
                            hydrate(a, slot, id, cx);
                        }
                        cx.notify();
                    }))
                    .child(div().truncate().child(name))
                    .into_any_element()
            })
            .collect()
    };
    let pop = div()
        .id("pe-game-picker")
        .occlude()
        .w(z(400.))
        .max_h(z(353.))
        .p(z(8.))
        .flex()
        .flex_col()
        .gap(z(4.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHEST)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(phoenix_ui_kit::shadow::popout_shadow())
        .on_mouse_down_out(cx.listener(|_, _, _, cx| {
            close_picker();
            cx.notify();
        }))
        .child(
            div()
                .h(z(38.))
                .flex_none()
                .px(z(10.))
                .flex()
                .items_center()
                .rounded(z(8.))
                .bg(c(tok(idx::INPUT_BACKGROUND_DEFAULT)))
                .border_1()
                .border_color(c(tok(idx::INPUT_BORDER_ACTIVE)))
                .child(Input::new(&input).appearance(false).bordered(false).px_0().text_size(z(16.))),
        )
        .child(div().id("pe-game-list").flex().flex_col().min_h_0().overflow_y_scroll().children(rows));
    Some(phoenix_media::lru::deferred(gpui::anchored().snap_to_window().child(phoenix_ui_kit::popout_motion::popout("pe-game-picker-motion", phoenix_ui_kit::popout_motion::Kind::Scale, phoenix_ui_kit::popout_motion::Side::Right, pop))).with_priority(2).into_any_element())
}

pub struct Colors {
    pub strong: gpui::Hsla,
    pub muted: gpui::Hsla,
    pub card: gpui::Hsla,
}

pub fn render<H: EditorHost>(app: &H, drafts: &[GameDraft], col: &Colors, cx: &mut Context<H>) -> Vec<Div> {
    let sugg = suggestions();
    drafts
        .iter()
        .enumerate()
        .map(|(slot, d)| {
            let taken: Vec<u64> = d.games.iter().map(|g| g.id).collect();
            let full = d.games.len() >= d.cap();
            let tiles = d.games.iter().enumerate().map(|(i, g)| {
                let name = g.name.clone();
                div()
                    .id(("pe-draft-game", slot * 32 + i))
                    .relative()
                    .child(cover(g, 83., 110., 4.))
                    .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(name.clone()).build(window, cx))
            });
            let add = (!full).then(|| {
                div()
                    .relative()
                    .child(
                        div()
                            .id(("pe-draft-add", slot))
                            .w(z(83.))
                            .h(z(110.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(col.card)
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.8))
                            .on_click(cx.listener(move |_, _, window, cx| open_picker::<H>(slot, window, cx)))
                            .child(gpui::svg().path(icons::path("plus")).size(z(24.)).text_color(col.muted)),
                    )
                    .child(div().absolute().top_0().left(z(91.)).children(picker_popout(app, slot, &taken, cx)))
            });
            let head = div()
                .flex()
                .gap(z(16.))
                .items_center()
                .children(tiles)
                .children(add)
                .when(d.games.is_empty(), |h| {
                    h.child(div().flex_1().min_w_0().text_size(z(14.)).line_height(z(16.)).text_color(col.strong).child(t!("pe.game_hint")))
                });
            let rest: Vec<Game> = matches(&sugg, "", &taken).into_iter().take(SUGGESTED).collect();
            let show_sugg = !d.dismissed && !full && !rest.is_empty();
            div()
                .p(z(16.))
                .rounded(z(12.))
                .bg(col.card)
                .flex()
                .flex_col()
                .gap(z(12.))
                .child(div().text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::SEMIBOLD).text_color(col.strong).child(t!(d.title)))
                .child(head)
                .when(show_sugg, |card| {
                    card.child(div().h(z(1.)).bg(col.muted.opacity(0.24))).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(z(8.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).text_color(col.strong).child(t!("pe.game_suggested")))
                                    .child(
                                        div()
                                            .id(("pe-draft-dismiss", slot))
                                            .size(z(20.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |a, _, _, cx| {
                                                with_draft(a, slot, |d| d.dismissed = true);
                                                cx.notify();
                                            }))
                                            .child(gpui::svg().path(icons::path("close")).size(z(16.)).text_color(col.muted)),
                                    ),
                            )
                            .child(div().flex().gap(z(12.)).children(rest.into_iter().enumerate().map(|(i, g)| {
                                let name: SharedString = t!("pe.game_add_named", game = g.name.clone());
                                let pick = g.clone();
                                div()
                                    .id(("pe-draft-sugg", slot * 32 + i))
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.8))
                                    .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(name.clone()).build(window, cx))
                                    .on_click(cx.listener(move |a, _, _, cx| {
                                        let g = pick.clone();
                                        with_draft(a, slot, |d| add_game(d, g));
                                        cx.notify();
                                    }))
                                    .child(cover(&g, 53., 71., 4.))
                            }))),
                    )
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::types::profile_games::{GameWidget, Kind};
    use phoenix_backend::types::profile_widgets::AppWidget;

    fn g(id: u64, name: &str) -> Game {
        Game { id, name: name.to_owned().into(), cover: None, icon: None }
    }

    #[test]
    fn favorite_takes_one_game_and_search_filters_taken_ones() {
        let mut d = GameDraft::new("favorite_games", "pe.widget_favorite");
        add_game(&mut d, g(1, "Homefront"));
        add_game(&mut d, g(2, "ROBLOX"));
        assert_eq!(d.games.iter().map(|g| g.id).collect::<Vec<_>>(), [1]);
        let all = [g(1, "Homefront"), g(2, "ROBLOX"), g(3, "Call of Duty: Black Ops")];
        assert_eq!(matches(&all, "call", &[]).len(), 1);
        assert_eq!(matches(&all, "", &[1]).iter().map(|g| g.id).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(suggestion_ids(&[5, 0, 5, 7]), [5, 7]);
    }

    #[test]
    fn remote_search_drops_excluded_and_taken_games_and_waits_like_the_client() {
        let hit = |id: u64, name: &str| GameHit { id, name: name.to_owned().into(), icon: None, platforms: Vec::new() };
        let hits = [hit(484425151631589378, "Blocked"), hit(9, "Sea of Thieves"), hit(4, "Taken"), hit(12, "Seafall")];
        assert_eq!(remote(&hits, &[4]).iter().map(|g| g.id).collect::<Vec<_>>(), [9, 12]);
        assert_eq!(debounce(None), Duration::ZERO);
        assert_eq!(debounce(Some(Duration::from_millis(100))), Duration::from_millis(200));
        assert_eq!(debounce(Some(Duration::from_millis(400))), Duration::from_millis(100));
        assert_eq!(debounce(Some(Duration::from_secs(2))), Duration::ZERO);
    }

    #[test]
    fn body_puts_new_widgets_first_and_keeps_the_rest_in_order() {
        let mut d = GameDraft::new("favorite_games", "pe.widget_favorite");
        let empty = GameDraft::new("played_games", "pe.widget_played");
        add_game(&mut d, g(9, "Homefront"));
        let board = Board {
            widgets: vec![AppWidget { app_id: 42, order: 1, ..Default::default() }],
            games: vec![GameWidget { kind: Kind::Played, games: vec![g(3, "R")], order: 0 }],
            ..Default::default()
        };
        let v = body(&[d, empty], &board);
        assert_eq!(
            v,
            json!([
                { "data": { "type": "favorite_games", "games": [{ "game_id": "9" }] } },
                { "data": { "type": "played_games", "games": [{ "game_id": "3" }] } },
                { "data": { "type": "application", "application_id": "42" } }
            ])
        );
        assert!(!phoenix_backend::guard::read_only_write(&phoenix_backend::guard::GuardedWrite::put_profile_widgets(v)));
    }
}
