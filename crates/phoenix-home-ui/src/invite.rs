use phoenix_backend::types::account::age_may_block;
use phoenix_ui_kit::a11y::A11yExt as _;
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*,
};
use phoenix_api::rest::experiments::{GUEST_VOICE_INVITES, GuildTraits, guild_experiment};
use phoenix_backend::backend::Backend;
use phoenix_backend::perms::{ADMINISTRATOR, CONNECT, CREATE_INSTANT_INVITE, MANAGE_ROLES, VIEW_CHANNEL};
use phoenix_backend::types::home::{InvitePreview, InviteSettings, NavReply, NavRequest, RelationshipKind};
use phoenix_i18n::t;
use phoenix_model::{ChannelKind, Id, Role};
use phoenix_theme::{Palette, c, ca, generated::idx, icons, tok, z};
use phoenix_ui_kit::controls::{self, BtnKind};
use phoenix_ui_kit::tag::Tag as _;

use crate::{
    host::FriendsHost,
    requests::invite::invite_code,
    state::{InviteDialog, InviteField, Overlay},
};

pub use phoenix_ui_kit::guild_icon::guild_icon;

pub trait InviteHost: FriendsHost {
    fn open_add_server(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn guild_channel_ids(&self, guild: Id) -> &[Id];
    fn record_invite(&mut self, guild: Id);
    fn is_lurking(guild: Id) -> bool;
    fn finish_lurking(&mut self, guild: Id, cx: &mut Context<Self>);
    fn guild_removed(&mut self, guild: Id, cx: &mut Context<Self>);
    fn hides_invites(&self) -> bool;
    fn can_grant_role(&self, guild: Id, role: &Role) -> bool;
    fn show_age_refusal(&mut self, error: &str);
    fn render_join_server(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement;
    fn render_guild_template(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement;
}

pub fn open_join_server<H: InviteHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    app.open_add_server(window, cx);
}

pub fn preview_invite<H: InviteHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(input) = &app.nav().invite_input else { return };
    let code = invite_code(&input.read(cx).value());
    if code == app.nav().invite_code {
        return;
    }
    let nav = app.nav_mut();
    nav.invite_code = code.clone();
    nav.invite_preview = None;
    let Some(code) = code else {
        cx.notify();
        return;
    };
    app.nav_request(NavRequest::FetchInvite(code.clone()), cx, move |this, res, _| {
        if this.nav().invite_code.as_deref() != Some(code.as_str()) {
            return;
        }
        this.nav_mut().invite_preview = Some(match res {
            Ok(NavReply::Invite(p)) => Ok(*p),
            Ok(_) => Err(t!("invite.invalid")),
            Err(_) => Err(t!("invite.invalid")),
        });
    });
}

fn has_guild<H: InviteHost>(app: &H, guild: Id) -> bool {
    app.guilds().iter().any(|x| x.id == guild)
}

pub fn join_invite<H: InviteHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(code) = app.nav().invite_code.clone() else {
        app.nav_mut().invite_preview = Some(Err(t!("invite.enter_valid")));
        cx.notify();
        return;
    };
    if let Some(Ok(p)) = &app.nav().invite_preview
        && let Some(g) = p.guild
        && has_guild(app, g)
    {
        app.close_overlay(cx);
        app.select_guild(Some(g), cx);
        return;
    }
    let nsfw_level = app.nav().invite_preview.as_ref().and_then(|p| p.as_ref().ok()).map_or(0, |p| p.nsfw_level);
    app.nav_mut().busy = true;
    app.nav_request(NavRequest::AcceptInvite(code, "Join Guild"), cx, move |this, res, cx| {
        this.nav_mut().busy = false;
        match res {
            Ok(_) => {
                let g = this.nav().invite_preview.as_ref().and_then(|p| p.as_ref().ok()).and_then(|p| p.guild);
                this.close_overlay(cx);
                if let Some(g) = g.filter(|g| has_guild(this, *g)) {
                    this.select_guild(Some(g), cx);
                }
            }
            Err(e) if age_may_block(nsfw_level) => {
                this.close_overlay(cx);
                this.show_age_refusal(&e.0);
            }
            Err(e) => this.nav_mut().invite_preview = Some(Err(e.0.into())),
        }
    });
    cx.notify();
}

