use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use gpui_component::input::{Input, InputState};
use phoenix_backend::{backend::Backend as _, role_gradient::RoleGradient, types::commands::ForumPost};
use phoenix_home_ui::slices::UiSlices;
use phoenix_host::AppHost;
use phoenix_model::{Channel, Id, User};
use phoenix_theme::{c, generated::idx, m, z};
use phoenix_ui_kit::{
    avatar::avatar,
    scrollbar,
    shadow::popout_shadow,
    tag::Tag as _,
    tokens::{named, tk},
};

use crate::{
    helpers::{facepile_more, thread_name_matches},
    parts::{HDR_RIGHT_THREADS, sm_text_button},
    pins::{PinsHost, close_on_press_outside},
};

pub trait ThreadsHost: AppHost + PinsHost + UiSlices {
    fn threads_popout_open(&self) -> bool;
    fn set_threads_popout_open(&mut self, open: bool);
    fn archived_threads(&self, channel: Id) -> Option<&Vec<ForumPost>>;
    fn threads_create(&mut self, channel: Id, window: &mut Window, cx: &mut Context<Self>);
    fn threads_open_full(&mut self, thread: Id, cx: &mut Context<Self>);
    fn name_text_with(name: SharedString, user: Option<&User>, size: f32, gradient: Option<RoleGradient>) -> AnyElement;
    fn open_thread_menu(thread: Id, at: gpui::Point<gpui::Pixels>, window: &mut Window);
}

pub fn threads_popout<H: ThreadsHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    if !app.threads_popout_open() {
        return None;
    }
    let ch = app.sel().channel?;
    let search = THREAD_SEARCH.with(|s| s.borrow().clone());
    let query = search.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default();
    let list_src: Vec<_> = app.nav().threads.get(&ch).cloned().unwrap_or_default().into_iter().filter(|t| thread_name_matches(&t.name, &query)).collect();
    let archived: Vec<_> = app.archived_threads(ch)
        .map(|v| v.iter().filter(|p| !list_src.iter().any(|t| t.id == p.thread) && thread_name_matches(&p.title, &query)).cloned().collect())
        .unwrap_or_default();
    let header = div()
        .flex_none()
        .h(z(49.))
        .px(z(16.))
        .flex()
        .items_center()
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .border_b_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .child(named("threads", 24., tk(idx::INTERACTIVE_TEXT_DEFAULT)).mr(z(8.)))
        .child(div().mr(z(16.)).text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(phoenix_i18n::t!("threads.title")))
        .child(div().mr(z(16.)).w(z(1.)).h(z(24.)).bg(tk(idx::BORDER_SUBTLE)))
        .child(
            div()
                .flex_grow(1.)
                .flex_basis(z(205.2))
                .min_w_0()
                .h(z(32.))
                .pl(z(4.))
                .gap(z(4.))
                .rounded(z(8.))
                .border_1()
                .border_color(tk(idx::INPUT_BORDER_ACTIVE))
                .bg(tk(idx::INPUT_BACKGROUND_DEFAULT))
                .flex()
                .items_center()
                .child(div().size(z(22.)).flex().items_center().justify_center().child(named("search", 16., tk(idx::TEXT_DEFAULT))))
                .child(match &search {
                    Some(i) => div().flex_1().min_w_0().text_size(z(14.)).line_height(z(18.)).child(Input::new(i).appearance(false).bordered(false)),
                    None => div().text_size(z(14.)).line_height(z(18.)).text_color(tk(idx::INPUT_PLACEHOLDER_TEXT_DEFAULT)).whitespace_nowrap().child(phoenix_i18n::t!("threads.search")),
                }),
        )
        .child(div().flex_1())
        .child(div().ml(z(8.)).child(sm_text_button("threads-create", phoenix_i18n::t!("threads.create"), true).on_click(cx.listener(|a, _, w, cx| {
            if let Some(ch) = a.sel().channel {
                a.threads_create(ch, w, cx);
            }
        }))));
    let mut list = div()
        .id("threads-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scrollbar::handle("threads-list"))
        .px(z(16.))
        .flex()
        .flex_col();
    if list_src.is_empty() && archived.is_empty() {
        list = list.child(
            div()
                .flex_1()
                .p(z(32.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_center()
                .child(div().mb(z(12.)).w(z(256.)).h(z(144.)).flex().items_center().justify_center().child(named("threads", 96., tk(idx::TEXT_BRAND))))
                .child(div().mb(z(8.)).text_size(z(24.)).line_height(z(32.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_STRONG)).child(phoenix_i18n::t!("threads.empty")))
                .child(div().text_size(z(16.)).line_height(z(20.)).text_color(tk(idx::TEXT_DEFAULT)).child(phoenix_i18n::t!("threads.empty_body")))
                .child(
                    div().mt(z(24.)).child(
                        sm_text_button("threads-create-cta", phoenix_i18n::t!("threads.create_thread"), true).on_click(cx.listener(|a, _, w, cx| {
                            if let Some(ch) = a.sel().channel {
                                a.threads_create(ch, w, cx);
                            }
                        })).h(z(40.)).px(z(16.)).text_size(z(16.)).line_height(z(20.)),
                    ),
                ),
        );
    } else if !list_src.is_empty() {
        list = list.child(
            div()
                .flex_none()
                .h(z(24.))
                .my(z(8.))
                .flex()
                .items_center()
                .text_size(z(14.))
                .line_height(z(18.67))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tk(idx::TEXT_DEFAULT))
                .child(phoenix_i18n::t!("threads.joined", n = list_src.len())),
        );
    }
    for t in list_src {
        let tid = t.id;
        list = list.child(thread_browser_row(app, &t, None).on_click(cx.listener(move |a, _, _, cx| {
            a.set_threads_popout_open(false);
            a.threads_open_full(tid, cx);
        })));
    }
    if !archived.is_empty() {
        list = list.child(section_header(phoenix_i18n::t!("threads.older").to_string()));
    }
    for p in archived {
        list = list.child(archived_row(app, p, cx));
    }
    Some(
        gpui::deferred(
            div()
                .id("threads-popout")
                .debug_selector(|| "threads-popout".into()).tag(|| "threads-popout".into())
                .map(|d| close_on_press_outside(d, cx))
                .absolute()
                .top(z(m::TITLE_BAR_H + m::HEADER_H))
                .right(z(HDR_RIGHT_THREADS))
                .w(z((phoenix_ui_kit::viewport::viewport_w_css() * 0.35).clamp(480., 600.)))
                .h(z(400.))
                .min_h(z(400.))
                .max_h(gpui::relative(0.8))
                .rounded(z(8.))
                .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
                .shadow(popout_shadow())
                .occlude()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(header)
                .child(
                    scrollbar::host(scrollbar::Bar::ThinFade)
                        .flex_1()
                        .min_h_0()
                        .child(list)
                        .children(scrollbar::bar_for("threads-list", scrollbar::Bar::ThinFade)),
                ),
        )
        .with_priority(10)
        .into_any_element(),
    )
}





thread_local! {
    static THREAD_SEARCH: std::cell::RefCell<Option<Entity<InputState>>> = const { std::cell::RefCell::new(None) };
}

pub fn section_header(label: String) -> gpui::Div {
    div()
        .flex_none()
        .h(z(24.))
        .my(z(8.))
        .flex()
        .items_center()
        .text_size(z(14.))
        .line_height(z(18.67))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tk(idx::TEXT_DEFAULT))
        .child(label)
}

