use phoenix_app::ui::chat::state::ChatActionsHost;
use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext, WindowHandle};

use phoenix_app::{
    app::PhoenixApp,
    backend::{Backend, Credentials},
    mock::MockBackend,
    model::{ChannelKind, Id, Message, ThreadRef},
};

struct Harness {
    window: WindowHandle<PhoenixApp>,
    vcx: VisualTestContext,
    channels: Vec<Id>,
}

fn setup(cx: &mut TestAppContext) -> Harness {
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("x".into()))).unwrap();
    cx.update(gpui_component::init);
    let backend: Arc<dyn Backend> = Arc::new(mock);
    let window = cx.add_window(|w, cx| PhoenixApp::new(backend, w, cx));
    let mut channels = Vec::new();
    window
        .update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            let g = app.guilds[0].id;
            app.select_guild(Some(g), cx);
            channels = app.guild_channels[&g].iter().copied().filter(|c| app.channels[c].kind == ChannelKind::Text).collect();
            app.select_channel(channels[0], cx);
        })
        .unwrap();
    let vcx = VisualTestContext::from_window(window.into(), cx);
    vcx.run_until_parked();
    Harness { window, vcx, channels }
}

impl Harness {
    fn act<T>(&mut self, f: impl FnOnce(&mut PhoenixApp, &mut gpui::Window, &mut gpui::Context<PhoenixApp>) -> T) -> T {
        let out = self.window.update(&mut self.vcx, f).unwrap();
        self.vcx.run_until_parked();
        out
    }
}

#[gpui::test]
fn thread_links_follow_split_view(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let t = h.channels[1];
    let link = move || ThreadRef { id: t, name: "t".into(), message_count: 0 };
    h.act(|a, w, cx| {
        a.prefs.synced.proto.insert("split-threads", 1);
        a.open_thread_link(link(), w, cx);
    });
    assert!(h.act(|a, _, _| a.chat.thread.as_ref().is_some_and(|p| p.thread.id == t)));
    h.act(|a, _, cx| a.close_thread(cx));
    h.act(|a, w, cx| {
        a.prefs.synced.proto.insert("split-threads", 0);
        a.open_thread_link(link(), w, cx);
    });
    assert!(h.act(|a, _, _| a.chat.thread.is_none() && a.sel.channel == Some(t)));
}

#[gpui::test]
fn reads_messages_in_the_viewed_channel_only(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    phoenix_app::tts::record();
    let (here, there) = (h.channels[0], h.channels[1]);
    h.act(|a, _, cx| {
        a.vc.deafened = false;
        a.prefs.local.ui.insert("read-all".into(), 1);
        a.sel.channel = Some(here);
        a.vc.deafened = false;
        let mut users: Vec<_> = a.users.keys().copied().filter(|u| *u != a.me.id && !a.nav.is_blocked(*u) && !a.nav.is_ignored(*u)).collect();
        users.sort_by_key(|u| u.0);
        let author = users[0];
        a.append_message(Message { id: Id(9_100_001), channel: here, author, content: "bonjour".into(), ..Default::default() }, cx);
        a.append_message(Message { id: Id(9_100_002), channel: there, author, content: "ailleurs".into(), ..Default::default() }, cx);
        a.prefs.local.ui.insert("read-all".into(), 2);
        a.append_message(Message { id: Id(9_100_003), channel: here, author, content: "jamais".into(), ..Default::default() }, cx);
    });
    let said = phoenix_app::tts::recorded();
    assert!(said.iter().any(|u| u.text.ends_with("bonjour") && !u.interrupt), "{said:?}");
    assert!(!said.iter().any(|u| u.text.contains("ailleurs") || u.text.contains("jamais")), "{said:?}");
}

