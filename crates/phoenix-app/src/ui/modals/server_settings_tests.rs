use crate::{
    actions::with_modal,
    app::PhoenixApp,
    ui::modals::{
        Modal,
        server_settings::{available_section, section_index},
    },
};

#[gpui::test]
fn member_without_permissions_gets_no_server_settings(cx: &mut gpui::TestAppContext) {
    use crate::{backend::{Backend, Credentials}, mock::MockBackend};
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    let guild = ready.guilds[0].id;
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
    window.update(cx, |app, _, cx| {
        app.apply_ready(ready, cx);
        let profile = section_index("menu.gs.profile");
        assert_eq!(available_section(app, guild, profile), None);
        app.open_server_settings(guild, profile, cx);
        assert!(with_modal(|m| m.is_none()));

        app.guilds[0].owner = Some(app.me.id);
        assert_eq!(available_section(app, guild, profile), Some(profile));
        app.open_server_settings(guild, profile, cx);
        assert!(with_modal(|m| matches!(m, Some(Modal::ServerSettings(s)) if s.guild == guild)));
        crate::actions::close_modal();
    }).unwrap();
}

#[gpui::test]
fn reopening_server_settings_reads_the_integrations_again(cx: &mut gpui::TestAppContext) {
    use crate::{backend::{Backend, Credentials}, mock::MockBackend, model::Id, ui::server_pages};
    use phoenix_api::{models::Snowflake, rest::guild_server::ServerCall};
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    let guild = ready.guilds[0].id;
    let other = Id(guild.0 + 1);
    let call = |g: Id| ServerCall::Integrations { guild: Snowflake(g.0) };
    let kept = ServerCall::Guild { guild: Snowflake(guild.0) };
    let stale = serde_json::json!("stale");
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
    window.update(cx, |app, _, cx| {
        app.apply_ready(ready, cx);
        app.guilds[0].owner = Some(app.me.id);
        app.open_server_settings(guild, 0, cx);
        for g in [guild, other] {
            server_pages::fetch(app, g, call(g), cx);
        }
        server_pages::fetch(app, guild, kept.clone(), cx);
    }).unwrap();
    cx.run_until_parked();
    window.update(cx, |app, _, cx| {
        for g in [guild, other] {
            server_pages::update_cached(g, &call(g), |v| *v = stale.clone());
        }
        server_pages::update_cached(guild, &kept, |v| *v = stale.clone());
        app.open_server_settings(guild, 0, cx);
        assert_eq!(server_pages::fetch(app, guild, call(guild), cx), Some(stale.clone()));
        crate::actions::close_modal();
        app.open_server_settings(guild, 0, cx);
        assert_eq!(server_pages::cached(other, &call(other)), Some(stale.clone()));
        assert_eq!(server_pages::cached(guild, &kept), Some(stale.clone()));
        assert_eq!(server_pages::fetch(app, guild, call(guild), cx), None);
    }).unwrap();
    cx.run_until_parked();
    let fresh = server_pages::cached(guild, &call(guild));
    assert!(fresh.is_some_and(|v| v != stale));
    crate::actions::close_modal();
}

#[gpui::test]
fn an_integration_page_for_a_gone_app_returns_to_the_list(cx: &mut gpui::TestAppContext) {
    use crate::{backend::{Backend, Credentials}, mock::MockBackend, ui::server_pages::{self, Sub, integrations}};
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    let guild = ready.guilds[0].id;
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
    window.update(cx, |app, _, cx| {
        app.apply_ready(ready, cx);
        server_pages::set_sub(guild, integrations::SECTION, Sub::App("7".into()));
        integrations::render(app, guild, cx);
        assert_eq!(server_pages::sub(guild, integrations::SECTION), Sub::App("7".into()));
    }).unwrap();
    cx.run_until_parked();
    window.update(cx, |app, _, cx| {
        integrations::render(app, guild, cx);
        assert_eq!(server_pages::sub(guild, integrations::SECTION), Sub::Root);
    }).unwrap();
}

fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    cx.run_until_parked();
    let bounds = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not on screen"));
    cx.simulate_click(bounds.center(), gpui::Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn role_member_dialog_buttons_work_when_clicked(cx: &mut gpui::TestAppContext) {
    use crate::{actions::ActionRequest, backend::{Backend, Credentials}, mock::MockBackend, model::Id};
    use crate::ui::modals::server_settings::roles::Editor;
    use phoenix_api::{models::Snowflake, rest::guild_manage::AdminCall};
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    let guild = ready.guilds[0].id;
    let backend = mock.clone();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(backend), w, cx));
    let (role, other) = window
        .update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            app.guilds[0].owner = Some(app.me.id);
            let (role, other) = (app.roles[&guild][0].id, app.roles[&guild][1].id);
            for r in [role, other] {
                futures::executor::block_on(mock.action(ActionRequest::SetRole { guild, user: Id(2), role: r, add: true })).unwrap();
            }
            if let Some(members) = app.members.get_mut(&guild) {
                members.retain(|m| m.user != Id(2));
            }
            app.open_server_settings(guild, section_index("menu.gs.roles"), cx);
            (role, other)
        })
        .unwrap();
    let cx = &mut gpui::VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    let holds = |r: Id| {
        let call = AdminCall::RoleMemberIds { guild: Snowflake(guild.0), role: Snowflake(r.0) };
        let crate::actions::ActionReply::Json(v) = futures::executor::block_on(mock.action(ActionRequest::Admin(call))).unwrap() else { panic!("no ids") };
        v.as_array().unwrap().iter().any(|x| x == "2")
    };
    let open = |add: bool| {
        with_modal(|m| {
            let Some(Modal::ServerSettings(s)) = m else { panic!("server settings closed") };
            let mut e = Editor::new(&serde_json::json!({ "id": role.0.to_string(), "name": "r" }), false);
            e.members = Some(vec![2]);
            s.role = Some(e);
            if add {
                s.role_add = Some(crate::ui::modals::channel_perms::AddMembers { search: None, picked: vec![(Id(3), 1)] });
            } else {
                s.role_remove = Some(2);
            }
        });
    };
    open(false);
    window.update(cx, |_, _, cx| cx.notify()).unwrap();
    click(cx, "ss-role-rm-ok");
    assert!(!holds(role));
    assert!(holds(other), "removing one role stripped the others");
    assert!(with_modal(|m| matches!(m, Some(Modal::ServerSettings(s)) if s.role_remove.is_none() && s.role.as_ref().is_some_and(|e| e.members == Some(vec![])))));
    open(true);
    window.update(cx, |_, _, cx| cx.notify()).unwrap();
    click(cx, "ss-role-am-add");
    assert!(with_modal(|m| matches!(m, Some(Modal::ServerSettings(s)) if s.role_add.is_none())));
    crate::actions::close_modal();
}

#[gpui::test]
fn members_entry_opens_the_member_page_with_one_search(cx: &mut gpui::TestAppContext) {
    use crate::{backend::{Backend, Credentials}, mock::MockBackend};
    use phoenix_modals_ui::server_settings::members_page;
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    let guild = ready.guilds[0].id;
    mock.claim_guild(guild);
    let backend = mock.clone();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(backend), w, cx));
    window
        .update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            app.guilds[0].owner = Some(app.me.id);
            app.select_guild(Some(guild), cx);
        })
        .unwrap();
    let cx = &mut gpui::VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    window.update(cx, |_, _, cx| cx.notify()).unwrap();
    click(cx, "g-members");
    window.update(cx, |app, _, _| assert!(members_page::is_open(app))).unwrap();
    assert!(cx.debug_bounds("members-page").is_some());
    assert!(with_modal(|m| m.is_none()));
    assert_eq!(mock.member_searches(), 1);
    click(cx, "g-members");
    assert_eq!(mock.member_searches(), 1);
    window
        .update(cx, |app, _, cx| {
            let channel = app.sel.channel.unwrap();
            phoenix_host::SharedHost::select_channel(app, channel, cx);
            assert!(!members_page::is_open(app));
        })
        .unwrap();
}

#[gpui::test]
fn members_page_is_exclusive_and_ignores_another_server_upload(cx: &mut gpui::TestAppContext) {
    use crate::{backend::{Backend, Credentials}, mock::MockBackend, model::Id};
    use phoenix_modals_ui::server_settings::{members_page, upload_picked, with_state};
    use phoenix_nav_ui::sidebar_view::SidebarHost;
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    let guild = ready.guilds[0].id;
    mock.claim_guild(guild);
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
    window
        .update(cx, |app, _, cx| {
            app.apply_ready(ready, cx);
            app.guilds[0].owner = Some(app.me.id);
            app.select_guild(Some(guild), cx);
        })
        .unwrap();
    let cx = &mut gpui::VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    window
        .update(cx, |app, window, cx| {
            app.open_community(guild, cx);
            app.open_members(guild, cx);
            assert!(members_page::is_open(app));
            assert!(!app.community_open(cx));
            app.open_community(guild, cx);
            assert!(app.community_open(cx));
            assert!(!members_page::is_open(app));
            app.open_members(guild, cx);

            upload_picked(app, Id(guild.0 + 1), "icon", "other.png".into(), cx);
            assert_eq!(with_state(|s| s.uploads.len()), Some(0));
            upload_picked(app, guild, "icon", "same.png".into(), cx);
            assert_eq!(with_state(|s| s.uploads.len()), Some(1));

            with_state(|s| s.prune = Some(Default::default()));
            app.escape_stack(window, cx);
            assert_eq!(with_state(|s| s.prune.is_some()), Some(false));
            assert!(members_page::is_open(app));

            app.clear_session();
            assert_eq!(with_state(|s| s.guild), None);
        })
        .unwrap();
}

