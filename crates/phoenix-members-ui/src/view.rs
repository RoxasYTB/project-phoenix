use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{AnyElement, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use phoenix_backend::{snowflake_time, types::presence::ActivityKind, voice_flags::flags};
use phoenix_i18n::t;
use phoenix_model::{Id, Member, Presence, User};
use phoenix_theme::{Palette, c, generated::idx, icons, m, role_color, space, tok, z};
use phoenix_ui_kit::{avatar, nameplate, tag::Tag as _, tooltip::Tipped as _};

use crate::{MembersHost, parts::*};

static ACTIVITY_EXPANDED: AtomicBool = AtomicBool::new(false);

pub const ACTIVITY_HIDDEN: &str = "member-activity-hidden";

pub fn empty_thread() -> gpui::Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .pt(z(16.))
        .px(z(16.))
        .flex()
        .flex_col()
        .items_center()
        .child(div().w_full().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::MEDIUM).text_color(c(tok(idx::TEXT_MUTED))).child(t!("members.members")))
        .child(div().mt(z(48.)).child(phoenix_ui_kit::icon::icon(phoenix_ui_kit::icon::Icon::Members, 40., c(tok(idx::ICON_MUTED)))))
        .child(div().mt(z(40.)).text_center().text_size(z(16.)).line_height(z(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(tok(idx::TEXT_STRONG))).child(t!("thread.nobody")))
        .child(div().mt(z(8.)).text_center().text_size(z(14.)).line_height(z(18.)).text_color(c(tok(idx::TEXT_DEFAULT))).child(t!("thread.nobody_sub")))
}

pub fn thread_rows<H: MembersHost>(app: &H, g: Id, mut members: Vec<Member>) -> Vec<phoenix_backend::types::presence::ListEntry> {
    use phoenix_backend::types::presence::ListEntry;
    let mut hoisted: Vec<_> = app.guild_roles(g).iter().filter(|r| r.hoist).collect();
    hoisted.sort_by_key(|r| std::cmp::Reverse(r.position));
    for m in &mut members {
        if m.presence == Presence::Offline {
            m.presence = app.presence_of(m.user);
        }
    }
    let name = |m: &Member| m.nick.clone().or_else(|| app.user(m.user).map(|u| u.display_name.clone())).unwrap_or_default().to_lowercase();
    members.sort_by_key(name);
    let group_of = |m: &Member| -> String {
        if m.presence == Presence::Offline {
            return "offline".into();
        }
        hoisted.iter().find(|r| m.roles.contains(&r.id)).map(|r| r.id.0.to_string()).unwrap_or_else(|| "online".into())
    };
    let mut order: Vec<String> = hoisted.iter().map(|r| r.id.0.to_string()).collect();
    order.push("online".into());
    order.push("offline".into());
    let mut out = Vec::new();
    for gid in order {
        let ms: Vec<&Member> = members.iter().filter(|m| group_of(m) == gid).collect();
        if ms.is_empty() {
            continue;
        }
        out.push(ListEntry::Group { id: gid.into(), count: ms.len() as u32 });
        out.extend(ms.into_iter().map(|m| ListEntry::Member(m.clone(), m.nick.clone())));
    }
    out
}

