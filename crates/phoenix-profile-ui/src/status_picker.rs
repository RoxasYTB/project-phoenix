use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, svg};

use phoenix_host::AppHost;
use phoenix_model::{Presence, User};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::{avatar::{avatar, status_dot}, tag::Tag as _};

pub trait StatusHost: AppHost + phoenix_host::SharedHost {
    fn set_own_status(&mut self, p: Presence, cx: &mut Context<Self>);
    fn close_overlays(&mut self);
    fn switch_account(&mut self, id: u64, cx: &mut Context<Self>);
    fn open_switch_accounts(&mut self, cx: &mut Context<Self>);
    fn account_targets(&self) -> Vec<User>;
    fn demo_account_id() -> u64;
    fn demo_badge_shown() -> bool;
    fn demo_badge() -> gpui::Div;
}

pub fn status_label(p: Presence) -> SharedString {
    match p {
        Presence::Online => phoenix_i18n::t!("status.online"),
        Presence::Idle => phoenix_i18n::t!("status.idle"),
        Presence::Dnd => phoenix_i18n::t!("status.dnd"),
        Presence::Offline => phoenix_i18n::t!("status.invisible"),
    }
}

pub fn status_open() -> bool {
    STATUS_SUB.with(|c| c.get())
}

pub fn accounts_open() -> bool {
    ACCOUNTS_SUB.with(|c| c.get())
}

pub fn wallet_open() -> bool {
    WALLET_SUB.with(|c| c.get())
}

pub const CARD_GROUP: &str = "acct-popout";

const ITEMS: [(Presence, Option<&str>); 4] = [
    (Presence::Online, None),
    (Presence::Idle, None),
    (Presence::Dnd, Some("status.dnd_desc")),
    (Presence::Offline, Some("status.invisible_desc")),
];

