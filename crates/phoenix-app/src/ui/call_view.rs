use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div};

use crate::app::PhoenixApp;
use crate::model::Id;
use crate::theme::{generated::idx, z};

pub use phoenix_voice_ui::call::*;
pub use phoenix_voice_ui::call_access::{active, channel_full, private_split};
use phoenix_voice_ui::call_access::{lobby_can_connect, lobby_channel};
pub use phoenix_voice_ui::call_controls::*;
pub use phoenix_voice_session::prefs::{participant_muted, participant_slider, set_participant_slider, set_stream_slider, stream_audio, stream_slider, toggle_participant_mute, toggle_stream_mute};
pub use phoenix_voice_ui::call_header::{premium_quality, quality_label};
pub use phoenix_voice_ui::call_screen::{camera_image, remote_aspect, remote_image, render, render_private, schedule_video_refresh, stream_image, tile_background};

pub fn members<'a>(app: &'a PhoenixApp, ch: &'a crate::model::Channel) -> &'a [Id] {
    if ch.guild.is_none() { app.parity.call_users.get(&ch.id).map_or(&[][..], Vec::as_slice) } else { &ch.voice_users }
}

pub fn immersive(app: &PhoenixApp, window: &Window) -> bool {
    window.is_fullscreen() && active(app) && !crate::ui::call_popout::is_open() && crate::ui::discovery::current().is_none()
}

fn lobby_join(a: &mut PhoenixApp, ch_id: Id, cx: &mut Context<PhoenixApp>) {
    if a.channels.get(&ch_id).is_some_and(|ch| ch.voice_users.contains(&a.me.id)) || !channel_full(a, ch_id) {
        a.enter_voice_channel(ch_id, cx);
        return;
    }
    crate::actions::open_modal(
        crate::ui::modals::Modal::Form(crate::ui::modals::Form {
            title: crate::t!("call.channel_full"),
            subtitle: Some(crate::t!("call.channel_full_body")),
            fields: Vec::new(),
            choices: Vec::new(),
            choice: None,
            check: None,
            submit: crate::t!("common.okay"),
            danger: false,
            preview: None,
            width: 440.,
            on_submit: std::rc::Rc::new(|_, _, _, _| {}),
        }),
        None,
    );
    cx.notify();
}

fn lobby_tile(app: &PhoenixApp, user: Id, zoom: f32, cx: &mut Context<PhoenixApp>) -> AnyElement {
    phoenix_voice_ui::call_room::lobby_tile(user, tile_background(app, user, cx), crate::ui::voice_panel::speaking_deco_avatar(app.users.get(&user), 48. * zoom, false))
}

fn render_lobby(app: &PhoenixApp, ch_id: Id, window: &mut Window, cx: &mut Context<PhoenixApp>) -> Option<AnyElement> {
    let ch = app.channels.get(&ch_id)?;
    let zoom = crate::theme::zoom();
    let name = crate::ui::dm_profile_panel::channel_name(app, ch);
    let names: Vec<String> = members(app, ch).iter().map(|&u| crate::ui::sidebar::voice_user_name(app, u).to_string()).collect();
    let tiles = members(app, ch).iter().take(5).map(|&u| lobby_tile(app, u, zoom, cx)).collect();
    let chat = chat_open(ch_id).then(|| crate::ui::chat::render(app, window, cx, true).into_any_element());
    let lobby = phoenix_voice_ui::call_room::Lobby {
        ch: ch_id,
        icon: header_icon(app, ch_id, false),
        header_name: crate::ui::emoji_text::label(name.clone(), 16.).into_any_element(),
        title: crate::ui::emoji_text::label(name, 28.).into_any_element(),
        names,
        tiles,
        can_connect: lobby_can_connect(app, ch_id),
        reconnect: ch.voice_users.contains(&app.me.id),
        chat,
    };
    Some(phoenix_voice_ui::call_room::lobby(lobby, lobby_join, cx))
}

fn header_status(app: &PhoenixApp, channel: Id, cx: &mut Context<PhoenixApp>) -> Option<gpui::Div> {
    let status = crate::voice::start_time::status(channel.0)?;
    Some(
        div().flex_none().pl(z(24. + 28.)).pr(z(24.)).flex().child(
            div()
                .min_w_0()
                .max_w(gpui::relative(0.75))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_size(z(12.))
                .line_height(z(16.))
                .text_color(t(idx::CHANNEL_ICON))
                .child(crate::ui::emoji_text::voice_status(app, &cx.entity(), channel, &status, 12.)),
        ),
    )
}

pub use phoenix_voice_ui::video::{VideoImage, demo_still, release_video_images, set_demo_still};

pub fn mirrored_image(frame: Option<phoenix_voice::media::VideoFrame>) -> Option<VideoImage> {
    phoenix_voice_ui::video::mirrored_image(frame)
}

pub fn frame_sink(stream: bool, user: u64) -> phoenix_voice::media::ffmpeg::FrameSink {
    phoenix_voice_ui::video::frame_sink(stream, user, crate::voice::call::remote_rotation)
}

