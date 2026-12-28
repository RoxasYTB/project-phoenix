use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*};
use gpui_component::input::{InputEvent, InputState};

use phoenix_backend::types::home::{InviteApp, InviteKind, InvitePreview, InviteRole};
use phoenix_backend::types::synced::SyncedSettings;
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::ImageRef;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::{
    avatar::{avatar, avatar_ref},
    controls::{BtnKind, button, switch},
    guild_badge::{self, Kind},
    guild_icon::guild_icon,
    modal::frame,
    spinner::spinner,
};

use crate::{
    card::{card, close_action, input_box_named, strong_marked},
    fields::clamp_insert,
    nickname::MAX_LEN,
};

pub trait AcceptInviteHost: AppHost {
    fn accept_invite(&mut self, cx: &mut Context<Self>);
    fn guild_cap_reached(&self, p: &InvitePreview) -> bool;
    fn edit_join_settings(&mut self, edit: JoinEdit, cx: &mut Context<Self>);
}

const CARD_W: f32 = 440.;
const LARGE_GUILD: u32 = 200;
const GUILD_CAP: usize = 100;
const STAFF_FLAG: u64 = 1;
const STREAM_TARGET: u8 = 1;
const APPLICATION_TARGET: u8 = 2;
const STUDENT_HUB_GUILD: u64 = 884924873015689226;
const GUILD_CAP_ART: &str = "https://cdn.discordapp.com/assets/content/e79d4cfdd618a7a39abcd4d48afd7b216dab54ca862f39d293270af910e517e7.png";

pub fn at_guild_cap(p: &InvitePreview, guilds: usize, nitro: bool, user_flags: u64) -> bool {
    p.guild.is_some() && over_guild_cap(guilds, nitro, user_flags)
}

pub fn over_guild_cap(guilds: usize, nitro: bool, user_flags: u64) -> bool {
    guilds >= GUILD_CAP && !nitro && user_flags & STAFF_FLAG == 0
}

pub fn application(p: &InvitePreview) -> Option<&InviteApp> {
    p.target_application.as_ref().filter(|_| p.kind == InviteKind::Guild)
}