pub fn open_invite_people<H: InviteHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    let channel = app
        .selected_channel()
        .filter(|c| app.channel(*c).is_some_and(|c| c.guild == Some(guild)))
        .or_else(|| {
            app.guild_channel_ids(guild).iter().copied().find(|id| app.channel(*id).is_some_and(|c| c.kind == ChannelKind::Text))
        });
    open_invite_to(app, guild, channel, cx);
}

pub fn open_invite_to<H: InviteHost>(app: &mut H, guild: Id, channel: Option<Id>, cx: &mut Context<H>) {
    let nav = app.nav_mut();
    nav.invite_request = nav.invite_request.wrapping_add(1);
    let request = nav.invite_request;
    let error = channel.is_none().then(|| t!("invite.no_target"));
    let mut dialog = InviteDialog::new(guild, channel, request, error);
    dialog.guest_toggle = channel.is_some_and(|channel| offers_guest_invites(app, guild, channel));
    app.show_overlay(Overlay::InviteLink(Box::new(dialog)), cx);
    let Some(channel) = channel else { return };
    let settings = default_settings(&app.backend().guild_features(guild));
    generate_invite_link(app, channel, request, settings, cx);
}

fn default_settings(features: &[String]) -> InviteSettings {
    let settings = InviteSettings::default();
    if features.iter().any(|f| f == "HUB") { InviteSettings { max_age: 0, ..settings } } else { settings }
}

fn guest_invites_allowed(kind: ChannelKind, permissions: Option<u64>, everyone: Option<(u64, u64, u64)>, bucket: i64) -> bool {
    let limited = everyone.is_some_and(|(base, _, deny)| base & CONNECT == 0 || deny & VIEW_CHANNEL != 0);
    kind == ChannelKind::Voice && permissions.is_none_or(|p| p & CREATE_INSTANT_INVITE != 0) && !limited && bucket == 1
}

fn offers_guest_invites<H: InviteHost>(app: &H, guild: Id, channel: Id) -> bool {
    let Some(kind) = app.channel(channel).map(|c| c.kind) else { return false };
    let features = app.backend().guild_features(guild);
    let member_count = app.guilds().iter().find(|g| g.id == guild).and_then(|g| g.member_count);
    let traits = GuildTraits { id: guild.0, features: &features, member_count };
    guest_invites_allowed(kind, app.backend().channel_permissions(channel), app.backend().everyone_overwrite(channel), guild_experiment(GUEST_VOICE_INVITES, &traits))
}

fn assignable_roles(guild: Id, roles: &[Role], can_manage_roles: bool, can_manage: impl Fn(&Role) -> bool) -> Vec<Role> {
    if !can_manage_roles {
        return Vec::new();
    }
    let mut out: Vec<Role> = roles.iter().filter(|r| r.id != guild && !r.managed && !r.connection && can_manage(r)).cloned().collect();
    out.sort_by_key(|r| std::cmp::Reverse(r.position));
    out
}

fn generate_invite_link<H: InviteHost>(app: &mut H, channel: Id, request: u64, settings: InviteSettings, cx: &mut Context<H>) {
    app.nav_request(NavRequest::CreateInvite(channel, settings.clone()), cx, move |this, res, _| {
        if let Some(Overlay::InviteLink(dialog)) = &mut this.nav_mut().overlay
            && dialog.request == request
        {
            dialog.finish_generate(settings, match res {
                Ok(NavReply::CreatedInvite { link, manual_approval }) if invite_code(&link).is_some() => Ok((link, manual_approval)),
                Ok(_) => Err(t!("invite.invalid")),
                Err(e) => Err(t!("invite.create_failed", e = e.0)),
            });
        }
    });
}

fn dialog_roles<H: InviteHost>(app: &H, guild: Id) -> Vec<Role> {
    let manages = app.backend().guild_permissions(guild) & (ADMINISTRATOR | MANAGE_ROLES) != 0;
    assignable_roles(guild, app.guild_roles(guild), manages, |role| app.can_grant_role(guild, role))
}

