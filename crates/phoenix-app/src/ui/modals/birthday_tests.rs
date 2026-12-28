use chrono::Datelike as _;
use futures::FutureExt as _;
use phoenix_login_ui::register::DobPart;

use super::{
    Modal, accept_invite,
    birthday::{self, Step},
    invite_age,
};
use crate::{
    app::PhoenixApp,
    backend::{Backend, Credentials},
    mock::MockBackend,
    model::{ChannelKind, Id},
    ui::home::data::{NavReply, NavRequest},
    voice::VoiceStatus,
};

fn born(years_ago: i32) {
    birthday::pick(DobPart::Day, 1);
    birthday::pick(DobPart::Month, 1);
    birthday::pick(DobPart::Year, chrono::Local::now().year() - years_ago);
}

#[gpui::test]
fn the_birthday_is_asked_only_while_the_age_is_unknown(cx: &mut gpui::TestAppContext) {
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
    let channel = window
        .update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            let channel: Id = app.channels.values().find(|c| c.guild.is_some()).unwrap().id;
            app.nav.extras.entry(channel).or_default().nsfw = true;
            phoenix_backend::types::account::set_adult(Some(false));
            app.open_channel_chat(channel, cx);
            assert_eq!(birthday::step(), None);
            phoenix_backend::types::account::set_adult(Some(true));
            app.open_channel_chat(channel, cx);
            assert_eq!(birthday::step(), None);
            phoenix_backend::types::account::set_adult(None);
            app.open_channel_chat(channel, cx);
            assert_eq!(birthday::step(), Some(Step::Entry));
            birthday::leave(app, cx);
            assert_eq!(birthday::step(), None);
            assert_eq!(app.sel.channel, None);
            app.open_channel_chat(channel, cx);
            born(17);
            birthday::submit(app, cx);
            assert_eq!(birthday::step(), Some(Step::Confirm(17)));
            birthday::send(app, cx);
            channel
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |app, _, cx| {
            assert_eq!(birthday::step(), None);
            assert_eq!(phoenix_backend::types::account::info().adult, Some(false));
            phoenix_backend::types::account::set_adult(None);
            app.open_channel_chat(channel, cx);
            born(8);
            birthday::submit(app, cx);
            birthday::send(app, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |app, window, cx| {
            assert!(matches!(birthday::step(), Some(Step::Underage(_))));
            app.escape_stack(window, cx);
            assert_eq!(birthday::step(), None);
            assert_eq!(app.sel.channel, None);
            app.open_channel_chat(channel, cx);
            assert_eq!(birthday::step(), Some(Step::Entry));
            app.escape_stack(window, cx);
            assert_eq!(birthday::step(), None);
            assert_eq!(app.sel.channel, None);
            let voice: Id = app.channels.values().find(|c| c.guild.is_some() && c.kind == ChannelKind::Voice).unwrap().id;
            app.nav.extras.entry(voice).or_default().nsfw = true;
            for confirmed in [false, true] {
                app.enter_voice_channel(voice, cx);
                app.vc.voice_channel = confirmed.then_some(voice);
                assert_ne!(app.voice.status, VoiceStatus::Idle);
                assert_eq!(birthday::step(), Some(Step::Entry));
                app.escape_stack(window, cx);
                assert_eq!(app.voice.status, VoiceStatus::Idle);
                assert_eq!(app.sel.channel, None);
            }
        })
        .unwrap();
    an_age_restricted_invite_sends_nothing_before_confirmation(&window, cx);
}

fn an_age_restricted_invite_sends_nothing_before_confirmation(window: &gpui::WindowHandle<PhoenixApp>, cx: &mut gpui::TestAppContext) {
    let joined = |app: &PhoenixApp, guild: u64| app.guilds.iter().any(|g| g.id == Id(guild));
    window
        .update(cx, |app, _, cx| {
            app.backend.nav(NavRequest::FetchInvite("phoenix-age".into())).now_or_never().unwrap().unwrap();
            app.accept_embed_invite("phoenix-age".into(), 3, Some(Id(9101)), None, cx);
            assert_eq!(birthday::step(), Some(Step::Entry));
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |app, window, cx| {
            assert!(!joined(app, 9101));
            app.escape_stack(window, cx);
            assert_eq!(birthday::step(), None);
            app.backend.nav(NavRequest::FetchInvite("phoenix-age-adults".into())).now_or_never().unwrap().unwrap();
            phoenix_backend::types::account::update_from_user(&info_adult());
            app.accept_embed_invite("phoenix-age-adults".into(), 3, Some(Id(9102)), None, cx);
            assert!(invite_age::is_open());
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |app, window, cx| {
            assert!(!joined(app, 9102));
            app.escape_stack(window, cx);
            assert!(!invite_age::is_open());
            let Ok(NavReply::Invite(preview)) = app.backend.nav(NavRequest::FetchInvite("phoenix-age-adults".into())).now_or_never().unwrap() else { panic!("no preview") };
            phoenix_backend::types::account::update_from_user(&info_adult());
            accept_invite::open_loading("phoenix-age-adults");
            accept_invite::show("phoenix-age-adults", Ok(*preview));
            accept_invite::AcceptInviteHost::accept_invite(app, cx);
            assert!(invite_age::is_open());
            invite_age::back(app, cx);
            assert!(crate::actions::with_modal(|m| matches!(m, Some(Modal::AcceptInvite(s)) if !s.busy)));
            accept_invite::AcceptInviteHost::accept_invite(app, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |app, _, cx| {
            assert!(!joined(app, 9102));
            invite_age::confirm(app, cx);
        })
        .unwrap();
    cx.run_until_parked();
    window.update(cx, |app, _, _| assert!(joined(app, 9102))).unwrap();
}

fn info_adult() -> phoenix_api::models::User {
    phoenix_api::models::User { id: phoenix_api::models::Snowflake(1), age_verification_status: Some(3), nsfw_allowed: Some(true), ..Default::default() }
}
