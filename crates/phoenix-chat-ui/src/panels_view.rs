use std::rc::Rc;
use std::time::Instant;

use gpui::{AnyElement, App, Context, Div, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*};
use phoenix_backend::backend::Backend as _;
use phoenix_model::{ChannelKind, Id, Message, Reaction};
use phoenix_theme::z;

use crate::bars::BarsHost;
use crate::composer_view::ComposerHost;
use crate::favorites::ReactionPickerHost;
use crate::history::ChannelMessages;
use crate::message_ext::MessageExtHost;
use crate::message_view::ChatViewHost;
use crate::panels::{forum_bar_max_reactions, reaction_token};
use crate::rich_text_view::RichTextHost;
use crate::thread_panel::{ForumPostBar, PostStarter, ThreadFrame, ThreadHost, thread_frame};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    Chat,
    Thread,
}

pub trait ChatPanelsHost: ComposerHost + ChatViewHost + MessageExtHost + ThreadHost + BarsHost + ReactionPickerHost + RichTextHost + crate::history::HistoryHost + crate::actions::ChatActionsHost {
    fn pan_author_name(&self, msg: &Message, size: f32) -> AnyElement;
    fn pan_confirm_delete(&mut self, cx: &mut Context<Self>);
    fn pan_confirm_pin(&mut self, cx: &mut Context<Self>) {
        crate::actions::ChatActionsHost::confirm_pin(self, cx)
    }
    fn pan_forum_reaction(r: &Reaction, thread: Id, msg: Id, cx: &mut Context<Self>) -> AnyElement;
    fn pan_default_emoji_token(id: Option<Id>, name: &str) -> String;
    fn pan_drop_title(&self, channel: Id, zone: Zone, cx: &App) -> Option<SharedString>;
    fn pan_drag_moved(zone: Zone, inside: bool, shift: bool) -> bool;
    fn pan_drag_start(zone: Zone) -> Option<Instant>;
    fn pan_shift_held() -> bool;
    fn pan_drop_ended();
    fn pan_reduced_motion() -> bool {
        phoenix_base::prefs::reduced_motion()
    }
    fn pan_drop_in_thread(&mut self, thread: Id, paths: Vec<std::path::PathBuf>, direct: bool, window: &mut Window, cx: &mut Context<Self>) {
        crate::actions::ChatActionsHost::drop_in_thread(self, thread, paths, direct, window, cx)
    }
}

pub fn overlays<H: ChatPanelsHost>(app: &H, cx: &mut Context<H>) -> Vec<AnyElement> {
    let mut out = Vec::new();
    if let Some(m) = app.chat().menu {
        out.push(crate::message_menu::message_menu(app, m, cx));
    }
    if let Some((ch, id)) = app.chat().confirm_delete {
        out.push(delete_modal(app, ch, id, cx));
    }
    if let Some((ch, m)) = &app.chat().confirm_pin {
        out.push(pin_modal(app, *ch, m, cx));
    }
    if app.chat().confirm_suppress.is_some() {
        out.push(suppress_modal(cx));
    }
    out
}

fn suppress_modal<H: ChatPanelsHost>(cx: &mut Context<H>) -> AnyElement {
    let e = cx.entity();
    let e2 = e.clone();
    crate::confirm::suppress_embeds(
        Rc::new(move |_, cx| e.update(cx, |a, cx| crate::actions::ChatActionsHost::confirm_suppress(a, cx))),
        Rc::new(move |_, cx| {
            e2.update(cx, |a, cx| {
                crate::composer_view::ChatSlices::chat_mut(a).confirm_suppress = None;
                cx.notify();
            })
        }),
    )
}

fn message_card<H: ChatPanelsHost>(app: &H, m: &Message, cx: &mut Context<H>) -> Div {
    let e = cx.entity();
    let body = if m.content.is_empty() && !m.attachments.is_empty() {
        phoenix_i18n::t!("msg.attachments", n = m.attachments.len()).into_any_element()
    } else {
        crate::rich_text_view::markdown_in(app, &m.content, &e, m.id).into_any_element()
    };
    crate::confirm::card(crate::confirm::MessageCardProps {
        avatar: phoenix_ui_kit::avatar::avatar(app.user(m.author), 40.).into_any_element(),
        name: app.pan_author_name(m, 16.),
        time: H::format_time_full(m.timestamp),
        body,
    })
}

fn find<H: ChatPanelsHost>(app: &H, ch: Id, id: Id) -> Option<&Message> {
    app.mv_messages(ch).and_then(|x| x.msgs.iter().find(|x| x.id == id))
}

