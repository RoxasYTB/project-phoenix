use std::time::Duration;

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*};
use phoenix_model::{Channel, ChannelKind, Id, ImageRef, VoiceFlags};
use phoenix_theme::{DEFAULT_AVATAR, c, generated::idx, tok, z};
use phoenix_voice_session::{call as vcall, prefs};

use crate::call::*;
use crate::call_bar::bottom_controls;
use crate::call_controls::t;
use crate::call_layers::{LayerBox, focused_layer, grid_layer};
use crate::call_room::{AvatarState, CallRoomHost, chat_column, split_handle, stream_menu, top_bar};
use crate::call_tile::{StreamTile, TileBody, TileBox, TileHead, UserTile};
use crate::panel::speaking_alpha;
use crate::stage_view::voice_user_name;
use crate::video::{VideoImage, demo_still};

pub fn schedule_video_refresh(window: &Window, cx: &gpui::App) {
    thread_local! {
        static PENDING: std::cell::RefCell<std::collections::HashSet<gpui::WindowId>> = Default::default();
    }

    let id = window.window_handle().window_id();
    if PENDING.with(|pending| pending.borrow_mut().insert(id)) {
        window.spawn(cx, async move |cx| {
            cx.background_executor().timer(Duration::from_millis(12)).await;
            PENDING.with(|pending| pending.borrow_mut().remove(&id));
            let _ = cx.update(|window, _| window.refresh());
        }).detach();
    }
}

pub fn camera_image() -> Option<VideoImage> {
    crate::video::mirrored_image(vcall::camera_preview())
}

pub fn remote_aspect(user: Id) -> Option<f32> {
    crate::video::remote_aspect(vcall::remote_frame(user.0), vcall::remote_rotation(user.0))
}

pub fn remote_image(user: Id) -> Option<VideoImage> {
    crate::video::remote_image(user, vcall::remote_frame(user.0), vcall::remote_rotation(user.0))
}

pub fn stream_image(owner: Id, own: bool) -> Option<VideoImage> {
    let f = if own { vcall::own_stream_frame() } else { vcall::stream_frame(owner.0) };
    crate::video::stream_image(owner, own, f)
}

pub fn tile_users<H: CallRoomHost>(app: &H, ch: &Channel) -> Vec<Id> {
    if ch.kind == ChannelKind::Stage { crate::stage::speakers(ch) } else { app.call_members(ch).to_vec() }
}

pub fn with_ringing(members: &[Id], ringing: &[Id], me: Id) -> Vec<Id> {
    let mut users = members.to_vec();
    users.extend(ringing.iter().filter(|u| **u != me && !members.contains(u)));
    users
}

fn call_flags<H: CallRoomHost>(app: &H, ch_id: Id, user: Id) -> VoiceFlags {
    let joined = app.channel(ch_id).is_some_and(|ch| app.call_members(ch).contains(&user));
    if joined { phoenix_backend::voice_flags::flags(user) } else { VoiceFlags::default() }
}

pub fn private_layout<H: CallRoomHost>(app: &H, ch: &Channel) -> (Vec<Tile>, bool) {
    let users = with_ringing(app.call_members(ch), app.call_ringing(ch.id), app.me().id);
    let tiles = call_tiles(app, ch.id, &users);
    let video = tiles.iter().any(|tile| tile.stream || call_flags(app, ch.id, tile.user).video);
    (tiles, video)
}