pub fn headline(p: &InvitePreview, error: Option<&SharedString>) -> (SharedString, SharedString) {
    match error {
        Some(e) => (t!("invite.accept.whoops"), e.clone()),
        None if p.kind == InviteKind::Friend => (SharedString::default(), t!("invite.accept.friend_title", name = p.inviter.clone().unwrap_or_default())),
        None => (lead(p), name(p)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Flower(Kind),
    Hub { verified: bool },
}

pub fn badge(features: &[String]) -> Option<Badge> {
    let has = |f: &str| features.iter().any(|x| x == f);
    let kind = guild_badge::kind(features);
    if kind != Kind::Staff && has("HUB") {
        return Some(Badge::Hub { verified: has("VERIFIED") });
    }
    Some(kind).filter(|k| matches!(k, Kind::Staff | Kind::Verified | Kind::VerifiedAndPartnered | Kind::Partnered)).map(Badge::Flower)
}

fn badge_label(badge: Badge) -> SharedString {
    match badge {
        Badge::Hub { verified: true } => t!("invite.accept.badge_verified_hub"),
        Badge::Hub { verified: false } => t!("invite.accept.badge_hub"),
        Badge::Flower(Kind::Staff) => t!("invite.accept.badge_staff"),
        Badge::Flower(Kind::Verified) => t!("invite.accept.badge_verified"),
        Badge::Flower(Kind::Partnered) => t!("invite.accept.badge_partnered"),
        Badge::Flower(_) => t!("invite.accept.badge_verified_partnered"),
    }
}

fn badge_element(badge: Badge) -> Option<gpui::Stateful<gpui::Div>> {
    let art = match badge {
        Badge::Flower(kind) => guild_badge::element(kind, false, f32::from(z(16.)))?,
        Badge::Hub { .. } => gpui::svg().path(phoenix_theme::icons::path("server/hub")).size(z(16.)).text_color(c(tok(idx::TEXT_STRONG))).into_any_element(),
    };
    Some(div().id("accept-invite-badge").flex_none().child(art).tooltip(phoenix_ui_kit::tooltip::tip(badge_label(badge))))
}

pub fn friend_note(p: &InvitePreview) -> Option<SharedString> {
    let name = p.inviter.clone().filter(|_| p.kind == InviteKind::Friend)?;
    Some(t!("invite.accept.friend_note", name = name))
}

pub fn shows_counts(p: &InvitePreview) -> bool {
    match p.kind {
        InviteKind::Guild => application(p).is_none() && p.guild.is_none_or(|g| g.0 != STUDENT_HUB_GUILD),
        InviteKind::GroupDm => p.members > 0,
        InviteKind::Friend => false,
    }
}

pub fn render_guild_cap<H: AppHost>(cx: &mut Context<H>) -> AnyElement {
    let art = img(GUILD_CAP_ART).w_full().h(z(160.)).object_fit(gpui::ObjectFit::Contain).into_any_element();
    let footer = button("guild-cap-get-nitro", t!("invite.accept.get_nitro"), BtnKind::Primary).on_click(cx.listener(|a, _, _, cx| {
        a.close_modal(cx);
        a.open_nitro_home(cx);
    }));
    card(440., t!("invite.accept.cap_title"), Some(t!("invite.accept.cap_body")), art, Some(footer.into_any_element()), cx)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinEdit {
    Toggle,
    AllowDms(bool),
    ShowActivity(bool),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JoinSettings {
    pub nickname: String,
    pub open: bool,
    pub allow_dms: Option<bool>,
    pub show_activity: Option<bool>,
}

impl JoinSettings {
    pub fn apply(&mut self, edit: JoinEdit) {
        match edit {
            JoinEdit::Toggle => self.open = !self.open,
            JoinEdit::AllowDms(v) => self.allow_dms = Some(v),
            JoinEdit::ShowActivity(v) => self.show_activity = Some(v),
        }
    }

    pub fn values(&self, allow_server_dms: bool, activity_where: usize, members: u32) -> (bool, bool) {
        let shown = match activity_where {
            0 => true,
            1 => members <= LARGE_GUILD,
            _ => false,
        };
        (self.allow_dms.unwrap_or(allow_server_dms), self.show_activity.unwrap_or(shown))
    }

    pub fn writes(&self, synced: &SyncedSettings, members: u32) -> (Option<bool>, Option<bool>) {
        if !synced.loaded {
            return (self.allow_dms, self.show_activity);
        }
        let (dms, activity) = self.values(synced.allow_server_dms, synced.pick("act-where"), members);
        (Some(dms), if synced.partial { self.show_activity } else { Some(activity) })
    }

    pub fn chosen_nickname(&self, p: &InvitePreview) -> Option<&str> {
        Some(self.nickname.trim()).filter(|n| !n.is_empty() && offers_join_settings(p) && p.nickname_changeable)
    }
}

pub fn splash_width(viewport: f32) -> Option<f32> {
    if viewport <= 720. {
        None
    } else if viewport <= 940. {
        Some(300.)
    } else {
        Some(520.)
    }
}

pub fn offers_join_settings(p: &InvitePreview) -> bool {
    p.kind == InviteKind::Guild && !p.guest
}

pub fn offers_activity_switch(synced: &SyncedSettings) -> bool {
    synced.flag("act-share")
}

pub struct State {
    pub code: String,
    pub invite: Option<Result<InvitePreview, ()>>,
    pub busy: bool,
    pub error: Option<SharedString>,
    pub join: JoinSettings,
    pub nickname_input: Option<Entity<InputState>>,
    pub nickname_limit: Option<gpui::Subscription>,
}

pub fn prepare<H: AcceptInviteHost>(s: &mut State, window: &mut Window, cx: &mut Context<H>, edit: fn(String)) {
    let wanted = s.join.open && matches!(&s.invite, Some(Ok(p)) if p.nickname_changeable && offers_join_settings(p));
    if !wanted || s.nickname_input.is_some() {
        return;
    }
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("invite.join.nickname_placeholder")));
    let mut last = String::new();
    s.nickname_limit = Some(cx.subscribe_in(&input, window, move |_, st, ev: &InputEvent, window, cx| {
        if !matches!(ev, InputEvent::Change) {
            return;
        }
        let now = st.read(cx).value().to_string();
        match clamp_insert(&last, &now, MAX_LEN) {
            Some((text, cursor)) => {
                st.update(cx, |s, cx| {
                    s.set_value(text.clone(), window, cx);
                    s.set_selected_range(cursor..cursor, cx);
                });
                last = text;
            }
            None => last = now,
        }
        edit(last.clone());
        cx.notify();
    }));
    s.nickname_input = Some(input);
}

fn text(size: f32, lh: f32, weight: FontWeight, col: usize, s: impl Into<SharedString>) -> gpui::Div {
    div().text_size(z(size)).line_height(z(lh)).font_weight(weight).text_color(c(tok(col))).child(s.into())
}

fn picture(src: Option<&ImageRef>, name: &str, size: f32, radius: f32) -> AnyElement {
    match src {
        Some(ImageRef::Url(u)) => img(gpui::ImageSource::from(u.clone())).size(z(size)).rounded(z(radius)).flex_none().into_any_element(),
        _ => guild_icon(None, name, size),
    }
}

fn icon(p: &InvitePreview) -> AnyElement {
    if let Some(a) = application(p) {
        return picture(a.icon.as_ref(), &a.name, 100., 16.);
    }
    if p.kind == InviteKind::Guild {
        return picture(p.guild_icon.as_ref(), &p.guild_name, 64., 16.);
    }
    let fallback = ImageRef::Default((p.inviter_id.map_or(0, |i| i.0 >> 22) % 6) as u8);
    avatar_ref(p.inviter_avatar.clone().unwrap_or(fallback), f32::from(z(80.)))
}

fn pill(dot: usize, label: SharedString) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .child(div().size(z(10.)).mr(z(4.)).rounded_full().bg(c(tok(dot))))
        .child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, label).whitespace_nowrap())
}

