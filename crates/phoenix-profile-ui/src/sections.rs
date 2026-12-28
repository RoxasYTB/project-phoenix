use gpui::{AnyElement, Context, Div, FontWeight, Pixels, Point, SharedString, Window, div, img, prelude::*};

use phoenix_backend::types::presence::{Connection, Profile};
use phoenix_backend::types::wishlist::WishItem;
use phoenix_host::AppHost;
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::parts::{mana_button, section_heading};

pub trait SectionsHost: AppHost + phoenix_host::SharedHost {
    fn platform_label(kind: &str) -> &'static str;
    fn wishlist_add_open() -> bool;
    fn open_wishlist_menu(add: bool, pos: Point<Pixels>, window: &mut Window);
}

pub fn format_date(ts: i64) -> SharedString {
    chrono::DateTime::from_timestamp(ts, 0).map(|d| phoenix_i18n::medium_date(d.with_timezone(&chrono::Local).date_naive())).unwrap_or_default().into()
}

pub fn member_since_row<H: SectionsHost>(app: &H, p: &Profile, guild: Option<Id>) -> Div {
    use phoenix_ui_kit::tooltip::Tipped as _;
    div()
        .flex()
        .items_center()
        .gap(z(8.))
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(
                    div()
                        .flex_none()
                        .size(z(16.))
                        .child(gpui::svg().path(phoenix_theme::icons::path("discord-logo")).size_full().text_color(c(tok(idx::TEXT_SUBTLE))))
                        .tip(phoenix_i18n::t!("profile.since_discord")),
                )
                .child(format_date(p.created)),
        )
        .when_some(p.joined, |d, j| {
            let gicon = guild.and_then(|g| app.guild(g)).map(|g| {
                div().flex_none().child(phoenix_ui_kit::guild_icon::guild_icon(Some(&g.icon), &g.name, 16.)).tip(g.name.clone())
            });
            d.child(div().size(z(4.)).rounded_full().bg(c(tok(idx::TEXT_DEFAULT))))
                .child(div().flex().items_center().gap(z(4.)).children(gicon).child(format_date(j)))
        })
}

pub fn member_since_section<H: SectionsHost>(app: &H, p: &Profile, guild: Option<Id>) -> Div {
    div().flex().flex_col().gap(z(8.)).child(section_heading(phoenix_i18n::t!("profile.member_since")).node("heading", || "profile-heading-member-since".into())).child(member_since_row(app, p, guild))
}

pub fn connections_section<H: SectionsHost>(list: &[Connection]) -> Option<Div> {
    (!list.is_empty()).then(|| {
        div().flex().flex_col().gap(z(8.)).child(section_heading(phoenix_i18n::t!("profile.connections"))).child(div().flex().flex_col().gap(z(16.)).children(list.iter().enumerate().map(|(n, a)| {
            let icon = H::connection_icon(&a.kind).map(|(u, _)| img(SharedString::from(u)).size(z(18.)).object_fit(gpui::ObjectFit::Contain));
            let url = a.url.clone();
            div()
                .flex()
                .items_center()
                .gap(z(8.))
                .child({
                    use phoenix_ui_kit::tooltip::Tipped as _;
                    div()
                        .flex_none()
                        .size(z(24.))
                        .rounded(z(8.))
                        .bg(gpui::white())
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(icon)
                        .tip(SharedString::from(H::platform_label(&a.kind).to_string()))
                })
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .id(("profile-connection", n as u64))
                                .flex()
                                .items_center()
                                .gap(z(2.))
                                .when(url.is_some(), |d| d.cursor_pointer())
                                .on_click(move |_, _, cx| {
                                    if let Some(u) = &url {
                                        cx.open_url(u)
                                    }
                                })
                                .child(div().truncate().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(a.name.clone()))
                                .when(a.url.is_some(), |d| d.child(gpui::svg().path(phoenix_theme::icons::path("chat/link")).size(z(16.)).flex_none().text_color(c(tok(idx::TEXT_DEFAULT))))),
                        )
                        .children(a.since.map(|t| {
                            div().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(phoenix_i18n::t!("profile.connection_since", date = format_date(t)))
                        })),
                )
        })))
    })
}

fn wishlist_controls<H: SectionsHost>(owner: bool, cx: &mut Context<H>) -> Div {
    let row = div().flex().items_center().gap(z(8.));
    if !owner {
        return row.child(
            mana_button("profile-wishlist-shop", phoenix_i18n::t!("profile.browse_shop"), false, false)
                .gap(z(4.))
                .child(gpui::svg().path(phoenix_theme::icons::path("shop")).size(z(16.)).flex_none().text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
                .on_click(cx.listener(|a, _, _, cx| a.open_shop(cx))),
        );
    }
    let add_open = H::wishlist_add_open();
    let chevron = if add_open { "close-small" } else { "chevron" };
    let add = mana_button("profile-wishlist-add", phoenix_i18n::t!("wishlist.add_item"), false, false)
        .gap(z(4.))
        .child(gpui::svg().path(phoenix_theme::icons::path(chevron)).size(z(16.)).flex_none().text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
        .on_click(|ev, w, _| H::open_wishlist_menu(true, ev.position(), w));
    let more = mana_button("profile-wishlist-more", SharedString::default(), false, false)
        .min_w(z(32.))
        .w(z(32.))
        .px_0()
        .child(gpui::svg().path(phoenix_theme::icons::path("more-horizontal")).size(z(16.)).text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
        .on_click(|ev, w, _| H::open_wishlist_menu(false, ev.position(), w));
    row.child(add).child(more)
}

pub fn wishlist_panel<H: SectionsHost>(app: &H, uid: Id, items: &[WishItem], cx: &mut Context<H>) -> Div {
    let empty = |t: SharedString| div().ml(z(12.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(t);
    let mut panel = div().flex().flex_col();
    if items.is_empty() {
        panel = panel.child(empty(phoenix_i18n::t!("profile.empty_wishlist")));
    } else {
        panel = panel
            .child(
                div()
                    .h(z(32.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_SUBTLE))).child(phoenix_i18n::t!("profile.wishlist_items", n = items.len())))
                    .child(wishlist_controls(uid == app.me().id, cx)),
            )
            .child(div().py(z(12.)).flex().flex_wrap().gap(z(16.)).children(items.iter().map(|it| {
                div()
                    .size(z(133.))
                    .rounded(z(12.))
                    .overflow_hidden()
                    .bg(c(tok(idx::USER_PROFILE_OVERLAY_BACKGROUND)))
                    .children(it.image.clone().map(|u| img(u).size_full().object_fit(gpui::ObjectFit::Contain)))
            })));
    }
    panel
}

pub fn mutual_row<H: SectionsHost>(
    id: impl Into<gpui::ElementId>,
    icon: AnyElement,
    name: SharedString,
    tag: Option<AnyElement>,
    sub: Option<SharedString>,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .p(z(4.))
        .pr(z(32.))
        .ml(z(12.))
        .my(z(1.))
        .rounded(z(4.))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .child(div().mr(z(10.)).flex_none().child(icon))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c(tok(idx::TEXT_STRONG)))
                                .text_ellipsis()
                                .child(phoenix_ui_kit::emoji_text::label(name, 16.)),
                        )
                        .children(tag),
                )
                .when_some(sub, |d, s| {
                    d.child(
                        div()
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(tok(idx::TEXT_DEFAULT)))
                            .text_ellipsis()
                            .child(s),
                    )
                }),
        )
}
