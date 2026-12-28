use gpui::{AnyElement, Context, Entity, IntoElement, SharedString, Window, prelude::*};
use phoenix_backend::backend::Backend as _;
use phoenix_backend::types::home::RelationshipKind;
use phoenix_model::{Channel, ChannelKind, Id};
use phoenix_theme::{c, generated::idx, tok};
use phoenix_ui_kit::{
    context_menu::MenuItem,
    controls::{BtnKind, button_sm},
    hover_buttons::{composer_button, composer_button_ext, composer_button_full},
    icon::Icon,
    tag::Tag as _,
};

use crate::announce_view::AnnounceHost;
use crate::composer::*;
use crate::composer_input::{self as ci, AttachMenu, Frame, Input, can_attach, can_poll, can_start_thread};
use crate::state::{PendingFile, Tray};
use crate::voice_msg_view::VoiceMsgHost;
use crate::{app_launcher, autocomplete_state, composer_bars, slash_state, tk, voice_msg_view};

pub trait ChatSlices: phoenix_home_ui::slices::UiSlices {
    fn chat_mut(&mut self) -> &mut crate::state::ChatState;
    fn compose_mut(&mut self) -> &mut phoenix_backend::state::compose::ComposeState;
    fn messages(&self) -> &std::collections::HashMap<Id, crate::history::ChannelMessages>;
    fn messages_mut(&mut self) -> &mut std::collections::HashMap<Id, crate::history::ChannelMessages>;
}

