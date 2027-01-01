use phoenix_app::ui::chat::state::ChatActionsHost;
use super::*;

#[gpui::test]
fn inbox_closes_like_the_client(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let open = |h: &mut Harness| {
        h.act(|a, _, cx| {
            a.parity.inbox.tab = phoenix_app::commands::state::InboxTab::Mentions;
            a.parity.inbox.open = false;
            a.toggle_inbox(cx);
        });
        assert!(h.read(|a| a.parity.inbox.open));
    };

    open(&mut h);
    let saved = h.bounds("inbox-tab-saved");
    h.click(saved.center());
    let (open_after_tab, tab) = h.read(|a| (a.parity.inbox.open, a.parity.inbox.tab));
    assert!(open_after_tab && tab == phoenix_app::commands::state::InboxTab::Saved, "the Saved tab did not get its press (open {open_after_tab}, tab {tab:?})");
    h.press_inside("inbox-popout", |a| a.parity.inbox.open);
    h.click_outside();
    assert!(!h.read(|a| a.parity.inbox.open), "press outside did not close the inbox");
    assert!(!h.read(|a| a.people.status_picker), "the closing press went through");

    open(&mut h);
    h.escape();
    assert!(!h.read(|a| a.parity.inbox.open), "Esc did not close the inbox");

    open(&mut h);
    let btn = h.bounds("title-inbox");
    h.click(btn.center());
    assert!(!h.read(|a| a.parity.inbox.open), "the inbox button did not close the inbox");
    h.click(btn.center());
    assert!(h.read(|a| a.parity.inbox.open), "the inbox button did not reopen the inbox");

    h.vcx.deactivate_window();
    h.vcx.run_until_parked();
    assert!(h.read(|a| a.parity.inbox.open), "window blur closed the inbox");

    assert_eq!(h.acks(), 0, "closing the inbox sent a read marker");
}

#[gpui::test]
fn inbox_filter_menu_closes_first_on_escape(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    h.act(|a, _, cx| {
        a.parity.inbox.tab = phoenix_app::commands::state::InboxTab::Mentions;
        a.toggle_inbox(cx);
        a.parity.inbox.filter_menu = true;
    });
    h.escape();
    assert!(h.read(|a| a.parity.inbox.open && !a.parity.inbox.filter_menu));
    h.escape();
    assert!(!h.read(|a| a.parity.inbox.open));
    assert_eq!(h.acks(), 0);
}

#[gpui::test]
fn threads_popout_closes_like_the_client(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let open = |h: &mut Harness| {
        h.act(|a, _, cx| {
            a.parity.threads_open = false;
            a.toggle_threads_popout(cx);
        });
        assert!(h.read(|a| a.parity.threads_open));
    };
    open(&mut h);
    h.press_inside("threads-popout", |a| a.parity.threads_open);
    h.click_outside();
    assert!(!h.read(|a| a.parity.threads_open), "press outside did not close the threads browser");

    open(&mut h);
    h.escape();
    assert!(!h.read(|a| a.parity.threads_open), "Esc did not close the threads browser");

    open(&mut h);
    let btn = h.bounds("hdr-threads");
    h.click(btn.center());
    assert!(!h.read(|a| a.parity.threads_open), "the threads button did not close it");

    open(&mut h);
    let other = h.channels.get(1).copied().unwrap_or(h.channels[0]);
    h.act(|a, _, cx| a.select_channel(other, cx));
    assert!(!h.read(|a| a.parity.threads_open), "switching channel kept the threads browser");
}

#[gpui::test]
fn pins_popout_closes_like_the_client(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let open = |h: &mut Harness| {
        h.act(|a, _, cx| {
            a.chat.pins = None;
            a.toggle_pins(cx);
        });
        assert!(h.read(|a| a.chat.pins.is_some()));
    };
    open(&mut h);
    h.press_inside("pins-popout", |a| a.chat.pins.is_some());
    h.click_outside();
    assert!(h.read(|a| a.chat.pins.is_none()), "press outside did not close the pins");

    open(&mut h);
    h.escape();
    assert!(h.read(|a| a.chat.pins.is_none()), "Esc did not close the pins");

    open(&mut h);
    let btn = h.bounds("hdr-pin");
    h.click(btn.center());
    assert!(h.read(|a| a.chat.pins.is_none()), "the pin button did not close the pins");

    if let Some(other) = h.channels.get(1).copied() {
        open(&mut h);
        h.act(|a, _, cx| a.select_channel(other, cx));
        assert!(h.read(|a| a.chat.pins.is_none()), "switching channel kept the pins");
    }
}

#[gpui::test]
fn account_popout_closes_like_the_client(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let open = |h: &mut Harness| {
        h.act(|a, w, cx| {
            a.people.close_overlays();
            a.toggle_status_picker(w, cx);
        });
        assert!(h.read(|a| a.people.status_picker));
    };

    open(&mut h);
    let vp = h.vcx.update(|w, _| w.viewport_size());
    h.click(point(vp.width / 2., vp.height / 2.));
    assert!(!h.read(|a| a.people.status_picker), "press outside did not close the account popout");

    open(&mut h);
    h.escape();
    assert!(!h.read(|a| a.people.status_picker), "Esc did not close the account popout");

    open(&mut h);
    h.act(|a, w, cx| a.toggle_status_picker(w, cx));
    assert!(!h.read(|a| a.people.status_picker), "the trigger did not close the account popout");
}

#[gpui::test]
fn one_header_popout_at_a_time(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    h.act(|a, _, cx| a.toggle_inbox(cx));
    h.act(|a, _, cx| a.toggle_threads_popout(cx));
    assert!(h.read(|a| a.parity.threads_open && !a.parity.inbox.open));
    h.click_outside();
    assert!(h.read(|a| !a.header_popout_open()));
}
