pub use phoenix_desktop::tray::*;

pub fn spawn(cx: &mut gpui::App) {
    phoenix_desktop::tray::spawn::<crate::app::PhoenixApp>(cx);
}

pub fn close_to_tray(enabled: bool, window: &gpui::Window) -> bool {
    let to_tray = enabled && running() && (window.can_hide_window() || window.window_controls().minimize);
    if to_tray {
        window.hide_window();
    }
    to_tray
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, atomic::Ordering};

    use gpui::VisualTestContext;

    use crate::{
        app::PhoenixApp,
        backend::{Backend, Credentials},
        mock::MockBackend,
    };

    #[gpui::test]
    fn the_cross_hides_the_window_and_open_brings_the_same_one_back(cx: &mut gpui::TestAppContext) {
        let mock = MockBackend::synchronous();
        let ready = futures::executor::block_on(mock.login(Credentials::Token("test".into()))).unwrap();
        cx.update(gpui_component::init);
        let window = cx.add_window(|w, cx| PhoenixApp::new(Arc::new(mock), w, cx));
        window.update(cx, |app, window, cx| {
            app.apply_ready(ready, cx);
            app.prefs.local.minimize_to_tray = true;
            let view = cx.entity().downgrade();
            window.on_window_should_close(cx, move |w, cx| crate::window_should_close(&view, w, cx));
            app.focus.clone().focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        let entity = window.entity(cx).unwrap();
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        let focus = cx.update(|window, cx| window.focused(cx));
        assert!(focus.is_some());

        super::RUNNING.store(true, Ordering::Relaxed);
        assert!(!cx.simulate_close());
        cx.update(|window, _| assert!(window.is_window_hidden()));

        cx.update(|_, cx| cx.defer(super::activate));
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(!window.is_window_hidden());
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
        super::RUNNING.store(false, Ordering::Relaxed);
        cx.update(|window, cx| {
            assert_eq!(window.focused(cx), focus);
            assert!(window.is_window_active());
        });
        assert_eq!(window.entity(cx).unwrap(), entity);
    }
}