pub trait ComposerHost: AnnounceHost + VoiceMsgHost + ChatSlices {
    fn cmp_lurking(guild: Id) -> bool;
    fn cmp_dm_peer(&self) -> Option<Id>;
    fn cmp_group_dm(&self, channel: Id) -> bool;
    fn cmp_dm_name(&self, channel: &Channel) -> SharedString;
    fn cmp_start_upload_previews(&self, cx: &mut Context<Self>);
    fn cmp_toggle_upload_spoiler(&mut self, which: Tray, ix: usize, cx: &mut Context<Self>);
    fn cmp_remove_upload(&mut self, which: Tray, ix: usize, cx: &mut Context<Self>);
    fn cmp_edit_upload(&mut self, which: Tray, ix: usize, cx: &mut Context<Self>);
    fn cmp_upload_text_as_file(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn cmp_open_create_thread(&mut self, channel: Id, window: &mut Window, cx: &mut Context<Self>);
    fn cmp_open_poll(channel: Id, window: &mut Window);
    fn cmp_schedule_items(entity: &Entity<Self>, channel: Id) -> Vec<MenuItem>;
    fn cmp_schedule_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement>;
    fn cmp_unblock(&mut self, user: Id, cx: &mut Context<Self>);
    fn cmp_toggle_sticker_picker(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn cmp_open_textarea_menu(area: &Entity<gpui_component::input::TextareaState>, window: &mut Window);

    fn tray(&self, which: Tray) -> &[PendingFile] {
        match which {
            Tray::Chat => &self.chat().uploads,
            Tray::Thread => self.chat().thread.as_ref().map_or(&[], |t| t.uploads.as_slice()),
        }
    }
}

fn reply_bar<H: ComposerHost>(app: &H, cx: &mut Context<H>) -> Option<gpui::Div> {
    let rid = app.compose().replying_to?;
    let m = app.cached_messages(app.sel().channel?)?.iter().find(|m| m.id == rid)?;
    let name = app.user(m.author).map(|u| u.display_name.clone()).unwrap_or_else(|| phoenix_i18n::t!("common.unknown"));
    let own = m.author == app.me().id;
    let cancel = phoenix_shell_ui::widgets::icon_button("cancel-reply", Icon::Close, tk(idx::INTERACTIVE_TEXT_DEFAULT), 16.);
    Some(
        composer_bars::reply_bar(
            name,
            own,
            app.chat().reply_mention,
            cancel,
            |a: &mut H, cx| {
                let m = &mut a.chat_mut().reply_mention;
                *m = !*m;
                cx.notify();
            },
            |a: &mut H, cx| {
                a.compose_mut().replying_to = None;
                cx.notify();
            },
            cx,
        )
        .node("banner", || "composer-reply-bar".into()),
    )
}

pub fn upload_tray<H: ComposerHost>(app: &H, which: Tray, cx: &mut Context<H>) -> Option<AnyElement> {
    app.cmp_start_upload_previews(cx);
    let hero_ch = if which == Tray::Chat { crate::announce_view::channel(app) } else { None };
    let files = app.tray(which);
    if files.iter().all(|f| crate::announce::is_hero(hero_ch, f)) {
        return None;
    }
    let events = composer_bars::TrayEvents {
        spoiler: |a: &mut H, which, ix, cx| a.cmp_toggle_upload_spoiler(which, ix, cx),
        edit: |a: &mut H, which, ix, cx| a.cmp_edit_upload(which, ix, cx),
        remove: |a: &mut H, which, ix, cx| a.cmp_remove_upload(which, ix, cx),
    };
    Some(composer_bars::upload_tray(which, files.iter().enumerate().filter(|(_, f)| !crate::announce::is_hero(hero_ch, f)), events, cx).into_any_element())
}

fn attach_click<H: ComposerHost>(a: &mut H, ev: &gpui::ClickEvent, cx: &mut Context<H>) {
    if ev.click_count() >= 2 {
        a.chat_mut().attach_menu = false;
        if can_attach(a) {
            a.prompt_attach(cx);
        }
    } else {
        let m = &mut a.chat_mut().attach_menu;
        *m = !*m;
    }
    cx.notify();
}

fn attach_menu<H: ComposerHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    if !app.chat().attach_menu {
        return None;
    }
    let ch = app.sel().channel?;
    let menu = AttachMenu::new(
        ch,
        |a: &mut H| a.chat_mut().attach_menu = false,
        |a: &mut H, cx| {
            if can_attach(a) {
                a.prompt_attach(cx);
            }
        },
        cx,
    );
    let attach_ok = can_attach(app);
    let mut items = Vec::new();
    if attach_ok {
        items.push(menu.item(phoenix_i18n::t!("attach.upload"), "attach/file-up", |a, _, _, cx| a.prompt_attach(cx)));
    }
    if attach_ok && !app.composer().read(cx).value().trim().is_empty() {
        items.push(menu.item(phoenix_i18n::t!("attach.text_file"), "attach/file-up", |a, _, w, cx| a.cmp_upload_text_as_file(w, cx)));
    }
    if can_start_thread(app, ch) {
        items.push(menu.item(phoenix_i18n::t!("attach.thread"), "attach/thread-plus", |a, ch, w, cx| a.cmp_open_create_thread(ch, w, cx)));
    }
    if can_poll(app, ch) {
        items.push(menu.item(phoenix_i18n::t!("attach.poll"), "attach/poll", |_, ch, w, _cx| H::cmp_open_poll(ch, w)));
    }
    items.push(menu.item(phoenix_i18n::t!("attach.apps"), "apps", |a, _, w, cx| {
        a.composer().clone().update(cx, |s, cx| {
            if s.value().is_empty() {
                crate::rich_input::set_value_at_end(s, "/".into(), w, cx);
            }
            s.focus(w, cx);
        });
    }));
    if let Some(me) = menu.entity.upgrade() {
        items.push(MenuItem::submenu_with_icon(phoenix_i18n::t!("attach.schedule"), "inbox/schedule", H::cmp_schedule_items(&me, ch)));
    }
    items.push(menu.item(phoenix_i18n::t!("attach.voice"), "mic", |a, _, _, cx| voice_msg_view::start(a, cx)));
    menu.render(items)
}

pub fn render<H: ComposerHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> AnyElement {
    if let Some(notice) = system_dm_notice(app) {
        return notice;
    }
    if let Some(notice) = blocked_dm_notice(app, cx) {
        return notice;
    }
    if let Some(ch) = crate::announce_view::active(app, cx) {
        return crate::announce_view::render(app, ch, window, cx);
    }
    render_text_area(app, window, cx).into_any_element()
}

pub fn channel_read_only<H: ComposerHost>(app: &H) -> bool {
    app.sel().guild.is_some_and(H::cmp_lurking) || app.sel().channel.and_then(|c| app.nav().extras.get(&c)).is_some_and(|extra| extra.send_blocked)
}

pub fn placeholder<H: ComposerHost>(app: &H) -> SharedString {
    use phoenix_i18n::t;
    match app.sel().channel.and_then(|c| app.channel(c)) {
        Some(c) if c.guild.is_none() && app.cmp_group_dm(c.id) => t!("chat.placeholder_thread", name = c.name),
        Some(c) if c.guild.is_none() => t!("chat.placeholder_dm", name = app.cmp_dm_name(c)),
        Some(c) if matches!(c.kind, ChannelKind::Voice | ChannelKind::Stage) => t!("chat.placeholder_voice", name = c.name),
        Some(c) if app.nav().thread_parent(c.id).is_some() => t!("chat.placeholder_thread_quoted", name = c.name),
        Some(c) => t!("chat.placeholder_channel", name = c.name),
        None => "".into(),
    }
}

const SYSTEM_DM_IMAGE: &str = "https://discord.com/assets/f13bb5d4ef6ec865.svg";
const SYSTEM_DM_ARTICLE: &str = "360036118732";

fn system_dm_notice<H: ComposerHost>(app: &H) -> Option<AnyElement> {
    let user = app.cmp_dm_peer()?;
    if !app.user(user).is_some_and(phoenix_model::User::is_system) {
        return None;
    }
    let learn = button_sm("system-dm-learn", phoenix_i18n::t!("chat.system_dm_learn"), BtnKind::Secondary).on_click(|_, _, cx| {
        cx.open_url(&format!("https://support.discord.com/hc/{}/articles/{SYSTEM_DM_ARTICLE}", phoenix_i18n::locale().to_lowercase()))
    });
    Some(composer_bars::dm_notice(Some(SYSTEM_DM_IMAGE), phoenix_i18n::t!("chat.system_dm_notice"), learn))
}

fn blocked_dm_notice<H: ComposerHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let user = app.cmp_dm_peer()?;
    if app.nav().relationship(user)?.kind != RelationshipKind::Blocked {
        return None;
    }
    let unblock = button_sm("dm-unblock", phoenix_i18n::t!("friends.unblock"), BtnKind::Secondary)
        .on_click(cx.listener(move |a: &mut H, _: &gpui::ClickEvent, _, cx| a.cmp_unblock(user, cx)));
    Some(composer_bars::dm_notice(None, phoenix_i18n::t!("chat.blocked_dm"), unblock))
}

