use std::{cell::RefCell, time::Duration};

use gpui::{
    AnchoredPositionMode, AnyElement, App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window,
    anchored, deferred, div, point,
};
use phoenix_backend::backend::Backend as _;
use phoenix_model::{Channel, ChannelKind, Id};
use phoenix_theme::{generated::idx, z};
use phoenix_ui_kit::{
    icon::{Icon, icon},
    popout_motion::{Kind, Side, popout},
    tag::Tag as _,
};

use crate::{channel_list::t, rail_host::RailHost};

pub const ENTER_DELAY: Duration = Duration::from_millis(200);
pub const EXIT_DELAY: Duration = Duration::from_millis(250);
pub const SPACING: f32 = 17.;

#[derive(Default)]
struct State {
    row: Option<Id>,
    over_popout: bool,
    shown: Option<Id>,
    ticket: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

pub fn shown(channel: Id) -> bool {
    STATE.with_borrow(|s| s.shown == Some(channel))
}

pub fn show(channel: Id) {
    STATE.with_borrow_mut(|s| s.shown = Some(channel));
}

pub fn more_threads<H: RailHost>(app: &H, channel: Id) -> Vec<Channel> {
    let mut v: Vec<Channel> = app.nav().other_threads.get(&channel).cloned().unwrap_or_default();
    v.sort_by_key(|t| std::cmp::Reverse(last_activity(t)));
    v
}

fn last_activity(t: &Channel) -> i64 {
    phoenix_model::thread_recent::get(t.id).map_or(((t.id.0 >> 22) / 1000 + 1_420_070_400) as i64, |r| r.ts)
}

pub fn limit(kind: ChannelKind) -> usize {
    if kind == ChannelKind::Forum { 5 } else { 3 }
}

fn later<H: RailHost>(entity: &Entity<H>, delay: Duration, window: &mut Window, cx: &mut App, f: impl FnOnce(&mut State) -> bool + 'static) {
    let ticket = STATE.with_borrow_mut(|s| {
        s.ticket += 1;
        s.ticket
    });
    let entity = entity.clone();
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(delay).await;
            let _ = cx.update(|_, cx| {
                let changed = STATE.with_borrow_mut(|s| s.ticket == ticket && f(s));
                if changed {
                    entity.update(cx, |_, cx| cx.notify());
                }
            });
        })
        .detach();
}

pub fn row_hover<H: RailHost>(entity: &Entity<H>, channel: Id, hovered: bool, window: &mut Window, cx: &mut App) {
    if hovered {
        STATE.with_borrow_mut(|s| s.row = Some(channel));
        later(entity, ENTER_DELAY, window, cx, move |s| {
            let show = s.row == Some(channel) && s.shown != Some(channel);
            if show {
                s.shown = Some(channel);
            }
            show
        });
    } else {
        let left = STATE.with_borrow_mut(|s| {
            let left = s.row == Some(channel);
            if left {
                s.row = None;
            }
            left
        });
        if left {
            schedule_close(entity, window, cx);
        }
    }
}

fn schedule_close<H: RailHost>(entity: &Entity<H>, window: &mut Window, cx: &mut App) {
    later(entity, EXIT_DELAY, window, cx, |s| {
        let close = s.shown.is_some() && !s.over_popout && s.row != s.shown;
        if close {
            s.shown = None;
        }
        close
    });
}

pub fn close() -> bool {
    STATE.with_borrow_mut(|s| {
        s.ticket += 1;
        s.over_popout = false;
        s.shown.take().is_some()
    })
}