fn counts(p: &InvitePreview) -> gpui::Div {
    div()
        .flex()
        .justify_center()
        .when(p.online > 0, |d| {
            d.child(pill(idx::ICON_FEEDBACK_POSITIVE, t!("invite.online", n = p.online)).mr(z(16.)))
        })
        .child(pill(idx::TEXT_DEFAULT, t!("invite.members", n = p.members)))
}

fn name(p: &InvitePreview) -> SharedString {
    if let Some(a) = application(p) {
        return a.name.clone();
    }
    match p.kind {
        InviteKind::Guild => p.guild_name.clone(),
        _ => p.channel_name.clone().filter(|n| !n.is_empty()).or_else(|| p.inviter.clone()).unwrap_or_default(),
    }
}

fn lead(p: &InvitePreview) -> SharedString {
    if p.kind == InviteKind::Guild {
        return match (p.target_type, &p.target_user) {
            (Some(STREAM_TARGET), Some(u)) => t!("invite.accept.stream", name = u.name),
            (Some(APPLICATION_TARGET), _) if application(p).is_some() => t!("invite.accept.play"),
            _ => t!("invite.accept.invited_to_join"),
        };
    }
    let unnamed_group = p.kind == InviteKind::GroupDm && p.channel_name.as_ref().is_none_or(|n| n.is_empty());
    match &p.inviter {
        _ if unnamed_group => t!("invite.accept.invited_group"),
        Some(i) => t!("invite.invited_you", i = i),
        None => t!("invite.accept.invited_to_join"),
    }
}

fn invalid<H: AcceptInviteHost>(cx: &mut Context<H>) -> AnyElement {
    let close = close_action(cx);
    let footer = button("accept-invite-got-it", t!("invite.accept.got_it"), BtnKind::Primary).on_click(move |_, w, cx| close(w, cx));
    card(
        440.,
        t!("invite.accept.invalid"),
        Some(t!("invite.accept.invalid_sub")),
        div().into_any_element(),
        Some(footer.into_any_element()),
        cx,
    )
}

fn separator() -> gpui::Div {
    div().h(z(1.)).w_full().bg(c(tok(idx::BORDER_SUBTLE)))
}

fn join_row<H: AcceptInviteHost>(id: &'static str, label: SharedString, on: bool, edit: fn(bool) -> JoinEdit, cx: &mut Context<H>) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(z(12.))
        .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT, label.clone()))
        .child(phoenix_ui_kit::a11y::switch(switch(id, on), label, on).on_click(cx.listener(move |a, _, _, cx| a.edit_join_settings(edit(!on), cx))))
}