fn assignable_now<H: InviteHost>(app: &H) -> Vec<Id> {
    match &app.nav().overlay {
        Some(Overlay::InviteLink(dialog)) => dialog_roles(app, dialog.guild).iter().map(|r| r.id).collect(),
        _ => Vec::new(),
    }
}

fn update_invite<H: InviteHost>(app: &mut H, cx: &mut Context<H>, change: impl FnOnce(&mut InviteDialog)) {
    let assignable = assignable_now(app);
    if let Some(Overlay::InviteLink(dialog)) = &mut app.nav_mut().overlay {
        dialog.retain_roles(&assignable);
        change(dialog);
        cx.notify();
    }
}

fn generate_from_settings<H: InviteHost>(app: &mut H, cx: &mut Context<H>) {
    let assignable = assignable_now(app);
    let Some(Overlay::InviteLink(dialog)) = &mut app.nav_mut().overlay else { return };
    let request = dialog.request;
    let Some((channel, settings)) = dialog.begin_generate(&assignable) else { return };
    generate_invite_link(app, channel, request, settings, cx);
    cx.notify();
}

fn age_label(max_age: u32) -> SharedString {
    match max_age {
        1800 => t!("invite.age_30m"),
        3600 => t!("invite.age_1h"),
        21600 => t!("invite.age_6h"),
        43200 => t!("invite.age_12h"),
        86400 => t!("invite.age_1d"),
        2_592_000 => t!("invite.age_30d"),
        0 => t!("invite.age_never"),
        _ => t!("invite.age_7d"),
    }
}

fn uses_label(max_uses: u32) -> SharedString {
    match max_uses {
        1 => t!("invite.uses_1"),
        5 => t!("invite.uses_5"),
        10 => t!("invite.uses_10"),
        25 => t!("invite.uses_25"),
        50 => t!("invite.uses_50"),
        100 => t!("invite.uses_100"),
        _ => t!("invite.uses_none"),
    }
}

fn expiry_text(settings: &InviteSettings) -> SharedString {
    let InviteSettings { max_age, max_uses, .. } = *settings;
    match (max_age, max_uses) {
        (0, 0) => t!("invite.link_never"),
        (0, _) => t!("invite.link_after", uses = uses_label(max_uses)),
        (_, 0) => t!("invite.link_expires_in", age = age_label(max_age)),
        _ => t!("invite.link_expires_in_or", age = age_label(max_age), uses = uses_label(max_uses)),
    }
}

fn setting_label(text: SharedString) -> gpui::Div {
    div().text_sm().font_weight(FontWeight::SEMIBOLD).child(text)
}

fn setting_select<H: InviteHost>(
    draft: &InviteSettings,
    field: InviteField,
    open: bool,
    cx: &mut Context<H>,
) -> gpui::Div {
    let (id, title, selected, values, label): (_, _, _, &[u32], fn(u32) -> SharedString) = match field {
        InviteField::Roles => return div(),
        InviteField::MaxAge => ("invite-max-age", t!("invite.expire_after"), draft.max_age, &InviteSettings::MAX_AGES, age_label),
        InviteField::MaxUses => ("invite-max-uses", t!("invite.max_uses"), draft.max_uses, &InviteSettings::MAX_USES, uses_label),
    };
    div().flex().flex_col().gap(z(6.))
        .child(setting_label(title.clone()))
        .child(controls::select_field(id, title, label(selected))
            .on_click(cx.listener(move |a: &mut H, _, _, cx| update_invite(a, cx, |d| d.toggle_field(field)))))
        .when(open, |d| d.child(div().id((id, 1usize)).max_h(z(160.)).overflow_y_scroll().p(z(8.)).rounded(z(8.))
            .bg(c(Palette::BG_TERTIARY)).flex().flex_col().gap(z(6.))
            .children(values.iter().map(|&value| {
                controls::radio_option((id, value as usize + 2), label(value), value == selected).flex_none()
                    .on_click(cx.listener(move |a: &mut H, _, _, cx| update_invite(a, cx, |d| d.choose(value))))
            }))))
}