fn delete_modal<H: ChatPanelsHost>(app: &H, ch: Id, id: Id, cx: &mut Context<H>) -> AnyElement {
    let e = cx.entity();
    let e2 = e.clone();
    let card = find(app, ch, id).map(|m| message_card(app, m, cx).shadow_md().into_any_element());
    crate::confirm::delete_message(
        card,
        Rc::new(move |_, cx| e.update(cx, |a, cx| a.pan_confirm_delete(cx))),
        Rc::new(move |_, cx| {
            e2.update(cx, |a, cx| {
                crate::composer_view::ChatSlices::chat_mut(a).confirm_delete = None;
                cx.notify();
            })
        }),
    )
}

fn pin_modal<H: ChatPanelsHost>(app: &H, ch: Id, msg: &Message, cx: &mut Context<H>) -> AnyElement {
    let e = cx.entity();
    let e2 = e.clone();
    let channel = app.channel(ch).filter(|c| c.guild.is_some()).map(|c| c.name.clone());
    let card = message_card(app, msg, cx).shadow_md().into_any_element();
    crate::confirm::pin_message(
        msg.pinned,
        channel,
        card,
        Rc::new(move |_, cx| e.update(cx, |a, cx| a.pan_confirm_pin(cx))),
        Rc::new(move |_, cx| {
            e2.update(cx, |a, cx| {
                crate::composer_view::ChatSlices::chat_mut(a).confirm_pin = None;
                cx.notify();
            })
        }),
    )
}

thread_local! {
    static THREAD_SCROLL: gpui::ScrollHandle = gpui::ScrollHandle::new();
    static THREAD_PENDING: std::cell::Cell<Option<(Id, bool)>> = const { std::cell::Cell::new(None) };
}

pub fn thread_opened(thread: Id) {
    THREAD_PENDING.with(|p| p.set(Some((thread, false))));
}

pub fn thread_sent(thread: Id) {
    THREAD_PENDING.with(|p| p.set(Some((thread, true))));
}

fn forum_of<H: ChatPanelsHost>(app: &H, thread: Id) -> Option<&phoenix_model::Channel> {
    app.channel(thread).or_else(|| app.nav().find_thread(thread)).and_then(|ch| ch.parent).or(app.sel().channel).and_then(|f| app.channel(f)).filter(|f| f.kind == ChannelKind::Forum)
}

fn forum_post_bar<H: ChatPanelsHost>(app: &H, thread: Id, width: gpui::Pixels, scroll: &gpui::ScrollHandle, cx: &mut Context<H>) -> Option<AnyElement> {
    let f = forum_of(app, thread)?;
    let forum = f.id;
    let entity: Entity<H> = cx.entity();
    let starter = app.mv_messages(thread).and_then(|e| e.msgs.first()).filter(|m| m.id == thread);
    let max = forum_bar_max_reactions(f32::from(width) / phoenix_theme::zoom());
    let starter = starter.map(|m| Message { reactions: m.reactions.iter().map(|r| Reaction { emoji: reaction_token(r).into(), ..r.clone() }).collect(), ..m.clone() });
    let starter = starter.as_ref().map(|m| {
        let has = !m.reactions.is_empty();
        let default_reaction = (!has)
            .then(|| app.backend().forum_settings(forum).and_then(|s| s.reaction))
            .flatten()
            .map(|(id, name)| Reaction { emoji: H::pan_default_emoji_token(id, &name).into(), count: 0, me: false, emoji_id: id, ..Default::default() })
            .map(|r| H::pan_forum_reaction(&r, thread, m.id, cx));
        let mut pills = Vec::new();
        if has {
            for (ix, r) in m.reactions.iter().enumerate().take(max) {
                if r.burst_count > 0 {
                    pills.push(crate::message_ext::burst_pill(app, &entity, m, ix, r));
                }
                if r.count > 0 {
                    pills.push(crate::message_ext::normal_pill(app, &entity, m, ix, r));
                }
            }
        }
        PostStarter { channel: m.channel, msg: m.id, has_reactions: has, default_reaction, pills }
    });
    let bar = ForumPostBar {
        thread,
        link: format!("https://discord.com/channels/{}/{}", f.guild.map_or(0, |g| g.0), thread.0),
        followed: app.backend().is_thread_joined(thread),
        lurking: f.guild.is_some_and(H::cmp_lurking),
        starter,
    };
    Some(crate::thread_panel::forum_post_bar(bar, scroll, cx))
}

fn forum_post_bar_absent<H: ChatPanelsHost>(app: &H, id: Id) -> bool {
    !app.channel(id).or_else(|| app.nav().find_thread(id)).and_then(|ch| ch.parent).and_then(|f| app.channel(f)).is_some_and(|f| f.kind == ChannelKind::Forum)
}

fn thread_intro<H: ChatPanelsHost>(app: &H, id: Id, name: SharedString, entry: &ChannelMessages) -> Div {
    let owner = app.nav().extras.get(&id).and_then(|x| x.owner).or_else(|| entry.msgs.first().map(|m| m.author));
    let owner_name = owner.map(|u| app.member_nick(u).or_else(|| app.user(u).map(|x| x.display_name.clone())).unwrap_or_else(|| phoenix_i18n::t!("common.unknown")));
    crate::thread_panel::thread_intro(name, owner_name)
}

