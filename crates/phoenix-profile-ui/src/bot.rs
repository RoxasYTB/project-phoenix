use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, Pixels, SharedString, Styled, div, prelude::*, px};

use phoenix_host::AppHost;
use phoenix_model::{Id, ImageRef};
use phoenix_theme::{c, generated::idx, tok, z};

pub struct BotIdentity {
    pub display: SharedString,
    pub user_name: Option<SharedString>,
}

pub trait BotHost: AppHost {
    fn bot_identity(&self, uid: Id, guild: Option<Id>) -> BotIdentity;
    fn bot_avatar(&self, uid: Id, guild: Option<Id>, size: f32, ring: f32, ring_color: u32) -> Div;
    fn bot_banner(&self, uid: Id, guild: Option<Id>, h: f32, radius: f32) -> gpui::Stateful<Div>;
    fn bot_tag(&self, uid: Id, guild: Option<Id>) -> Div;
    fn bot_name_label(text: SharedString, font_px: f32) -> AnyElement;
    fn bot_bio(bio: SharedString) -> Div;
    fn bot_roles(&self, guild: Option<Id>, uid: Id, cx: &mut Context<Self>) -> Option<Div>;
    fn bot_member_since(&self, uid: Id, guild: Option<Id>) -> Option<Div>;
    fn bot_streamer_hides_info(&self) -> bool;
    fn bot_mutual_guild(&self, gid: Id) -> Option<(ImageRef, SharedString)>;
    fn open_bot_overflow(uid: Id, guild: Option<Id>, pos: gpui::Point<Pixels>, window: &mut gpui::Window);
    fn bot_message_user(&mut self, uid: Id, cx: &mut Context<Self>);
    fn bot_add_app(&mut self, app_id: u64, window: &mut gpui::Window, cx: &mut Context<Self>);
    fn bot_open_guild(&mut self, gid: Id, cx: &mut Context<Self>);
}

pub const W: f32 = 600.;
pub const BANNER: f32 = 210.;
pub const HEADER_TOP: f32 = 212.;
pub const AVATAR: f32 = 120.;
pub const RING: f32 = 6.;

pub const TAB_BIO: u8 = 0;
pub const TAB_SERVERS: u8 = 1;
pub const TAB_DATA: u8 = 2;

thread_local! {
    static TAB: std::cell::Cell<u8> = const { std::cell::Cell::new(TAB_BIO) };
}

pub fn set_tab(t: u8) {
    TAB.with(|c| c.set(t));
}

pub fn height(vh: f32) -> f32 {
    (vh - 48.).max(220.)
}

pub fn tabs(mutual: usize) -> [(u8, SharedString); 3] {
    let servers = if mutual == 0 { phoenix_i18n::t!("profile.tab_no_mutual_servers") } else { phoenix_i18n::t!("profile.mutual_servers", n = mutual) };
    [(TAB_BIO, phoenix_i18n::t!("profile.bot_bio")), (TAB_SERVERS, servers), (TAB_DATA, phoenix_i18n::t!("profile.bot_data_access"))]
}

pub(crate) fn heading(t: SharedString) -> Div {
    div().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_DEFAULT))).child(t)
}

fn section(t: SharedString, body: impl IntoElement) -> Div {
    div().flex().flex_col().gap(z(8.)).child(heading(t)).child(body)
}

fn secondary(id: impl Into<gpui::ElementId>) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .h(z(32.))
        .min_w(z(32.))
        .flex()
        .items_center()
        .justify_center()
        .gap(z(4.))
        .rounded(z(8.))
        .border_1()
        .border_color(c(tok(idx::CONTROL_SECONDARY_BORDER_DEFAULT)))
        .bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_DEFAULT)))
        .hover(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_HOVER))))
        .active(|s| s.bg(c(tok(idx::CONTROL_SECONDARY_BACKGROUND_ACTIVE))))
        .cursor_pointer()
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT)))
}

