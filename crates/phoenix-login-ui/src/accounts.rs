use gpui::{AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_model::User;
use phoenix_modals_ui::card::card;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::{
    avatar::avatar,
    context_menu::{Dismiss, MenuItem, render_anchored_at},
    controls::{BtnKind, button},
};

use crate::host::{LoginAction, LoginHost};

pub struct AccountsProps {
    pub me: Option<User>,
    pub name: SharedString,
    pub demo_id: u64,
    pub demo_shown: bool,
    pub demo_active: bool,
    pub demo_parked: bool,
    pub targets: Vec<User>,
    pub saved: usize,
}

pub const MAX_ACCOUNTS: usize = 5;

thread_local! {
    static MENU: std::cell::Cell<Option<gpui::Point<gpui::Pixels>>> = const { std::cell::Cell::new(None) };
    static LIMIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn limit_shown() -> bool {
    LIMIT.with(std::cell::Cell::get)
}

pub fn reset() {
    MENU.with(|m| m.set(None));
    LIMIT.with(|l| l.set(false));
}

pub fn request_add<H: LoginHost>(app: &mut H, saved: usize, window: &mut Window, cx: &mut Context<H>) {
    if saved >= MAX_ACCOUNTS {
        LIMIT.with(|l| l.set(true));
        cx.notify();
        return;
    }
    LIMIT.with(|l| l.set(false));
    app.login_action(LoginAction::AddAccount, window, cx);
}

fn account_card<H: LoginHost>(app: &H, p: &AccountsProps, cx: &mut Context<H>) -> gpui::Div {
    let me = p.me.as_ref();
    let name = p.name.clone();
    let more = div()
        .id("acct-more")
        .size(z(32.))
        .flex_none()
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .on_click(cx.listener(|_, ev: &gpui::ClickEvent, w, cx| {
            MENU.with(|m| m.set(Some(ev.position())));
            w.refresh();
            cx.notify();
        }))
        .child(gpui::svg().path(phoenix_theme::icons::path("more-horizontal")).size(z(20.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))));
    div().flex().px(z(16.)).py(z(12.)).child(
        div()
            .w_full()
            .flex()
            .items_center()
            .child(avatar(me, 40.))
            .child(
                div()
                    .ml(z(8.))
                    .max_w(gpui::relative(0.76))
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_size(z(16.))
                            .line_height(z(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(tok(idx::TEXT_STRONG)))
                            .flex()
                            .items_center()
                            .gap(z(8.))
                            .child(name)
                            .when(p.demo_shown, |d| d.child(app.demo_badge())),
                    )
                    .child(
                        div()
                            .text_size(z(14.))
                            .line_height(z(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(tok(idx::TEXT_FEEDBACK_POSITIVE)))
                            .child(phoenix_i18n::t!("accounts.active")),
                    ),
            )
            .child(div().ml_auto().flex().items_center().gap(z(8.)).child(more)),
    )
}

fn saved_card<H: LoginHost>(app: &H, user: User, demo_id: u64, cx: &mut Context<H>) -> gpui::Div {
    let id = user.id.0;
    let demo = id == demo_id;
    let switch = button(("acct-switch-to", id), phoenix_i18n::t!("accounts.switch"), BtnKind::Secondary).on_click(cx.listener(move |a, _, w, cx| a.login_action(LoginAction::SwitchTo(id), w, cx)));
    div().flex().px(z(16.)).py(z(12.)).border_t_1().border_color(c(tok(idx::BORDER_SUBTLE))).child(
        div()
            .w_full()
            .flex()
            .items_center()
            .child(avatar(Some(&user), 40.))
            .child(
                div()
                    .ml(z(8.))
                    .max_w(gpui::relative(if demo { 0.3 } else { 0.6 }))
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_size(z(16.))
                    .line_height(z(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(tok(idx::TEXT_STRONG)))
                    .child(user.display_name.clone()),
            )
            .when(demo, |d| {
                d.child(div().ml(z(8.)).child(app.demo_badge())).child(
                    div().ml(z(8.)).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().text_size(z(12.)).text_color(c(tok(idx::TEXT_MUTED))).child(phoenix_i18n::t!("accounts.demo_hint")),
                )
            })
            .child(div().ml_auto().flex().items_center().child(switch)),
    )
}

pub fn render<H: LoginHost>(app: &H, cx: &mut Context<H>) -> AnyElement {
    let p = app.accounts();
    let demo = p.demo_active;
    let mut list = div().flex().flex_col().rounded(z(8.)).bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))).child(account_card(app, &p, cx));
    for user in p.targets.iter().cloned() {
        list = list.child(saved_card(app, user, p.demo_id, cx));
    }
    let saved = p.saved;
    let add = button("acct-add", phoenix_i18n::t!("status.add_account"), BtnKind::Secondary)
        .flex_1()
        .on_click(cx.listener(move |a, _, w, cx| request_add(a, saved, w, cx)));
    let footer = div().w_full().flex().when(!demo, |d| d.child(add));
    let limit = limit_shown().then(|| div().mb(z(16.)).child(crate::gate::inline_notice(crate::gate::NoticeKind::Critical, phoenix_i18n::t!("accounts.limit", n = MAX_ACCOUNTS), None)));
    let mut body = div().relative().pb(z(16.)).children(limit).child(list);
    if let Some(pos) = MENU.with(|m| m.get()) {
        let e = cx.entity();
        let back = e.clone();
        let items = if demo && p.demo_parked {
            vec![MenuItem::action(phoenix_i18n::t!("accounts.demo_back"), None, move |_, w: &mut Window, cx: &mut App| {
                MENU.with(|m| m.set(None));
                back.update(cx, |a, cx| a.login_action(LoginAction::LeaveDemo, w, cx));
            })]
        } else {
            vec![MenuItem::danger(phoenix_i18n::t!("accounts.log_out"), None, move |_, w: &mut Window, cx: &mut App| {
            MENU.with(|m| m.set(None));
            e.update(cx, |a, cx| a.login_action(LoginAction::LogOut, w, cx));
        })]
        };
        let dismiss: Dismiss = std::rc::Rc::new(|w, _| {
            MENU.with(|m| m.set(None));
            w.refresh();
        });
        body = body.child(render_anchored_at(pos, gpui::Anchor::TopLeft, items, dismiss, 40));
    }
    card(480., phoenix_i18n::t!("status.manage_accounts"), Some(phoenix_i18n::t!("accounts.subtitle")), body.into_any_element(), Some(footer.into_any_element()), cx)
}