#[gpui::test]
fn composer_markdown_is_styled_while_typing(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let ranges = |h: &mut Harness| h.act(|a, _, cx| a.composer.read(cx).decorations().iter().map(|d| (d.range.clone(), d.style.font_weight)).collect::<Vec<_>>());
    h.act(|a, w, cx| {
        a.prefs.synced.proto.insert("md-preview", 1);
        a.prefs.synced.proto.insert("legacy-input", 0);
        a.composer.update(cx, |s, cx| s.set_value("a **b**", w, cx));
        phoenix_app::ui::chat::rich_input::sync(a, cx);
    });
    assert_eq!(
        ranges(&mut h),
        vec![(2..4, Some(gpui::FontWeight::SEMIBOLD)), (4..5, Some(gpui::FontWeight::BOLD)), (5..7, Some(gpui::FontWeight::SEMIBOLD))]
    );
    h.act(|a, _, cx| assert!(!phoenix_app::ui::chat::rich_input::needs_sync(a, cx)));
    h.act(|a, _, cx| {
        a.prefs.synced.proto.insert("md-preview", 0);
        phoenix_app::ui::chat::rich_input::sync(a, cx);
    });
    assert!(ranges(&mut h).is_empty());
}

#[gpui::test]
fn inserted_mentions_are_pills_without_a_render(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let state = |h: &mut Harness| {
        h.act(|a, _, cx| {
            let s = a.composer.read(cx);
            (s.value().to_string(), s.tokens().iter().map(|t| (t.range(), t.token().text().to_string())).collect::<Vec<_>>())
        })
    };
    h.act(|a, w, cx| {
        a.prefs.synced.proto.insert("md-preview", 1);
        a.prefs.synced.proto.insert("legacy-input", 0);
        a.composer.update(cx, |s, cx| {
            s.set_value("hi there".to_string(), w, cx);
            s.set_selected_range(3..3, cx);
        });
        phoenix_app::ui::chat::rich_input::insert_mention(a, "<@42>".into(), w, cx);
    });
    assert_eq!(state(&mut h), ("hi <@42>there".to_string(), vec![(3..8, "<@42>".to_string())]));
    h.act(|a, w, cx| {
        a.composer.update(cx, |s, cx| s.set_selected_range(13..13, cx));
        phoenix_app::ui::chat::rich_input::insert_mention(a, "<#7>".into(), w, cx);
        phoenix_app::ui::chat::rich_input::insert_mention(a, "<@&9>".into(), w, cx);
        let area = a.composer.clone();
        phoenix_app::ui::chat::rich_input::insert_at_cursor(a, &area, "<:cat:5>".into(), w, cx);
    });
    let (text, toks) = state(&mut h);
    assert_eq!(text, "hi <@42>there<#7><@&9><:cat:5>");
    assert_eq!(toks.iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["<@42>", "<#7>", "<@&9>", "<:cat:5>"]);
    h.act(|a, _, cx| assert!(!phoenix_app::ui::chat::rich_input::needs_sync(a, cx)));
}

fn caret_after(h: &mut Harness, text: &str, preview: bool) -> f32 {
    h.act(|a, w, cx| {
        a.prefs.synced.proto.insert("md-preview", preview as u64);
        a.prefs.synced.proto.insert("legacy-input", 0);
        a.composer.update(cx, |s, cx| {
            s.set_value(text.to_string(), w, cx);
            s.focus(w, cx);
        });
        phoenix_app::ui::chat::rich_input::sync(a, cx);
        w.refresh();
    });
    h.act(|_, w, _| w.refresh());
    h.act(|a, _, cx| f32::from(a.composer.read(cx).cursor_layout().expect("caret laid out").0.left()))
}

#[gpui::test]
fn composer_quote_hides_its_marker_and_indents_the_caret(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let plain = caret_after(&mut h, "ab", true);
    let quoted = caret_after(&mut h, "> ab", true);
    assert!((quoted - plain - 16.).abs() < 0.5, "plain {plain} quoted {quoted}");
    let lines = h.act(|a, _, cx| a.composer.read(cx).rich_decorations().lines().len());
    assert_eq!(lines, 1);
}