pub fn card<H: BotHost>(app: &H, uid: Id, guild: Option<Id>, vp: gpui::Size<Pixels>, cx: &mut Context<H>) -> Div {
    let i = app.bot_identity(uid, guild);
    let prof = app.profile(uid);
    let e = cx.entity();
    let ring = tok(idx::MODAL_BACKGROUND);
    let sel = TAB.with(|c| c.get());
    let mutual = prof.map(|p| p.mutual_guilds).unwrap_or(0);

    let more = {
        let e = e.clone();
        div()
            .id(("bot-profile-more", uid.0))
            .absolute()
            .top(z(12.))
            .right(z(16.))
            .size(z(32.))
            .rounded_full()
            .border_1()
            .border_color(gpui::hsla(0., 0., 1., 0.08))
            .bg(gpui::hsla(0., 0., 0., 0.56))
            .hover(|s| s.bg(gpui::hsla(0., 0., 0., 0.72)))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("profile.more")))
            .child(gpui::svg().path(phoenix_theme::icons::path("more-horizontal")).size(z(16.)).text_color(gpui::white()))
            .on_click(move |ev, w, cx| {
                H::open_bot_overflow(uid, guild, ev.position(), w);
                e.update(cx, |_, cx| cx.notify());
            })
    };

    let message = {
        let e = e.clone();
        secondary(("bot-profile-message", uid.0))
            .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("pe.send_message")))
            .child(gpui::svg().path(phoenix_theme::icons::path("chat")).size(z(16.)).text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
            .on_click(move |_, _, cx| e.update(cx, |a, cx| a.bot_message_user(uid, cx)))
    };
    let add_app = secondary(("bot-profile-add-app", uid.0))
        .px(z(11.))
        .child(gpui::svg().path(phoenix_theme::icons::path("plus")).size(z(16.)).text_color(c(tok(idx::CONTROL_SECONDARY_TEXT_DEFAULT))))
        .child(phoenix_i18n::t!("profile.add_app"))
        .on_click(cx.listener(move |a, _, window, cx| a.bot_add_app(uid.0, window, cx)));

    let header = div()
        .relative()
        .min_h(z(52.))
        .mr(z(16.))
        .flex()
        .justify_end()
        .child(
            div()
                .id(("bot-profile-avatar", uid.0))
                .absolute()
                .left(z(24. - RING))
                .top(z(-68. - RING))
                .when_some(app.user(uid).and_then(|u| crate::header::avatar_viewer(u, i.display.clone())), |d, open| {
                    d.cursor_pointer().tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("profile.view_avatar"))).on_click(open)
                })
                .child(app.bot_avatar(uid, guild, AVATAR, RING, ring)),
        )
        .child(div().pt(z(16.)).flex().items_center().justify_end().gap(z(8.)).child(message).child(add_app));

    let username = i.user_name.clone().map(|u| match prof.and_then(|p| p.discriminator.clone()) {
        Some(d) => SharedString::from(format!("{u}#{d}")),
        None => u,
    });
    let info = div()
        .mx(z(16.))
        .mt(z(16.))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .text_size(z(24.))
                .line_height(z(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(H::bot_name_label(i.display.clone(), 24.))
                .child(app.bot_tag(uid, guild)),
        )
        .children(username.map(|n| div().mt(z(8.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_STRONG))).child(n)));

    let tab = |n: u8, t: SharedString| {
        let on = sel == n;
        div()
            .id(("bot-profile-tab", n as u64))
            .group(SharedString::from(format!("bot-tab-{n}")))
            .relative()
            .h(z(25.))
            .pb(z(16.))
            .mb(z(-1.))
            .flex_none()
            .whitespace_nowrap()
            .text_size(z(14.))
            .line_height(z(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(if on { tok(idx::TEXT_STRONG) } else { tok(idx::TEXT_SUBTLE) }))
            .when(!on, |d| d.cursor_pointer().hover(|s| s.text_color(c(tok(idx::TEXT_STRONG)))))
            .on_click(move |_, window, _| {
                set_tab(n);
                window.refresh();
            })
            .child(t)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(z(2.))
                    .rounded_t(z(2.))
                    .when(on, |d| d.bg(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))))
                    .when(!on, |d| d.group_hover(SharedString::from(format!("bot-tab-{n}")), |s| s.bg(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))))),
            )
    };
    let bar = div()
        .mt(z(16.))
        .px(z(16.))
        .flex()
        .gap(z(32.))
        .border_b_1()
        .border_color(c(tok(idx::USER_PROFILE_BORDER)))
        .children(tabs(mutual).into_iter().map(|(n, t)| tab(n, t)));

    let mut panel = div().flex().flex_col().gap(z(20.)).p(z(16.));
    match sel {
        TAB_SERVERS => {
            let ids = prof.map(|p| p.mutual_guild_ids.clone()).unwrap_or_default();
            panel = panel.p(z(12.)).gap(z(0.));
            if ids.is_empty() {
                panel = panel.child(div().p(z(4.)).text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_MUTED))).child(phoenix_i18n::t!("profile.bot_no_mutual_servers")));
            }
            for gid in ids {
                let Some((icon, name)) = app.bot_mutual_guild(gid) else { continue };
                let e3 = e.clone();
                panel = panel.child(
                    div()
                        .id(("bot-mutual-guild", gid.0))
                        .h(z(48.))
                        .p(z(4.))
                        .flex()
                        .items_center()
                        .gap(z(10.))
                        .rounded(z(4.))
                        .cursor_pointer()
                        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                        .child(phoenix_ui_kit::guild_icon::guild_icon(Some(&icon), &name, 40.))
                        .child(div().min_w_0().truncate().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_DEFAULT))).child(name.clone()))
                        .on_click(move |_, _, cx| {
                            e3.update(cx, |a, cx| a.bot_open_guild(gid, cx))
                        }),
                );
            }
        }
        TAB_DATA => {
            panel = panel.child(div().text_size(z(12.)).line_height(z(16.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(phoenix_i18n::t!("profile.bot_data_access_text")));
        }
        _ => {
            if let Some(p) = prof.filter(|p| !p.bio.is_empty()) {
                panel = panel.child(H::bot_bio(p.bio.clone()));
            }
            panel = panel.children(app.bot_roles(guild, uid, cx));
            if let Some(row) = app.bot_member_since(uid, guild) {
                panel = panel.child(section(phoenix_i18n::t!("profile.created_on"), row));
            }
            if crate::note::shown(crate::note::Surface::FullProfile, false, false, app.bot_streamer_hides_info()) {
                let note = prof.map(|p| p.note.clone()).unwrap_or_default();
                panel = panel.child(section(
                    phoenix_i18n::t!("profile.note_title"),
                    crate::note::modal_note(note, uid, crate::note::NoteLook::Bot, cx),
                ));
            }
        }
    }

    let h = height(f32::from(vp.height));
    div()
        .relative()
        .w(px(W))
        .h(px(h))
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(z(12.))
        .bg(c(tok(idx::MODAL_BACKGROUND)))
        .shadow_lg()
        .child(app.bot_banner(uid, guild, BANNER, 12.).border_b_0())
        .child(div().h(z(HEADER_TOP - BANNER)).flex_none())
        .child(header)
        .child(more)
        .child(info)
        .child(
            div()
                .mt(z(12.))
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(bar)
                .child(div().id(("bot-profile-panel", uid.0)).flex_1().min_h_0().overflow_y_scroll().child(panel)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bot_modal_uses_the_client_layout() {
        assert_eq!(height(788.), 740.);
        assert_eq!(height(100.), 220.);
        let t = tabs(1);
        assert_eq!(t[0].0, TAB_BIO);
        assert_eq!(t[1].1, phoenix_i18n::t!("profile.mutual_servers", n = 1));
        assert_eq!(tabs(0)[1].1, phoenix_i18n::t!("profile.tab_no_mutual_servers"));
    }
}