fn join_settings<H: AcceptInviteHost>(app: &H, s: &State, p: &InvitePreview, cx: &mut Context<H>) -> gpui::Div {
    let open = s.join.open;
    let synced = app.synced();
    let (dms, activity) = s.join.values(synced.allow_server_dms, synced.pick("act-where"), p.members);
    let share = offers_activity_switch(synced);
    let header = div()
        .id("accept-invite-settings")
        .flex()
        .items_center()
        .gap(z(12.))
        .p(z(12.))
        .rounded_t(z(8.))
        .when(!open, |d| d.rounded_b(z(8.)))
        .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
        .cursor_pointer()
        .child(
            div()
                .size(z(36.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(z(4.))
                .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
                .child(gpui::svg().path(phoenix_theme::icons::path("gear")).size(z(18.)).text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT)))),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(z(2.))
                .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT, t!("invite.join.settings")))
                .child(text(12., 16., FontWeight::MEDIUM, idx::TEXT_SUBTLE, t!("invite.join.settings_sub"))),
        )
        .child(gpui::svg().path(phoenix_theme::icons::path(if open { "chevron" } else { "chevron-right" })).size(z(20.)).flex_none().text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))))
        .a11y_button(|| t!("invite.join.settings"))
        .on_click(cx.listener(|a, _, _, cx| a.edit_join_settings(JoinEdit::Toggle, cx)));
    div().w_full().flex().flex_col().text_left().child(header).when(open, |d| {
        d.child(
            div()
                .flex()
                .flex_col()
                .gap(z(12.))
                .p(z(12.))
                .rounded_b(z(8.))
                .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
                .when_some(s.nickname_input.as_ref().filter(|_| p.nickname_changeable), |d, i| {
                    let label = t!("invite.join.nickname");
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(z(4.))
                            .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT, label.clone()))
                            .child(input_box_named(i, Some(label))),
                    )
                    .child(separator())
                })
                .child(join_row("accept-invite-dms", t!("invite.join.allow_dms"), dms, JoinEdit::AllowDms, cx))
                .when(share, |d| d.child(separator()).child(join_row("accept-invite-activity", t!("invite.join.show_activity"), activity, JoinEdit::ShowActivity, cx))),
        )
    })
}

fn title_row(p: &InvitePreview, title: SharedString) -> gpui::Div {
    let badge = badge(&p.features).filter(|_| p.kind == InviteKind::Guild).and_then(badge_element);
    let group = p.channel_icon.as_ref().filter(|_| p.kind == InviteKind::GroupDm && p.channel_name.as_ref().is_some_and(|n| !n.is_empty()));
    div()
        .flex()
        .items_center()
        .justify_center()
        .max_w_full()
        .when_some(badge, |d, b| d.child(div().mr(z(6.)).child(b)))
        .when_some(group, |d, i| d.child(div().mr(z(8.)).child(avatar_ref(i.clone(), f32::from(z(32.))))))
        .child(text(24., 30., FontWeight::SEMIBOLD, idx::TEXT_STRONG, title).min_w_0().text_center())
}

fn application_guild(p: &InvitePreview) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, t!("invite.accept.app_in")).my(z(4.)))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(z(8.))
                .child(picture(p.guild_icon.as_ref(), &p.guild_name, 30., 10.))
                .child(text(18., 22., FontWeight::NORMAL, idx::TEXT_STRONG, p.guild_name.clone())),
        )
}

fn roles(list: &[InviteRole]) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(z(4.))
        .w_full()
        .child(text(14., 18., FontWeight::SEMIBOLD, idx::TEXT_DEFAULT, t!("invite.accept.roles")))
        .child(div().flex().flex_wrap().justify_center().gap(z(4.)).w_full().px(z(16.)).children(list.iter().map(|r| {
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .h(z(24.))
                .p(z(4.))
                .rounded(z(4.))
                .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
                .child(div().size(z(12.)).flex_none().rounded_full().bg(c(r.color.unwrap_or_else(|| tok(idx::TEXT_MUTED)))))
                .child(text(14., 18., FontWeight::MEDIUM, idx::INTERACTIVE_TEXT_ACTIVE, r.name.clone()))
        })))
}