#[gpui::test]
fn composer_inline_code_gets_the_code_font_and_a_bordered_box(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let start = caret_after(&mut h, "", true);
    let off = caret_after(&mut h, "`abcdefgh`", false) - start;
    let on = caret_after(&mut h, "`abcdefgh`", true) - start;
    assert!(on > off, "the code box border moves the caret: off {off} on {on}");
    let code = h.act(|a, _, cx| {
        let rich = a.composer.read(cx).rich_decorations().spans().to_vec();
        rich.iter().any(|s| s.font_size == Some(gpui::px(13.6)) && s.font_family.is_some())
            && rich.iter().any(|s| s.text_box.as_ref().is_some_and(|b| b.border_width == gpui::px(1.)))
    });
    assert!(code);
    let state = h.act(|a, _, cx| phoenix_app::ui::chat::rich_input::needs_sync(a, cx));
    assert!(!state);
}

#[gpui::test]
fn composer_tokens_follow_the_preview_setting(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let ch = h.channels[0];
    let tokens = |h: &mut Harness| h.act(|a, _, cx| a.composer.read(cx).tokens().iter().map(|t| t.token().label().to_string()).collect::<Vec<_>>());
    h.act(|a, w, cx| {
        a.prefs.synced.proto.insert("md-preview", 1);
        a.prefs.synced.proto.insert("legacy-input", 0);
        a.composer.update(cx, |s, cx| s.set_value(format!("go <#{}> now", ch.0), w, cx));
        phoenix_app::ui::chat::rich_input::sync(a, cx);
    });
    let name = h.act(|a, _, _| a.channels[&ch].name.to_string());
    assert_eq!(tokens(&mut h), vec![format!("#{name}")]);
    h.act(|a, _, cx| {
        a.prefs.synced.proto.insert("legacy-input", 1);
        phoenix_app::ui::chat::rich_input::sync(a, cx);
    });
    assert!(tokens(&mut h).is_empty());
}

#[gpui::test]
fn message_edit_uses_the_rich_composer(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let here = h.channels[0];
    let id = Id(9_200_001);
    h.act(|a, w, cx| {
        a.prefs.synced.proto.insert("md-preview", 1);
        a.prefs.synced.proto.insert("legacy-input", 0);
        let me = a.me.id;
        a.append_message(Message { id, channel: here, author: me, content: "a **b**\nsecond".into(), ..Default::default() }, cx);
        a.start_edit(id, w, cx);
    });
    h.act(|a, _, cx| phoenix_app::ui::chat::rich_input::sync(a, cx));
    let (value, bold) = h.act(|a, _, cx| {
        let s = a.chat.edit.as_ref().expect("editing").input.read(cx);
        (s.value().to_string(), s.decorations().iter().any(|d| d.style.font_weight == Some(gpui::FontWeight::BOLD)))
    });
    assert_eq!(value, "a **b**\nsecond");
    assert!(bold);
    h.act(|a, w, cx| {
        phoenix_app::ui::pickers::open(a, phoenix_app::ui::pickers::Tab::Emoji, phoenix_app::ui::pickers::EmojiTarget::Edit, w, cx);
        phoenix_app::ui::pickers::pick(a, phoenix_app::ui::pickers::PickItem::Unicode(0), false, w, cx);
    });
    let (edit_len, composer) = h.act(|a, _, cx| (a.chat.edit.as_ref().unwrap().input.read(cx).value().len(), a.composer.read(cx).value().to_string()));
    assert!(edit_len > "a **b**\nsecond".len());
    assert!(composer.is_empty());
    h.act(|a, w, cx| a.cancel_edit(w, cx));
    assert!(h.act(|a, _, cx| a.chat.edit.is_none() && !phoenix_app::ui::pickers::is_open(cx)));
}