pub fn archived_row<H: ThreadsHost>(app: &H, p: ForumPost, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let tid = p.thread;
    let last = p.last_message.unwrap_or(p.thread);
    let secs = ((last.0 >> 22) / 1000 + 1_420_070_400) as i64;
    let date = phoenix_model::thread_recent::ago(chrono::Local::now().timestamp() - secs);
    let owner_cow = p.owner.and_then(|o| app.member_user(app.sel().guild, o));
    let owner = owner_cow.as_deref();
    let owner_name = p
        .owner
        .and_then(|o| app.member_nick(o))
        .or_else(|| owner.map(|u| if u.display_name.is_empty() { u.name.clone() } else { u.display_name.clone() }))
        .unwrap_or_default();
    let (owner_color, owner_gradient) = p.owner.map_or((None, None), |o| app.author_role_style_in(app.sel().guild, o));
    let owner_color = owner_color.map(c).unwrap_or_else(|| tk(idx::TEXT_DEFAULT));
    div()
        .id(("archived-thread-row", p.thread.0))
        .flex_none()
        .h(z(72.))
        .mb(z(8.))
        .p(z(15.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
        .hover(|s| s.bg(tk(idx::BACKGROUND_SURFACE_HIGHEST)).border_color(tk(idx::BORDER_NORMAL)))
        .cursor_pointer()
        .flex()
        .items_center()
        .on_click(cx.listener(move |a, _, _, cx| {
            a.set_threads_popout_open(false);
            a.threads_open_full(tid, cx);
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_DEFAULT)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(p.title.clone()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .text_color(tk(idx::TEXT_DEFAULT))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(div().flex_none().mr(z(8.)).child(avatar(owner, 16.)))
                        .child(div().flex_none().child(phoenix_i18n::t!("threads.started_by")))
                        .child(div().flex_none().ml(z(4.)).font_weight(FontWeight::SEMIBOLD).text_color(owner_color).child(
                            match owner_gradient {
                                Some(stops) => H::name_text_with(owner_name, owner, 14., Some(stops)),
                                None => owner_name.into_any_element(),
                            },
                        ))
                        .child(div().flex_none().w(z(20.)).flex().justify_center().text_color(gpui::rgba(0x97979f14)).child("•"))
                        .child(phoenix_i18n::t!("threads.last_activity", date = date)),
                ),
        )
        .when_some(thread_facepile(app, &p.member_ids_preview, p.member_count), |d, f| d.child(f))
}

pub fn thread_browser_row<H: ThreadsHost>(app: &H, t: &Channel, parent: Option<SharedString>) -> gpui::Stateful<gpui::Div> {
    let now = chrono::Local::now().timestamp();
    let guild = t.guild.or(app.sel().guild);
    let info = app.backend().thread_info(t.id);
    let info = info.as_ref();
    let created = ((t.id.0 >> 22) / 1000 + 1_420_070_400) as i64;
    let recent = phoenix_model::thread_recent::get(t.id);
    let when = phoenix_model::thread_recent::ago(now - recent.as_ref().map_or(created, |r| r.ts));
    let sub = match &recent {
        Some(r) => {
            let u = app.member_user(guild, r.author);
            let (color, gradient) = app.author_role_style_in(guild, r.author);
            let color = color.map(c).unwrap_or_else(|| tk(idx::TEXT_STRONG));
            div()
                .flex()
                .items_center()
                .min_w_0()
                .child(div().flex_none().mr(z(8.)).child(avatar(u.as_deref(), 16.)))
                .child({
                    let name = app.member_nick(r.author).unwrap_or_else(|| r.name.clone());
                    div().flex_none().max_w(z(160.)).overflow_hidden().text_ellipsis().font_weight(FontWeight::MEDIUM).text_color(color).child(
                        match gradient {
                            Some(stops) => H::name_text_with(name, u.as_deref(), 14., Some(stops)),
                            None => name.into_any_element(),
                        },
                    )
                })
                .child(div().flex_none().child(": "))
                .child(div().flex_shrink(1.).min_w_0().overflow_hidden().text_ellipsis().child(r.content.clone()))
                .child(div().flex_none().w(z(20.)).flex().justify_center().child("•"))
                .child(div().flex_none().child(when))
        }
        None => div().flex().items_center().child(phoenix_i18n::t!("threads.no_recent")).child(div().flex_none().w(z(20.)).flex().justify_center().child("•")).child(when),
    };
    let menu_id = t.id;
    div()
        .id(("thread-row", t.id.0))
        .on_mouse_down(gpui::MouseButton::Right, move |ev, w, cx| {
            cx.stop_propagation();
            H::open_thread_menu(menu_id, ev.position, w)
        })
        .flex_none()
        .h(z(72.))
        .mb(z(8.))
        .p(z(15.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
        .hover(|s| s.bg(tk(idx::BACKGROUND_SURFACE_HIGHEST)).border_color(tk(idx::BORDER_NORMAL)))
        .cursor_pointer()
        .flex()
        .items_center()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .min_w_0()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(div().min_w_0().overflow_hidden().text_ellipsis().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(tk(idx::TEXT_DEFAULT)).child(t.name.clone()))
                        .children(parent.map(|p| div().flex_none().ml(z(8.)).text_size(z(14.)).line_height(z(18.)).font_weight(FontWeight::MEDIUM).text_color(tk(idx::TEXT_MUTED)).child(p))),
                )
                .child(div().text_size(z(14.)).line_height(z(18.)).text_color(tk(idx::TEXT_DEFAULT)).whitespace_nowrap().overflow_hidden().child(sub)),
        )
        .when_some(info.and_then(|i| thread_facepile(app, &i.member_ids_preview, i.member_count)), |d, f| d.child(f))
}

pub fn thread_facepile<H: ThreadsHost>(app: &H, ids: &[Id], count: u32) -> Option<gpui::Div> {
    if ids.is_empty() {
        return None;
    }
    let more = facepile_more(ids.len(), count);
    let n = ids.len();
    let has_more = more.is_some();
    Some(
        div()
            .flex_none()
            .ml(z(16.))
            .flex()
            .items_center()
            .children(ids.iter().enumerate().map(|(k, u)| {
                let last = k + 1 == n && !has_more;
                let u_cow = app.member_user(app.sel().guild, *u);
                div().flex_none().size(z(24.)).when(!last, |d| d.mr(z(-6.))).child(avatar(u_cow.as_deref(), 24.))
            }))
            .when_some(more, |d, t| {
                d.child(
                    div()
                        .flex_none()
                        .h(z(24.))
                        .min_w(z(24.))
                        .px(z(8.))
                        .rounded(z(12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(tk(idx::BACKGROUND_BASE_LOWEST))
                        .text_color(tk(idx::TEXT_DEFAULT))
                        .text_size(z(12.))
                        .line_height(z(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t),
                )
            }),
    )
}


pub fn prepare_threads<H: ThreadsHost>(app: &H, window: &mut Window, cx: &mut Context<H>) {
    if app.threads_popout_open() {
        if THREAD_SEARCH.with(|s| s.borrow().is_none()) {
            let i = cx.new(|cx| InputState::new(window, cx).placeholder(phoenix_i18n::t!("threads.search")));
            cx.subscribe(&i, |_: &mut H, _, ev: &gpui_component::input::InputEvent, cx| {
                if matches!(ev, gpui_component::input::InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
            i.update(cx, |s, cx| s.focus(window, cx));
            THREAD_SEARCH.with(|s| *s.borrow_mut() = Some(i));
        }
    } else if let Some(i) = THREAD_SEARCH.with(|s| s.borrow_mut().take()) {
        drop(i);
    }
}
