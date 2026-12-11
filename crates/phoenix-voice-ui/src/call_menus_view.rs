use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, App, Context, point};
use phoenix_backend::backend::Backend as _;
use phoenix_backend::guard::GuardedWrite;
use phoenix_backend::perms::has_perm;
use phoenix_backend::types::commands_state::CallRegion;
use phoenix_i18n::t;
use phoenix_model::{ChannelKind, Id};
use phoenix_host::AppHost;
use phoenix_modals_ui::host::ModalsHost;
use phoenix_settings_ui::state::Page;
use phoenix_theme::{icons, z};
use phoenix_ui_kit::context_menu::{Dismiss, MenuItem, render_anchored};
use phoenix_voice_session::stream::{self, Preset, Quality};

use crate::call::{Focus, focus, set_focus};
use crate::call_menus::*;
use crate::go_live_modal::{group_label, resolution_label};
use crate::go_live;
use phoenix_backend::voice_flags::flags;

pub trait CallMenusHost: ModalsHost + phoenix_modals_ui::view::ViewHost + phoenix_settings_ui::host::SettingsHost {
    fn call_region(&self, channel: Id) -> Option<&CallRegion>;
    fn invite_to_call(&mut self, guild: Id, channel: Id, cx: &mut Context<Self>);
    fn open_settings_page(&mut self, page: Page, cx: &mut Context<Self>);
    fn open_stream_feedback();
}