thread_local! {
    static DRAWN: std::cell::RefCell<Vec<(Id, bool, f32, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn report_video_view<H: CallRoomHost>(app: &H, voice_users: &[Id], focus: Option<&Tile>, scale: f32) {
    let me = app.me().id;
    let drawn = DRAWN.with(|d| std::mem::take(&mut *d.borrow_mut()));
    let mut view = phoenix_voice::sink_wants::CallView { incoming_video: true, ..Default::default() };
    view.others = voice_users.iter().filter(|u| **u != me).count();
    view.selected = focus.filter(|t| !t.stream && t.activity.is_none() && t.user != me).map(|t| t.user.0);
    {
        let prefs = prefs::prefs().lock();
        view.local_mutes = voice_users.iter().filter(|u| **u != me && prefs.user(**u).muted).map(|u| u.0).collect();
    }
    for (user, stream, w, h) in drawn {
        let (pw, ph) = device_pixels(w, h, scale);
        if stream {
            if user != me
                && let Some(key) = app.stream_key(user)
            {
                vcall::set_stream_view(&key, pw, ph);
            }
        } else if user != me {
            let px = pw as u64 * ph as u64;
            let e = view.pixels.entry(user.0).or_insert(0);
            *e = (*e).max(px);
        }
    }
    vcall::set_call_view(view);
}

pub struct Tile {
    pub user: Id,
    pub stream: bool,
    pub invite: bool,
    pub activity: Option<u64>,
}

pub fn render<H: CallRoomHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    if !app.call_view_active() {
        return app.call_lobby(window, cx);
    }
    let immersive = window.is_fullscreen() && !app.call_popout_open();
    if app.call_private_split() && !immersive {
        return None;
    }
    let ch_id = app.voice_channel()?;
    let ch = app.channel(ch_id)?;
    if app.call_popout_open() {
        return Some(popped_out(cx).flex_1().min_w_0().h_full().into_any_element());
    }
    let zoom = phoenix_theme::zoom();

    let stage = ch.kind == ChannelKind::Stage;
    if stage {
        crate::stage_view::ensure_search(window, cx);
    }
    let mut tiles = call_tiles(app, ch_id, &with_ringing(&tile_users(app, ch), app.call_ringing(ch_id), app.me().id));
    if stage {
        tiles.retain(|t| !t.invite);
    }

    let vp = window.viewport_size();
    let side = (if chat_open(ch_id) { CHAT_W } else { 0. }) + (if crate::stage_view::sidebar_open(ch_id) { crate::stage::SIDEBAR_W } else { 0. });
    let (chrome_w, chrome_h) = if immersive {
        (0., 0.)
    } else {
        (phoenix_theme::m::SERVER_BAR_W + H::call_sidebar_width(), 32. + if phoenix_theme::frame_borders() { 1. } else { 0. })
    };
    let gw = (f32::from(vp.width) / zoom - chrome_w - side).max(100.);
    let gh = (f32::from(vp.height) / zoom - chrome_h).max(60.);
    let focus = match focus() {
        Focus::Grid => None,
        Focus::Tile(u, s) => tiles.iter().position(|t| t.user == u && t.stream == s),
        Focus::Auto => tiles.iter().position(|t| t.stream),
    };
    let (fade, fading) = overlay_opacity();
    if fading || H::call_effects_active() {
        window.request_animation_frame();
    } else if vcall::camera_active() || vcall::remote_video_active() {
        schedule_video_refresh(window, cx);
    }

    DRAWN.with(|d| d.borrow_mut().clear());
    let focused = focus.filter(|_| tiles.len() > 1);
    let selected = focused.and_then(|i| tiles.get(i)).map(|t| (t.user, t.stream));
    let stage_layer = |el: AnyElement| div().absolute().top_0().left_0().w(z(gw)).h(z(gh)).child(el).into_any_element();
    let tiles_el = if stage && crate::stage_view::show_start(app, ch) {
        stage_layer(crate::stage_view::start_screen(app, ch_id, cx).unwrap_or_else(|| div().into_any_element()))
    } else if stage && tiles.is_empty() {
        stage_layer(crate::stage_view::empty_state())
    } else if let Some(fi) = focused {
        focused_layer(app, &tiles, fi, focus_aspect(app, &tiles[fi]), LayerBox { w: gw, h: gh, fade }, &render_tile, cx)
    } else {
        grid_layer(app, &tiles, LayerBox { w: gw, h: gh, fade }, &render_tile, cx)
    };
    report_video_view(app, app.call_members(ch), focused.and_then(|i| tiles.get(i)), zoom * window.scale_factor());

    let toasts = app.call_toasts(ch_id, window, cx);
    let call = div()
        .id("call-view")
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .h_full()
        .flex()
        .flex_col()
        .bg(t(idx::BLACK))
        .when(phoenix_theme::frame_borders(), |d| d.border_t_1().border_color(t(idx::APP_FRAME_BORDER)))
        .on_mouse_move(cx.listener(|_, _, _, cx| woke(cx)))
        .child(tiles_el)
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .relative()
                .top(z(-CONTROLS_SLIDE * (1. - fade)))
                .opacity(fade)
                .pt(z(8.))
                .child(top_bar(app, app.channel_label(ch), selected, cx))
                .children(app.call_header_status(ch_id, cx))
                .child(div().h(z(8.))),
        )
        .child(div().flex_1().min_h_0())
        .child(div().flex_none().flex().flex_col().relative().top(z(CONTROLS_SLIDE * (1. - fade))).opacity(fade).child(match crate::stage_view::bottom(app, ch_id, cx) {
            Some(b) => b,
            None => bottom_controls(app, collapse(gw), window.is_fullscreen(), selected, cx).into_any_element(),
        }))
        .relative()
        .children(toasts);

    let root = div()
        .flex_1()
        .min_w_0()
        .size_full()
        .overflow_hidden()
        .flex()
        .flex_row()
        .bg(c(tok(idx::BACKGROUND_BASE_LOWEST)))
        .child(call)
        .children(crate::stage_view::sidebar(app, ch_id, cx))
        .children(crate::stage_view::leave_menu(ch_id, cx))
        .children(stream_menu(app, cx))
        .children(app.call_menus(ch_id, cx));
    Some(if chat_open(ch_id) {
        root.child(chat_column(app.call_chat(window, cx)).w(z(CHAT_W)).flex_none().min_w_0().h_full())
        .into_any_element()
    } else {
        root.into_any_element()
    })
}