#[gpui::test]
fn voice_switch_warning_follows_the_setting(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let (g, voice): (Id, Vec<Id>) = h.act(|a, _, _| {
        a.guilds
            .iter()
            .map(|g| (g.id, a.guild_channels.get(&g.id).into_iter().flatten().copied().filter(|c| a.channels[c].kind == ChannelKind::Voice).collect::<Vec<_>>()))
            .find(|(_, v)| v.len() >= 2)
            .unwrap()
    });
    let (here, there) = (voice[0], voice[1]);
    h.act(|a, _, _| a.vc.voice_channel = Some(here));
    assert!(h.act(|a, _, _| a.voice_switch_needs_confirm(there)));
    assert!(!h.act(|a, _, _| a.voice_switch_needs_confirm(here)));
    h.act(|a, _, cx| a.select_channel(there, cx));
    assert!(phoenix_app::actions::with_modal(|m| matches!(m, Some(phoenix_app::ui::modals::Modal::VoiceSwitch(_)))));
    assert_eq!(h.act(|a, _, _| a.vc.voice_channel), Some(here));
    phoenix_app::actions::close_modal();
    h.act(|a, _, _| {
        a.prefs.local.ui.insert("vo-switch-warn".into(), 0);
    });
    assert!(!h.act(|a, _, _| a.voice_switch_needs_confirm(there)));
    h.act(|a, _, _| {
        a.prefs.local.ui.remove("vo-switch-warn");
        if let Some(gg) = a.guilds.iter_mut().find(|x| x.id == g) {
            gg.afk_channel = Some(here);
        }
    });
    assert!(!h.act(|a, _, _| a.voice_switch_needs_confirm(there)));
}

#[gpui::test]
fn server_preview_opens_a_readable_channel_and_returns_to_discovery(cx: &mut TestAppContext) {
    use phoenix_app::{backend::AppEvent, ui::{discovery, join_flow}};

    let mut h = setup(cx);
    h.act(|app, _, cx| {
        let guild = app.sel.guild.unwrap();
        let channel = app.channels[&app.sel.channel.unwrap()].clone();
        join_flow::mark_lurking(guild);
        app.handle_event(AppEvent::GuildChannels { guild, channels: vec![] }, cx);
        assert_eq!(app.sel.channel, None);

        let channel_id = channel.id;
        app.handle_event(AppEvent::GuildChannels { guild, channels: vec![channel] }, cx);
        assert_eq!(app.sel.channel, Some(channel_id));
        assert!(phoenix_app::ui::chat::composer::channel_read_only(app));

        app.handle_event(AppEvent::GuildDelete(guild), cx);
        assert!(!join_flow::is_lurking(guild));
        assert!(!app.guilds.iter().any(|g| g.id == guild));
        assert_eq!(discovery::current(), Some(discovery::Tab::Servers));
        discovery::close();
    });
}

#[gpui::test]
fn server_tag_opens_from_the_full_profile(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let guild_id = h.act(|app, _, cx| {
        let guild_id = app.sel.guild.unwrap();
        let user = app.users.values_mut().find(|u| !u.bot && u.id != app.me.id).unwrap();
        user.tag = Some(("TEST".into(), None));
        user.tag_guild = Some(guild_id);
        let user_id = user.id;
        app.open_profile_modal(user_id, cx);
        guild_id
    });
    let center = h.vcx.debug_bounds("profile-server-tag").expect("profile tag is visible").center();
    let zoom = h.vcx.update(|window, _| window.page_zoom());
    let position = gpui::point(center.x * zoom, center.y * zoom);
    let modifiers = gpui::Modifiers::none();
    h.vcx.simulate_mouse_move(position, None::<gpui::MouseButton>, modifiers);
    h.vcx.run_until_parked();
    h.vcx.simulate_click(position, modifiers);
    assert!(h.act(|app, _, _| app.people.tag_popout.as_ref().is_some_and(|popout| popout.guild_id == guild_id)));
}