pub fn activity_section<H: MembersHost>(app: &H, entity: &Entity<H>, g: Id) -> AnyElement {
    let acts = app.feed_cards(g);
    let count = acts.len();
    let expanded = ACTIVITY_EXPANDED.load(Ordering::Relaxed);
    let hidden = app.local_prefs().flag(ACTIVITY_HIDDEN, false);
    if acts.is_empty() || !app.activity_feed_shown(g) {
        return div().into_any_element();
    }
    let now = H::now_secs();
    let muted = c(Palette::TEXT_MUTED);
    let mut col = div().flex_none().flex().flex_col().child(
        div()
            .pt(z(space::lg()))
            .pb(z(space::xxs()))
            .pl(z(space::md()))
            .pr(z(space::xxs()))
            .child(
                div()
                    .h(z(24.))
                    .my(z(-3.))
                    .flex()
                    .items_center()
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(muted)
                    .child(t!("members.activity", n = count))
                    .child(
                        div()
                            .id("activity-settings")
                            .size(z(24.))
                            .p(z(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(|ev, window, cx| {
                                cx.stop_propagation();
                                H::open_activity_menu(ev.position(), window);
                            })
                            .child(gpui::svg().path(icons::path("gear")).size(z(12.)).text_color(muted)),
                    )
                    .child(div().flex_1())
                    .when(!hidden && acts.len() > 3, |d| {
                        let ent = entity.clone();
                        d.child(
                            div()
                                .id("activity-expand")
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    ACTIVITY_EXPANDED.fetch_xor(true, Ordering::Relaxed);
                                    ent.update(cx, |a, cx| {
                                        a.remeasure_members();
                                        cx.notify();
                                    });
                                })
                                .w(z(24.))
                                .h(z(18.))
                                .flex()
                                .justify_center()
                                .child(
                                    gpui::svg()
                                        .path(icons::path(if expanded { "chevron" } else { "chevron-right" }))
                                        .size(z(18.))
                                        .text_color(c(Palette::INTERACTIVE)),
                                ),
                        )
                    }),
            ),
    );
    let shown = if hidden { 0 } else if expanded { usize::MAX } else { 3 };
    for e in acts.into_iter().take(shown) {
        let uid = e.author;
        let feed_app = e.app;
        let user_cow = app.member_user(Some(g), uid);
        let user = user_cow.as_deref();
        let mem = app.member_in(g, uid);
        let (role_col, role_grad) = mem.map_or((None, None), |m| app.member_role_style(g, m));
        let name = mem.and_then(|m| m.nick.clone()).or_else(|| user.map(|u| u.display_name.clone())).unwrap_or_default();
        let ent = entity.clone();
        let game: SharedString = e.game.clone().unwrap_or_default().into();
        let art = match e.icon.clone() {
            Some(url) => gpui::img(url).size_full().rounded(z(4.)).object_fit(gpui::ObjectFit::Cover).into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(z(16.))
                .font_weight(FontWeight::BOLD)
                .text_color(muted)
                .child(SharedString::from(game.chars().next().map(String::from).unwrap_or_default()))
                .into_any_element(),
        };
        let badge_in = |ic: &'static str, t: SharedString, col: gpui::Hsla| {
            div()
                .flex()
                .items_center()
                .min_w_0()
                .overflow_hidden()
                .gap(z(4.))
                .child(gpui::svg().path(icons::path(ic)).size(z(12.)).flex_none().text_color(col))
                .child(div().min_w_0().text_size(z(12.)).line_height(z(16.)).text_color(col).text_ellipsis().child(t))
        };
        let badge = |ic: &'static str, t: SharedString| badge_in(ic, t, c(Palette::TEXT_MUTED));
        let entry_live = e.live && e.expires_ms.is_none_or(|x| x > now * 1000);
        let live_start = e.started_ms.filter(|_| entry_live).or_else(|| {
            app.activities(uid).and_then(|acts| {
                acts.iter().find(|a| e.game.as_deref().is_some_and(|g| a.name.eq_ignore_ascii_case(g))).and_then(|a| a.start)
            })
        });
        let time_icon = if e.content_type == 8 { "apps" } else { "game-controller" };
        let time_badge = match live_start {
            Some(start) => badge_in(time_icon, live_timer(start, now), c(tok(idx::TEXT_FEEDBACK_POSITIVE))),
            None => badge(time_icon, H::ago(snowflake_time(e.id.0), now)),
        };
        col = col.child(
            div()
                .id(("activity-card", e.id.0))
                .mt(z(8.))
                .ml(z(8.))
                .w(z(m::member_list_w() - 16.))
                .h(z(52. + 16. + 2. * 0.667))
                .overflow_hidden()
                .p(z(8.))
                .rounded(z(12.))
                .border_1()
                .border_color(c(tok(idx::BORDER_MUTED)))
                .bg(c(tok(idx::BACKGROUND_SURFACE_HIGH)))
                .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(z(8.))
                .on_click(move |ev, window, cx| {
                    let at = ev.position();
                    ent.update(cx, |a, cx| a.open_member_profile(uid, Some(g), at, window, cx));
                })
                .on_mouse_down(gpui::MouseButton::Right, move |ev, window, cx| {
                    cx.stop_propagation();
                    H::open_feed_card_menu(uid, feed_app, ev.position, window);
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .mb(z(-2.))
                        .child(
                            div()
                                .h(z(18.))
                                .mb(z(2.))
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .items_center()
                                .child(div().mr(z(6.)).child(avatar::avatar(user, 16.)))
                                .child(
                                    phoenix_text::fonts::styled_name(
                                        div()
                                            .min_w_0()
                                            .max_w(gpui::relative(0.85))
                                            .overflow_hidden()
                                            .text_size(z(14.))
                                            .line_height(z(18.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(role_col.map(c).unwrap_or_else(|| c(tok(idx::CHANNELS_DEFAULT))))
                                            .text_ellipsis(),
                                        user,
                                        false,
                                    )
                                    .child(H::name_text(name, user, 14., role_grad)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(z(14.))
                                .line_height(z(18.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c(Palette::TEXT_NORMAL))
                                .text_ellipsis()
                                .child(game.clone()),
                        )
                        .child(
                            div()
                                .h(z(16.))
                                .flex()
                                .gap(z(8.))
                                .overflow_hidden()
                                .when(e.content_type != 6, |d| d.child(time_badge.flex_none()))
                                .when_some(e.count.filter(|_| e.content_type == 6), |d, n| d.child(badge("trophy", t!("members.top_tracks", n = n))))
                                .when(e.first_time, |d| d.child(badge("medal", t!("members.new_player"))))
                                .when(e.resurrected, |d| d.child(badge("refresh", t!("members.resurrection"))))
                                .when(e.trending, |d| d.child(badge("fire", t!("members.trending"))))
                                .when_some(e.streak_days.filter(|n| *n >= 3), |d, n| d.child(badge("streak", t!("pa.streak", n = n)))),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .size(z(48.))
                        .rounded(z(4.))
                        .overflow_hidden()
                        .when(e.icon.is_none(), |d| d.bg(c(Palette::BG_MOD_SELECTED)))
                        .child(art),
                ),
        );
    }
    col.into_any_element()
}

pub fn group_header<H: MembersHost>(app: &H, g: Id, id: &str, count: u32) -> AnyElement {
    let name = group_name(app, g, id);
    let spoken = phoenix_ui_kit::a11y::member_group(name.trim(), count);
    let icon = id.parse::<u64>().ok().and_then(|r| app.guild_roles(g).iter().find(|x| x.id == Id(r))?.icon.clone());
    div()
        .pt(z(space::lg()))
        .pb(z(space::xxs()))
        .pl(z(space::md()))
        .pr(z(space::xxs()))
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(Palette::TEXT_MUTED))
        .child(
            div()
                .h(z(18.))
                .flex()
                .when_some(icon, |d, url| d.child(gpui::img(url).flex_none().size(z(16.)).mr(z(4.))))
                .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child({ let t = name.trim(); if t.len() == name.len() { SharedString::from(name) } else { SharedString::from(t.to_owned()) } }))
                .child(div().flex_none().whitespace_nowrap().child(SharedString::from(format!("\u{a0}— {count}")))),
        )
        .id(SharedString::from(format!("member-group-{id}")))
        .node("heading", || format!("member-group-{id}"))
        .map(|d| phoenix_ui_kit::a11y::named(d, gpui::Role::Heading, move || spoken))
        .into_any_element()
}

fn group_name<H: MembersHost>(app: &H, g: Id, id: &str) -> String {
    match id {
        "online" => t!("status.online").to_string(),
        "offline" => t!("status.offline").to_string(),
        _ => id
            .parse::<u64>()
            .ok()
            .and_then(|r| app.guild_roles(g).iter().find(|x| x.id == Id(r)).map(|x| x.name.to_string()))
            .unwrap_or_else(|| t!("members.members").to_string()),
    }
}

pub fn row<H: MembersHost>(entity: &Entity<H>, ix: usize, cx: &mut gpui::App) -> AnyElement {
    use phoenix_backend::types::presence::ListEntry;
    let app = entity.read(cx);
    let Some(g) = app.selected_guild() else { return div().into_any_element() };
    let Some(ix) = ix.checked_sub(1) else {
        let el = div().flex().flex_col().child(activity_section(app, entity, g)).into_any_element();
        H::refresh_feed(entity, cx);
        return el;
    };
    let Some(rows) = app.list_entries(g) else { return app.fallback_row(entity, g, ix) };
    match rows.get(ix) {
        Some(ListEntry::Group { id, count }) => {
            let n = if *count > 0 { *count } else { rows[ix + 1..].iter().take_while(|r| !matches!(r, ListEntry::Group { .. })).count() as u32 };
            group_header(app, g, id, n)
        }
        Some(ListEntry::Member(mem, nick)) => member_row(app, entity, g, mem, nick.as_ref()),
        Some(ListEntry::Loading) => placeholder(ix),
        None => div().into_any_element(),
    }
}

pub fn member_row<H: MembersHost>(app: &H, entity: &Entity<H>, g: Id, mem: &Member, nick: Option<&SharedString>) -> AnyElement {
    let hoisted = mem.presence != Presence::Offline && app.guild_roles(g).iter().any(|r| r.hoist && mem.roles.contains(&r.id));
    let owner = !hoisted && app.guilds().iter().find(|x| x.id == g).and_then(|x| x.owner) == Some(mem.user);
    member_row_in(app, entity, Some(g), mem, nick, owner)
}

fn voice_state<H: MembersHost>(app: &H, g: Option<Id>, uid: Id) -> (bool, bool) {
    let in_voice = app.in_voice(g, uid) && !flags(uid).undiscoverable;
    (in_voice, in_voice && flags(uid).stream)
}

fn row_name(nick: Option<&SharedString>, mem: &Member, user: Option<&phoenix_model::User>) -> SharedString {
    nick.or(mem.nick.as_ref()).or_else(|| user.map(|u| &u.display_name)).cloned().unwrap_or_default()
}

pub fn dim_member_row(offline: bool, selected: bool, user: Id, current_user: Id) -> bool {
    offline && !selected && user != current_user
}

pub fn group_dm_presence(presence: Presence, friend: bool, user: Id, current_user: Id) -> Presence {
    if friend || user == current_user { presence } else { Presence::Offline }
}

pub fn member_row_in<H: MembersHost>(app: &H, entity: &Entity<H>, g: Option<Id>, mem: &Member, nick: Option<&SharedString>, owner: bool) -> AnyElement {
    let user_cow = app.member_user(g, mem.user);
    let user = user_cow.as_deref();
    let offline = mem.presence == Presence::Offline;
    let name = row_name(nick, mem, user);
    let uid = mem.user;
    let (role_col, role_grad) = g.map_or((None, None), |g| app.member_role_style(g, mem));
    let e = entity.clone();
    let tag = user.and_then(|u| u.tag.clone());
    let acts = app.activities(uid).unwrap_or(&[]);
    let streaming = !offline && acts.iter().any(|a| a.kind == ActivityKind::Streaming);
    let typing = app.member_typing(uid, offline);
    let (in_voice, go_live) = voice_state(app, g, uid);
    let sub = SubText::of(acts, go_live);
    let voice_icon = if go_live { "golive/screen" } else { "speaker" };
    let two_lines = !offline && (in_voice || sub.is_some() || (acts.is_empty() && mem.activity.is_some()));
    let has_plate = user.is_some_and(|u| u.nameplate.is_some());
    let key = H::avatar_hover_key(1, uid.0);
    let sel = app.popout_user() == Some(uid);
    let slug = phoenix_ui_kit::tag::slug(&name);
    div().child(phoenix_ui_kit::tag::Tag::tag(div().py(z(1.)).ml(z(8.)), move || format!("member-row-{slug}")).child(div()
        .id(("member", mem.user.0))
        .child(
            gpui::canvas(move |b, _, _| H::note_row_anchor(uid, b), |_, _, _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        )
        .when(phoenix_ui_kit::a11y::on(), |d| {
            let status = if streaming {
                t!("activity.live")
            } else {
                match mem.presence {
                    Presence::Online => t!("status.online"),
                    Presence::Idle => t!("status.idle"),
                    Presence::Dnd => t!("status.dnd"),
                    Presence::Offline => t!("status.offline"),
                }
            };
            let activity = sub.as_ref().and_then(|s| s.main.as_ref().map(|m| m.0.clone()).or_else(|| s.custom.as_ref().and_then(|c| c.1.clone())));
            d.role(gpui::Role::ListItem).aria_label(phoenix_ui_kit::a11y::member(&name, &status, activity.as_deref()))
        })
        .child(app.avatar_hover_guard(key))
        .on_hover({
            let e = e.clone();
            move |h, _, cx| {
                if H::set_avatar_hover(key, *h, cx) {
                    H::notify_members(&e, cx);
                }
            }
        })
        .group("member-row")
        .h(z(if two_lines { m::MEMBER_ROW_H } else { m::MEMBER_ROW_H - 2. }))
        .pl(z(space::xs()))
        .pr(z(if has_plate { 32. } else { 8. }))
        .py(z(4.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .cursor_pointer()
        .when(dim_member_row(offline, sel, uid, app.me().id), |d| d.opacity(0.3))
        .hover(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_HOVER))).opacity(1.))
        .active(|s| s.bg(c(tok(idx::INTERACTIVE_BACKGROUND_ACTIVE))))
        .relative()
        .map(|d| phoenix_ui_kit::focus_ring::ring_inset(d, phoenix_ui_kit::hover::key(("member", uid.0)), 8., 4., 3.))
        .when_some(
            user.and_then(|u| {
                let name_w = name.chars().count() as f32 * 9.0
                    + if tag.is_some() { 56.0 } else { 0.0 }
                    + if u.bot { 50.0 } else { 0.0 }
                    + if owner || mem.premium_since.is_some() { 18.0 } else { 0.0 };
                let sub_chars = sub
                    .as_ref()
                    .map(|s| s.custom.as_ref().and_then(|c| c.1.as_ref()).map_or(0, |t| t.chars().count()) + s.main.as_ref().map_or(0, |(t, _)| t.chars().count()))
                    .unwrap_or(0);
                let sub_w = if two_lines { sub_chars as f32 * 6.5 + 16.0 } else { 0.0 };
                let fallback = (26.0 + name_w.max(sub_w) + 30.0).clamp(120.0, 220.0);
                let row_h = if two_lines { m::MEMBER_ROW_H } else { m::MEMBER_ROW_H - 2. };
                let fade = nameplate::Fade::Measured { place: nameplate::Place::Member, id: uid.0, offset: 10., fallback };
                nameplate::layer_with_fade(u, row_h, nameplate::Place::Member, false, sel, fade)
            }),
            |d, l| d.child(l),
        )
        .when(sel, |d| d.bg(c(tok(idx::INTERACTIVE_BACKGROUND_SELECTED))).opacity(1.))
        .node("listitem", move || format!("member-item-{}", uid.0))
        .on_click(move |ev, window, cx| {
            let at = ev.position();
            let shift = ev.modifiers().shift;
            e.update(cx, |a, cx| if shift { a.insert_member_mention(uid, window, cx) } else { a.open_member_profile(uid, g, at, window, cx) });
        })
        .on_mouse_down(gpui::MouseButton::Right, move |ev, window, cx| {
            cx.stop_propagation();
            H::open_user_menu(uid, g, ev.position, window);
        })
        .child(
            div()
                .relative()
                .min_w_0()
                .max_w_full()
                .flex()
                .items_center()
                .gap(z(12.))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .child({
                            let deco = H::deco_source(user, Some(key));
                            let play = sel || H::deco_plays(key);
                            if typing {
                                let pill = if streaming { c(tok(idx::PLATFORM_TWITCH)) } else { avatar::presence_color(mem.presence) };
                                phoenix_shell_ui::widgets::typing_cutout_colored(deco_avatar(user, deco, play, uid), 32., pill)
                                    .node("avatar", move || format!("member-avatar-{}", uid.0))
                            } else if mem.presence == Presence::Online && phoenix_backend::mobile_status::is_mobile(uid.0) {
                                mobile_avatar_at(deco_avatar(user, deco, play, uid), 32.)
                                    .node("avatar", move || format!("member-avatar-{}", uid.0))
                            } else {
                                avatar::avatar_with_status_tagged(
                                    user,
                                    32.,
                                    mem.presence,
                                    c(Palette::BG_SECONDARY),
                                    deco,
                                    play,
                                    None,
                                    phoenix_ui_kit::tag::id_for(|| format!("member-avatar-{}", uid.0)).map(|a| (a, format!("member-status-{}", uid.0))),
                                )
                            }
                        })
                        .when(streaming && !typing, |d| d.child(streaming_dot())),
                )
                .child(
                    div()
                        .flex_grow_1()
                        .flex_shrink_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(z(4.))
                                .child(
                                    phoenix_text::fonts::styled_name(div(), user, false)
                                        .id("member-name")
                                        .text_size(z(16.))
                                        .line_height(z(20.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .map(|d| match role_col {
                                            Some(col) => d.text_color(role_color(Some(col))),
                                            None if sel => d.text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE))),
                                            None => d.text_color(c(tok(idx::CHANNELS_DEFAULT))).group_hover("member-row", |s| s.text_color(c(tok(idx::INTERACTIVE_TEXT_HOVER)))),
                                        })
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .node("username", move || format!("member-name-{}", uid.0))
                                        .child(H::role_name_text(name, user, 16., g.is_some(), role_grad, H::deco_hovered(key))),
                                )
                                .when_some(tag, |d, t| d.child(H::tag_chip(server_tag(&t).my(z(1.)), ("member-tag", uid.0).into(), user.and_then(|u| u.tag_guild), &t, entity.clone())))
                                .when(user.is_some_and(|u| u.bot), |d| d.child(bot_tag_px(user)))
                                .when(owner, |d| {
                                    d.child(
                                        div()
                                            .flex_none()
                                            .size(z(14.))
                                            .child(gpui::svg().path(icons::path("crown")).size_full().text_color(c(tok(idx::TEXT_FEEDBACK_WARNING))))
                                            .tip(t!("members.owner_tip")),
                                    )
                                })
                                .when_some(mem.premium_since, |d, since| {
                                    d.child(
                                        div()
                                            .flex_none()
                                            .size(z(14.))
                                            .ml(z(3.))
                                            .relative()
                                            .top(z(1.))
                                            .child(gpui::svg().path(icons::path("chat/boost")).size_full().text_color(c(tok(idx::GUILD_BOOSTING_PINK))))
                                            .tip(t!("members.boosting_since", date = H::format_date(since))),
                                    )
                                }),
                        )
                        .when(two_lines, |d| {
                            d.child(
                                sub_text::<H>(in_voice, voice_icon, user.is_some_and(|u| u.bot), sub, mem.activity.clone().filter(|_| acts.is_empty()))
                                    .node("status", move || format!("member-activity-{}", uid.0)),
                            )
                        }),
                )
                .when(has_plate, |d| d.child(nameplate::width_probe(nameplate::Place::Member, uid.0))),
        )))
        .into_any_element()
}

fn deco_avatar(user: Option<&User>, deco: Option<SharedString>, play: bool, uid: Id) -> gpui::Div {
    let id = deco.as_ref().and_then(|_| phoenix_ui_kit::tag::id_for(|| format!("deco-member-avatar-{}", uid.0)));
    div()
        .relative()
        .size(px(32.))
        .child(avatar::avatar_hover(user, 32., play))
        .when_some(deco, |d, src| d.child(phoenix_ui_kit::deco::layer(src, 32.)))
        .when_some(id, |d, id| d.child(phoenix_ui_kit::deco::marker(32., id)))
}

pub fn dm_sub_text<H: MembersHost>(app: &H, uid: Id, selected: bool) -> Option<gpui::Div> {
    if app.user(uid).is_some_and(User::is_system) {
        return Some(
            div()
                .min_w_0()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_size(z(12.))
                .line_height(z(16.))
                .font_weight(FontWeight::MEDIUM)
                .child(t!("dm.official_message")),
        );
    }
    if app.presence_of(uid) == Presence::Offline {
        return None;
    }
    let acts = app.activities(uid).unwrap_or(&[]);
    let (in_voice, go_live) = voice_state(app, None, uid);
    let sub = SubText::of(acts, go_live);
    let fallback = app.nav_activity(uid).filter(|_| acts.is_empty());
    if !in_voice && sub.is_none() && fallback.is_none() {
        return None;
    }
    let bot = app.user(uid).is_some_and(|u| u.bot);
    let row = sub_text::<H>(in_voice, if go_live { "golive/screen" } else { "speaker" }, bot, sub, fallback);
    Some(if selected { row.text_color(c(tok(idx::TEXT_DEFAULT))) } else { row })
}

pub fn self_sub_text<H: MembersHost>(app: &H) -> Option<gpui::Div> {
    let uid = app.me().id;
    let acts = app.activities(uid).unwrap_or(&[]);
    let in_voice = app.voice_channel().is_some();
    let go_live = in_voice && flags(uid).stream;
    let sub = SubText::of(acts, go_live);
    if !in_voice && sub.as_ref().is_none_or(|s| s.main.is_none()) {
        return None;
    }
    Some(
        sub_text::<H>(in_voice, if go_live { "golive/screen" } else { "speaker" }, false, sub, None)
            .mt(z(0.))
            .h(z(13.))
            .line_height(z(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c(tok(idx::INTERACTIVE_TEXT_DEFAULT))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_row_shows_the_server_nickname() {
        let mut mem = Member {
            user: Id(1),
            roles: Vec::new(),
            presence: Presence::Online,
            activity: None,
            nick: Some("Al".into()),
            avatar: None,
            decoration: None,
            nameplate: None,
            joined_at: None,
            rejoined: false,
            premium_since: None,
        };
        let user = phoenix_model::User {
            id: Id(1),
            name: "phoenix".into(),
            display_name: "Phoenix".into(),
            avatar: phoenix_model::ImageRef::Default(0),
            bot: false,
            verified_bot: false,
            tag: None,
            tag_guild: None,
            nameplate: None,
            name_style: None,
            decoration: None,
            flags: 0,
        };
        assert_eq!(row_name(None, &mem, Some(&user)), "Al");
        assert_eq!(row_name(Some(&"Listed".into()), &mem, Some(&user)), "Listed");
        mem.nick = None;
        assert_eq!(row_name(None, &mem, Some(&user)), "Phoenix");
    }

    #[test]
    fn only_other_offline_members_are_dimmed() {
        let current_user = Id(1);
        let other_user = Id(2);
        assert!(!dim_member_row(true, false, current_user, current_user));
        assert!(dim_member_row(true, false, other_user, current_user));
        assert!(!dim_member_row(false, false, other_user, current_user));
    }

    #[test]
    fn selected_rows_are_never_dimmed() {
        assert!(!dim_member_row(true, true, Id(2), Id(1)));
        assert!(!dim_member_row(false, true, Id(2), Id(1)));
    }

    #[test]
    fn invisible_current_user_keeps_full_opacity() {
        let me = Id(1);
        let p = group_dm_presence(Presence::Offline, false, me, me);
        assert_eq!(p, Presence::Offline);
        assert!(!dim_member_row(p == Presence::Offline, false, me, me));
    }

    #[test]
    fn group_dm_non_friends_show_offline_and_dimmed() {
        let me = Id(1);
        let stranger = Id(3);
        for p in [Presence::Online, Presence::Idle, Presence::Dnd, Presence::Offline] {
            let shown = group_dm_presence(p, false, stranger, me);
            assert_eq!(shown, Presence::Offline);
            assert!(dim_member_row(shown == Presence::Offline, false, stranger, me));
        }
    }

    #[test]
    fn group_dm_friends_and_self_follow_their_presence() {
        let me = Id(1);
        let friend = Id(2);
        for p in [Presence::Online, Presence::Idle, Presence::Dnd, Presence::Offline] {
            assert_eq!(group_dm_presence(p, true, friend, me), p);
            assert_eq!(group_dm_presence(p, false, me, me), p);
        }
        assert!(!dim_member_row(false, false, friend, me));
        assert!(dim_member_row(true, false, friend, me));
    }
}