thread_local! {
    static STATUS_SUB: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ACCOUNTS_SUB: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static WALLET_SUB: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set_wallet(v: bool, w: &mut Window) {
    let a = ACCOUNTS_SUB.with(|c| c.replace(false));
    let s = STATUS_SUB.with(|c| c.replace(false));
    if WALLET_SUB.with(|c| c.replace(v)) != v || a || s {
        w.refresh();
    }
}

pub fn debug_open_wallet(v: bool) {
    WALLET_SUB.with(|c| c.set(v));
}

const ORBS_HELP: &str = "https://support.discord.com/hc/articles/30593690165783-Discord-Orbs";

pub fn orb_wallet<H: StatusHost>(balance: u64, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let cta = |id: &'static str, ic: &'static str, label: SharedString| phoenix_ui_kit::controls::button_icon(id, ic, label, phoenix_ui_kit::controls::BtnKind::Secondary).flex_1();
    let quests = cta("wallet-quests", "quests", phoenix_i18n::t!("wallet.quests")).on_click(cx.listener(|a, _, w, cx| {
        set_wallet(false, w);
        a.close_overlays();
        a.open_quests_home(cx);
    }));
    let shop = cta("wallet-shop", "shop", phoenix_i18n::t!("wallet.shop")).on_click(cx.listener(|a, _, w, cx| {
        set_wallet(false, w);
        a.close_overlays();
        a.open_shop_home(cx);
    }));
    let header = div()
        .px(z(16.))
        .flex()
        .flex_row()
        .items_center()
        .gap_x(z(12.))
        .child(div().size(z(48.)).flex_none().flex().items_center().justify_center().child(svg().path(phoenix_theme::icons::path("orbs")).size(z(40.)).text_color(c(tok(idx::TEXT_STRONG)))))
        .child(
            div()
                .flex()
                .flex_col()
                .justify_center()
                .gap_y(z(4.))
                .child(
                    div()
                        .max_w(z(260.))
                        .pr(z(20.))
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .font_family(phoenix_text::fonts::HEADLINE)
                        .text_size(z(32.))
                        .line_height(z(34.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .child(SharedString::from(balance.to_string())),
                ),
        );
    let footer = div()
        .px(z(16.))
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap_y(z(16.))
        .child(div().w_full().flex().flex_row().justify_center().gap_x(z(12.)).child(quests).child(shop))
        .child(
            div()
                .id("wallet-help")
                .cursor_pointer()
                .text_size(z(12.))
                .line_height(z(16.))
                .text_color(c(tok(idx::TEXT_LINK)))
                .hover(|s| s.underline())
                .on_click(|_, _, cx| cx.open_url(ORBS_HELP))
                .child(phoenix_i18n::t!("wallet.help")),
        );
    div()
        .id("orb-wallet")
        .occlude()
        .w(z(340.))
        .py(z(16.))
        .flex()
        .flex_col()
        .items_start()
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_BASE_LOW)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow_lg()
        .on_hover(|h, w, _| {
            if !*h {
                set_wallet(false, w)
            }
        })
        .child(header)
        .child(div().w_full().my(z(16.)).border_t_1().border_color(c(tok(idx::BORDER_SUBTLE))))
        .child(footer)
}

pub fn set_sub(v: bool, w: &mut Window) {
    let a = ACCOUNTS_SUB.with(|c| c.replace(false)) | WALLET_SUB.with(|c| c.replace(false));
    if STATUS_SUB.with(|c| c.replace(v)) != v || a {
        w.refresh();
    }
}

pub fn set_accounts_sub(v: bool, w: &mut Window) {
    let s = STATUS_SUB.with(|c| c.replace(false)) | WALLET_SUB.with(|c| c.replace(false));
    if ACCOUNTS_SUB.with(|c| c.replace(v)) != v || s {
        w.refresh();
    }
}

pub fn debug_open_accounts_submenu(v: bool) {
    ACCOUNTS_SUB.with(|c| c.set(v));
}

pub fn accounts_submenu<H: StatusHost>(app: &H, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let me = app.user(app.me().id);
    let name = SharedString::from(app.me().name.to_string());
    let row = |id: (&'static str, u64)| {
        div()
            .id(id)
            .min_h(z(32.))
            .p(z(8.))
            .rounded(z(4.))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(z(14.))
            .line_height(z(18.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c(tok(idx::TEXT_STRONG)))
            .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
    };
    let account = row(("acct-sub-me", 0))
        .gap(z(8.))
        .child(avatar(me, 24.))
        .child(
            div()
                .flex_grow(1.)
                .max_w(z(132.))
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .font_weight(FontWeight::NORMAL)
                .child(name),
        )
        .when(H::demo_badge_shown(), |d| d.child(H::demo_badge()))
        .child(svg().path(phoenix_theme::icons::path("circle-check")).size(z(20.)).flex_none().text_color(c(tok(idx::BRAND_500))))
        .on_click(cx.listener(|a, _, w, cx| {
            set_accounts_sub(false, w);
            a.close_overlays();
            cx.notify();
        }));
    let others = app.account_targets().into_iter().map(|user| {
        let id = user.id.0;
        let demo = id == H::demo_account_id();
        row(("acct-sub-other", id))
            .gap(z(8.))
            .child(avatar(Some(&user), 24.))
            .child(div().flex_grow(1.).max_w(z(132.)).min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap().font_weight(FontWeight::NORMAL).child(user.display_name.clone()))
            .when(demo, |d| d.child(H::demo_badge()))
            .on_click(cx.listener(move |a, _, w, cx| {
                set_accounts_sub(false, w);
                a.close_overlays();
                a.switch_account(id, cx);
            }))
    });
    let others: Vec<_> = others.collect();
    let manage = row(("acct-sub-manage", 0)).child(phoenix_i18n::t!("status.manage_accounts")).on_click(cx.listener(|a, _, w, cx| {
        set_accounts_sub(false, w);
        a.open_switch_accounts(cx);
    }));
    div()
        .id("accounts-sub")
        .occlude()
        .min_w(z(188.))
        .p(z(8.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGHER)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow_lg()
        .flex()
        .flex_col()
        .node("menu", || "accounts-submenu".into())
        .on_hover(|h, w, _| {
            if !*h {
                set_accounts_sub(false, w)
            }
        })
        .child(account)
        .children(others)
        .child(div().h(z(1.)).my(z(8.)).bg(c(tok(idx::BORDER_SUBTLE))))
        .child(manage)
}

pub fn debug_open_status_submenu(v: bool) {
    STATUS_SUB.with(|c| c.set(v));
}

pub fn pop_row(id: &'static str, icon: AnyElement, label: AnyElement, trailing: Option<AnyElement>, caret: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .rounded(z(8.))
        .p(z(8.))
        .flex()
        .items_center()
        .gap(z(8.))
        .cursor_pointer()
        .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))
        .hover(|s| s.bg(c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND_HOVER))).text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER))))
        .node("menuitem", move || id.into())
        .child(div().size(z(16.)).flex_none().flex().items_center().justify_center().child(icon))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .justify_between()
                .gap(z(4.))
                .child(div().min_w_0().truncate().text_size(z(14.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).child(label))
                .children(trailing),
        )
        .when(caret, |d| d.child(div().pl(z(8.)).flex_none().child(svg().path(phoenix_theme::icons::path("chevron-right")).size(z(16.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))))
}

