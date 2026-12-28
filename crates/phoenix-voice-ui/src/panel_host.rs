use std::cell::Cell;

use gpui::{AnyElement, App, Bounds, Context, Div, Entity, Pixels, Point, SharedString, Window};
use phoenix_backend::backend::Backend as _;
use phoenix_host::AppHost;
use phoenix_model::{Channel, Id, User};

pub trait VoicePanelHost: AppHost + phoenix_backend::state::Slices {
    fn toggle_self_mute(&mut self);
    fn toggle_self_deafen(&mut self);
    fn call_members<'a>(&'a self, channel: &'a Channel) -> &'a [Id];
    fn channel_label(&self, channel: &Channel) -> SharedString;
    fn profile_popout_user(&self) -> Option<Id>;
    fn voice_user_label(&self, user: Id) -> AnyElement;
    fn enlarge_targets(&self, cx: &mut Context<Self>) -> bool {
        enlarge_targets(self, cx)
    }
    fn soundboard_button(&self, cx: &mut Context<Self>) -> AnyElement;
    fn voice_row_stream_preview(&self, user: Id, entity: Entity<Self>) -> Option<AnyElement>;

    fn open_voice_channel(&mut self, cx: &mut Context<Self>);
    fn leave_voice(&mut self, cx: &mut Context<Self>);
    fn set_camera(&mut self, on: bool, cx: &mut Context<Self>);
    fn set_camera_device(&self, name: String);
    fn open_activities(&mut self, cx: &mut Context<Self>);
    fn open_voice_settings(&mut self, cx: &mut Context<Self>);
    fn open_profile_at(
        &mut self,
        user: Id,
        guild: Option<Id>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    fn focus_call_tile(&mut self, channel: Id, user: Id, cx: &mut Context<Self>);

    fn open_rtc_channel_menu(channel: Id, pos: Point<Pixels>, window: &mut Window);
    fn open_user_context_menu(user: Id, guild: Option<Id>, pos: Point<Pixels>, window: &mut Window);
    fn voice_row_record(user: Id, bounds: Bounds<Pixels>);
    fn voice_row_anchor(user: Id, fallback: Point<Pixels>) -> Point<Pixels>;
    fn voice_row_hovered(entity: &Entity<Self>, user: Id, hovered: bool, cx: &mut App);
    fn voice_row_options(user: Id, guild: Option<Id>, in_call: bool) -> AnyElement;
    fn speaking_avatar(
        user: Option<&User>,
        size: f32,
        cdn: Option<u32>,
        speaking: bool,
    ) -> AnyElement;
    fn quick_mic_test(cx: &mut Context<Self>) -> Div;
    fn stop_quick_mic_test();
    fn live_level() -> Option<(f32, bool)>;
    fn mono_font() -> &'static str;
}

thread_local! {
    static ENLARGE: Cell<Option<bool>> = const { Cell::new(None) };
    static ENLARGE_FETCHING: Cell<bool> = const { Cell::new(false) };
}

pub fn set_target_size_experiment(list: &[(u32, i64)]) {
    let on = phoenix_api::rest::experiments::bucket(list, phoenix_api::rest::experiments::A11Y_TARGET_SIZE) >= 1;
    ENLARGE.with(|e| e.set(Some(on)));
}

pub fn enlarge_targets<H: AppHost>(app: &H, cx: &mut Context<H>) -> bool {
    if let Some(on) = ENLARGE.with(Cell::get) {
        return on;
    }
    if !ENLARGE_FETCHING.with(|f| f.replace(true)) {
        let fut = app.backend().user_experiments();
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |_, cx| {
                match res {
                    Ok(list) => set_target_size_experiment(&list),
                    Err(_) => ENLARGE.with(|e| e.set(Some(false))),
                }
                cx.notify();
            });
        })
        .detach();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::*;
    use phoenix_backend::types::voice::Quality;
    use phoenix_theme::generated::idx;

    #[test]
    fn speaking_ring_is_all_or_nothing() {
        assert_eq!(crate::panel::speaking_alpha(true), 1.);
        assert_eq!(crate::panel::speaking_alpha(false), 0.);
        assert_eq!(self_ring_inset(true, false), Some(SELF_SPEAKING_INSET));
        assert_eq!(self_ring_inset(false, true), Some(SELF_SPEAKING_INSET));
        assert_eq!(self_ring_inset(false, false), None);
    }

    #[test]
    fn connection_icon_follows_the_client_quality_map() {
        assert_eq!(connection_icon(Quality::Good), ("connection-fine", idx::ICON_FEEDBACK_POSITIVE));
        assert_eq!(connection_icon(Quality::Fair), ("connection-average", idx::ICON_FEEDBACK_WARNING));
        assert_eq!(connection_icon(Quality::Bad), ("connection-bad", idx::ICON_FEEDBACK_CRITICAL));
        assert_eq!(connection_icon(Quality::Unknown), ("connection-unknown", idx::INTERACTIVE_ICON_DEFAULT));
    }

    #[test]
    fn enlarged_voice_panel_lands_on_the_client_boxes() {
        let b = panel_box(true);
        let ping = 1. + b.pad_top + b.ping_top;
        let buttons = 1. + b.pad_top + 40. + b.gap;
        let separator = buttons + 32. + b.pad_bottom;
        assert_eq!((ping, buttons, separator), (15., 59., 105.));
        let d = panel_box(false);
        let pad = phoenix_theme::space::md() - phoenix_theme::space::xs() + 4.;
        assert_eq!(d.pad_top + 32. + d.gap + 32. + d.pad_bottom, 2. * pad + 76.);
    }

    #[test]
    fn target_size_experiment_turns_on_for_both_enabled_buckets() {
        let h = phoenix_api::rest::experiments::murmur3(phoenix_api::rest::experiments::A11Y_TARGET_SIZE);
        for (bucket, on) in [(0, false), (1, true), (2, true)] {
            set_target_size_experiment(&[(h, bucket)]);
            assert_eq!(ENLARGE.with(Cell::get), Some(on));
        }
        set_target_size_experiment(&[]);
        assert_eq!(ENLARGE.with(Cell::get), Some(false));
    }

    #[test]
    fn video_connected_follows_any_camera_in_the_channel() {
        use phoenix_backend::voice_flags::{channel_has_video, set_flags};
        use phoenix_model::VoiceFlags;
        let (me, other) = (Id(1), Id(2));
        assert!(!channel_has_video(&[me, other]));
        set_flags(other, VoiceFlags { video: true, ..Default::default() });
        assert!(channel_has_video(&[me, other]));
        assert!(!channel_has_video(&[me]));
        assert!(!channel_has_video(&[]));
    }

    #[test]
    fn camera_pick_falls_back_to_the_first_device() {
        let cams = vec!["A".to_owned(), "B".to_owned()];
        assert_eq!(picked_camera(&cams, None), Some(0));
        assert_eq!(picked_camera(&cams, Some("B")), Some(1));
        assert_eq!(picked_camera(&cams, Some("gone")), Some(0));
        assert_eq!(picked_camera(&[], None), None);
    }
}