pub fn render_private<H: CallRoomHost>(app: &H, header: gpui::Div, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    if !app.call_private_split() {
        return None;
    }
    let ch_id = app.voice_channel()?;
    let ch = app.channel(ch_id)?;
    let zoom = phoenix_theme::zoom();
    let vp = window.viewport_size();
    let column_h = f32::from(vp.height) / zoom - 32.;
    let w = (f32::from(vp.width) / zoom - phoenix_theme::m::SERVER_BAR_W - H::call_sidebar_width() - 16.).max(100.);
    let popped = app.call_popout_open();
    let (tiles, video) = private_layout(app, ch);
    let max = (column_h - SPLIT_CHAT_RESERVE).max(SPLIT_MIN_H);
    let h = if popped { SPLIT_POPPED_H } else { split_height(stored_split_height(), column_h, video) };
    let (fade, fading) = overlay_opacity();
    if video && fading {
        window.request_animation_frame();
    } else if video && (vcall::camera_active() || vcall::remote_video_active()) {
        schedule_video_refresh(window, cx);
    }
    let header = header.bg(gpui::transparent_black()).border_color(gpui::transparent_black());
    let body: AnyElement = if popped {
        popped_out(cx).flex_1().min_h_0().w_full().into_any_element()
    } else if video {
        let avail = (h - (m_header() + 8.) - (49. + 19. + 12.)).max(40.);
        let (_cols, tw) = grid(tiles.len(), w, avail, 8.);
        let th = tw * 9. / 16.;
        div()
            .flex_1()
            .min_h_0()
            .px(z(8.))
            .flex()
            .flex_wrap()
            .content_center()
            .justify_center()
            .gap(z(8.))
            .children(tiles.iter().map(|tile| render_tile(app, tile, TileBox { w: tw, h: th, rule_w: tw, fade, toolbar: None }, cx)))
            .into_any_element()
    } else {
        let joined = app.call_members(ch);
        let users = with_ringing(joined, app.call_ringing(ch_id), app.me().id);
        let size = voice_avatar_size(users.len(), w);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .pb(z(24.))
            .flex()
            .items_center()
            .justify_center()
            .children(users.iter().map(|&u| {
                let avatar = if joined.contains(&u) { voice_avatar(app, u, size) } else { app.call_ringing_avatar(u, size) };
                div().flex_none().child(avatar).on_mouse_down(gpui::MouseButton::Right, move |ev: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    H::open_call_tile_menu(u, None, ev.position, window);
                })
            }))
            .into_any_element()
    };
    let container = div()
        .id("dm-call-container")
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .when(video, |d| d.bg(t(idx::BLACK)))
        .when(phoenix_theme::frame_borders(), |d| d.border_t_1().border_color(t(idx::APP_FRAME_BORDER)))
        .on_mouse_move(cx.listener(|_, _, _, cx| woke(cx)))
        .child(header)
        .child(body)
        .when(!popped, |d| d.child(bottom_controls(app, collapse(w + 16.), window.is_fullscreen(), None, cx)));
    Some(
        div()
            .id("dm-call")
            .relative()
            .w_full()
            .flex_none()
            .h(z(h))
            .bg(c(tok(if video { idx::BACKGROUND_BASE_LOWEST } else { idx::BACKGROUND_SURFACE_HIGH })))
            .child(container)
            .children(stream_menu(app, cx))
            .children(app.call_menus(ch_id, cx))
            .when(!popped, |d| d.child(split_handle(max, cx)))
            .into_any_element(),
    )
}

fn m_header() -> f32 {
    phoenix_theme::m::HEADER_H + 1.
}

