use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, img, prelude::*};
use gpui_component::input::{InputEvent, InputState};

use phoenix_backend::types::home::{InviteKind, InvitePreview};
use phoenix_backend::types::synced::SyncedSettings;
use phoenix_host::AppHost;
use phoenix_i18n::t;
use phoenix_model::ImageRef;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::{
    avatar::avatar,
    controls::{BtnKind, button, switch},
    guild_icon::guild_icon,
    modal::frame,
    spinner::spinner,
};

use crate::{
    card::{card, close_action, input_box_named},
    fields::clamp_insert,
    nickname::MAX_LEN,
};

pub trait AcceptInviteHost: AppHost {
    fn accept_invite(&mut self, cx: &mut Context<Self>);
    fn edit_join_settings(&mut self, edit: JoinEdit, cx: &mut Context<Self>);
}

const CARD_W: f32 = 440.;
const LARGE_GUILD: u32 = 200;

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

fn icon(p: &InvitePreview) -> AnyElement {
    let src = match p.kind {
        InviteKind::Guild => p.guild_icon.as_ref(),
        _ => p.channel_icon.as_ref().or(p.inviter_avatar.as_ref()),
    };
    match src {
        Some(ImageRef::Url(u)) => img(gpui::ImageSource::from(u.clone())).size(z(64.)).rounded(z(16.)).flex_none().into_any_element(),
        _ => guild_icon(None, &p.guild_name, 64.),
    }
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
    match p.kind {
        InviteKind::Guild => p.guild_name.clone(),
        _ => p.channel_name.clone().filter(|n| !n.is_empty()).or_else(|| p.inviter.clone()).unwrap_or_default(),
    }
}

fn lead(p: &InvitePreview) -> SharedString {
    if p.kind == InviteKind::Guild {
        return t!("invite.accept.invited_to_join");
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
    let me = app.me().display_name.clone();
    let me = if me.is_empty() { app.me().name.clone() } else { me };
    let me = s.join.chosen_nickname(p).map_or(me, |n| SharedString::from(n.to_owned()));
    let header = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(z(8.))
        .w_full()
        .child(icon(p))
        .child(text(16., 20., FontWeight::NORMAL, idx::TEXT_DEFAULT, lead(p)))
        .child(text(24., 30., FontWeight::SEMIBOLD, idx::TEXT_STRONG, name(p)).flex().items_center().justify_center().text_center())
        .when(p.kind == InviteKind::Guild, |d| d.child(counts(p)))
        .when(offers_join_settings(p), |d| d.child(join_settings(app, s, p, cx).mt(z(16.))))
        .when_some(s.error.clone(), |d, e| d.child(text(14., 18., FontWeight::NORMAL, idx::TEXT_FEEDBACK_CRITICAL, e)));
    let label = if p.kind == InviteKind::Guild { t!("invite.accept.accept_as", name = me) } else { t!("invite.accept.accept") };
    let actions = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(z(8.))
        .w_full()
        .child(
            phoenix_ui_kit::a11y::named(button("accept-invite-accept", SharedString::default(), BtnKind::Primary), gpui::Role::Button, {
                let label = label.clone();
                move || label.clone()
            })
                .w_full()
                .gap(z(8.))
                .when(!s.busy, |d| d.child(avatar(Some(app.me()), f32::from(z(16.)))))
                .child(if s.busy { t!("invite.joining") } else { label })
                .on_click(cx.listener(|a, _, _, cx| a.accept_invite(cx))),
        )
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
    let splash = p.splash.clone().filter(|_| p.kind == InviteKind::Guild).zip(splash_width(phoenix_ui_kit::viewport::viewport_w_css()));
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