#[gpui::test]
fn server_navigation_restores_its_last_channel_and_message_position(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let channel = h.channels[0];
    let (guild, other_guild, position) = h.act(|app, _, _| {
        let guild = app.sel.guild.unwrap();
        let other_guild = app.guilds.iter().find(|g| g.id != guild).unwrap().id;
        assert_eq!(app.sel.channel, Some(channel));
        assert!(app.lists.message_list.viewport_bounds().size.height > gpui::px(0.));
        let item_ix = 4;
        let message = app.messages[&channel].msgs[item_ix - 1].id;
        app.lists.message_list.scroll_to(gpui::ListOffset { item_ix, offset_in_item: gpui::px(7.) });
        (guild, other_guild, phoenix_app::ui::home::data::ScrollPosition { message, offset: 7 })
    });
    h.act(|app, _, cx| app.select_guild(Some(other_guild), cx));
    assert_eq!(h.act(|app, _, _| app.nav.scroll_positions.get(&channel).copied()), Some(position));
    h.act(|app, _, cx| app.select_guild(Some(guild), cx));
    h.act(|app, _, _| {
        assert_eq!(app.sel.channel, Some(channel));
        assert!(!app.chat.at_bottom);
        let top = app.lists.message_list.logical_scroll_top();
        assert_eq!(app.messages[&channel].msgs[top.item_ix - 1].id, position.message);
        assert_eq!(top.offset_in_item, gpui::px(7.));
    });
}

#[cfg(target_os = "linux")]
#[used]
#[unsafe(link_section = ".init_array")]
static ARM_BEFORE_MAIN: extern "C" fn() = {
    extern "C" fn arm_before_main() {
        phoenix_api::paths::sandbox();
        phoenix_app::i18n::use_test_defaults();
        phoenix_app::history_ui::use_inline_layout();
    }
    arm_before_main
};

#[gpui::test]
fn a_hundred_servers_without_nitro_sends_no_join(cx: &mut TestAppContext) {
    use phoenix_app::ui::modals::accept_invite::{self, AcceptInviteHost as _};
    use phoenix_app::ui::home::data::{NavReply, NavRequest};
    use phoenix_app::ui::modals::Modal;

    let mock = MockBackend::synchronous();
    mock.drop_premium();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("x".into()))).unwrap();
    cx.update(gpui_component::init);
    let backend: Arc<dyn Backend> = Arc::new(mock.clone());
    let window = cx.add_window(|w, cx| PhoenixApp::new(backend, w, cx));
    window.update(cx, |app, _, cx| app.apply_ready(ready, cx)).unwrap();
    let vcx = VisualTestContext::from_window(window.into(), cx);
    let mut h = Harness { window, vcx, channels: Vec::new() };
    h.vcx.run_until_parked();
    let code = phoenix_app::mock::writes_mock::JOIN_INVITE;
    let NavReply::Invite(preview) = futures::executor::block_on(mock.nav(NavRequest::FetchInvite(code.into()))).unwrap() else { panic!("no preview") };
    h.act(|a, _, _| {
        let spare = a.guilds[0].clone();
        a.guilds.resize(100, spare);
    });
    h.act(|a, _, cx| {
        accept_invite::open_loading(code);
        accept_invite::show(code, Ok(*preview));
        a.accept_invite(cx);
    });
    h.vcx.run_until_parked();
    let guild = phoenix_app::mock::writes_mock::JOIN_GUILD;
    assert!(h.act(|a, _, _| a.guilds.iter().all(|g| g.id != guild)));
    assert!(phoenix_app::actions::with_modal(|m| matches!(m, Some(Modal::AcceptInvite(s)) if !s.busy)));
    h.act(|a, _, cx| a.accept_embed_invite(code.into(), 0, Some(guild), None, cx));
    h.vcx.run_until_parked();
    assert!(h.act(|a, _, _| a.guilds.iter().all(|g| g.id != guild)));
    assert!(phoenix_app::actions::with_modal(|m| matches!(m, Some(Modal::GuildCap))));
}