#[test]
fn role_members_tab_follows_member_updates() {
    use crate::model::{Id, Member, Presence};
    use crate::ui::modals::server_settings::{State, roles::Editor, sync_role_members};
    let member = |user: u64, roles: Vec<Id>| Member {
        user: Id(user),
        roles,
        presence: Presence::Online,
        activity: None,
        nick: None,
        avatar: None,
        decoration: None,
        nameplate: None,
        joined_at: None,
        rejoined: false,
        premium_since: None,
    };
    let mut s = State::new(Id(1), 0);
    s.data.insert("counts", serde_json::json!({ "7": 2 }));
    let mut e = Editor::new(&serde_json::json!({ "id": "7" }), false);
    e.members = Some(vec![1, 9]);
    s.role = Some(e);
    sync_role_members(&mut s, &[], &[member(1, vec![]), member(2, vec![Id(7)]), member(3, vec![Id(7)])]);
    assert_eq!(s.role.as_ref().unwrap().members, Some(vec![9, 2, 3]));
    assert_eq!(s.data["counts"]["7"], 3);
}

#[test]
fn a_truncated_role_member_list_keeps_its_count_until_a_role_really_changes() {
    use crate::model::{Id, Member, Presence};
    use crate::ui::modals::server_settings::{State, roles::Editor, sync_role_members};
    let member = |user: u64, roles: Vec<Id>| Member {
        user: Id(user),
        roles,
        presence: Presence::Online,
        activity: None,
        nick: None,
        avatar: None,
        decoration: None,
        nameplate: None,
        joined_at: None,
        rejoined: false,
        premium_since: None,
    };
    let mut s = State::new(Id(1), 0);
    s.data.insert("counts", serde_json::json!({ "7": 250 }));
    let mut e = Editor::new(&serde_json::json!({ "id": "7" }), false);
    e.members = Some(vec![1]);
    s.role = Some(e);
    let holders = [member(1, vec![Id(7)]), member(2, vec![Id(7)]), member(3, vec![])];
    sync_role_members(&mut s, &[], &holders);
    sync_role_members(&mut s, &holders, &holders);
    assert_eq!(s.role.as_ref().unwrap().members, Some(vec![1]));
    assert_eq!(s.data["counts"]["7"], 250);
    let after = [member(1, vec![Id(7)]), member(2, vec![]), member(3, vec![Id(7)])];
    sync_role_members(&mut s, &holders, &after);
    assert_eq!(s.role.as_ref().unwrap().members, Some(vec![1, 3]));
    assert_eq!(s.data["counts"]["7"], 250);
    sync_role_members(&mut s, &after, &[member(1, vec![]), member(3, vec![Id(7)])]);
    assert_eq!(s.data["counts"]["7"], 249);
}

#[gpui::test]
fn a_change_to_my_own_user_reaches_the_account(cx: &mut gpui::TestAppContext) {
    use crate::{backend::{AppEvent, Backend, Credentials}, mock::MockBackend, model::ImageRef};
    let mock = MockBackend::synchronous();
    let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
    cx.update(gpui_component::init);
    let window = cx.add_window(|w, cx| PhoenixApp::new(std::sync::Arc::new(mock), w, cx));
    window.update(cx, |app, _, cx| {
        app.apply_ready(ready, cx);
        let old = app.me.clone();
        let mut me = old.clone();
        me.avatar = ImageRef::Default(0);
        app.handle_event(AppEvent::Users(vec![me.clone()]), cx);
        app.handle_event(AppEvent::MeUpdate(me), cx);
        assert_eq!(app.me.avatar, ImageRef::Default(0));
        app.handle_event(AppEvent::Users(vec![old]), cx);
        assert_eq!(app.me.avatar, ImageRef::Default(0));
    }).unwrap();
}