pub fn icon(name: &str) -> AnyElement {
    svg().path(phoenix_theme::icons::path(name)).size(z(16.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))).into_any_element()
}

pub fn text(t: SharedString) -> AnyElement {
    div().child(t).into_any_element()
}

pub fn pop_group(rows: Vec<AnyElement>) -> gpui::Div {
    let n = rows.len();
    let mut g = div().rounded(z(8.)).p(z(8.)).bg(c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND))).flex().flex_col();
    for (k, r) in rows.into_iter().enumerate() {
        g = g.child(r);
        if k + 1 < n {
            g = g.child(div().h(z(1.)).mx(z(4.)).my(z(8.)).bg(c(tok(idx::USER_PROFILE_BORDER))));
        }
    }
    g
}

pub fn status_submenu<H: StatusHost>(cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let bg = c(tok(idx::BACKGROUND_SURFACE_HIGHER));
    let mut menu = div()
        .id("status-sub")
        .occlude()
        .w(z(300.))
        .p(z(8.))
        .rounded(z(8.))
        .bg(bg)
        .border(z(phoenix_ui_kit::viewport::hairline_css()))
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow_lg()
        .flex()
        .flex_col()
        .node("menu", || "status-submenu".into())
        .on_hover(|h, w, _| {
            if !*h {
                set_sub(false, w)
            }
        });
    for (k, (p, desc)) in ITEMS.into_iter().enumerate() {
        if k == 1 {
            menu = menu.child(div().h(z(1.)).my(z(8.)).bg(c(tok(idx::BORDER_SUBTLE))));
        }
        menu = menu.child(
            div()
                .id(("status-item", k))
                .p(z(8.))
                .min_h(z(36.))
                .rounded(z(2.))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER)))
                .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .node("menuitem", move || {
                    format!(
                        "status-item-{}",
                        match p {
                            Presence::Online => "online",
                            Presence::Idle => "idle",
                            Presence::Dnd => "dnd",
                            Presence::Offline => "invisible",
                        }
                    )
                })
                .on_click(cx.listener(move |a, _, _, cx| a.set_own_status(p, cx)))
                .child(div().size(z(20.)).mr(z(8.)).flex_none().flex().items_center().justify_center().child(status_dot(p, 10., bg)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(status_label(p))
                        .children(desc.map(|d| {
                            div()
                                .mt(z(2.))
                                .text_size(z(12.))
                                .line_height(z(16.))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(c(tok(idx::TEXT_MUTED)))
                                .child(phoenix_i18n::t!(d))
                        })),
                )
                .when(k > 0, |d| {
                    d.child(
                        div()
                            .ml(z(8.))
                            .size(z(20.))
                            .flex_none()
                            .node("icon", move || format!("status-caret-{k}"))
                            .child(svg().path(phoenix_theme::icons::path("chevron-right")).size(z(20.)).text_color(c(tok(idx::TEXT_MUTED)))),
                    )
                }),
        );
    }
    menu
}
