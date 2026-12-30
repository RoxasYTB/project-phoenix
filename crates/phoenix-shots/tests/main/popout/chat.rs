use phoenix_app::ui::chat::state::ChatActionsHost;
use super::*;

#[gpui::test]
fn wheel_and_touchpad_scroll_the_chat_from_its_bottom(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    let from_end = |h: &mut Harness| {
        h.read(|a| f32::from(a.lists.message_list.max_offset_for_scrollbar().y) + f32::from(a.lists.message_list.scroll_px_offset_for_scrollbar().y))
    };
    let (max, open_top, count, anchor) = h.read(|a| {
        let l = &a.lists.message_list;
        (f32::from(l.max_offset_for_scrollbar().y), -f32::from(l.scroll_px_offset_for_scrollbar().y), l.item_count(), l.logical_scroll_top().item_ix)
    });
    assert!(max > 200., "the mock chat must have room to scroll, max offset {max}");
    assert_eq!((open_top, anchor), (max, count), "the chat must open at its bottom");
    let chat = h.read(|a| a.lists.message_list.viewport_bounds());
    let at = h.device(chat.center());
    h.vcx.simulate_mouse_move(at, None::<gpui::MouseButton>, Modifiers::none());
    h.vcx.run_until_parked();

    h.vcx.simulate_event(gpui::ScrollEvent { position: at, delta: gpui::ScrollDelta::Pixels(point(px(0.), px(120.))), ..Default::default() });
    h.vcx.run_until_parked();
    let after = from_end(&mut h);
    assert!(after > 100. && after < 140., "a 120 px touchpad scroll left the chat {after} px from its end");
    assert!(h.read(|a| a.lists.message_list.logical_scroll_top().item_ix) < count, "the chat went back to its end");

    h.act(|a, _, _| a.lists.message_list.scroll_to_end());
    assert!(from_end(&mut h) < 0.5);
    h.vcx.simulate_event(gpui::ScrollEvent { position: at, delta: gpui::ScrollDelta::Lines(point(0., 3.)), ..Default::default() });
    h.vcx.run_until_parked();
    for _ in 0..25 {
        std::thread::sleep(std::time::Duration::from_millis(12));
        h.vcx.executor().advance_clock(std::time::Duration::from_millis(16));
        h.vcx.update(|w, cx| {
            w.simulate_next_frame(cx);
        });
        h.vcx.run_until_parked();
    }
    let after = from_end(&mut h);
    assert!(after > 40., "a wheel notch left the chat {after} px from its end");
    assert!(!h.read(|a| a.chat.at_bottom), "the jump to present bar must follow the wheel");
}

#[gpui::test]
fn pin_and_delete_confirm_modals_are_drawn_inside_the_window(cx: &mut TestAppContext) {
    let mut h = setup(cx);
    h.vcx.update(|_, cx| phoenix_app::media::lru::init(cx));
    let ch = h.channels[0];
    let vp = h.vcx.update(|w, _| w.viewport_size());
    let inside = |b: Bounds<Pixels>| b.size.width > px(0.) && b.size.height > px(0.) && b.origin.y >= px(0.) && b.origin.y + b.size.height <= vp.height;
    for unpin in [false, true] {
        h.act(|a, _, cx| {
            let mut m = a.messages[&ch].msgs.iter().rev().find(|m| !m.content.is_empty()).cloned().unwrap();
            m.pinned = unpin;
            a.request_pin_message(ch, m, false, cx);
        });
        let b = h.bounds("modal-card");
        assert!(inside(b), "pin modal at {b:?} outside {vp:?}");
        h.act(|a, _, cx| {
            a.chat.confirm_pin = None;
            cx.notify();
        });
    }
    h.act(|a, _, cx| {
        let id = a.messages[&ch].msgs.last().unwrap().id;
        a.chat.confirm_delete = Some((ch, id));
        cx.notify();
    });
    let b = h.bounds("modal-card");
    assert!(inside(b), "delete modal at {b:?} outside {vp:?}");
}
