pub use phoenix_login_ui::gate::*;
pub use phoenix_login_ui::text::violation_text;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use std::time::Duration;

    use phoenix_backend::backend::{AgeCheck, ManualReviewReply};
    use phoenix_login_ui::{gate::{NoticeKind, age_notice_parts}, host::LoginAction, state::{AgeModal, AgeStatus, AgeStep, ManualMethods}};

    use crate::{app::PhoenixApp, auth::gate, backend::AccountStatus, mock::MockBackend};

    fn login(app: &mut PhoenixApp, who: &str, window: &mut gpui::Window, cx: &mut gpui::Context<PhoenixApp>) {
        app.login.email.update(cx, |s, cx| s.set_value(who, window, cx));
        app.login.password.update(cx, |s, cx| s.set_value("pw", window, cx));
        app.submit_login(window, cx);
    }

    #[gpui::test]
    fn new_location_code_authorizes_then_logs_in(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window.update(cx, |app, window, cx| login(app, "location@phoenix.demo", window, cx)).unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, window, cx| {
                assert_eq!(app.login.account, Some(AccountStatus::PhoneAuthorization));
                assert!(app.login.error.is_none());
                gate::submit_phone(app, "000000".into(), window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, window, cx| {
                assert_eq!(app.login_ui.phone.error.as_deref(), Some("Invalid verification code"));
                assert_eq!(app.login.account, Some(AccountStatus::PhoneAuthorization));
                gate::submit_phone(app, "123456".into(), window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, _, _| {
                assert_eq!(app.login.account, None);
                assert!(app.screen != crate::app::Screen::Login);
            })
            .unwrap();
    }

    #[gpui::test]
    fn cancel_keeps_the_typed_login(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window.update(cx, |app, window, cx| login(app, "location@phoenix.demo", window, cx)).unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, _, cx| {
                gate::cancel_phone(app, cx);
                assert_eq!(app.login.account, None);
                assert_eq!(app.login.email.read(cx).value().as_ref(), "location@phoenix.demo");
            })
            .unwrap();
    }

    #[gpui::test]
    fn suspended_login_opens_the_safety_hub_and_log_in_goes_back(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window.update(cx, |app, window, cx| login(app, "suspended@phoenix.demo", window, cx)).unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, window, cx| {
                assert_eq!(app.login.account, Some(AccountStatus::Suspended));
                let gate::HubState::Ready(hub) = &app.login_ui.suspended.hub else { panic!("hub not loaded") };
                assert_eq!(hub.state, 500);
                let (active, _) = hub.split(chrono::Utc::now());
                let id = active[0].id;
                assert!(!active[0].appealed);
                gate::toggle(app, 0, cx);
                gate::more(app, 0, 4, cx);
                assert_eq!(app.login_ui.suspended.shown(0, 4), 4);
                gate::open_detail(app, id, cx);
                gate::let_us_know(app, window, cx);
                assert_eq!(app.login_ui.suspended.appeal.as_ref().map(|a| a.step), Some(gate::AppealStep::SpeedBump));
                assert!(app.login_ui.suspended.appeal.as_ref().is_some_and(|a| a.note.is_some()));
                gate::appeal_back(app, cx);
                assert!(app.login_ui.suspended.appeal.is_none());
                assert_eq!(app.login_ui.suspended.detail, Some(id));
                gate::let_us_know(app, window, cx);
                gate::appeal_next(app, cx);
                gate::select_signal(app, gate::SOMETHING_ELSE, window, cx);
                let note = app.login_ui.suspended.appeal.as_ref().and_then(|a| a.note.clone()).unwrap();
                note.update(cx, |s, cx| s.set_value("context", window, cx));
                assert_eq!(app.login_ui.suspended.appeal.as_ref().unwrap().note_text(cx), "context");
                gate::select_signal(app, 2, window, cx);
                assert_eq!(app.login_ui.suspended.appeal.as_ref().unwrap().note_text(cx), "");
                gate::toggle_note(app, cx);
                assert!(app.login_ui.suspended.appeal.as_ref().unwrap().editing_note);
                gate::appeal_next(app, cx);
                assert_eq!(app.login_ui.suspended.appeal.as_ref().map(|a| a.step), Some(gate::AppealStep::Confirm));
                gate::appeal_next(app, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, window, cx| {
                let appeal = app.login_ui.suspended.appeal.clone().expect("appeal open");
                assert_eq!((appeal.step, appeal.signal, appeal.error), (gate::AppealStep::Sent, Some(2), None));
                assert!(gate::violation(app, appeal.violation).is_some_and(|v| v.appealed));
                gate::appeal_next(app, cx);
                assert!(app.login_ui.suspended.appeal.is_none());
                gate::close_detail(app, cx);
                assert!(app.login_ui.suspended.detail.is_none());
                gate::close_suspended(app, window, cx);
                assert_eq!(app.login.account, None);
                assert!(app.login.email.read(cx).value().is_empty());
                assert_eq!(app.login_ui.suspended.hub, gate::HubState::Loading);
            })
            .unwrap();
        window.update(cx, |app, window, cx| login(app, "suspended-expired@phoenix.demo", window, cx)).unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, _, _| {
                assert_eq!(app.login.account, Some(AccountStatus::Suspended));
                assert_eq!(app.login_ui.suspended.hub, gate::HubState::Expired);
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_suspended_account_found_at_the_mfa_step_opens_the_safety_hub(cx: &mut gpui::TestAppContext) {
        let (backend, window) = window_for("suspended-mfa@phoenix.demo", cx);
        window
            .update(cx, |app, window, cx| {
                assert!(app.login.mfa_step);
                app.login.mfa.update(cx, |s, cx| s.set_value("123456", window, cx));
                crate::auth::submit_mfa(app, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, window, cx| {
                assert_eq!(app.login.account, Some(AccountStatus::Suspended));
                assert!(matches!(app.login_ui.suspended.hub, gate::HubState::Ready(_)));
                assert!(!app.login.mfa_step);
                assert!(app.login_ui.mfa.error.is_none());
                assert!(app.login.error.is_none());
                assert!(!crate::backend::Backend::needs_mfa(backend.as_ref()));
                gate::close_suspended(app, window, cx);
                login(app, "invalid@phoenix.demo", window, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, _, _| {
                assert!(!app.login.mfa_step);
                assert!(app.login.error.is_some());
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_security_key_failure_explains_itself_and_offers_another_way(cx: &mut gpui::TestAppContext) {
        use phoenix_backend::types::auth::MfaSlide;
        let generic = phoenix_i18n::t!("login_mfa.error_generic");
        for (who, key, methods) in [
            ("key@phoenix.demo", "login_mfa.key_unsupported", 1),
            ("key-offline@phoenix.demo", "login.network_error", 1),
            ("key-denied@phoenix.demo", "login_mfa.key_refused_because", 3),
        ] {
            let (_, window) = window_for(who, cx);
            act(window, cx, LoginAction::MfaWebauthn);
            window
                .update(cx, |app, _, _| {
                    let flow = &app.login_ui.mfa;
                    assert!(flow.key_failed && !flow.submitting, "{who}");
                    let shown = flow.error.clone().unwrap();
                    assert_eq!(shown, phoenix_i18n::t!(key, message = "Invalid security key"));
                    assert_ne!(shown, generic);
                    assert_eq!(flow.methods.len(), methods);
                    assert!(app.login.mfa_step);
                })
                .unwrap();
            act(window, cx, if methods > 1 { LoginAction::MfaSlide(MfaSlide::Totp) } else { LoginAction::MfaBack });
            window
                .update(cx, |app, _, _| {
                    assert!(!app.login_ui.mfa.key_failed && app.login_ui.mfa.error.is_none());
                    assert_eq!(app.login.mfa_step, methods > 1);
                })
                .unwrap();
        }
    }

    #[gpui::test]
    fn a_security_key_pin_is_masked_counted_and_never_kept(cx: &mut gpui::TestAppContext) {
        use phoenix_backend::types::auth::MfaSlide;
        let (_, window) = window_for("key-pin@phoenix.demo", cx);
        act(window, cx, LoginAction::MfaWebauthn);
        window
            .update(cx, |app, window, cx| {
                let flow = &app.login_ui.mfa;
                assert_eq!((flow.slide, flow.pin_left, flow.error.clone()), (MfaSlide::KeyPin, Some(8), None));
                crate::auth::sync(app, window, cx);
                app.login.mfa.update(cx, |s, cx| s.set_value("0000", window, cx));
                crate::auth::submit_mfa(app, cx);
                crate::auth::sync(app, window, cx);
                assert!(app.login.mfa.read(cx).value().is_empty());
            })
            .unwrap();
        cx.run_until_parked();
        window
            .update(cx, |app, window, cx| {
                let flow = &app.login_ui.mfa;
                assert_eq!(flow.slide, MfaSlide::KeyPin);
                assert!(!flow.submitting);
                assert_eq!(flow.error.clone().unwrap(), phoenix_i18n::t!("login_mfa.key_pin_invalid", count = 7));
                app.login.mfa.update(cx, |s, cx| s.set_value("1234", window, cx));
                crate::auth::submit_mfa(app, cx);
            })
            .unwrap();
        cx.run_until_parked();
        window.update(cx, |app, _, _| assert!(app.screen == crate::app::Screen::Main)).unwrap();
    }

    #[gpui::test]
    fn a_failure_after_a_correct_pin_offers_retry_and_other_ways(cx: &mut gpui::TestAppContext) {
        use phoenix_backend::types::auth::MfaSlide;
        for (who, key) in [("key-pin-offline@phoenix.demo", "login.network_error"), ("key-pin-denied@phoenix.demo", "login_mfa.key_refused_because")] {
            let (_, window) = window_for(who, cx);
            act(window, cx, LoginAction::MfaWebauthn);
            window
                .update(cx, |app, window, cx| {
                    assert_eq!(app.login_ui.mfa.slide, MfaSlide::KeyPin, "{who}");
                    crate::auth::sync(app, window, cx);
                    app.login.mfa.update(cx, |s, cx| s.set_value("1234", window, cx));
                    crate::auth::submit_mfa(app, cx);
                })
                .unwrap();
            cx.run_until_parked();
            window
                .update(cx, |app, window, cx| {
                    crate::auth::sync(app, window, cx);
                    let flow = &app.login_ui.mfa;
                    assert_eq!(flow.slide, MfaSlide::Webauthn, "{who}");
                    assert!(flow.key_failed && !flow.submitting && app.login.mfa_step);
                    assert_eq!(flow.error.clone().unwrap(), phoenix_i18n::t!(key, message = "Invalid security key"));
                    assert_eq!(flow.methods.len(), 2);
                    assert!(app.login.mfa.read(cx).value().is_empty());
                })
                .unwrap();
        }
    }

    #[gpui::test]
    fn an_expired_ticket_goes_back_to_the_password(cx: &mut gpui::TestAppContext) {
        let (_, window) = window_for("key-expired@phoenix.demo", cx);
        act(window, cx, LoginAction::MfaWebauthn);
        window
            .update(cx, |app, _, _| {
                assert!(!app.login.mfa_step);
                assert_eq!(app.login.error.clone(), Some(phoenix_i18n::t!("login_mfa.ticket_expired")));
            })
            .unwrap();
    }

    #[gpui::test]
    fn the_passkey_link_explains_the_other_way(cx: &mut gpui::TestAppContext) {
        let backend = Arc::new(MockBackend::synchronous());
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        act(window, cx, LoginAction::Passkey);
        window.update(cx, |app, _, _| assert!(app.login_ui.passkey_note)).unwrap();
    }

    #[gpui::test]
    fn a_security_key_signs_in(cx: &mut gpui::TestAppContext) {
        let (backend, window) = window_for("key-ok@phoenix.demo", cx);
        act(window, cx, LoginAction::MfaWebauthn);
        window
            .update(cx, |app, _, _| {
                assert!(!app.login.mfa_step);
                assert!(app.screen == crate::app::Screen::Main);
                assert!(!crate::backend::Backend::needs_mfa(backend.as_ref()));
            })
            .unwrap();
    }

    fn age_status(app: &PhoenixApp) -> Option<AgeStatus> {
        app.login_ui.suspended.age.status.clone()
    }

    fn suspended_window(cx: &mut gpui::TestAppContext) -> (Arc<MockBackend>, gpui::WindowHandle<PhoenixApp>) {
        let backend = Arc::new(MockBackend::synchronous());
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window.update(cx, |app, window, cx| login(app, "coppa@phoenix.demo", window, cx)).unwrap();
        cx.run_until_parked();
        (backend, window)
    }

    fn wait(cx: &mut gpui::TestAppContext, secs: u64) {
        cx.executor().advance_clock(Duration::from_secs(secs));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_age_check_waits_two_seconds_then_fifteen_and_stops_after_five_calls(cx: &mut gpui::TestAppContext) {
        let (backend, window) = suspended_window(cx);
        window.update(cx, |app, _, cx| gate::start_age_check(app, cx)).unwrap();
        cx.run_until_parked();
        wait(cx, 1);
        assert!(backend.age_asked().is_empty());
        wait(cx, 1);
        assert_eq!(backend.age_asked().len(), 1);
        wait(cx, 14);
        assert_eq!(backend.age_asked().len(), 1);
        wait(cx, 1);
        assert_eq!(backend.age_asked().len(), 2);
        for _ in 0..3 {
            assert_eq!(window.update(cx, |app, _, _| age_status(app)).unwrap(), Some(AgeStatus::Loading));
            wait(cx, 15);
        }
        assert_eq!(window.update(cx, |app, _, _| age_status(app)).unwrap(), None);
        wait(cx, 60);
        let asked = backend.age_asked();
        assert_eq!(asked.len(), 5);
        assert!(asked.iter().all(|at| *at == asked[0]));
    }

    #[gpui::test]
    fn closing_the_suspended_page_stops_the_age_check(cx: &mut gpui::TestAppContext) {
        let (backend, window) = suspended_window(cx);
        window.update(cx, |app, _, cx| gate::start_age_check(app, cx)).unwrap();
        cx.run_until_parked();
        wait(cx, 2);
        window.update(cx, gate::close_suspended).unwrap();
        cx.run_until_parked();
        wait(cx, 60);
        assert_eq!(backend.age_asked().len(), 1);
        assert_eq!(window.update(cx, |app, _, _| age_status(app)).unwrap(), None);
    }

    #[gpui::test]
    fn each_age_status_has_its_notice_and_resolved_ones_reload_the_hub(cx: &mut gpui::TestAppContext) {
        let (backend, window) = suspended_window(cx);
        let cases = [
            (AgeCheck::Verified, AgeStatus::Verified, NoticeKind::Success, "login.age.verified", Some(LoginAction::CloseSuspended), false),
            (AgeCheck::OtherViolations, AgeStatus::OtherViolations, NoticeKind::Success, "login.age.other_violations", None, true),
            (AgeCheck::Underage, AgeStatus::Underage, NoticeKind::Critical, "login.age.underage", Some(LoginAction::AgeOpen), true),
            (AgeCheck::ManualReview, AgeStatus::ManualReview(ManualMethods::Missing), NoticeKind::Critical, "login.age.underage_review", Some(LoginAction::ManualReview), true),
        ];
        for (check, status, kind, key, action, banner) in cases {
            backend.script_age(vec![Ok(check)], Vec::new());
            window
                .update(cx, |app, _, cx| {
                    app.login_ui.suspended.hub = gate::HubState::Failed;
                    app.login_ui.suspended.open[0] = true;
                    gate::start_age_check(app, cx);
                })
                .unwrap();
            cx.run_until_parked();
            wait(cx, 2);
            let reloaded = matches!(check, AgeCheck::Verified | AgeCheck::OtherViolations);
            window
                .update(cx, |app, _, _| {
                    assert_eq!(age_status(app), Some(status.clone()));
                    assert_eq!(matches!(app.login_ui.suspended.hub, gate::HubState::Ready(_)), reloaded);
                    assert!(app.login_ui.suspended.open[0]);
                    let (shown, message, button) = age_notice_parts(&status);
                    assert_eq!((shown, button.map(|b| b.1)), (kind, action));
                    assert_eq!(message, phoenix_i18n::t!(key));
                })
                .unwrap();
            assert_eq!(status != AgeStatus::Verified, banner);
        }
        window.update(cx, |app, _, cx| gate::load_hub(app, cx)).unwrap();
        cx.run_until_parked();
        backend.script_age(vec![Ok(AgeCheck::Verified)], Vec::new());
        let mut cx = gpui::VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        assert!(cx.debug_bounds("suspended-banner").is_some());
        window.update(&mut cx, |app, _, cx| gate::start_age_check(app, cx)).unwrap();
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert!(cx.debug_bounds("suspended-banner").is_none(), "the red banner stays after verification");
        assert!(cx.debug_bounds("suspended-age-notice").is_some());
    }

    #[gpui::test]
    fn manual_review_with_methods_offers_a_retry_and_errors_are_shown(cx: &mut gpui::TestAppContext) {
        let (backend, window) = suspended_window(cx);
        backend.script_age(vec![Ok(AgeCheck::ManualReview), Err(String::new())], vec![Default::default()]);
        window.update(cx, |app, _, cx| gate::start_age_check(app, cx)).unwrap();
        cx.run_until_parked();
        wait(cx, 2);
        let status = window.update(cx, |app, _, _| age_status(app)).unwrap();
        assert_eq!(status, Some(AgeStatus::ManualReview(ManualMethods::Available)));
        assert_eq!(age_notice_parts(&status.unwrap()).2.map(|b| b.1), Some(LoginAction::AgeOpen));
        window.update(cx, |app, _, cx| gate::start_age_check(app, cx)).unwrap();
        cx.run_until_parked();
        wait(cx, 2);
        assert_eq!(window.update(cx, |app, _, _| age_status(app)).unwrap(), Some(AgeStatus::Error(String::new())));
        wait(cx, 60);
        assert_eq!(backend.age_asked().len(), 2);
    }

    fn window_for(who: &str, cx: &mut gpui::TestAppContext) -> (Arc<MockBackend>, gpui::WindowHandle<PhoenixApp>) {
        let backend = Arc::new(MockBackend::synchronous());
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(backend.clone(), w, cx));
        window.update(cx, |app, window, cx| login(app, who, window, cx)).unwrap();
        cx.run_until_parked();
        (backend, window)
    }

    fn act(window: gpui::WindowHandle<PhoenixApp>, cx: &mut gpui::TestAppContext, action: LoginAction) {
        window.update(cx, |app, window, cx| phoenix_login_ui::host::LoginHost::login_action(app, action, window, cx)).unwrap();
        cx.run_until_parked();
    }

    fn modal(window: gpui::WindowHandle<PhoenixApp>, cx: &mut gpui::TestAppContext) -> Option<AgeModal> {
        window.update(cx, |app, _, _| app.login_ui.suspended.age_modal.clone()).unwrap()
    }

    fn step(window: gpui::WindowHandle<PhoenixApp>, cx: &mut gpui::TestAppContext) -> Option<AgeStep> {
        modal(window, cx).map(|m| m.step)
    }

    #[gpui::test]
    fn only_a_global_age_check_replaces_the_appeal_with_the_age_row(cx: &mut gpui::TestAppContext) {
        for (who, shown) in [("age-ok@phoenix.demo", true), ("coppa@phoenix.demo", false)] {
            let (_, window) = window_for(who, cx);
            let id = window
                .update(cx, |app, _, _| match &app.login_ui.suspended.hub {
                    gate::HubState::Ready(hub) => hub.violations[0].id,
                    _ => panic!("hub not loaded"),
                })
                .unwrap();
            act(window, cx, LoginAction::OpenDetail(id));
            let mut visual = gpui::VisualTestContext::from_window(window.into(), cx);
            visual.run_until_parked();
            assert_eq!(visual.debug_bounds("appeal-age-confirm").is_some(), shown, "{who}");
        }
    }

    #[gpui::test]
    fn a_chosen_method_opens_the_provider_page_and_done_starts_the_check(cx: &mut gpui::TestAppContext) {
        let (backend, window) = window_for("age-ok@phoenix.demo", cx);
        act(window, cx, LoginAction::AgeOpen);
        let loaded = modal(window, cx).expect("modal");
        assert_eq!((loaded.step, loaded.list.methods.len()), (AgeStep::Methods, 3));
        assert!(!loaded.list.footer.is_empty());
        act(window, cx, LoginAction::AgeChoose(1));
        assert_eq!(step(window, cx), Some(AgeStep::Waiting { manual: false }));
        assert_eq!(backend.edit_age(|a| a.requested.clone()).unwrap(), vec![loaded.list.methods[1].clone()]);
        assert!(backend.age_asked().is_empty());
        act(window, cx, LoginAction::AgeDone);
        assert_eq!(step(window, cx), None);
        wait(cx, 2);
        assert_eq!(window.update(cx, |app, _, _| age_status(app)).unwrap(), Some(AgeStatus::Verified));
    }

    #[gpui::test]
    fn a_method_without_a_web_page_shows_an_error_and_the_modal_can_be_reopened(cx: &mut gpui::TestAppContext) {
        let (backend, window) = window_for("age-ok@phoenix.demo", cx);
        backend.edit_age(|a| a.requests = [Ok("http://example.test".to_owned()), Err(String::new()), Err("blocked".to_owned())].into());
        act(window, cx, LoginAction::AgeOpen);
        for expected in [phoenix_i18n::t!("login.age.failed").to_string(), phoenix_i18n::t!("login.age.failed").to_string(), "blocked".to_owned()] {
            act(window, cx, LoginAction::AgeChoose(0));
            let shown = modal(window, cx).expect("modal");
            assert_eq!((shown.step, shown.busy, shown.error.map(|e| e.to_string())), (AgeStep::Methods, None, Some(expected)));
        }
        act(window, cx, LoginAction::AgeClose);
        assert_eq!(step(window, cx), None);
        act(window, cx, LoginAction::AgeOpen);
        assert_eq!(step(window, cx), Some(AgeStep::Methods));
        assert!(modal(window, cx).is_some_and(|m| m.error.is_none()));
    }

    #[gpui::test]
    fn empty_and_failed_method_lists_can_be_reloaded(cx: &mut gpui::TestAppContext) {
        let (backend, window) = window_for("age-ok@phoenix.demo", cx);
        backend.edit_age(|a| a.unreachable = true);
        act(window, cx, LoginAction::AgeOpen);
        assert_eq!(step(window, cx), Some(AgeStep::LoadFailed));
        backend.edit_age(|a| {
            a.unreachable = false;
            a.methods.clear();
        });
        act(window, cx, LoginAction::AgeOpen);
        let empty = modal(window, cx).expect("modal");
        assert_eq!((empty.step, empty.list.methods.len()), (AgeStep::Methods, 0));
    }

    #[gpui::test]
    fn the_manual_review_fallback_keeps_a_way_to_ask_again_and_shows_each_answer(cx: &mut gpui::TestAppContext) {
        let (backend, window) = window_for("age-manual@phoenix.demo", cx);
        act(window, cx, LoginAction::AgeOpen);
        assert_eq!(step(window, cx), Some(AgeStep::Fallback));
        backend.edit_age(|a| a.reviews = [Err(String::new())].into());
        act(window, cx, LoginAction::ManualReview);
        assert_eq!(step(window, cx), Some(AgeStep::Fallback));
        let status = window.update(cx, |app, _, _| age_status(app)).unwrap().expect("notice");
        assert_eq!(status, AgeStatus::ReviewFailed(String::new()));
        assert_eq!(age_notice_parts(&status).2.map(|b| b.1), Some(LoginAction::ManualReview));
        let teen = ManualReviewReply::DecidedTeen { range: "13-15".into(), passed: true };
        let page = ManualReviewReply::Page("https://phoenix.demo/review".into());
        for (reply, expected) in [
            (ManualReviewReply::Submitted, AgeStep::ReviewPending),
            (teen, AgeStep::ReviewTeen { range: "13-15".into(), passed: true }),
            (page, AgeStep::Waiting { manual: true }),
        ] {
            backend.edit_age(|a| a.reviews = [Ok(reply)].into());
            act(window, cx, LoginAction::ManualReview);
            assert_eq!(step(window, cx), Some(expected));
        }
        assert!(backend.age_asked().is_empty());
    }

    #[gpui::test]
    fn a_closed_modal_ignores_a_late_method_list(cx: &mut gpui::TestAppContext) {
        let (_, window) = window_for("age-ok@phoenix.demo", cx);
        window
            .update(cx, |app, _, cx| {
                gate::open_age(app, cx);
                gate::close_age(app, cx);
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(step(window, cx), None);
    }

    #[gpui::test]
    fn the_check_is_dated_when_the_modal_opens_and_a_reload_keeps_that_date(cx: &mut gpui::TestAppContext) {
        let (backend, window) = window_for("age-ok@phoenix.demo", cx);
        let before = chrono::Utc::now().timestamp();
        act(window, cx, LoginAction::AgeOpen);
        let dated = window.update(cx, |app, _, _| app.login_ui.suspended.age.requested_at).unwrap();
        assert!(dated >= before && dated <= chrono::Utc::now().timestamp());
        window.update(cx, |app, _, _| app.login_ui.suspended.age.requested_at = 1_700_000_000).unwrap();
        act(window, cx, LoginAction::AgeOpen);
        act(window, cx, LoginAction::AgeChoose(0));
        act(window, cx, LoginAction::AgeDone);
        wait(cx, 2);
        assert_eq!(backend.age_asked(), vec![1_700_000_000]);
    }

    #[gpui::test]
    fn a_manual_review_answer_after_closing_opens_neither_modal_nor_browser(cx: &mut gpui::TestAppContext) {
        let (backend, window) = window_for("age-manual@phoenix.demo", cx);
        act(window, cx, LoginAction::AgeOpen);
        backend.edit_age(|a| a.reviews = [Ok(ManualReviewReply::Page("https://phoenix.demo/review".into()))].into());
        window
            .update(cx, |app, _, cx| {
                gate::request_manual_review(app, cx);
                gate::close_age(app, cx);
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(step(window, cx), None);
        assert_eq!(cx.opened_url(), None);
        assert!(!window.update(cx, |app, _, _| app.login_ui.suspended.age.asking).unwrap());
        assert_eq!(backend.edit_age(|a| a.reviews.len()), Some(0));
    }
}