fn voice_avatar<H: CallRoomHost>(app: &H, user: Id, size: f32) -> AnyElement {
    let me = user == app.me().id;
    let mut f = phoenix_backend::voice_flags::flags(user);
    if me {
        f.self_mute = app.vc().mic_muted;
        f.self_deaf = app.vc().deafened;
    }
    let local_muted = !me && prefs::prefs().lock().user(user).muted;
    let can_ring = !(f.self_mute || f.server_mute) && !(f.self_deaf || f.server_deaf) && !local_muted;
    let sb = phoenix_voice_session::soundboard::is_user_playing(user);
    let active = can_ring && (app.voice().is_speaking(user) || sb);
    let avatar = H::speaking_avatar(app.user(user), size * phoenix_theme::zoom(), None, active);
    let state = AvatarState { flags: f, local_muted, ring_alpha: speaking_alpha(active), soundboard: sb };
    crate::call_room::voice_avatar(user, size, state, avatar)
}

fn popped_out<H: CallRoomHost>(cx: &mut Context<H>) -> gpui::Stateful<gpui::Div> {
    crate::call_room::popped_out(H::close_call_popout, cx)
}

fn call_tiles<H: CallRoomHost>(app: &H, ch_id: Id, users: &[Id]) -> Vec<Tile> {
    let mut tiles = Vec::new();
    let hide_no_video = crate::call_menus::no_video_hidden(ch_id);
    let hide_own_stream = crate::call_menus::self_stream_hidden(ch_id);
    let me = app.me().id;
    let mut keyed = Vec::new();
    for &u in users {
        let f = call_flags(app, ch_id, u);
        let name = voice_user_name(app, u);
        if f.stream && !(hide_own_stream && u == me) {
            keyed.push((sort_key(true, f.video, true, &name, u), Tile { user: u, stream: true, invite: false, activity: None }));
        }
        if !hide_no_video || f.video {
            keyed.push((sort_key(false, f.video, f.stream, &name, u), Tile { user: u, stream: false, invite: false, activity: None }));
        }
    }
    for (app_id, _) in app.call_channel_activities(ch_id) {
        keyed.push((format!("\u{1}{app_id}"), Tile { user: Id(app_id), stream: false, invite: false, activity: Some(app_id) }));
    }
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    tiles.extend(keyed.into_iter().map(|(_, t)| t));
    let solo = match users {
        [only] if !tiles.iter().any(|t| t.stream) => Some(*only),
        _ => None,
    };
    if let Some(user) = solo.filter(|_| app.call_solo_tile_allowed(ch_id)) {
        tiles.push(Tile { user, stream: false, invite: true, activity: None });
    }
    tiles
}

