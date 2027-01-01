use std::any::Any;
use std::cell::RefCell;

use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, prelude::*};
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};

use super::{State, load, needs, people, prepare as prepare_state, section_index, visible};
use crate::host::ModalsHost;

const KEY: &str = "menu.gs.members";

struct Page {
    from: Option<Id>,
    state: State,
}

thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}

fn read<R>(f: impl FnOnce(&mut Page) -> R) -> Option<R> {
    PAGE.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn is_open<H: ModalsHost>(app: &H) -> bool {
    read(|p| Some(p.state.guild) == app.selected_guild() && p.from == app.selected_channel()) == Some(true)
}

pub fn open<H: ModalsHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    if is_open(app) || !visible(app, guild, KEY) {
        return;
    }
    let page = Page { from: app.selected_channel(), state: State::new(guild, section_index(KEY)) };
    PAGE.with(|p| *p.borrow_mut() = Some(page));
    load(app, cx);
    cx.notify();
}

pub fn close() {
    PAGE.with(|p| {
        if let Ok(mut p) = p.try_borrow_mut() {
            *p = None;
        }
    });
}

pub fn suspend() {
    read(|p| {
        p.state.pending.clear();
        p.state.msearch_wait = false;
    });
}

pub fn close_prune<H: ModalsHost>(app: &H) -> bool {
    is_open(app) && read(|p| p.state.prune.take().is_some()) == Some(true)
}

pub fn visit(f: &mut dyn FnMut(&mut dyn Any) -> bool) {
    read(|p| f(&mut p.state));
}

pub fn render<H: ModalsHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    if !is_open(app) {
        return None;
    }
    read(|p| {
        let s = &mut p.state;
        if !visible(app, s.guild, KEY) {
            return None;
        }
        prepare_state(s, window, cx);
        if needs(KEY).iter().any(|k| !s.data.contains_key(k) && !s.pending.contains(k)) {
            let e = cx.entity();
            cx.defer(move |cx| e.update(cx, load));
        }
        let header = div()
            .h(z(48.))
            .flex_none()
            .px(z(16.))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(c(tok(idx::BORDER_SUBTLE)))
            .child(div().size(z(32.)).flex().items_center().justify_center().child(gpui::svg().path(phoenix_theme::icons::path("members")).size(z(20.)).flex_none().text_color(c(tok(idx::ICON_MUTED)))))
            .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_STRONG))).child(phoenix_i18n::t!("guild.top.members")));
        Some(
            div()
                .debug_selector(|| "members-page".into())
                .size_full()
                .min_w_0()
                .flex()
                .flex_col()
                .child(header)
                .child(div().id("members-page-scroll").flex_1().min_h_0().overflow_y_scroll().p(z(32.)).child(people::members(app, s, cx)))
                .into_any_element(),
        )
    })
    .flatten()
}

pub fn modal<H: ModalsHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    if !is_open(app) {
        return None;
    }
    read(|p| p.state.prune.as_ref().map(|prune| gpui::deferred(people::prune_modal(app, &p.state, prune, cx)).with_priority(25).into_any_element())).flatten()
}