pub fn popout_for<H: RailHost>(app: &H, entity: &Entity<H>, channel: Id) -> Option<AnyElement> {
    if !shown(channel) {
        return None;
    }
    let kind = app.channel(channel).map_or(ChannelKind::Text, |c| c.kind);
    let threads = more_threads(app, channel);
    if threads.is_empty() {
        return None;
    }
    let forum = kind == ChannelKind::Forum;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut list = div().w_full().flex().flex_col().gap(z(2.));
    for th in threads.into_iter().take(limit(kind)) {
        let owner = app.backend().thread_info(th.id).and_then(|i| i.owner);
        let user = owner.and_then(|u| app.member_user(th.guild, u));
        let when = phoenix_model::thread_recent::ago(now - last_activity(&th));
        let id = th.id;
        let e = entity.clone();
        list = list.child(
            row(("thread-more-row", id.0))
                .tag(move || format!("thread-more-{}", id.0))
                .child(lead(phoenix_ui_kit::avatar::avatar(user.as_deref(), 16.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .child(div().min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().child(th.name.clone()))
                        .child(div().flex_none().text_color(t(idx::TEXT_MUTED)).child("\u{2022}"))
                        .child(div().flex_none().whitespace_nowrap().text_color(t(idx::TEXT_MUTED)).id("thread-more-when").group_hover(row_group(id.0), |s| s.text_color(t(idx::TEXT_STRONG))).child(when)),
                )
                .group(row_group(id.0))
                .on_click(move |_, _, cx| {
                    close();
                    e.update(cx, |a, cx| a.select_thread(id, cx));
                }),
        );
    }
    let e = entity.clone();
    list = list.child(
        row("thread-more-all")
            .tag(|| "thread-more-all".into())
            .child(lead(icon(if forum { Icon::Forum } else { Icon::Threads }, 16., t(idx::INTERACTIVE_TEXT_DEFAULT)).into_any_element()))
            .child(div().flex_1().min_w_0().child(phoenix_i18n::t!("threads.see_all")))
            .on_click(move |_, _, cx| {
                close();
                e.update(cx, |a, cx| a.open_thread_browser(channel, cx));
            }),
    );
    let title = if forum { phoenix_i18n::t!("threads.more_active_posts") } else { phoenix_i18n::t!("threads.more_active") };
    let hover_entity = entity.clone();
    let card = div()
        .id(("thread-more", channel.0))
        .tag(move || format!("thread-more-popout-{}", channel.0))
        .occlude()
        .min_w(z(272.))
        .max_w(z(400.))
        .p(z(8.))
        .flex()
        .flex_col()
        .rounded(z(8.))
        .bg(t(idx::BACKGROUND_SURFACE_HIGH))
        .border_1()
        .border_color(t(idx::BORDER_SUBTLE))
        .shadow_lg()
        .text_size(z(14.))
        .line_height(z(18.))
        .child(div().pt(z(8.)).px(z(8.)).pb(z(2.)).text_color(t(idx::TEXT_MUTED)).font_weight(gpui::FontWeight::MEDIUM).child(title))
        .child(list)
        .on_hover(move |over, window, cx| {
            STATE.with_borrow_mut(|s| s.over_popout = *over);
            if !*over {
                schedule_close(&hover_entity, window, cx);
            }
        });
    let anchored_card = deferred(
        anchored()
            .position_mode(AnchoredPositionMode::Local)
            .position(point(z(SPACING), z(0.)))
            .child(popout(("thread-more-motion", channel.0), Kind::Translate, Side::Right, card)),
    )
    .with_priority(2);
    Some(div().absolute().top_0().right_0().w(z(0.)).child(anchored_card).into_any_element())
}

fn row_group(id: u64) -> SharedString {
    format!("thread-more-row-{id}").into()
}

fn row(id: impl Into<gpui::ElementId>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(z(8.))
        .py(z(8.))
        .px(z(8.))
        .rounded(z(4.))
        .text_color(t(idx::TEXT_DEFAULT))
        .cursor_pointer()
        .hover(|s| s.bg(t(idx::BACKGROUND_MOD_NORMAL)).text_color(t(idx::TEXT_STRONG)))
}

fn lead(child: AnyElement) -> gpui::Div {
    div().size(z(16.)).flex_none().flex().items_center().justify_center().child(child)
}