fn upsell<H: AcceptInviteHost>(cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    div()
        .id("accept-invite-get-nitro")
        .flex()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap(z(8.))
        .w_full()
        .p(z(16.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_MOD_SUBTLE)))
        .cursor_pointer()
        .child(gpui::svg().path(phoenix_theme::icons::path("nitro")).size(z(20.)).flex_none().text_color(c(tok(idx::PREMIUM_TIER_2_PINK))))
        .child(text(14., 18., FontWeight::MEDIUM, idx::TEXT_DEFAULT, t!("invite.accept.server_limit_upsell")).text_center())
        .child(text(14., 18., FontWeight::SEMIBOLD, idx::TEXT_LINK, t!("invite.accept.get_nitro")))
        .a11y_button(|| t!("invite.accept.get_nitro"))
        .on_click(cx.listener(|a, _, _, cx| {
            a.close_modal(cx);
            a.open_nitro_home(cx);
        }))
}

fn application_buttons<H: AcceptInviteHost>(busy: bool, cx: &mut Context<H>) -> gpui::Div {
    let play = if busy { t!("invite.joining") } else { t!("invite.accept.play_button") };
    div()
        .flex()
        .gap(z(8.))
        .w_full()
        .child(button("accept-invite-spectate", t!("invite.accept.spectate"), BtnKind::Secondary).flex_1().on_click(cx.listener(|a, _, _, cx| a.accept_invite(cx))))
        .child(button("accept-invite-play", play, BtnKind::Primary).flex_1().on_click(cx.listener(|a, _, _, cx| a.accept_invite(cx))))
}

fn accept_button<H: AcceptInviteHost>(app: &H, s: &State, p: &InvitePreview, capped: bool, cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    let me = app.me().display_name.clone();
    let me = if me.is_empty() { app.me().name.clone() } else { me };
    let me = s.join.chosen_nickname(p).map_or(me, |n| SharedString::from(n.to_owned()));
    let label = if capped {
        t!("invite.accept.server_limit")
    } else if p.kind == InviteKind::Guild {
        t!("invite.accept.accept_as", name = me)
    } else {
        t!("invite.accept.accept")
    };
    phoenix_ui_kit::a11y::named(button("accept-invite-accept", SharedString::default(), BtnKind::Primary), gpui::Role::Button, {
        let label = label.clone();
        move || label.clone()
    })
    .w_full()
    .gap(z(8.))
    .when(!s.busy && !capped, |d| d.child(avatar(Some(app.me()), f32::from(z(16.)))))
    .child(if s.busy { t!("invite.joining") } else { label })
    .when(capped, |d| d.opacity(0.5).cursor_not_allowed())
    .when(!capped, |d| d.on_click(cx.listener(|a, _, _, cx| a.accept_invite(cx))))
}

fn root<H: AcceptInviteHost>(body: gpui::Div, cx: &mut Context<H>) -> AnyElement {
    wide_root(CARD_W, body, cx)
}

fn wide_root<H: AcceptInviteHost>(width: f32, body: gpui::Div, cx: &mut Context<H>) -> AnyElement {
    let el = div()
        .relative()
        .w(z(width))
        .overflow_hidden()
        .rounded(z(12.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.24),
            offset: gpui::point(z(0.), z(12.)),
            blur_radius: z(24.),
            spread_radius: z(0.),
            inset: false,
        }])
        .child(body);
    frame("accept-invite-backdrop", close_action(cx), el)
}

