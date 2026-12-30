use super::*;
use crate::{
    backend::{AppEvent, Backend, Credentials},
    mock::MockBackend,
    ui::region::{Kind, RENDERS},
};
use gpui::{TestAppContext, WindowHandle};
use phoenix_model::{ChannelKind, Id};
use std::{sync::Arc, time::Instant};

type Painted = (Vec<String>, Vec<String>);

fn open(cx: &mut TestAppContext) -> WindowHandle<PhoenixApp> {
    PINNED_REVISION.set(Some(0));
    let backend = Arc::new(MockBackend::synchronous());
    let ready = futures::executor::block_on(backend.login(Credentials::Token("x".into()))).unwrap();
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::media::lru::init(cx);
        cx.set_reduce_motion(true);
    });
    let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
    window.update(cx, |app, _, cx| app.apply_ready(ready, cx)).unwrap();
    cx.run_until_parked();
    window
}

fn settle(cx: &mut TestAppContext, window: WindowHandle<PhoenixApp>) {
    for _ in 0..40 {
        window.update(cx, |_, _, cx| cx.notify()).unwrap();
        cx.run_until_parked();
    }
    window.update(cx, |app, _, cx| app.handle_event(AppEvent::Connection(true), cx)).unwrap();
    cx.run_until_parked();
}

fn painted(cx: &mut TestAppContext, window: WindowHandle<PhoenixApp>) -> Painted {
    window
        .update(cx, |_, window, _| {
            (
                window.painted_quads().iter().filter(|q| !format!("{:?}", q.bounds.size).ends_with("× 4px (scaled) }")).map(|q| format!("{:?} {:?} {:?} {:?}", q.bounds, q.background, q.corner_radii, q.content_mask)).collect(),
                window.painted_underlines().iter().map(|u| format!("{:?} {:?} {:?}", u.bounds, u.color, u.content_mask)).collect(),
            )
        })
        .unwrap()
}

fn renders_after(cx: &mut TestAppContext, window: WindowHandle<PhoenixApp>, change: impl FnOnce(&mut PhoenixApp, &mut Context<PhoenixApp>)) -> Vec<Kind> {
    window
        .update(cx, |app, _, cx| {
            RENDERS.with_borrow_mut(Vec::clear);
            NOTIFIED_AT.set(Some(live_revision()));
            change(app, cx);
        })
        .unwrap();
    cx.run_until_parked();
    RENDERS.with_borrow(Clone::clone)
}

fn assert_like_a_full_render(cx: &mut TestAppContext, window: WindowHandle<PhoenixApp>, step: &str) {
    let partial = painted(cx, window);
    window.update(cx, |_, _, cx| cx.notify()).unwrap();
    cx.run_until_parked();
    let full = painted(cx, window);
    assert_eq!(partial, full, "{step}");
}

fn count(renders: &[Kind], kind: Kind) -> usize {
    renders.iter().filter(|k| **k == kind).count()
}

fn assert_only_typing_regions(renders: &[Kind], step: &str) {
    for kind in [Kind::Rail, Kind::Messages, Kind::Header, Kind::Panels, Kind::Title] {
        assert_eq!(count(renders, kind), 0, "{step}: {kind:?} in {renders:?}");
    }
    assert!(count(renders, Kind::Composer) >= 1, "{step}: {renders:?}");
}

fn start_and_expire(cx: &mut TestAppContext, window: WindowHandle<PhoenixApp>, channel: Id, user: Id) {
    settle(cx, window);
    let idle = painted(cx, window);
    let renders = renders_after(cx, window, |app, cx| app.handle_event(AppEvent::TypingStart { channel, user, nick: None }, cx));
    assert_only_typing_regions(&renders, "start");
    assert_ne!(painted(cx, window), idle, "typing paints something");
    assert_like_a_full_render(cx, window, "start");
    settle(cx, window);
    let renders = renders_after(cx, window, |app, cx| {
        for (_, at) in app.composing.typing.get_mut(&channel).unwrap() {
            *at = Instant::now().checked_sub(Duration::from_secs(11)).unwrap();
        }
        app.expire_typing(cx);
    });
    assert_only_typing_regions(&renders, "expire");
    assert_like_a_full_render(cx, window, "expire");
    assert_eq!(painted(cx, window), idle);
}

fn open_server_channel(cx: &mut TestAppContext) -> (WindowHandle<PhoenixApp>, Id, Id) {
    let window = open(cx);
    let channel = window
        .update(cx, |app, _, cx| {
            let guild = app.guilds[0].id;
            app.select_guild(Some(guild), cx);
            let channel = app.guild_channels[&guild].iter().copied().find(|c| app.channels[c].kind == ChannelKind::Text && !app.is_trap_channel(*c)).unwrap();
            app.select_channel(channel, cx);
            channel
        })
        .unwrap();
    cx.run_until_parked();
    let user = window
        .update(cx, |app, _, _| {
            let members = &app.members[&app.sel.guild.unwrap()];
            app.lists
                .member_rows
                .iter()
                .find_map(|row| match row {
                    MemberRow::Member(ix) => Some(members[*ix].user).filter(|u| *u != app.me.id && app.presence_of(*u) != phoenix_model::Presence::Offline),
                    _ => None,
                })
                .unwrap()
        })
        .unwrap();
    (window, channel, user)
}

#[gpui::test]
fn typing_in_a_server_channel_redraws_only_the_regions_that_show_it(cx: &mut TestAppContext) {
    let (window, channel, user) = open_server_channel(cx);
    start_and_expire(cx, window, channel, user);
}

#[gpui::test]
fn typing_in_a_direct_message_redraws_only_the_regions_that_show_it(cx: &mut TestAppContext) {
    let window = open(cx);
    let (channel, user) = window
        .update(cx, |app, _, cx| {
            app.select_guild(None, cx);
            let (channel, user) = app
                .dms
                .iter()
                .find_map(|id| {
                    let dm = app.channels.get(id)?;
                    (dm.guild.is_none() && dm.voice_users.len() == 1).then(|| (*id, dm.voice_users[0]))
                })
                .unwrap();
            app.select_channel(channel, cx);
            (channel, user)
        })
        .unwrap();
    cx.run_until_parked();
    start_and_expire(cx, window, channel, user);
}

#[gpui::test]
fn typing_after_an_unpainted_cache_change_redraws_everything(cx: &mut TestAppContext) {
    let (window, channel, user) = open_server_channel(cx);
    settle(cx, window);
    let renders = renders_after(cx, window, |app, cx| {
        PINNED_REVISION.set(Some(1));
        app.handle_event(AppEvent::TypingStart { channel, user, nick: None }, cx);
    });
    assert!(count(&renders, Kind::Messages) >= 1, "{renders:?}");
}