fn role_select<H: InviteHost>(draft: &InviteSettings, roles: &[Role], open: bool, disabled: bool, cx: &mut Context<H>) -> gpui::Div {
    let title = t!("invite.roles");
    let names: Vec<&str> = roles.iter().filter(|r| draft.role_ids.contains(&r.id)).map(|r| r.name.as_ref()).collect();
    let value: SharedString = if names.is_empty() { t!("invite.select_roles") } else { names.join(", ").into() };
    div().flex().flex_col().gap(z(6.))
        .child(setting_label(title.clone()))
        .child(controls::select_field("invite-roles", title, value)
            .when(disabled, |d| d.opacity(0.5))
            .when(!disabled, |d| d.on_click(cx.listener(|a: &mut H, _, _, cx| update_invite(a, cx, |d| d.toggle_field(InviteField::Roles))))))
        .when(open && !disabled, |d| d.child(div().id("invite-role-list").max_h(z(160.)).overflow_y_scroll().p(z(8.)).rounded(z(8.))
            .bg(c(Palette::BG_TERTIARY)).flex().flex_col().gap(z(6.))
            .children(roles.iter().map(|role| {
                let id = role.id;
                div().flex_none().flex().items_center().gap(z(8.))
                    .child(div().size(z(12.)).flex_none().rounded_full().bg(c(role.color.unwrap_or(Palette::GREY))))
                    .child(controls::checkbox_option(("invite-role", id.0), role.name.clone(), draft.role_ids.contains(&id)).flex_1()
                        .on_click(cx.listener(move |a: &mut H, _, _, cx| update_invite(a, cx, |d| d.toggle_role(id)))))
            }))))
}

fn setting_switch<H: InviteHost>(id: &'static str, label: SharedString, sub: SharedString, on: bool, disabled: bool, change: fn(&mut InviteDialog), cx: &mut Context<H>) -> gpui::Div {
    let name = label.clone();
    div().flex().items_center().gap(z(12.))
        .child(div().flex_1().min_w_0().flex().flex_col().gap(z(2.))
            .child(setting_label(label))
            .child(div().text_xs().text_color(c(Palette::TEXT_MUTED)).child(sub)))
        .child(phoenix_ui_kit::a11y::named(controls::switch(id, on), gpui::Role::Switch, move || name.clone())
            .when(disabled, |d| d.opacity(0.5))
            .when(!disabled, |d| d.on_click(cx.listener(move |a: &mut H, _, _, cx| update_invite(a, cx, change)))))
}

fn invite_settings<H: InviteHost>(app: &H, dialog: &InviteDialog, draft: &InviteSettings, cx: &mut Context<H>) -> AnyElement {
    let guild = dialog.guild;
    let roles = dialog_roles(app, guild);
    let chosen = roles.iter().any(|r| draft.role_ids.contains(&r.id));
    let hidden = dialog.hides_temporary();
    let inner = div().p(z(18.)).flex().flex_col().gap(z(12.))
        .child(div().pr(z(28.)).text_size(z(19.)).font_weight(FontWeight::BOLD).child(t!("invite.settings_title")))
        .child(setting_select(draft, InviteField::MaxAge, dialog.open_field == Some(InviteField::MaxAge), cx))
        .child(setting_select(draft, InviteField::MaxUses, dialog.open_field == Some(InviteField::MaxUses), cx))
        .when(!roles.is_empty(), |d| d.child(role_select(draft, &roles, dialog.open_field == Some(InviteField::Roles), draft.temporary && !hidden, cx)))
        .when(!hidden, |d| d.child(setting_switch("invite-temporary", t!("invite.temporary"), t!("invite.temporary_sub"), draft.temporary, chosen, InviteDialog::toggle_temporary, cx)))
        .when(dialog.guest_toggle, |d| d.child(setting_switch("invite-guest", t!("invite.guest"), t!("invite.guest_sub"), draft.flags & InviteSettings::GUEST_FLAG != 0, false, InviteDialog::toggle_guest, cx)))
        .child(div().flex().justify_end().gap(z(8.))
            .child(controls::button("invite-settings-cancel", t!("common.cancel"), BtnKind::Secondary)
                .on_click(cx.listener(|a: &mut H, _, _, cx| update_invite(a, cx, InviteDialog::cancel_settings))))
            .child(controls::button("invite-generate", t!("invite.generate"), BtnKind::Primary)
                .on_click(cx.listener(|a: &mut H, _, _, cx| generate_from_settings(a, cx)))));
    modal("invite-modal", cx, inner)
}