pub fn stream_key_in(app: &PhoenixApp, owner: Id) -> Option<String> {
    let (id, ch) = app.channels.iter().find(|(_, c)| members(app, c).contains(&owner))?;
    Some(crate::voice::stream::key(ch.guild.map(|g| g.0), id.0, owner.0))
}

pub fn stream_key(app: &PhoenixApp, owner: Id) -> Option<String> {
    let ch = app.vc.voice_channel?;
    let guild = app.channels.get(&ch).and_then(|c| c.guild);
    Some(crate::voice::stream::key(guild.map(|g| g.0), ch.0, owner.0))
}

fn header_icon(app: &PhoenixApp, ch: Id, stage: bool) -> &'static str {
    phoenix_voice_ui::call_room::header_icon(app, ch, stage)
}

impl phoenix_voice_ui::call_room::CallRoomHost for PhoenixApp {
    fn call_voice_control(&mut self, control: crate::voice::VoiceControl) {
        drop(self.backend.voice_control(control));
    }

    fn call_ringing(&self, ch: Id) -> &[Id] {
        self.parity.call_ringing.get(&ch).map(Vec::as_slice).unwrap_or_default()
    }

    fn call_ringing_avatar(&self, user: Id, size: f32) -> AnyElement {
        div().mx(z(8.)).child(crate::ui::dm_call::ringing_avatar(self, user, size)).into_any_element()
    }


    fn call_lobby(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        lobby_channel(self).and_then(|ch| render_lobby(self, ch, window, cx))
    }


    fn call_chat(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::chat::render(self, window, cx, true).into_any_element()
    }

    fn call_toasts(&self, ch: Id, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::ui::call_toasts::render(self, ch, window, cx)
    }

    fn call_menus(&self, ch: Id, cx: &mut Context<Self>) -> Option<AnyElement> {
        crate::ui::call_menus::render(self, ch, cx)
    }

    fn call_header_status(&self, ch: Id, cx: &mut Context<Self>) -> Option<gpui::Div> {
        header_status(self, ch, cx)
    }

    fn call_channel_activities(&self, ch: Id) -> Vec<(u64, Vec<u64>)> {
        crate::ui::call_activity::channel_activities(self, ch)
    }

    fn call_activity_tile(&self, app_id: u64, w: f32, h: f32, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::call_activity::tile(self, app_id, w, h, cx)
    }

    fn call_activity_badge(&self, user: Id, width: f32, cx: &mut gpui::App) -> Option<AnyElement> {
        crate::ui::call_activity::badge(self, user, width, cx)
    }

    fn call_deco_avatar(&self, user: Id, size: f32, speaking: bool) -> AnyElement {
        crate::ui::voice_panel::speaking_deco_avatar(self.users.get(&user), size, crate::ui::voice_panel::speaking_plays(speaking))
    }

    fn call_profile_theme(&self, user: Id, cx: &mut Context<Self>) -> Option<(u32, u32)> {
        crate::ui::dm_profile_panel::ensure_profile(self, user, cx);
        self.people.profiles.get(&user).and_then(|p| p.theme)
    }

    fn call_avatar_color(url: &str, cx: &mut Context<Self>) -> Option<u32> {
        crate::ui::avatar_color::ensure(url, cx);
        crate::ui::avatar_color::get(url)
    }

    fn call_choose_activity(&mut self, cx: &mut Context<Self>) {
        self.stub(&crate::t!("call.choose_activity"), cx);
    }

    fn close_call_popout(cx: &mut gpui::App) {
        crate::ui::call_popout::close(cx);
    }

    fn call_sidebar_width() -> f32 {
        crate::ui::sidebar_resize::width()
    }

    fn call_effects_active() -> bool {
        crate::ui::voice_effects::has_effects()
    }

    fn call_effect_overlay(user: Id, w: f32, h: f32) -> Option<AnyElement> {
        crate::ui::voice_effects::overlay(user, w, h)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::{backend::Backend, mock::MockBackend};
    use phoenix_backend::voice_flags::set_flags;
    use phoenix_voice_ui::call_screen::private_layout;

    #[gpui::test]
    fn a_rung_person_keeps_the_voice_state_of_another_channel_out_of_the_call(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        let ready = futures::executor::block_on(backend.login(crate::backend::Credentials::Token("x".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window
            .update(cx, |app, _, cx| {
                app.apply_ready(ready, cx);
                let dm = app.channels.values().find(|c| c.guild.is_none()).unwrap().clone();
                let (me, other) = (app.me.id, Id(2));
                app.parity.call_users.insert(dm.id, vec![me]);
                app.parity.call_ringing.insert(dm.id, vec![other]);
                set_flags(other, phoenix_model::VoiceFlags { stream: true, video: true, ..Default::default() });
                let (tiles, video) = private_layout(app, &dm);
                let theirs: Vec<bool> = tiles.iter().filter(|t| t.user == other).map(|t| t.stream).collect();
                assert_eq!((theirs, video), (vec![false], false));
                app.parity.call_users.insert(dm.id, vec![me, other]);
                let (tiles, video) = private_layout(app, &dm);
                assert_eq!((tiles.iter().filter(|t| t.user == other).count(), video), (2, true));
                set_flags(other, Default::default());
            })
            .unwrap();
    }
}