#[gpui::test]
fn joining_saves_the_switches_and_sends_the_nickname_after_the_rules(cx: &mut TestAppContext) {
    use phoenix_app::backend::AppEvent;
    use phoenix_app::ui::modals::accept_invite::{self, AcceptInviteHost as _, JoinEdit};
    use phoenix_app::ui::home::data::{NavReply, NavRequest};

    let mock = MockBackend::synchronous();
    let guild = phoenix_app::mock::writes_mock::JOIN_GUILD;
    mock.require_rules(guild);
    let ready = futures::executor::block_on(mock.login(Credentials::Token("x".into()))).unwrap();
    cx.update(gpui_component::init);
    let backend: Arc<dyn Backend> = Arc::new(mock.clone());
    let window = cx.add_window(|w, cx| PhoenixApp::new(backend, w, cx));
    window.update(cx, |app, _, cx| app.apply_ready(ready, cx)).unwrap();
    let vcx = VisualTestContext::from_window(window.into(), cx);
    let mut h = Harness { window, vcx, channels: Vec::new() };
    h.vcx.run_until_parked();
    let code = phoenix_app::mock::writes_mock::JOIN_INVITE;
    let NavReply::Invite(preview) = futures::executor::block_on(mock.nav(NavRequest::FetchInvite(code.into()))).unwrap() else { panic!("no preview") };
    h.act(|a, _, cx| {
        accept_invite::open_loading(code);
        accept_invite::show(code, Ok(*preview));
        accept_invite::set_nickname("Al".into());
        a.edit_join_settings(JoinEdit::AllowDms(false), cx);
        a.accept_invite(cx);
    });
    let nick = |a: &PhoenixApp| a.members.get(&guild).and_then(|m| m.iter().find(|m| m.user == a.me.id)).and_then(|m| m.nick.clone());
    assert!(phoenix_app::ui::settings::account::dm_restricted().contains(&guild.0));
    assert!(h.act(|a, _, _| a.pending_nicks.len() == 1 && nick(a).is_none()));
    futures::executor::block_on(mock.nav(NavRequest::SubmitMemberVerification { guild, version: "v".into(), form_fields: Vec::new() })).unwrap();
    h.act(|a, _, cx| {
        let channels = a.channels.values().filter(|c| c.guild == Some(guild)).cloned().collect();
        a.handle_event(AppEvent::GuildChannels { guild, channels }, cx);
        assert!(a.pending_nicks.is_empty());
    });
    h.vcx.run_until_parked();
    assert_eq!(h.act(|a, _, _| nick(a)), Some("Al".into()));
}

#[gpui::test]
fn the_pending_rules_banner_opens_the_rules_form_and_sending_it_clears_the_banner(cx: &mut TestAppContext) {
    use phoenix_app::ui::member_application;

    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("x".into()))).unwrap();
    cx.update(gpui_component::init);
    let backend: Arc<dyn Backend> = Arc::new(mock.clone());
    let window = cx.add_window(|w, cx| PhoenixApp::new(backend, w, cx));
    let mut guild = Id(0);
    window
        .update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            guild = app.guilds[0].id;
            mock.require_rules(guild);
            app.select_guild(Some(guild), cx);
            let text = app.guild_channels[&guild].iter().copied().find(|c| app.channels[c].kind == ChannelKind::Text).unwrap();
            app.select_channel(text, cx);
        })
        .unwrap();
    let vcx = VisualTestContext::from_window(window.into(), cx);
    let mut h = Harness { window, vcx, channels: Vec::new() };
    h.vcx.run_until_parked();
    let click = |h: &mut Harness, selector: &'static str| {
        let center = h.vcx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} not drawn")).center();
        let zoom = h.vcx.update(|window, _| window.page_zoom());
        let at = gpui::point(center.x * zoom, center.y * zoom);
        h.vcx.simulate_mouse_move(at, None::<gpui::MouseButton>, gpui::Modifiers::none());
        h.vcx.run_until_parked();
        h.vcx.simulate_click(at, gpui::Modifiers::none());
        h.vcx.run_until_parked();
    };
    click(&mut h, "member-rules-open");
    assert!(member_application::is_open(), "the banner did not open the rules form");
    click(&mut h, "app-form-submit");
    assert!(mock.my_membership(guild).is_some_and(|m| m.pending), "sent before the box was ticked");
    click(&mut h, "app-form-agree");
    click(&mut h, "app-form-submit");
    assert!(mock.my_membership(guild).is_some_and(|m| !m.pending), "the rules were not sent as member verification");
    assert!(!member_application::is_open());
    h.act(|_, _, cx| cx.notify());
    h.vcx.run_until_parked();
    assert!(h.act(|a, _, cx| phoenix_app::ui::join_flow::rules_banner(a, cx).is_none()));
}