pub fn prepare_invite_dialog<H: InviteHost>(app: &mut H, window: &mut Window, cx: &mut Context<H>) {
    if !matches!(app.nav().overlay, Some(Overlay::InviteLink(_))) || app.nav().invite_friend_search.is_some() {
        return;
    }
    let input = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder(t!("invite.find_friend")));
    let sub = cx.observe(&input, |_, _, cx| cx.notify());
    let nav = app.nav_mut();
    nav.invite_friend_search_sub = Some(sub);
    nav.invite_friend_search = Some(input);
}

fn send_friend_invite<H: InviteHost>(app: &mut H, user: Id, cx: &mut Context<H>) {
    let Some(Overlay::InviteLink(dialog)) = &mut app.nav_mut().overlay else { return };
    let Some(link) = dialog.ready_link().cloned() else { return };
    if dialog.sent.contains(&user) || !dialog.sending.insert(user) { return; }
    dialog.send_error = None;
    let request = dialog.request;
    let guild = dialog.guild;
    let text = link.to_string();
    let backend = app.backend().clone();
    cx.spawn(async move |entity, cx| {
        let result = async {
            let dm = backend.open_dm(user).await?;
            backend.send_message(dm, text, None).await
        }.await;
        let _ = entity.update(cx, |app, cx| {
            if result.is_ok() {
                app.record_invite(guild);
            }
            if let Some(Overlay::InviteLink(dialog)) = &mut app.nav_mut().overlay
                && dialog.request == request
            {
                dialog.sending.remove(&user);
                match result {
                    Ok(_) => { dialog.sent.insert(user); }
                    Err(e) => dialog.send_error = Some(t!("invite.send_failed", error = e.0)),
                }
                cx.notify();
            }
        });
    }).detach();
    cx.notify();
}

pub fn leave_guild<H: InviteHost>(app: &mut H, guild: Id, cx: &mut Context<H>) {
    app.close_overlay(cx);
    if H::is_lurking(guild) {
        app.finish_lurking(guild, cx);
        return;
    }
    app.nav_request(NavRequest::LeaveGuild { guild, lurking: false }, cx, move |this, res, cx| {
        if res.is_ok() && has_guild(this, guild) {
            this.guild_removed(guild, cx);
        }
    });
}