fn render_text_area<H: ComposerHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> gpui::Div {
    let area = app.composer().clone();
    let placeholder_text = placeholder(app);
    let placeholder_empty = area.read(cx).value().is_empty();
    let (remaining, show_count) = char_count(app.backend().premium_tier2(), area.read(cx).value().chars().count() as i64);
    let reply = reply_bar(app, cx);
    let sched = if reply.is_none() { app.cmp_schedule_bar(cx) } else { None };
    let has_banner = reply.is_some() || sched.is_some();
    let tray = upload_tray(app, Tray::Chat, cx);
    let blocked = channel_read_only(app);
    let show_send_button = should_show_send_button(app.local_prefs().flag("send-btn", false), blocked);
    let can_send = !placeholder_empty || !app.chat().uploads.is_empty();
    let label = if blocked { phoenix_i18n::t!("chat.no_permission") } else { placeholder_text };
    let vbar = voice_msg_view::bar(app, window, cx);
    let voice_on = vbar.is_some();
    let mut above: Vec<AnyElement> = attach_menu(app, cx).into_iter().collect();
    above.extend(slash_state::render(app, cx));
    let mut banners: Vec<AnyElement> = autocomplete_state::render(app, window, cx).into_iter().collect();
    banners.extend(reply.map(IntoElement::into_any_element));
    banners.extend(sched);
    banners.extend(tray);
    let attach = (!voice_on).then(|| ci::attach_button(composer_button("attach", Icon::Plus).node("button", || "composer-upload".into()).on_click(cx.listener(|a, ev, _, cx| attach_click(a, ev, cx))), blocked));
    let mut buttons = vec![
        composer_button_ext("gift", Icon::Gift, 20., false)
            .node("button", || "composer-gift".into())
            .on_click(cx.listener(|a: &mut H, _, _, cx| {
                let recipient = a.cmp_dm_peer();
                a.open_gift_nitro(recipient, cx);
            }))
            .into_any_element(),
    ];
    if full_buttons() {
        buttons.push(composer_button("gif", Icon::Gif).node("button", || "composer-gif".into()).on_click(cx.listener(|a: &mut H, _, w, cx| a.toggle_gif_picker(w, cx))).into_any_element());
        buttons.push(composer_button("sticker", Icon::Sticker).node("button", || "composer-sticker".into()).on_click(cx.listener(|a: &mut H, _, w, cx| a.cmp_toggle_sticker_picker(w, cx))).into_any_element());
    }
    buttons.push({
        use phoenix_pickers_ui::state::{EmojiTarget as P, Tab};
        let emoji_open = matches!(phoenix_pickers_ui::frame::open_tab(cx), Some((Tab::Emoji, P::Composer)));
        composer_button_full("emoji", Icon::Emoji, 18., true, emoji_open)
            .when(emoji_open, |d| d.bg(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED))))
            .node("button", || "composer-emoji".into())
            .on_click(cx.listener(|a: &mut H, _, _, cx| a.open_composer_emoji(cx)))
            .into_any_element()
    });
    buttons.push(ci::apps_button(app_launcher::anchor_probe(), |a: &mut H, w, cx| app_launcher::toggle(a, w, cx), cx).into_any_element());
    let send = show_send_button.then(|| composer_bars::send_button(can_send, |a: &mut H, w, cx| a.submit_composer(w, cx), cx).node("button", || "composer-send".into()).into_any_element());
    let focused = phoenix_ui_kit::focus_ring::tab_focused(&gpui::Focusable::focus_handle(area.read(cx), cx), window);
    let format_bar = crate::format_bar::render(&area, gpui::Focusable::focus_handle(area.read(cx), cx).is_focused(window), cx);
    let input = ci::input(
        Input { area, label, blocked, empty: placeholder_empty, on_context: H::cmp_open_textarea_menu, on_paste: |a: &mut H, item, cx| a.paste_clipboard(item, cx) },
        cx,
    )
    .children(format_bar);
    ci::frame(
        Frame {
            focused,
            above,
            typing: typing(app, window).into_any_element(),
            banners,
            has_banner,
            counter: show_count.then_some(remaining),
            on_key: |a: &mut H, key, w, cx| slash_state::on_key(a, key, w, cx),
            voice_bar: vbar,
            attach,
            input,
            actions: ci::actions::<H>(blocked, buttons, send),
        },
        cx,
    )
}

