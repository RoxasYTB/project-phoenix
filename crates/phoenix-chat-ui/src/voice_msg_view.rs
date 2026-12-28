use std::sync::Arc;
use std::time::Instant;

use gpui::{AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, svg};
use phoenix_backend::backend::Backend as _;
use phoenix_host::AppHost;
use phoenix_model::{ChannelKind, Id, Message};
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_voice::audio::AudioControl;
use phoenix_voice::audio::effects::{self, Pcm};
use phoenix_voice::audio::voice_message::{self as vm, Recorder, Recording, Source};

use crate::voice_message::*;

pub trait VoiceMsgHost: AppHost {
    fn vm_send_blocked(&self, channel: Id) -> bool;
    fn vm_recorder_control(&self) -> Arc<AudioControl>;
    fn vm_input_device(&self) -> Option<String>;
    fn vm_toast(&mut self, msg: impl Into<SharedString>, cx: &mut Context<Self>);
    fn vm_play_stopped_sound(&self);
    fn vm_take_reply(&mut self) -> Option<(Id, bool)>;
    fn vm_sent(&mut self, message: Message, channel: Id, cx: &mut Context<Self>);
    fn vm_saved_volume(&self) -> Option<u64>;
    fn vm_save_volume(&mut self, value: u64);
    fn vm_last_voice_attachment(&self, channel: Id) -> Option<(SharedString, f32)>;
    fn vm_is_group_dm(&self, channel: Id) -> bool;
    fn vm_group_avatar(&self, channel: Id, size: f32) -> AnyElement;
    fn vm_channel_icon(&self, kind: ChannelKind) -> SharedString;
    fn vm_open_channel(&mut self, channel: Id, cx: &mut Context<Self>);
}

fn source(device: Option<String>) -> Source {
    if let Some(path) = std::env::var_os("PHOENIX_VOICE_MESSAGE_WAV") {
        return match std::fs::read(path).ok().and_then(|b| vm::pcm_from_wav(&b)) {
            Some((rate, samples)) => Source::Pcm { rate, samples },
            None => Source::Pcm { rate: 48_000, samples: Vec::new() },
        };
    }
    if let Some(secs) = std::env::var_os("PHOENIX_VOICE_MESSAGE_TONE") {
        let secs = secs.to_str().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.5);
        return Source::Pcm { rate: 48_000, samples: vm::tone(48_000, secs.clamp(0.5, 60.), 440., 0.4) };
    }
    Source::Microphone(device)
}