pub fn modal<H: InviteHost>(id: &'static str, cx: &mut Context<H>, inner: gpui::Div) -> AnyElement {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .bg(ca(0x000000B3))
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|a: &mut H, _, _, cx| a.close_overlay(cx)))
        .child(
            phoenix_ui_kit::a11y::role(div().id("modal-card"), gpui::Role::Dialog)
                .w(z(442.))
                .rounded(z(12.))
                .bg(c(tok(idx::MODAL_BACKGROUND)))
                .border_1()
                .border_color(c(tok(idx::BORDER_NORMAL)))
                .tag(|| "modal-card".into())
                .shadow_lg()
                .overflow_hidden()
                .a11y_named(gpui::Role::Dialog, move || match id {
                    "add-server-modal" => phoenix_i18n::t!("a11y.add_server"),
                    "invite-modal" => phoenix_i18n::t!("a11y.invite_friends"),
                    _ => phoenix_i18n::t!("a11y.join_server"),
                })
                .on_click(|_, _, cx| cx.stop_propagation())
                .relative()
                .child(inner)
                .child(
                    phoenix_ui_kit::a11y::named(div().id("modal-close"), gpui::Role::Button, || phoenix_i18n::t!("common.close"))
                        .absolute()
                        .top(z(12.))
                        .right(z(12.))
                        .size(z(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(c(Palette::INTERACTIVE))
                        .hover(|s| s.text_color(c(Palette::TEXT_NORMAL)))
                        .on_click(cx.listener(|a: &mut H, _, _, cx| a.close_overlay(cx)))
                        .child(gpui::svg().path(icons::path("close")).size(z(20.)).text_color(c(Palette::INTERACTIVE))),
                ),
        )
        .into_any_element()
}

fn title(t: impl Into<SharedString>) -> gpui::Div {
    div()
        .px(z(28.))
        .text_size(z(24.))
        .font_weight(FontWeight::BOLD)
        .text_color(c(Palette::TEXT_HEADER))
        .text_center()
        .child(t.into())
}

fn button(id: &'static str, label: impl Into<SharedString>, bg: u32) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(z(38.))
        .px(z(16.))
        .rounded(z(4.))
        .bg(c(bg))
        .text_color(gpui::white())
        .text_size(z(14.))
        .font_weight(FontWeight::MEDIUM)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .child(label.into())
}

fn footer() -> gpui::Div {
    div().p(z(16.)).bg(c(Palette::BG_SECONDARY)).flex().justify_end().items_center().gap(z(8.))
}

pub fn preview_card(p: &InvitePreview) -> gpui::Div {
    let dot = |col: u32| div().size(z(8.)).rounded_full().bg(c(col));
    div()
        .mt(z(12.))
        .p(z(16.))
        .rounded(z(8.))
        .bg(c(Palette::BG_SECONDARY))
        .flex()
        .items_center()
        .gap(z(16.))
        .child(guild_icon(p.guild_icon.as_ref(), &p.guild_name, 50.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(z(2.))
                .when_some(p.inviter.clone(), |d, i| {
                    d.child(
                        div()
                            .text_size(z(12.))
                            .text_color(c(Palette::TEXT_MUTED))
                            .child(t!("invite.invited_you", i = i)),
                    )
                })
                .child(
                    div()
                        .text_size(z(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(Palette::TEXT_HEADER))
                        .text_ellipsis()
                        .child(p.guild_name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .text_size(z(12.))
                        .text_color(c(Palette::TEXT_MUTED))
                        .child(dot(Palette::GREEN))
                        .child(t!("invite.online", n = p.online))
                        .child(div().w(z(8.)))
                        .child(dot(Palette::GREY))
                        .child(t!("invite.members", n = p.members)),
                ),
        )
}

fn invite_dialog<H: InviteHost>(app: &H, dialog: &InviteDialog, cx: &mut Context<H>) -> AnyElement {
    let name = app.guilds().iter().find(|g| g.id == dialog.guild).map(|g| g.name.clone()).unwrap_or_default();
    let target = dialog.channel.and_then(|id| app.channel(id)).map(|ch| ch.name.clone());
    let query = app.nav().invite_friend_search.as_ref().map(|input| input.read(cx).value().trim().to_lowercase()).unwrap_or_default();
    let mut friends: Vec<_> = app.nav().relationships.iter()
        .filter(|rel| rel.kind == RelationshipKind::Friend)
        .filter_map(|rel| app.user(rel.user).map(|user| (rel, user)))
        .filter(|(rel, user)| user.name.to_lowercase().contains(&query) || user.display_name.to_lowercase().contains(&query)
            || rel.nickname.as_ref().is_some_and(|name| name.to_lowercase().contains(&query)))
        .collect();
    friends.sort_by_cached_key(|(rel, user)| rel.nickname.as_ref().unwrap_or(&user.display_name).to_lowercase());
    if let Some(draft) = &dialog.draft {
        return invite_settings(app, dialog, draft, cx);
    }
    let can_send = dialog.ready_link().is_some();
    let friend_list = div().id("invite-friends-list").max_h(z(320.)).overflow_y_scroll().flex().flex_col()
        .when(friends.is_empty(), |d| d.child(div().py(z(12.)).text_color(c(Palette::TEXT_MUTED)).child(t!("invite.no_friends"))))
        .children(friends.into_iter().map(|(rel, user)| {
            let id = user.id;
            let sent = dialog.sent.contains(&id);
            let sending = dialog.sending.contains(&id);
            let active = can_send && !sent && !sending;
            div().id(("invite-friend", id.0)).flex().items_center().gap(z(10.)).py(z(5.))
                .child(phoenix_ui_kit::avatar::avatar(Some(user), 32.))
                .child(div().flex_1().min_w_0().flex().flex_col()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_ellipsis().overflow_hidden()
                        .child(rel.nickname.clone().unwrap_or_else(|| user.display_name.clone())))
                    .child(div().text_xs().text_color(c(Palette::TEXT_MUTED)).text_ellipsis().overflow_hidden().child(user.name.clone())))
                .child(controls::button(("send-friend-invite", id.0),
                    if sent { t!("invite.sent") } else if sending { t!("invite.sending") } else { t!("invite.send") },
                    BtnKind::Secondary)
                    .when(active, |b| b.on_click(cx.listener(move |app: &mut H, event: &gpui::ClickEvent, _, cx| {
                        if event.click_count() <= 1 { send_friend_invite(app, id, cx); }
                    })))
                    .when(!active, |b| b.opacity(0.55)))
        }));
    let shown = match &dialog.link {
        _ if dialog.generating => t!("invite.creating"),
        Some(Ok(_)) if app.hides_invites() => t!("streamer.invite_hidden"),
        Some(Ok(link)) | Some(Err(link)) => link.clone(),
        None => t!("invite.creating"),
    };
    let inner = div().p(z(18.)).flex().flex_col().gap(z(12.))
        .child(div().pr(z(28.)).text_size(z(19.)).font_weight(FontWeight::BOLD).child(t!("invite.friends_to", name = name)))
        .when_some(target, |d, channel| d.child(div().text_sm().text_color(c(Palette::TEXT_MUTED)).child(t!("invite.target", channel = channel))))
        .when_some(app.nav().invite_friend_search.clone(), |d, input| d.child(phoenix_modals_ui::card::input_box(&input)))
        .child(friend_list)
        .when_some(dialog.send_error.clone(), |d, error| d.child(div().text_sm().text_color(c(Palette::NOTIFICATION)).child(error)))
        .child(div().pt(z(10.)).border_t_1().border_color(c(Palette::BORDER_MUTED)).text_sm().font_weight(FontWeight::SEMIBOLD).child(t!("invite.or_send")))
        .child(div().px(z(6.)).py(z(4.)).rounded(z(6.)).bg(c(Palette::BG_TERTIARY)).flex().items_center().gap(z(8.))
            .child(div().flex_1().min_w_0().text_sm().text_ellipsis().overflow_hidden().child(shown))
            .child(button("copy-invite", if dialog.copied { t!("invite.copied") } else { t!("common.copy") }, Palette::BLURPLE)
                .h(z(32.)).when(can_send, |b| b.on_click(cx.listener(|app: &mut H, _, _, cx| {
                    if let Some(Overlay::InviteLink(dialog)) = &mut app.nav_mut().overlay
                        && let Some(link) = dialog.ready_link().cloned()
                    {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.to_string()));
                        dialog.copied = true;
                        cx.notify();
                    }
                }))).when(!can_send, |b| b.opacity(0.55))))
        .when(can_send, |d| d.child(div().flex().flex_wrap().items_center().gap(z(4.)).text_xs().text_color(c(Palette::TEXT_MUTED))
            .child(expiry_text(&dialog.settings))
            .child(phoenix_ui_kit::a11y::named(div().id("invite-edit-link"), gpui::Role::Button, || t!("invite.edit_link"))
                .tag(|| "invite-edit-link".into())
                .text_color(c(tok(idx::TEXT_LINK)))
                .cursor_pointer()
                .hover(|s| s.underline())
                .child(t!("invite.edit_link"))
                .on_click(cx.listener(|a: &mut H, _, _, cx| update_invite(a, cx, InviteDialog::edit_settings))))));
    modal("invite-modal", cx, inner)
}

pub fn render<H: InviteHost>(app: &H, ov: &Overlay, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    match ov {
        Overlay::JoinServer => app.render_join_server(window, cx),
        Overlay::GuildTemplate => app.render_guild_template(window, cx),
        Overlay::InviteLink(dialog) => invite_dialog(app, dialog, cx),
        Overlay::LeaveGuild(g) => {
            let g = *g;
            let name = app.guilds().iter().find(|x| x.id == g).map(|x| x.name.clone()).unwrap_or_default();
            let (e1, e2) = (cx.entity(), cx.entity());
            phoenix_ui_kit::modal::confirm(phoenix_ui_kit::modal::Confirm {
                title: t!("invite.leave_title", name = name.clone()),
                body: vec![t!("invite.leave_body", name = name).into_any_element()],
                confirm_label: t!("menu.leave_server"),
                danger: true,
                on_confirm: std::rc::Rc::new(move |_, cx| e1.update(cx, |a, cx| leave_guild(a, g, cx))),
                on_cancel: std::rc::Rc::new(move |_, cx| e2.update(cx, |a, cx| a.close_overlay(cx))),
            })
        }
        Overlay::Stub(what) => {
            let inner = div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .p(z(16.))
                        .flex()
                        .flex_col()
                        .gap(z(8.))
                        .child(title(what.clone()))
                        .child(
                            div()
                                .text_size(z(14.))
                                .text_color(c(Palette::TEXT_MUTED))
                                .text_center()
                                .child(t!("invite.stub")),
                        ),
                )
                .child(
                    footer().child(
                        button("stub-ok", t!("common.okay"), Palette::BLURPLE)
                            .on_click(cx.listener(|a: &mut H, _, _, cx| a.close_overlay(cx))),
                    ),
                );
            modal("stub-modal", cx, inner)
        }
        Overlay::Topic(_) => div().into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::reducers::members::Hierarchy;

    fn role(id: u64, position: i32, managed: bool, connection: bool) -> Role {
        Role { id: Id(id), name: "r".into(), color: None, position, hoist: false, icon: None, managed, connection }
    }

    #[test]
    fn only_grantable_roles_are_offered() {
        let roles = [role(1, 0, false, false), role(2, 1, false, false), role(3, 2, true, false), role(4, 3, false, true), role(5, 9, false, false), role(6, 4, false, false)];
        let ids = |manages| assignable_roles(Id(1), &roles, manages, |r| r.position < 5).iter().map(|r| r.id.0).collect::<Vec<_>>();
        assert_eq!(ids(true), [6, 2]);
        assert!(ids(false).is_empty());
    }

    #[test]
    fn an_unloaded_member_is_offered_no_role() {
        let roles = [role(2, 1, false, false), role(5, 9, false, false)];
        let h = Hierarchy { me: Id(7), owner: Some(Id(9)), roles: Some(&roles), members: None };
        assert!(assignable_roles(Id(1), &roles, true, |r| h.can_grant_role(None, r)).is_empty());
    }

    #[test]
    fn guest_invites_need_the_experiment_and_an_open_voice_channel() {
        let open = Some((CONNECT, 0, 0));
        assert!(guest_invites_allowed(ChannelKind::Voice, None, open, 1));
        assert!(!guest_invites_allowed(ChannelKind::Voice, None, open, 0));
        assert!(!guest_invites_allowed(ChannelKind::Stage, None, open, 1));
        assert!(!guest_invites_allowed(ChannelKind::Voice, Some(0), open, 1));
        assert!(!guest_invites_allowed(ChannelKind::Voice, None, Some((0, 0, 0)), 1));
        assert!(!guest_invites_allowed(ChannelKind::Voice, None, Some((CONNECT, 0, VIEW_CHANNEL)), 1));
    }

    #[test]
    fn hub_invites_never_expire_by_default() {
        assert_eq!(default_settings(&["HUB".into()]).max_age, 0);
        assert_eq!(default_settings(&[]).max_age, 604800);
    }
}