fn slowmode_of<H: ComposerHost>(app: &H, ch: Id) -> u32 {
    app.nav().extras.get(&ch).filter(|x| !x.bypass_slowmode).map_or(0, |x| x.slowmode)
}

pub fn cooldown_left<H: ComposerHost>(app: &H, ch: Id) -> u64 {
    let secs = slowmode_of(app, ch) as u64;
    LAST_SENT.with(|m| m.borrow().get(&ch).map_or(0, |t| secs.saturating_sub(t.elapsed().as_secs())))
}

pub fn send_held<H: ComposerHost>(app: &H, ch: Id) -> bool {
    let held = cooldown_left(app, ch) > 0;
    if held {
        emphasize_cooldown();
    }
    held
}

pub fn emphasize_cooldown() {
    EMPHASIZED.with(|e| e.set(Some(std::time::Instant::now())));
    phoenix_shell_ui::shake::start(200, 2.);
}

pub fn slowmode_label<H: ComposerHost>(app: &H, ch: Id) -> Option<SharedString> {
    let x = app.nav().extras.get(&ch).filter(|x| x.slowmode > 0)?;
    let left = cooldown_left(app, ch);
    Some(if x.bypass_slowmode {
        phoenix_i18n::t!("chat.slowmode_immune")
    } else if left > 0 {
        phoenix_backend::voice_start_time::mark_shown();
        format_cooldown(left).into()
    } else {
        phoenix_i18n::t!("chat.slowmode_on")
    })
}

fn cooldown<H: ComposerHost>(app: &H) -> Option<AnyElement> {
    let ch = app.sel().channel?;
    let text = slowmode_label(app, ch)?;
    let x = app.nav().extras.get(&ch)?;
    Some(composer_bars::cooldown_chip(text, emphasized(), slowmode_tip(x.slowmode)))
}

pub fn typing_name<H: ComposerHost>(app: &H, channel: Id, user: Id) -> Option<SharedString> {
    if app.nav().is_blocked(user) || app.nav().is_ignored(user) {
        return None;
    }
    app.compose().typing_nicks.get(&(channel, user)).cloned().or_else(|| app.member_nick(user)).or_else(|| app.user(user).map(|u| u.display_name.clone()))
}

pub fn typing<H: ComposerHost>(app: &H, window: &Window) -> gpui::Div {
    let names: Vec<SharedString> = app
        .sel()
        .channel
        .and_then(|c| app.compose().typing.get(&c).map(|v| (c, v)))
        .map(|(c, v)| v.iter().filter_map(|(u, _)| typing_name(app, c, *u)).collect())
        .unwrap_or_default();
    typing_bar(names, window, app.chat().error.clone(), cooldown(app))
}