pub fn start<H: VoiceMsgHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(channel) = app.selected_channel() else { return };
    if app.vm_send_blocked(channel) {
        return;
    }
    let existing = cx
        .try_global::<Store>()
        .and_then(|s| s.draft.as_ref())
        .map(|d| (d.channel, matches!(d.phase, Phase::Recorded(_)), matches!(d.phase, Phase::Recording(_))));
    if let Some((other, recorded, recording)) = existing {
        if other != channel && recorded {
            if app.channel(other).is_some() {
                store(cx).modal = Some((other, channel));
            } else {
                discard(cx, other);
            }
            cx.notify();
        } else if other != channel && recording {
            stop_recording(app, other, true, false, cx);
        }
        return;
    }
    let st = store(cx);
    st.next_token += 1;
    let token = st.next_token;
    st.draft = Some(Draft {
        channel,
        phase: Phase::Requesting,
        started: Instant::now(),
        token,
        frozen: Vec::new(),
        frozen_ms: 0.,
        collapse: None,
        entrance: None,
    });
    st.focus_send = true;
    let control = app.vm_recorder_control();
    let src = source(app.vm_input_device());
    ensure_ticker(cx);
    cx.spawn(async move |this, cx| {
        let res = cx.background_spawn(async move { Recorder::start(control, src) }).await;
        let _ = this.update(cx, |app, cx| {
            let st = store(cx);
            let ours = st.draft.as_ref().is_some_and(|d| d.token == token && matches!(d.phase, Phase::Requesting));
            match res {
                Ok(rec) if ours => {
                    if let Some(d) = st.draft.as_mut() {
                        d.phase = Phase::Recording(rec);
                        d.started = Instant::now();
                    }
                }
                Ok(rec) => {
                    cx.background_spawn(async move { rec.cancel() }).detach();
                }
                Err(e) => {
                    tracing::warn!("voice message recording: {e}");
                    if ours {
                        st.draft = None;
                        app.vm_toast(phoenix_i18n::t!("voice_msg.failed_start"), cx);
                    }
                }
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

fn stop_recording<H: VoiceMsgHost>(app: &mut H, channel: Id, interrupted: bool, by_button: bool, cx: &mut Context<H>) {
    let Some((rec, token)) = take_recorder(cx, channel) else { return };
    if by_button && !phoenix_base::prefs::reduced_motion() {
        let st = store(cx);
        if let Some(d) = st.draft.as_mut() {
            d.collapse = Some(Instant::now());
        }
        st.focus_send = true;
        bump(cx, 200);
    } else if by_button {
        store(cx).focus_send = true;
    }
    if interrupted {
        app.vm_play_stopped_sound();
        app.vm_toast(phoenix_i18n::t!("voice_msg.stopped"), cx);
    }
    cx.spawn(async move |this, cx| {
        let res = cx.background_spawn(async move { rec.stop() }).await;
        let _ = this.update(cx, |app, cx| {
            let st = store(cx);
            let Some(d) = st.draft.as_mut().filter(|d| d.token == token) else { return };
            match res {
                Ok(r) => {
                    let r = Arc::new(r);
                    let key = draft_key(channel);
                    d.phase = Phase::Recorded(r.clone());
                    st.audio.insert(key.clone(), Audio::Loading);
                    let ogg = r.ogg.clone();
                    cx.spawn(async move |this, cx| {
                        let pcm = cx.background_spawn(async move { vm::decode_ogg(&ogg).ok() }).await;
                        let _ = this.update(cx, |_, cx| {
                            store(cx).audio.insert(key, pcm.map_or(Audio::Failed, |p| Audio::Ready(Arc::new(p))));
                            cx.notify();
                        });
                    })
                    .detach();
                }
                Err(e) => {
                    tracing::warn!("voice message finalize: {e}");
                    st.draft = None;
                    app.vm_toast(phoenix_i18n::t!("voice_msg.failed_send"), cx);
                }
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

pub fn send<H: VoiceMsgHost>(app: &mut H, cx: &mut Context<H>) -> bool {
    let Some(channel) = app.selected_channel() else { return false };
    if !active(cx, channel) {
        return false;
    }
    if let Some((rec, token)) = take_recorder(cx, channel) {
        cx.spawn(async move |this, cx| {
            let res = cx.background_spawn(async move { rec.stop() }).await;
            let _ = this.update(cx, |app, cx| {
                if !store(cx).draft.as_ref().is_some_and(|d| d.token == token) {
                    return;
                }
                discard(cx, channel);
                match res {
                    Ok(r) => upload(app, channel, Arc::new(r), cx),
                    Err(_) => app.vm_toast(phoenix_i18n::t!("voice_msg.failed_send"), cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
        return true;
    }
    let rec = match cx.try_global::<Store>().and_then(|s| s.draft.as_ref()).map(|d| &d.phase) {
        Some(Phase::Recorded(r)) => r.clone(),
        _ => return true,
    };
    discard(cx, channel);
    upload(app, channel, rec, cx);
    cx.notify();
    true
}

fn upload<H: VoiceMsgHost>(app: &mut H, channel: Id, rec: Arc<Recording>, cx: &mut Context<H>) {
    if rec.duration_secs < vm::MIN_DURATION_SECS {
        return;
    }
    let voice = phoenix_backend::backend::VoiceUpload { ogg: rec.ogg.clone(), duration_secs: rec.duration_secs, waveform: waveform_b64(&rec.samples) };
    let reply = app.vm_take_reply();
    let nonce = phoenix_backend::rest::messages::make_nonce();
    let fut = app.backend().send_voice_message(channel, voice, reply, nonce);
    cx.spawn(async move |this, cx| {
        let res = fut.await;
        let _ = this.update(cx, |app, cx| match res {
            Ok(mut m) => {
                m.nonce.get_or_insert(nonce);
                app.vm_sent(m, channel, cx);
            }
            Err(e) => {
                tracing::warn!("voice message upload: {}", e.0);
                app.vm_toast(phoenix_i18n::t!("voice_msg.failed_send"), cx);
            }
        });
    })
    .detach();
}

pub fn on_enter<H: VoiceMsgHost>(app: &mut H, cx: &mut Context<H>) -> bool {
    let Some(channel) = app.selected_channel() else { return false };
    let ready = cx
        .try_global::<Store>()
        .and_then(|s| s.draft.as_ref())
        .is_some_and(|d| d.channel == channel && matches!(d.phase, Phase::Recording(_) | Phase::Recorded(_)));
    if ready { send(app, cx) } else { active(cx, channel) }
}

pub fn on_channel_change<H: VoiceMsgHost>(app: &mut H, cx: &mut Context<H>) {
    let Some(d) = cx.try_global::<Store>().and_then(|s| s.draft.as_ref()) else { return };
    if Some(d.channel) == app.selected_channel() {
        return;
    }
    let ch = d.channel;
    let (recording, requesting) = (matches!(d.phase, Phase::Recording(_)), matches!(d.phase, Phase::Requesting));
    if recording {
        stop_recording(app, ch, true, false, cx);
    } else if requesting {
        discard(cx, ch);
    }
}

pub fn bar<H: VoiceMsgHost>(app: &H, window: &mut Window, cx: &mut Context<H>) -> Option<AnyElement> {
    let weak = cx.entity().downgrade();
    let saved = app.vm_saved_volume();
    let fresh = cx.try_global::<Store>().is_none_or(|s| s.send_focus.is_none()).then(|| cx.focus_handle());
    let st = store(cx);
    if st.persist.is_none() {
        st.persist = Some(Box::new(move |v, cx| {
            weak.update(cx, |a, _| a.vm_save_volume((v.clamp(0., 1.) * 1_000_000.).round() as u64))
            .ok();
        }));
        if let Some(v) = saved {
            st.volume = (v as f32 / 1_000_000.).clamp(0., 1.);
        }
    }
    if let Some(h) = fresh {
        st.send_focus = Some(h);
    }
    let channel = app.selected_channel()?;
    let st = cx.try_global::<Store>()?;
    let d = st.draft.as_ref().filter(|d| d.channel == channel)?;
    let painter = window.current_view();
    let key = draft_key(channel);
    let reduced = phoenix_base::prefs::reduced_motion();
    let recording = matches!(d.phase, Phase::Recording(_));
    let can_send = matches!(d.phase, Phase::Recording(_) | Phase::Recorded(_));
    let elapsed = d.started.elapsed();
    let now = Instant::now();
    let collapsing = d.collapse.map(|t| ms_between(t, now)).filter(|ms| *ms < 100.);
    let recorded = match &d.phase {
        Phase::Recorded(r) if collapsing.is_none() => Some(r.clone()),
        _ => None,
    };
    let collapse_at = d.collapse;
    let needs_entrance = recorded.is_some() && d.collapse.is_some() && d.entrance.is_none();
    let entrance = d.entrance;
    let frozen: Vec<f32> = d.frozen.iter().map(|&s| f32::from(s) / 255.).collect();
    let frozen_ms = d.frozen_ms;
    let live: Vec<u8> = match &d.phase {
        Phase::Recording(r) => r.samples(),
        _ => Vec::new(),
    };
    let focus = st.send_focus.clone();
    watch_view(painter, cx);
    let focus_now = std::mem::take(&mut store(cx).focus_send);
    if focus_now && let Some(h) = &focus {
        window.focus(h, cx);
    }
    if needs_entrance && let Some(dr) = store(cx).draft.as_mut() {
        dr.entrance = Some(now);
    }
    let entrance = if needs_entrance { Some(now) } else { entrance };
    if recording && elapsed >= vm::MAX_DURATION {
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |a, cx| stop_recording(a, channel, false, false, cx));
        })
        .detach();
    }
    let capture: AnyElement = match recorded {
        Some(r) => {
            let dur = r.duration_secs as f32;
            let v = view(cx, &key);
            let values: Vec<f32> = vm::waveform(&r.samples).iter().map(|&b| f32::from(b) / 255.).collect();
            let shown = if v.played { (dur - v.current).max(0.).ceil() } else { dur.ceil() };
            let k1 = key.clone();
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(z(16.))
                .child(
                    chat_button("vm-preview-play", if v.playing { "pause" } else { "play" }, if v.playing { phoenix_i18n::t!("voice_msg.pause") } else { phoenix_i18n::t!("voice_msg.play") })
                        .on_click(move |_, _, cx| toggle(&k1, None, cx)),
                )
                .child(
                    div().id("vm-preview-wave").flex_1().min_w_0().ml(z(4.)).h(z(32.)).my(z(-4.)).cursor_pointer().child(
                        wave_canvas(Wave {
                            key: key.clone(),
                            values,
                            fluid: true,
                            played: v.played,
                            frac: v.current / dur.max(0.001),
                            playing: v.playing,
                            brand: false,
                            entrance: if reduced { None } else { entrance },
                            duration: dur,
                        })
                        .size_full(),
                    ),
                )
                .child(div().flex_none().flex().items_center().child(timer_text(format_secs(shown as u64), c(tok(idx::TEXT_DEFAULT)))))
                .into_any_element()
        }
        None => {
            let (levels, ms) = if recording {
                (live.iter().map(|&s| f32::from(s) / 255.).collect::<Vec<f32>>(), elapsed.as_secs_f32() * 1000.)
            } else {
                (frozen, frozen_ms)
            };
            let warn = if !recording {
                None
            } else if elapsed >= vm::WARN_IMMINENT {
                Some(250u128)
            } else if elapsed >= vm::WARN_APPROACHING {
                Some(500u128)
            } else {
                None
            };
            let blink = warn.is_some_and(|p| {
                let period = if reduced { 1000 } else { p };
                (elapsed.as_millis() / period) % 2 == 1
            });
            let secs = if recording { elapsed.as_secs() } else { 0 };
            let ch = channel;
            let has_levels = !levels.is_empty() || recording;
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(z(16.))
                .when(recording, |d| {
                    d.child(chat_button("vm-stop", "stop", phoenix_i18n::t!("voice_msg.stop")).on_click(cx.listener(move |a, _, _, cx| stop_recording(a, ch, false, true, cx))))
                })
                .child(
                    div().flex_1().min_w_0().h(z(32.)).my(z(-4.)).overflow_hidden().child(
                        live_wave(
                            levels,
                            if has_levels { ms } else { 0. },
                            recording,
                            reduced,
                            if reduced { None } else { collapsing.or(collapse_at.map(|_| 100.)) },
                            c(tok(idx::INTERACTIVE_TEXT_ACTIVE)),
                        )
                        .size_full(),
                    ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(z(4.))
                        .child(div().flex_none().size(z(4.)).rounded_full().when(recording, |d| d.bg(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))))
                        .child(timer_text(format_secs(secs), c(tok(if blink { idx::TEXT_FEEDBACK_CRITICAL } else { idx::TEXT_DEFAULT })))),
                )
                .into_any_element()
        }
    };
    let ch = channel;
    let send_focused = focus.as_ref().is_some_and(|h| h.is_focused(window));
    let (send_hover, send_press) = cx.try_global::<Store>().map_or((false, false), |s| (s.send_hover, s.send_press));
    let send_target = c(tok(if !can_send {
        idx::ICON_MUTED
    } else if send_press {
        idx::BRAND_500
    } else if send_focused || send_hover {
        idx::BRAND_430
    } else {
        idx::TEXT_BRAND
    }));
    let send_color = faded(cx, "vm-send", send_target, SEND_FADE_MS, ease_in_out);
    let mut send_btn = div()
        .id("vm-send")
        .group("vm-send")
        .size(z(32.))
        .p(z(4.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(z(8.))
        .tooltip(phoenix_ui_kit::tooltip::tip(phoenix_i18n::t!("voice_msg.send")))
        .when(can_send, |d| {
            d.cursor_pointer().on_click(cx.listener(|a, _, _, cx| {
                send(a, cx);
            }))
        })
        .when(!can_send, |d| d.cursor(gpui::CursorStyle::OperationNotAllowed))
        .on_hover(|over, window, cx| {
            store(cx).send_hover = *over;
            window.refresh();
        })
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            store(cx).send_press = true;
            window.refresh();
        })
        .on_mouse_up(MouseButton::Left, |_, window, cx| {
            store(cx).send_press = false;
            window.refresh();
        })
        .on_mouse_up_out(MouseButton::Left, |_, window, cx| {
            store(cx).send_press = false;
            window.refresh();
        })
        .child(svg().path(phoenix_theme::icons::path("send-message")).size(z(20.)).flex_none().text_color(send_color));
    if let Some(h) = &focus {
        send_btn = send_btn.track_focus(h);
    }
    Some(
        div()
            .flex_1()
            .min_w_0()
            .min_h(z(56.))
            .pl(z(12.))
            .flex()
            .items_center()
            .gap(z(8.))
            .child(capture)
            .child(div().flex_none().w(z(1.)).h(z(22.)).bg(c(tok(idx::BORDER_SUBTLE))))
            .child(chat_button("vm-trash", "chat/trash", phoenix_i18n::t!("voice_msg.delete")).on_click(cx.listener(move |_, _, _, cx| {
                discard(cx, ch);
                cx.notify();
            })))
            .child(send_btn)
            .into_any_element(),
    )
}

pub fn shot_state<H: VoiceMsgHost>(app: &H, spec: &str, cx: &mut App) {
    let Some(channel) = app.selected_channel() else { return };
    let found = app.vm_last_voice_attachment(channel);
    for part in spec.split(',').map(str::trim) {
        let (what, arg) = part.split_once(':').unwrap_or((part, ""));
        let f = arg.parse::<f32>().unwrap_or(0.).clamp(0., 1.);
        match (what, &found) {
            ("pos", Some((key, dur))) => {
                store(cx).positions.insert(key.clone(), f * dur);
            }
            ("play", Some((key, dur))) => {
                let rate = 48_000;
                let silent = Pcm { rate, channels: 1, samples: vec![0.; rate as usize] };
                let handle = effects::play(Arc::new(silent), 0., true);
                let st = store(cx);
                st.muted.insert(key.clone());
                st.playing = Some(Playing { key: key.clone(), handle, from: f * dur, at: Instant::now(), rate: 0.0001, duration: *dur });
                ensure_ticker(cx);
            }
            ("volume", _) => {
                set_slider(&SharedString::default(), f, cx);
            }
            ("modal", _) => {
                if let Ok(from) = arg.parse::<u64>() {
                    store(cx).modal = Some((Id(from), channel));
                }
            }
            _ => {}
        }
    }
}

pub fn draft_modal<H: VoiceMsgHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    use phoenix_ui_kit::controls::{BtnKind, button};
    let (from, target) = cx.try_global::<Store>()?.modal?;
    let painter = cx.entity_id();
    watch_view(painter, cx);
    let ch = app.channel(from)?;
    let tgt_guild = app.channel(target).and_then(|c| c.guild);
    let is_dm = ch.guild.is_none();
    let group = is_dm && app.vm_is_group_dm(from);
    let recipients: Vec<&phoenix_model::User> = ch.voice_users.iter().filter_map(|u| app.user(*u)).collect();
    let peer = recipients.first().copied();
    let strong = c(tok(idx::TEXT_STRONG));
    let mut sub = div().flex().flex_wrap().items_center();
    if group {
        for w in flow_text(&phoenix_i18n::t!("voice_msg.unsent_body_group")) {
            sub = sub.child(w);
        }
    } else if is_dm {
        let name: SharedString = peer.map(|u| u.display_name.clone()).filter(|n| !n.is_empty()).or_else(|| peer.map(|u| u.name.clone())).unwrap_or_else(|| ch.name.clone());
        for w in flow_text(&phoenix_i18n::t!("voice_msg.unsent_body_dm")) {
            sub = sub.child(w);
        }
        sub = sub.child(div().flex_none().whitespace_nowrap().font_weight(FontWeight::BOLD).text_color(strong).child(name));
    } else {
        for w in flow_text(&phoenix_i18n::t!("voice_msg.unsent_body")) {
            sub = sub.child(w);
        }
        sub = sub.child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(z(4.))
                .whitespace_nowrap()
                .text_color(strong)
                .child(svg().path(app.vm_channel_icon(ch.kind)).size(z(12.)).flex_none().text_color(strong))
                .child(div().font_weight(FontWeight::BOLD).child(ch.name.clone())),
        );
    }
    let show_card = is_dm || ch.guild != tgt_guild;
    let entity = cx.entity();
    let go_back = {
        let e = entity.clone();
        std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
            store(cx).modal = None;
            e.update(cx, |a, cx| {
                a.vm_open_channel(from, cx);
                cx.notify();
            });
        })
    };
    let close: phoenix_ui_kit::modal::Action = {
        let e = entity.clone();
        std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
            store(cx).modal = None;
            e.update(cx, |_, cx| cx.notify());
        })
    };
    let drop_draft = {
        let e = entity.clone();
        std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
            store(cx).modal = None;
            discard(cx, from);
            e.update(cx, |_, cx| cx.notify());
        })
    };
    let card_el = show_card.then(|| {
        let (icon, primary, secondary): (AnyElement, SharedString, Option<(bool, SharedString)>) = if let Some(gid) = ch.guild {
            let g = app.guilds().iter().find(|g| g.id == gid);
            (
                div()
                    .size(z(32.))
                    .rounded(z(8.))
                    .overflow_hidden()
                    .child(phoenix_ui_kit::guild_icon::guild_icon(g.map(|g| &g.icon), g.map_or("", |g| g.name.as_ref()), 32. * phoenix_theme::zoom()))
                    .into_any_element(),
                g.map(|g| g.name.clone()).unwrap_or_default(),
                Some((true, ch.name.clone())),
            )
        } else if group {
            let tags: Vec<String> = recipients.iter().map(|u| u.name.to_string()).collect();
            (app.vm_group_avatar(from, 32. * phoenix_theme::zoom()), ch.name.clone(), Some((false, tags.join(", ").into())))
        } else {
            (
                phoenix_ui_kit::avatar::avatar(peer, 32.),
                peer.map(|u| if u.display_name.is_empty() { u.name.clone() } else { u.display_name.clone() }).unwrap_or_else(|| ch.name.clone()),
                peer.map(|u| (false, u.name.clone())),
            )
        };
        let back = go_back.clone();
        phoenix_ui_kit::focus_ring::ring(
            div()
                .id("vm-unsent-destination")
                .mx(z(-8.))
                .px(z(8.))
                .min_h(z(48.))
                .min_w_0()
                .rounded(z(8.))
                .flex()
                .items_center()
                .gap(z(12.))
                .overflow_hidden()
                .cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .on_click(move |_, w, cx| back(w, cx))
                .child(div().flex_none().child(icon))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(z(2.))
                        .overflow_hidden()
                        .child(
                            div().min_w_0().truncate().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_DEFAULT))).child(primary),
                        )
                        .children(secondary.filter(|(_, s)| !s.is_empty()).map(|(chan, s)| {
                            div()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(z(2.))
                                .overflow_hidden()
                                .text_color(c(tok(idx::TEXT_MUTED)))
                                .when(chan, |d| d.child(svg().path(app.vm_channel_icon(ch.kind)).size(z(12.)).flex_none().text_color(c(tok(idx::TEXT_MUTED)))))
                                .child(div().flex_1().min_w_0().truncate().text_size(z(12.)).line_height(z(16.)).font_weight(FontWeight::MEDIUM).child(s))
                        })),
                ),
            phoenix_ui_kit::hover::key("vm-unsent-destination"),
            8.,
        )
        .into_any_element()
    });
    let back2 = go_back.clone();
    let drop2 = drop_draft.clone();
    let close2 = close.clone();
    let card = div()
        .relative()
        .w(z(400.))
        .rounded(z(12.))
        .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.24),
            offset: gpui::point(z(0.), z(12.)),
            blur_radius: z(24.),
            spread_radius: z(0.),
            inset: false,
        }])
        .pt(z(8.))
        .pb(z(16.))
        .flex()
        .flex_col()
        .child(
            div()
                .pt(z(16.))
                .px(z(24.))
                .pb(z(8.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(div().pr(z(36.)).text_size(z(20.)).line_height(z(24.)).font_weight(FontWeight::SEMIBOLD).text_color(strong).child(phoenix_i18n::t!("voice_msg.unsent_title")))
                .child(sub.text_size(z(16.)).line_height(z(20.)).text_color(c(tok(idx::TEXT_SUBTLE)))),
        )
        .children(card_el.map(|el| div().pt(z(16.)).pb(z(8.)).px(z(24.)).flex().flex_col().child(el)))
        .child(
            phoenix_ui_kit::focus_ring::ring(
                div()
                    .id("vm-unsent-close")
                    .absolute()
                    .top(z(8.))
                    .right(z(8.))
                    .size(z(40.))
                    .rounded(z(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(c(tok(idx::CONTROL_ICON_ONLY_BACKGROUND_HOVER))))
                    .on_click(move |_, w, cx| close2(w, cx))
                    .child(svg().path(phoenix_theme::icons::path("close")).size(z(20.)).text_color(c(tok(idx::CONTROL_ICON_ONLY_ICON_DEFAULT)))),
                phoenix_ui_kit::hover::key("vm-unsent-close"),
                8.,
            ),
        )
        .child(
            div()
                .pt(z(16.))
                .px(z(24.))
                .pb(z(8.))
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(phoenix_ui_kit::focus_ring::ring(
                    button("vm-unsent-return", phoenix_i18n::t!("voice_msg.unsent_return"), BtnKind::Secondary).relative().w_full().on_click(move |_, w, cx| back2(w, cx)),
                    phoenix_ui_kit::hover::key("vm-unsent-return"),
                    8.,
                ))
                .child(phoenix_ui_kit::focus_ring::ring(
                    button("vm-unsent-discard", phoenix_i18n::t!("voice_msg.unsent_discard"), BtnKind::Critical).relative().w_full().on_click(move |_, w, cx| drop2(w, cx)),
                    phoenix_ui_kit::hover::key("vm-unsent-discard"),
                    8.,
                )),
        );
    Some(phoenix_ui_kit::modal::frame("vm-unsent-backdrop", close, card))
}
