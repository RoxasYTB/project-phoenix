use chrono::Datelike as _;
use phoenix_login_ui::register::DobPart;

use super::birthday::{self, Step};
use crate::{
    app::PhoenixApp,
    backend::{Backend, Credentials},
    mock::MockBackend,
    model::{ChannelKind, Id},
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
}