fn woke<H: 'static>(cx: &mut Context<H>) {
    let was_idle = idle();
    if was_idle {
        wake();
    }
    let stale = last_move().is_none_or(|t| t.elapsed() >= Duration::from_millis(250));
    touch();
    if stale {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(IDLE_TIMEOUT + Duration::from_millis(20)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    if was_idle {
        cx.notify();
    }
}

fn focus_aspect<H: CallRoomHost>(app: &H, ft: &Tile) -> f32 {
    if ft.stream {
        let frame = if ft.user == app.me().id { vcall::own_stream_frame() } else { vcall::stream_frame(ft.user.0) };
        frame.filter(|f| f.width > 0 && f.height > 0).map_or(16. / 9., |f| f.width as f32 / f.height as f32)
    } else {
        16. / 9.
    }
}

pub fn tile_background<H: CallRoomHost>(app: &H, user: Id, cx: &mut Context<H>) -> gpui::Background {
    let theme = app.call_profile_theme(user, cx);
    let dominant = match app.user(user).map(|u| &u.avatar) {
        Some(ImageRef::Url(url)) => H::call_avatar_color(url, cx).map(c),
        Some(ImageRef::Default(ix)) => Some(c(DEFAULT_AVATAR[*ix as usize % DEFAULT_AVATAR.len()])),
        None => None,
    };
    match tile_fill(theme, dominant) {
        TileFill::Theme(a, b) => {
            let (top, bottom) = phoenix_theme::profile_theme::video_tile_stops((a, b));
            gpui::linear_gradient(180., gpui::linear_color_stop(c(top), 0.), gpui::linear_color_stop(c(bottom), 1.))
        }
        TileFill::Avatar(d) => d.into(),
        TileFill::Loading => t(idx::PRIMARY_800).into(),
    }
}

fn render_tile<H: CallRoomHost>(app: &H, tile: &Tile, bx: TileBox, cx: &mut Context<H>) -> AnyElement {
    let TileBox { w, h, rule_w, .. } = bx;
    if tile.invite {
        return crate::call_header::solo_tile(w, h, H::call_choose_activity, cx);
    }
    if let Some(app_id) = tile.activity {
        return app.call_activity_tile(app_id, w, h, cx);
    }
    let me = tile.user == app.me().id;
    DRAWN.with(|d| d.borrow_mut().push((tile.user, tile.stream, w, h)));
    let head = TileHead { user: tile.user, stream: tile.stream, me, name: voice_user_name(app, tile.user), guild: app.selected_guild() };
    let body = if tile.stream { TileBody::Stream(stream_tile(app, tile.user, me, cx)) } else { TileBody::User(user_tile(app, tile.user, me, (w, h, rule_w), cx)) };
    crate::call_tile::tile(head, body, bx, cx)
}

fn stream_tile<H: CallRoomHost>(app: &H, owner: Id, me: bool, cx: &mut Context<H>) -> StreamTile {
    let skey = app.stream_key(owner);
    let watching = skey.as_ref().is_some_and(|k| app.voice().watching.contains(k));
    let video = (if me || watching { stream_image(owner, me) } else { None }).or_else(|| demo_still(owner));
    let preview = match (&video, &skey) {
        (None, Some(k)) => {
            crate::voice_row::fetch_preview(app, k.clone(), cx);
            crate::voice_row::preview_url(k)
        }
        _ => None,
    };
    let still: Option<gpui::ImageSource> = video.map(Into::into).or_else(|| preview.map(Into::into));
    let aspect = still
        .as_ref()
        .and_then(|_| if me { vcall::own_stream_frame() } else { vcall::stream_frame(owner.0) })
        .filter(|f| f.height > 0)
        .map(|f| f.width as f32 / f.height as f32);
    StreamTile { key: skey, watching, still, aspect, muted: !me && prefs::stream_audio(owner).muted }
}

fn user_tile<H: CallRoomHost>(app: &H, user: Id, me: bool, (w, h, rule_w): (f32, f32, f32), cx: &mut Context<H>) -> UserTile {
    let mut f = app.voice_channel().map(|ch| call_flags(app, ch, user)).unwrap_or_default();
    if me {
        f.self_mute = app.vc().mic_muted;
        f.self_deaf = app.vc().deafened;
    }
    let speaking = app.voice().is_speaking(user);
    let sb = phoenix_voice_session::soundboard::is_user_playing(user);
    let local_muted = !me && prefs::prefs().lock().user(user).muted;
    let show_video = f.video && !prefs::prefs().lock().user(user).video_disabled;
    let background = tile_background(app, user, cx);
    let video = show_video.then(|| if me { camera_image().filter(|_| !crate::call_menus::self_video_hidden()) } else { remote_image(user).or_else(|| demo_still(user)) }).flatten();
    let aspect = video.as_ref().and_then(|_| if me { None } else { remote_aspect(user) });
    let loading = video.is_none() && show_video && !me && vcall::in_call();
    let look = crate::layout::tile_look(rule_w);
    let avatar = (video.is_none() && !loading).then(|| app.call_deco_avatar(user, look.avatar * phoenix_theme::zoom(), speaking));
    let effect = H::call_effect_overlay(user, w, h);
    let badge = if look.show_name { app.call_activity_badge(user, rule_w, cx) } else { None };
    UserTile {
        state_icon: voice_status_icon(f, local_muted),
        ring_alpha: speaking_alpha(speaking || sb),
        soundboard: sb,
        background,
        video,
        aspect,
        loading,
        avatar,
        effect,
        badge,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rung_person_who_joins_is_shown_once() {
        assert_eq!(with_ringing(&[Id(1)], &[Id(2)], Id(1)), [Id(1), Id(2)]);
        assert_eq!(with_ringing(&[Id(1), Id(2)], &[Id(2)], Id(1)), [Id(1), Id(2)]);
        assert_eq!(with_ringing(&[Id(1)], &[], Id(1)), [Id(1)]);
    }

    #[test]
    fn my_own_account_is_never_shown_as_rung() {
        assert_eq!(with_ringing(&[Id(2)], &[Id(1), Id(3)], Id(1)), [Id(2), Id(3)]);
        assert_eq!(with_ringing(&[Id(1)], &[Id(1)], Id(1)), [Id(1)]);
    }
}