pub fn render<H: AcceptInviteHost>(app: &H, s: &State, cx: &mut Context<H>) -> AnyElement {
    let p = match &s.invite {
        None => return root(div().h(z(200.)).flex().items_center().justify_center().child(spinner()), cx),
        Some(Err(())) => return invalid(cx),
        Some(Ok(p)) => p,
    };
    let (lead, title) = headline(p, s.error.as_ref());
    let app_invite = application(p).is_some();
    let capped = app.guild_cap_reached(p);
    let header = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(z(8.))
        .w_full()
        .child(icon(p))
        .when(!lead.is_empty(), |d| d.child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, lead).text_center()))
        .child(if s.error.is_some() { text(24., 30., FontWeight::SEMIBOLD, idx::TEXT_STRONG, title).w_full().text_center() } else { title_row(p, title) })
        .when_some(friend_note(p).filter(|_| s.error.is_none()), |d, note| {
            d.child(div().w_full().mt(z(-4.)).text_center().text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(strong_marked(&note)))
        })
        .when(app_invite, |d| d.child(application_guild(p)))
        .when(shows_counts(p), |d| d.child(counts(p)))
        .when(p.kind == InviteKind::Guild && !p.roles.is_empty(), |d| d.child(roles(&p.roles).mt(z(16.))))
        .when(offers_join_settings(p), |d| d.child(join_settings(app, s, p, cx).mt(z(16.))));
    let actions = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(z(8.))
        .w_full()
        .when(capped, |d| d.child(upsell(cx)))
        .map(|d| if app_invite { d.child(application_buttons(s.busy, cx)) } else { d.child(accept_button(app, s, p, capped, cx)) })
        .child(
            div()
                .id("accept-invite-no-thanks")
                .cursor_pointer()
                .px(z(8.))
                .py(z(2.))
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_MUTED)))
                .hover(|d| d.text_color(c(tok(idx::TEXT_DEFAULT))).underline())
                .child(t!("invite.accept.no_thanks"))
                .a11y_button(|| t!("invite.accept.no_thanks"))
                .on_click(cx.listener(|a, _, _, cx| a.close_modal(cx))),
        );
    let content = div().min_h(z(340.)).px(z(24.)).pt(z(48.)).pb(z(24.)).flex().flex_col().justify_between().gap(z(48.)).child(header).child(actions);
    let art = match application(p) {
        Some(a) => a.cover.clone(),
        None => p.splash.clone().filter(|_| p.kind == InviteKind::Guild),
    };
    let splash = art.zip(splash_width(phoenix_ui_kit::viewport::viewport_w_css()));
    match splash {
        None => root(content, cx),
        Some((url, w)) => wide_root(
            CARD_W + w,
            div()
                .flex()
                .child(content.w(z(CARD_W)).flex_none())
                .child(div().relative().w(z(w)).flex_none().child(img(url).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover))),
            cx,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::types::home::InviteUser;
    use phoenix_model::Id;

    fn guild_invite() -> InvitePreview {
        InvitePreview { kind: InviteKind::Guild, guild: Some(Id(1)), guild_name: "G".into(), ..Default::default() }
    }

    #[test]
    fn title_follows_the_invite_target() {
        let base = guild_invite();
        assert_eq!(headline(&base, None), (t!("invite.accept.invited_to_join"), "G".into()));
        let stream = InvitePreview { target_type: Some(1), target_user: Some(InviteUser { name: "Live".into(), ..Default::default() }), ..base.clone() };
        assert_eq!(headline(&stream, None), (t!("invite.accept.stream", name = "Live"), "G".into()));
        assert!(headline(&stream, None).0.contains("Live"));
        let play = InvitePreview { target_type: Some(2), target_application: Some(InviteApp { name: "Poker".into(), ..Default::default() }), ..base.clone() };
        assert_eq!(headline(&play, None), (t!("invite.accept.play"), "Poker".into()));
    }

    #[test]
    fn an_error_takes_the_place_of_the_title() {
        let error = SharedString::from("Maximum number of guilds reached");
        assert_eq!(headline(&guild_invite(), Some(&error)), (t!("invite.accept.whoops"), error.clone()));
    }

    #[test]
    fn guild_cap_spares_nitro_and_staff() {
        let p = guild_invite();
        assert!(at_guild_cap(&p, 100, false, 0));
        assert!(!at_guild_cap(&p, 99, false, 0));
        assert!(!at_guild_cap(&p, 100, true, 0));
        assert!(!at_guild_cap(&p, 100, false, 1));
        assert!(!at_guild_cap(&InvitePreview { guild: None, ..p }, 100, false, 0));
    }

    #[test]
    fn badge_only_for_official_server_kinds() {
        let f = |v: &[&str]| badge(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(f(&["VERIFIED"]), Some(Badge::Flower(Kind::Verified)));
        assert_eq!(f(&["PARTNERED"]), Some(Badge::Flower(Kind::Partnered)));
        assert_eq!(f(&["HUB"]), Some(Badge::Hub { verified: false }));
        assert_eq!(f(&["VERIFIED", "HUB"]), Some(Badge::Hub { verified: true }));
        assert_eq!(f(&["INTERNAL_EMPLOYEE_ONLY", "HUB"]), Some(Badge::Flower(Kind::Staff)));
        assert_eq!(f(&["COMMUNITY"]), None);
    }

    #[test]
    fn a_friend_invite_has_its_own_title_and_note() {
        let p = InvitePreview { kind: InviteKind::Friend, inviter: Some("Alice".into()), ..Default::default() };
        let (lead, title) = headline(&p, None);
        assert!(lead.is_empty());
        assert_eq!(title, t!("invite.accept.friend_title", name = "Alice"));
        assert!(friend_note(&p).is_some_and(|n| n.contains("**Alice**")));
        assert!(friend_note(&guild_invite()).is_none());
    }

    #[test]
    fn member_counts_follow_the_invite_kind() {
        assert!(shows_counts(&guild_invite()));
        assert!(!shows_counts(&InvitePreview { guild: Some(Id(884924873015689226)), ..guild_invite() }));
        assert!(shows_counts(&InvitePreview { kind: InviteKind::GroupDm, members: 4, ..Default::default() }));
        assert!(!shows_counts(&InvitePreview { kind: InviteKind::GroupDm, ..Default::default() }));
        assert!(!shows_counts(&InvitePreview { kind: InviteKind::Friend, members: 4, ..Default::default() }));
    }

    #[test]
    fn join_settings_follow_the_client_defaults_until_edited() {
        let mut j = JoinSettings::default();
        assert_eq!([0, 1, 2].map(|w| j.values(false, w, 200)), [(false, true), (false, true), (false, false)]);
        assert_eq!([0, 1, 2].map(|w| j.values(true, w, 201)), [(true, true), (true, false), (true, false)]);
        j.apply(JoinEdit::Toggle);
        j.apply(JoinEdit::AllowDms(false));
        j.apply(JoinEdit::ShowActivity(true));
        assert!(j.open);
        assert_eq!(j.values(true, 2, 500), (false, true));
    }

    #[test]
    fn unloaded_settings_only_write_the_switches_the_user_touched() {
        let mut j = JoinSettings::default();
        let mut synced = SyncedSettings::default();
        assert_eq!(j.writes(&synced, 10), (None, None));
        j.apply(JoinEdit::AllowDms(false));
        assert_eq!(j.writes(&synced, 10), (Some(false), None));
        synced.loaded = true;
        assert_eq!(j.writes(&synced, 10), (Some(false), Some(true)));
        synced.partial = true;
        assert_eq!(j.writes(&synced, 10), (Some(false), None));
        j.apply(JoinEdit::ShowActivity(false));
        assert_eq!(j.writes(&synced, 10), (Some(false), Some(false)));
    }

    #[test]
    fn activity_switch_follows_the_current_game_setting() {
        let mut synced = SyncedSettings::default();
        assert!(offers_activity_switch(&synced));
        synced.proto.insert("act-share", phoenix_backend::types::synced_map::bool_wire(&synced.proto, "act-share", false));
        assert!(!offers_activity_switch(&synced));
    }

    #[test]
    fn nickname_counts_only_when_the_invite_allows_it() {
        let j = JoinSettings { nickname: " Al ".into(), ..Default::default() };
        let allowed = InvitePreview { kind: InviteKind::Guild, nickname_changeable: true, ..Default::default() };
        assert_eq!(j.chosen_nickname(&allowed), Some("Al"));
        assert_eq!(j.chosen_nickname(&InvitePreview { nickname_changeable: false, ..allowed.clone() }), None);
        assert_eq!(j.chosen_nickname(&InvitePreview { guest: true, ..allowed.clone() }), None);
        assert_eq!(JoinSettings::default().chosen_nickname(&allowed), None);
    }

    #[test]
    fn splash_narrows_then_hides_like_the_client() {
        assert_eq!([1200., 941., 940., 721., 720.].map(splash_width), [Some(520.), Some(520.), Some(300.), Some(300.), None]);
        assert!(offers_join_settings(&InvitePreview { kind: InviteKind::Guild, ..Default::default() }));
        assert!(!offers_join_settings(&InvitePreview { kind: InviteKind::Guild, guest: true, ..Default::default() }));
        assert!(!offers_join_settings(&InvitePreview { kind: InviteKind::GroupDm, ..Default::default() }));
    }
}