pub fn thread_panel<H: ChatPanelsHost>(app: &H, width: gpui::Pixels, cx: &mut Context<H>) -> Option<AnyElement> {
    let t = app.chat().thread.as_ref()?;
    let entity: Entity<H> = cx.entity();
    let id = t.thread.id;
    let scroll = THREAD_SCROLL.with(|h| h.clone());
    let mut body = div().id("thread-msgs").flex_1().min_h_0().overflow_y_scroll().track_scroll(&scroll).flex().flex_col().pb(z(8.));
    if let Some(bar) = forum_post_bar(app, id, width, &scroll, cx) {
        body = body.child(bar);
    }
    let tname = t.thread.name.clone();
    let dm = app.channel(id).is_some_and(|c| c.guild.is_none());
    match app.mv_messages(id) {
        Some(entry) if entry.loaded_once => {
            if let Some((pending, to_end)) = THREAD_PENDING.with(|p| p.get())
                && pending == id
            {
                THREAD_PENDING.with(|p| p.set(None));
                if to_end || forum_of(app, id).is_none() {
                    scroll.scroll_to_bottom();
                } else {
                    scroll.set_offset(gpui::Point::default());
                }
            }
            if entry.reached_start && !dm && forum_post_bar_absent(app, id) {
                body = body.child(thread_intro(app, id, tname, entry));
            }
            for (ix, m) in entry.msgs.iter().enumerate() {
                let r = crate::message_view::rendered_message(app, id, entry, ix);
                body = body.child(crate::message_view::message(app, &entity, m, &r, entry, cx));
            }
        }
        _ => {
            body = body.child(div().flex_1().flex().flex_col().justify_end().overflow_hidden().child(crate::skeleton::for_channel(id.0, app.synced().compact)));
        }
    }
    let frame = ThreadFrame {
        thread: id,
        name: t.thread.name.clone(),
        is_post: forum_of(app, id).is_some(),
        dm,
        width,
        input: t.input.clone(),
        empty: t.input.read(cx).value().is_empty(),
        tray: crate::composer_view::upload_tray(app, crate::state::Tray::Thread, cx),
        overlay: drop_overlay(app, Zone::Thread, Some(id), cx),
    };
    let root = track_drop::<H>(div().id("thread-panel"), Zone::Thread).group("thread-drop").relative().on_drop(cx.listener(move |a, paths: &gpui::ExternalPaths, window, cx| {
        let direct = H::pan_shift_held() || window.modifiers().shift;
        H::pan_drop_ended();
        a.pan_drop_in_thread(id, paths.paths().to_vec(), direct, window, cx)
    }));
    Some(thread_frame(root, frame, body, cx))
}

pub fn new_messages_bar<H: crate::summaries::SummariesHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let nm = app.chat().new_messages;
    let Some((ch, list)) = app.sel().channel.and_then(|c| crate::summaries::for_channel(app, c, cx).map(|l| (c, l))) else {
        return crate::bars::new_messages_bar(nm, None, cx);
    };
    let bar = match nm {
        Some(_) => {
            let pill = crate::summaries::pill(ch, &list, true, cx);
            crate::bars::new_messages_bar(nm, Some(pill), cx)?
        }
        None => crate::summaries::standalone_bar(ch, &list, cx),
    };
    let drop = crate::summaries::dropdown(app, ch, &list, cx);
    Some(div().absolute().top_0().left_0().right_0().child(bar).children(drop).into_any_element())
}

pub fn jump_bar<H: ChatPanelsHost>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    let scrolled_up = app.chat().more_after || crate::detached::is_detached(app);
    let loading = app.sel().channel.and_then(|c| app.history(c)).filter(|e| e.detached && e.loading).and_then(|e| e.jumping_present);
    crate::bars::jump_bar(scrolled_up, app.chat().reply_return.filter(|(ch, _)| Some(*ch) == app.sel().channel), loading, cx)
}

pub fn track_drop<H: ChatPanelsHost>(el: gpui::Stateful<Div>, zone: Zone) -> gpui::Stateful<Div> {
    crate::drop_zone::track_drop(el, move |inside, shift| H::pan_drag_moved(zone, inside, shift))
}

pub fn drop_overlay<H: ChatPanelsHost>(app: &H, zone: Zone, channel: Option<Id>, cx: &App) -> Option<AnyElement> {
    let title = app.pan_drop_title(channel?, zone, cx)?;
    let group = match zone {
        Zone::Chat => "chat-drop",
        Zone::Thread => "thread-drop",
    };
    Some(crate::drop_zone::drop_overlay(title, group, H::pan_drag_start(zone), H::pan_reduced_motion()))
}