fn ensure_regions<H: CallMenusHost>(app: &H, cx: &mut Context<H>) {
    if REGIONS.with_borrow(Option::is_some) || REGIONS_LOADING.with(|l| l.replace(true)) {
        return;
    }
    let fut = app.backend().voice_regions();
    cx.spawn(async move |this, cx| {
        let list = fut.await.unwrap_or_default();
        REGIONS_LOADING.with(|l| l.set(false));
        set_regions(list);
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

pub fn selected_region(call: Option<&CallRegion>, regions: &[(gpui::SharedString, gpui::SharedString)]) -> (Option<gpui::SharedString>, gpui::SharedString) {
    match call.filter(|c| c.updated).and_then(|c| c.id.clone()) {
        Some(id) => {
            let name = regions.iter().find(|(r, _)| **r == *id).map_or_else(|| id.clone().into(), |(_, n)| n.clone());
            (Some(id.into()), name)
        }
        None => (None, t!("call.region_auto")),
    }
}

fn region_item<H: CallMenusHost>(app: &H, channel: Id, e: gpui::Entity<H>) -> MenuItem {
    let list = regions().unwrap_or_default();
    let (current, name) = selected_region(app.call_region(channel), &list);
    let label = t!("call.region");
    if list.is_empty() {
        return MenuItem::action(label, None, |_, _, _: &mut App| {}).with_subtext(name);
    }
    let items = list
        .into_iter()
        .map(|(id, region)| {
            let e = e.clone();
            let checked = current.as_ref() == Some(&id);
            MenuItem::radio(region, checked, move |_, _, cx: &mut App| {
                let w = GuardedWrite::change_call_region(channel.0, &id);
                e.update(cx, |a, cx| a.blocked_write(w, cx));
            })
        })
        .collect();
    MenuItem::submenu(label, items).with_subtext(name)
}

fn grid_checked<H: CallMenusHost>(app: &H, channel: Id) -> bool {
    match focus() {
        Focus::Grid => true,
        Focus::Tile(..) => false,
        Focus::Auto => !app
            .channel(channel)
            .is_some_and(|c| c.voice_users.iter().any(|u| flags(*u).stream)),
    }
}

fn stream_selected<H: CallMenusHost>(app: &H, channel: Id) -> bool {
    match focus() {
        Focus::Tile(_, s) => s,
        Focus::Grid => false,
        Focus::Auto => !grid_checked(app, channel),
    }
}

fn context<H: CallMenusHost>(app: &H, channel: Id) -> MoreCtx {
    let ch = app.channel(channel);
    let guild = ch.and_then(|c| c.guild);
    let perms = guild.map_or(0, |g| app.backend().guild_permissions(g));
    MoreCtx {
        stage: ch.is_some_and(|c| c.kind == ChannelKind::Stage),
        guild_voice: ch.is_some_and(|c| c.kind == ChannelKind::Voice),
        private: guild.is_none(),
        can_invite: guild.is_some() && (has_perm(perms, 1) || has_perm(perms, 1 << 3)),
        stream_selected: stream_selected(app, channel),
        remote: false,
        self_streaming: flags(app.me().id).stream,
    }
}

fn refresh<H: CallMenusHost>(e: &gpui::Entity<H>, cx: &mut App) {
    e.update(cx, |_, cx| cx.notify());
}

pub const HIDE_SELF_CONFIRM_OFF: &str = "hide-self-confirm-off";

type HideApply = Rc<dyn Fn(&mut App)>;

struct HideConfirm {
    stream: bool,
    apply: HideApply,
    dont_ask: Rc<Cell<bool>>,
}

pub fn hide_needs_confirm(hiding: bool, disabled: bool) -> bool {
    hiding && !disabled
}

fn hide_self<H: CallMenusHost>(e: &gpui::Entity<H>, hiding: bool, stream: bool, apply: HideApply, w: &mut gpui::Window, cx: &mut App) {
    let disabled = e.read(cx).prefs().local.flag(HIDE_SELF_CONFIRM_OFF, false);
    if !hide_needs_confirm(hiding, disabled) {
        apply(cx);
        refresh(e, cx);
        return;
    }
    phoenix_modals_ui::view::Simple::new(HideConfirm { stream, apply, dont_ask: Rc::new(Cell::new(false)) }, hide_confirm_view::<H>).open(Some(w));
    refresh(e, cx);
}

fn hide_confirm_view<H: CallMenusHost>(_: &H, s: &HideConfirm, cx: &mut Context<H>) -> AnyElement {
    use gpui::prelude::*;
    let e = cx.entity();
    let (ok, cancel, tick) = (e.clone(), e.clone(), e);
    let (apply, dont, flip) = (s.apply.clone(), s.dont_ask.clone(), s.dont_ask.clone());
    let checkbox = phoenix_ui_kit::controls::checkbox_option("hide-self-dont-ask", t!("call.hide_self_dont_ask"), s.dont_ask.get()).on_click(move |_, _, cx| {
        flip.set(!flip.get());
        tick.update(cx, |_, cx| cx.notify());
    });
    phoenix_ui_kit::modal::confirm(phoenix_ui_kit::modal::Confirm {
        title: t!("call.hide_self_title"),
        body: vec![
            gpui::div().child(t!(if s.stream { "call.hide_self_stream_body" } else { "call.hide_self_camera_body" })).into_any_element(),
            gpui::div().pt(z(8.)).child(checkbox).into_any_element(),
        ],
        confirm_label: t!("common.okay"),
        danger: false,
        on_confirm: Rc::new(move |_, cx| {
            let remember = dont.get();
            apply(cx);
            ok.update(cx, |a, cx| {
                if remember {
                    phoenix_settings_ui::blocks::update_local(a, |p| {
                        p.ui.insert(HIDE_SELF_CONFIRM_OFF.into(), 1);
                    }, cx);
                }
                a.close_modal(cx);
            });
        }),
        on_cancel: Rc::new(move |_, cx| cancel.update(cx, |a, cx| a.close_modal(cx))),
    })
}

fn more_items<H: CallMenusHost>(app: &H, channel: Id, cx: &mut Context<H>) -> Vec<MenuItem> {
    use MoreEntry as M;
    let e = cx.entity();
    let app_me = app.me().id;
    let guild = app.channel(channel).and_then(|c| c.guild);
    if guild.is_none() {
        ensure_regions(app, cx);
    }
    more_layout(context(app, channel))
        .into_iter()
        .map(|entry| {
            let e = e.clone();
            match entry {
                M::InviteFriends => MenuItem::action(t!("call.invite_voice"), Some(icons::path("invite")), move |_, _, cx: &mut App| {
                    if let Some(g) = guild {
                        e.update(cx, |a, cx| a.invite_to_call(g, channel, cx));
                    }
                }),
                M::GridView => {
                    let on = grid_checked(app, channel);
                    MenuItem::check(t!("call.grid_view"), on, move |_, _, cx: &mut App| {
                        set_focus(if on { Focus::Auto } else { Focus::Grid });
                        refresh(&e, cx);
                    })
                }
                M::ShowMyCamera => {
                    let on = !self_video_hidden();
                    MenuItem::check(t!("call.show_my_camera"), on, move |_, w, cx: &mut App| {
                        let apply: HideApply = Rc::new(move |_| set_self_video_hidden(on));
                        hide_self(&e, on, false, apply, w, cx);
                    })
                }
                M::ShowMyStream => {
                    let on = !self_stream_hidden(channel);
                    MenuItem::check(t!("call.show_my_stream"), on, move |_, w, cx: &mut App| {
                        let apply: HideApply = Rc::new(move |_| {
                            set_self_stream_hidden(channel, on);
                            if on && matches!(crate::call::focus(), crate::call::Focus::Tile(u, true) if u == app_me) {
                                crate::call::set_focus(crate::call::Focus::Auto);
                            }
                        });
                        hide_self(&e, on, true, apply, w, cx);
                    })
                }
                M::ShowNoVideo => {
                    let on = !no_video_hidden(channel);
                    MenuItem::check(t!("call.show_no_video"), on, move |_, _, cx: &mut App| {
                        set_no_video_hidden(channel, on);
                        refresh(&e, cx);
                    })
                }
                M::ChatToasts => {
                    let on = chat_toasts(channel);
                    MenuItem::check(t!("call.chat_toasts"), on, move |_, _, cx: &mut App| {
                        set_chat_toasts(channel, !on);
                        refresh(&e, cx);
                    })
                }
                M::VoiceSettings => MenuItem::action(t!("voice.voice_video_settings"), Some(icons::path("gear")), move |_, _, cx: &mut App| {
                    e.update(cx, |a, cx| a.open_settings_page(Page::VoiceVideo, cx))
                }),
                M::Region => region_item(app, channel, e),
                M::ReportStream => report_item(e),
                M::Separator => MenuItem::Separator,
            }
        })
        .collect()
}

fn report_item<H: CallMenusHost>(e: gpui::Entity<H>) -> MenuItem {
    MenuItem::danger(t!("call.report_problem"), Some(icons::path("settings/circle-error")), move |_, _, cx: &mut App| {
        H::open_stream_feedback();
        refresh(&e, cx);
    })
}

fn set_quality<H: CallMenusHost>(e: &gpui::Entity<H>, cx: &mut App, q: Quality) {
    e.update(cx, |a, _| go_live::update_quality(a, q));
    refresh(e, cx);
}

fn nitro_upsell<H: CallMenusHost>(e: &gpui::Entity<H>, cx: &mut App) {
    e.update(cx, |a, cx| {
        a.open_settings_page(Page::Nitro, cx);
        cx.notify();
    });
}

fn streams_items<H: CallMenusHost>(app: &H, cx: &mut Context<H>) -> Vec<MenuItem> {
    use StreamEntry as S;
    let e = cx.entity();
    let q = go_live::quality();
    let perks = go_live::perks(app);
    let (res, fps) = stream::resolve(q, perks);
    streams_layout(stream_live(app), true)
        .into_iter()
        .map(|entry| {
            let e = e.clone();
            match entry {
                S::StopStreaming => MenuItem::danger(t!("call.stop_streaming"), Some(icons::path("voice/screen-x")), move |_, _, cx: &mut App| {
                    e.update(cx, |a, cx| {
                        go_live::stop(a);
                        cx.notify();
                    })
                }),
                S::Quality => {
                    let mut items = vec![MenuItem::Custom(group_label(t!("golive.fps")))];
                    for f in stream::FRAME_RATES {
                        let (e, ok) = (e.clone(), stream::allowed(perks, res, f, false));
                        items.push(MenuItem::radio(t!("golive.fps_n", value = f), f == fps, move |_, _, cx: &mut App| {
                            if ok { set_quality(&e, cx, Quality { preset: Preset::Custom, resolution: res, fps: f, ..q }) } else { nitro_upsell(&e, cx) }
                        }));
                    }
                    items.push(MenuItem::Custom(group_label(t!("call.resolution"))));
                    let fps_for_res = if q.preset == Preset::Documents { 30 } else { fps };
                    for r in QUALITY_RESOLUTIONS {
                        let (e, ok) = (e.clone(), stream::allowed(perks, r, fps_for_res, false));
                        items.push(MenuItem::radio(resolution_label(r), r == res, move |_, _, cx: &mut App| {
                            if ok { set_quality(&e, cx, Quality { preset: Preset::Custom, resolution: r, fps: fps_for_res, ..q }) } else { nitro_upsell(&e, cx) }
                        }));
                    }
                    MenuItem::submenu(t!("call.stream_quality"), items)
                }
                S::ShareAudio => MenuItem::check(t!("call.share_stream_audio"), q.sound, move |_, _, cx: &mut App| set_quality(&e, cx, Quality { sound: !q.sound, ..q })),
                S::ReportProblem => report_item(e),
                S::Separator => MenuItem::Separator,
            }
        })
        .collect()
}

pub fn stream_live<H: AppHost>(app: &H) -> bool {
    go_live::live(app) || flags(app.me().id).stream
}

pub fn render<H: CallMenusHost>(app: &H, channel: Id, cx: &mut Context<H>) -> Option<AnyElement> {
    let menu = opened()?;
    let e = cx.entity();
    let dismiss: Dismiss = Rc::new(move |_, cx| {
        open(None);
        e.update(cx, |_, cx| cx.notify());
    });
    let (items, at, corner) = match menu {
        TrayMenu::More => {
            let b = MORE_AT.with(Cell::get)?;
            (more_items(app, channel, cx), point(b.right(), b.top() - z(SPACING)), gpui::Anchor::BottomRight)
        }
        TrayMenu::Streams => {
            let b = SCREEN_AT.with(Cell::get)?;
            let items = streams_items(app, cx);
            if items.is_empty() {
                return None;
            }
            (items, point(b.center().x, b.top() - z(SPACING)), gpui::Anchor::BottomCenter)
        }
    };
    Some(render_anchored(at, corner, items, dismiss))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_your_own_camera_or_stream_asks_once_unless_disabled() {
        assert!(hide_needs_confirm(true, false));
        assert!(!hide_needs_confirm(true, true));
        assert!(!hide_needs_confirm(false, false));
    }

    #[test]
    fn more_menu_follows_the_client_groups() {
        use MoreEntry as M;
        let voice = MoreCtx { guild_voice: true, can_invite: true, ..Default::default() };
        assert_eq!(
            more_layout(voice),
            vec![M::InviteFriends, M::Separator, M::GridView, M::ShowMyCamera, M::ShowNoVideo, M::ChatToasts, M::Separator, M::VoiceSettings]
        );
        let streaming = MoreCtx { stream_selected: true, ..voice };
        assert_eq!(more_layout(streaming).last(), Some(&M::ReportStream));
        let no_invite = MoreCtx { can_invite: false, ..voice };
        assert_eq!(more_layout(no_invite)[0], M::GridView);
        let stage = MoreCtx { stage: true, can_invite: true, ..Default::default() };
        assert_eq!(more_layout(stage), vec![M::ShowMyCamera, M::ChatToasts, M::Separator, M::VoiceSettings]);
        let dm = MoreCtx { private: true, ..Default::default() };
        assert_eq!(more_layout(dm), vec![M::GridView, M::ShowMyCamera, M::ShowNoVideo, M::Separator, M::VoiceSettings, M::Region]);
        let live = MoreCtx { self_streaming: true, ..dm };
        assert_eq!(more_layout(live)[..3], [M::GridView, M::ShowMyCamera, M::ShowMyStream]);
    }

    #[test]
    fn region_subtext_follows_the_call_store() {
                let list: Vec<(gpui::SharedString, gpui::SharedString)> = vec![("rotterdam".into(), "Rotterdam".into())];
        assert_eq!(selected_region(None, &list), (None, t!("call.region_auto")));
        let fresh = CallRegion { id: Some("rotterdam".into()), updated: false };
        assert_eq!(selected_region(Some(&fresh), &list).0, None);
        let moved = CallRegion { id: Some("rotterdam".into()), updated: true };
        assert_eq!(selected_region(Some(&moved), &list), (Some("rotterdam".into()), "Rotterdam".into()));
        let unknown = CallRegion { id: Some("mars".into()), updated: true };
        assert_eq!(selected_region(Some(&unknown), &list).1, gpui::SharedString::from("mars"));
    }

    #[test]
    fn manage_streams_lists_the_own_stream_options() {
        use StreamEntry as S;
        assert!(streams_layout(false, true).is_empty());
        assert_eq!(streams_layout(true, true), vec![S::StopStreaming, S::Quality, S::ShareAudio, S::Separator, S::ReportProblem]);
        assert_eq!(streams_layout(true, false), vec![S::StopStreaming, S::Quality, S::Separator, S::ReportProblem]);
    }

    #[test]
    fn call_view_toggles_are_local() {
        let ch = Id(9);
        assert!(!no_video_hidden(ch));
        set_no_video_hidden(ch, true);
        assert!(no_video_hidden(ch));
        set_no_video_hidden(ch, false);
        assert!(chat_toasts(ch));
        set_chat_toasts(ch, false);
        assert!(!chat_toasts(ch));
        open(Some(TrayMenu::More));
        toggle(TrayMenu::More);
        assert_eq!(opened(), None);
    }
}
