use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use phoenix_model::Id;
use phoenix_theme::{Palette, c, generated::idx, m, space, tok, z};

use crate::MembersHost;

pub fn elapsed(start_ms: i64, now_s: i64) -> String {
    let s = (now_s - start_ms / 1000).max(0);
    match s {
        0..60 => phoenix_i18n::t!("time.now").to_string(),
        60..3600 => phoenix_i18n::t!("time.minutes_ago_short", n = s / 60).to_string(),
        3600..86_400 => phoenix_i18n::t!("time.hours_ago_short", n = s / 3600).to_string(),
        _ => phoenix_i18n::t!("time.days_ago_short", n = s / 86_400).to_string(),
    }
}

pub fn since_short(start_ms: i64, now_s: i64) -> String {
    let s = (now_s - start_ms / 1000).max(0);
    match s {
        0..60 => phoenix_i18n::t!("time.since_m", n = 1).to_string(),
        60..3600 => phoenix_i18n::t!("time.since_m", n = s / 60).to_string(),
        3600..86_400 => phoenix_i18n::t!("time.since_h", n = s / 3600).to_string(),
        86_400..2_592_000 => phoenix_i18n::t!("time.since_d", n = s / 86_400).to_string(),
        2_592_000..31_104_000 => phoenix_i18n::t!("time.since_mo", n = s / 2_592_000).to_string(),
        _ => phoenix_i18n::t!("time.since_y", n = s / 31_104_000).to_string(),
    }
}

pub fn live_timer(start_ms: i64, now_s: i64) -> SharedString {
    let s = (now_s - start_ms / 1000).max(0);
    let (h, m, sec) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{sec:02}") } else { format!("{m}:{sec:02}") }.into()
}

pub fn server_tag(tag: &(SharedString, Option<SharedString>)) -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .px(z(4.))
        .rounded(z(4.))
        .bg(c(tok(idx::BACKGROUND_MOD_STRONG)))
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(Palette::TEXT_NORMAL))
        .whitespace_nowrap()
        .when_some(tag.1.clone(), |d, url| d.child(gpui::img(url).size(z(14.)).mr(z(2.)).flex_none()))
        .child(tag.0.clone())
}

pub fn header(t: SharedString) -> AnyElement {
    div()
        .pt(z(space::lg()))
        .pb(z(space::xxs()))
        .pl(z(space::md()))
        .pr(z(space::xxs()))
        .text_size(z(14.))
        .line_height(z(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(Palette::TEXT_MUTED))
        .text_ellipsis()
        .child(t)
        .into_any_element()
}

pub fn placeholder(ix: usize) -> AnyElement {
    let w = 60. + ((ix * 37) % 80) as f32;
    div()
        .ml(z(16.))
        .h(px(m::MEMBER_ROW_H))
        .flex()
        .items_center()
        .gap(z(12.))
        .child(div().size(z(32.)).rounded_full().bg(c(Palette::BG_MOD_HOVER)))
        .child(div().w(px(w)).h(z(12.)).rounded(z(6.)).bg(c(Palette::BG_MOD_HOVER)))
        .into_any_element()
}

pub fn member_typing(typing: &std::collections::HashMap<Id, Vec<(Id, std::time::Instant)>>, channel: Option<Id>, user: Id, offline: bool) -> bool {
    !offline && channel.and_then(|ch| typing.get(&ch)).is_some_and(|v| v.iter().any(|(who, _)| *who == user))
}

pub fn streaming_dot() -> gpui::Div {
    let ring = c(Palette::BG_SECONDARY);
    div()
        .absolute()
        .right(px(-4.))
        .bottom(px(-4.))
        .size(px(16.))
        .rounded_full()
        .bg(ring)
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(10.))
                .rounded_full()
                .bg(c(tok(idx::PLATFORM_TWITCH)))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::svg().path(phoenix_theme::icons::path("play")).size(px(6.)).text_color(ring)),
        )
}

pub fn bot_tag_px(user: Option<&phoenix_model::User>) -> gpui::Div {
    let system = user.is_some_and(phoenix_model::User::is_system);
    bot_tag_px_with(system || user.is_some_and(|u| u.verified_bot), system)
}

pub fn bot_tag_px_with(verified: bool, system: bool) -> gpui::Div {
    div()
        .flex_none()
        .h(z(16.))
        .px(z(4.))
        .rounded(z(4.))
        .bg(c(tok(idx::BACKGROUND_BRAND)))
        .flex()
        .items_center()
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(gpui::white())
        .when(verified, |d| d.child(if system { verified_check_plain() } else { verified_check() }.ml(z(-2.))))
        .child(if system { phoenix_i18n::t!("sys.official") } else { phoenix_i18n::t!("common.app") }.to_uppercase())
}

pub fn verified_check_plain() -> gpui::Div {
    div().flex_none().size(z(16.)).child(gpui::svg().path(phoenix_theme::icons::path("check-small-bold")).size_full().text_color(gpui::white()))
}

pub fn verified_check() -> gpui::Div {
    use phoenix_ui_kit::tooltip::Tipped;
    div()
        .relative()
        .flex_none()
        .size(z(16.))
        .child(gpui::svg().path(phoenix_theme::icons::path("check-small-bold")).size_full().text_color(gpui::white()))
        .tip(phoenix_i18n::t!("common.verified_app"))
}

pub fn mobile_avatar_at(content: impl IntoElement, size: f32) -> gpui::Div {
    let (_, _, st) = phoenix_ui_kit::status_svg::geometry(size);
    let pad = st * 0.3;
    let hole = phoenix_ui_kit::blob_mask::Hole { x: size - st - pad, y: size - 1.5 * st - pad, w: st + 2. * pad, h: 1.5 * st + 2. * pad, r: st * 0.42 };
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .child(phoenix_ui_kit::blob_mask::cut(div().relative().size(px(size)).child(content), [hole]))
        .child(
            gpui::svg()
                .path(phoenix_ui_kit::status_svg::MOBILE)
                .absolute()
                .left(px(size - st))
                .top(px(size - 1.5 * st))
                .w(px(st))
                .h(px(1.5 * st))
                .text_color(phoenix_ui_kit::avatar::presence_color(phoenix_model::Presence::Online)),
        )
}

pub struct SubText {
    pub custom: Option<(Option<SharedString>, Option<SharedString>)>,
    pub main: Option<(SharedString, Option<&'static str>)>,
    pub count: usize,
}

pub fn activity_text(a: &phoenix_backend::types::presence::Activity) -> Option<SharedString> {
    use phoenix_backend::types::presence::ActivityKind as K;
    let nz = |v: &Option<SharedString>| v.clone().filter(|t| !t.is_empty());
    let name = Some(a.name.clone()).filter(|t| !t.is_empty());
    let (details, state) = (nz(&a.details), nz(&a.state));
    let mut m = if a.kind == K::Streaming { details.clone().or(name.clone()) } else { name.clone() };
    match a.display_type {
        Some(0) if name.is_some() => m = name.clone(),
        Some(1) if state.is_some() => m = state.clone(),
        Some(2) if details.is_some() => m = details.clone(),
        _ => {}
    }
    if a.is_spotify()
        && let Some(st) = state
    {
        return Some(st.replace("; ", ", ").into());
    }
    m
}

pub fn activity_icon(a: &phoenix_backend::types::presence::Activity) -> Option<&'static str> {
    use phoenix_backend::types::presence::ActivityKind as K;
    match a.kind {
        K::Playing | K::Competing => Some("game-controller"),
        K::Listening => Some("music"),
        K::Watching | K::Streaming => Some("tv"),
        K::Custom => None,
    }
}

impl SubText {
    pub fn of(acts: &[phoenix_backend::types::presence::Activity], go_live: bool) -> Option<Self> {
        use phoenix_backend::types::presence::ActivityKind as K;
        let custom = acts
            .iter()
            .find(|a| a.kind == K::Custom)
            .map(|a| (a.emoji.clone(), a.state.as_ref().map(|t| SharedString::from(t.trim().to_string())).filter(|t| !t.is_empty())))
            .filter(|(e, t)| e.is_some() || t.is_some());
        let stream_game = acts.iter().find(|a| go_live && a.kind == K::Playing);
        let mut seen: Vec<&phoenix_backend::types::presence::Activity> = Vec::new();
        for a in acts.iter().filter(|a| a.kind != K::Custom && stream_game.is_none_or(|g| a.name != g.name)) {
            let same = |b: &&phoenix_backend::types::presence::Activity| {
                (a.application_id.is_some() && b.application_id.is_some() && a.application_id == b.application_id) || a.name == b.name
            };
            if !seen.iter().any(same) {
                seen.push(a);
            }
        }
        let main = if go_live {
            stream_game.map(|g| (g.name.clone(), Some("tv")))
        } else {
            seen.first().map(|a| (activity_text(a).unwrap_or_default(), activity_icon(a)))
        };
        let count = seen.len();
        (custom.is_some() || main.is_some()).then_some(Self { custom, main, count })
    }
}

pub fn sub_text<H: MembersHost>(in_voice: bool, voice_icon: &'static str, bot: bool, sub: Option<SubText>, fallback: Option<SharedString>) -> gpui::Div {
    let green = c(tok(idx::STATUS_ONLINE));
    let (custom, main, count) = sub.map(|s| (s.custom, s.main, s.count)).unwrap_or((None, None, 0));
    let total = count + usize::from(in_voice);
    let custom_text = custom.as_ref().is_some_and(|c| c.1.is_some());
    let text_el = |t: SharedString| div().min_w_0().font_weight(FontWeight::MEDIUM).text_ellipsis().child(phoenix_ui_kit::emoji_text::status_label(t, 14. * phoenix_theme::zoom() / 1.375));
    let mut row = div()
        .mt(z(-2.))
        .h(z(16.))
        .flex()
        .items_center()
        .gap(z(4.))
        .text_size(z(12.))
        .line_height(z(16.))
        .text_color(c(Palette::TEXT_MUTED))
        .overflow_hidden();
    let piece = match main {
        Some((t, icon)) => Some((Some(t), icon)),
        None if in_voice => Some((Some(phoenix_i18n::t!("members.in_voice")), Some(voice_icon))),
        None => None,
    };
    if let Some((t, icon)) = piece {
        if let Some(i) = icon.filter(|_| !bot) {
            row = row.child(gpui::svg().path(phoenix_theme::icons::path(i)).size(z(12.)).flex_none().text_color(green));
        }
        if let Some(t) = t.filter(|t| !custom_text && !t.is_empty()) {
            row = row.child(text_el(t));
        }
        if total > 1 && !bot {
            row = row.child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::MEDIUM)
                    .when(custom_text, |d| d.text_color(c(tok(idx::STATUS_POSITIVE))))
                    .child(SharedString::from(format!("+{}", total - 1))),
            );
        }
    } else if custom.is_none()
        && let Some(t) = fallback.filter(|_| !in_voice)
    {
        row = row.child(text_el(t));
    }
    if let Some((emoji, state)) = custom {
        if total > 0 {
            row = row.child(div().flex_none().font_weight(FontWeight::NORMAL).text_color(c(Palette::TEXT_NORMAL)).child("•"));
        }
        if let Some(e) = emoji {
            use phoenix_ui_kit::tooltip::Tipped as _;
            let el = status_emoji(&e, 14.).debug_selector(|| "status-emoji".to_owned());
            row = row.child(if state.is_none() {
                el.tip_delayed(phoenix_ui_kit::tooltip::Body::Plain(phoenix_ui_kit::emoji_text::emoji_tip(&e)), phoenix_ui_kit::tooltip::Side::Top, 150)
            } else {
                el
            });
        }
        if let Some(t) = state {
            row = row.child(text_el(t).debug_selector(|| "status-text".to_owned()));
        }
    }
    row
}

pub fn status_emoji(token: &str, size: f32) -> gpui::Div {
    div().flex_none().size(z(size)).flex().items_center().overflow_hidden().child(phoenix_media::emoji::emoji_element(token, size * phoenix_theme::zoom()))
}

pub fn bot_tag(user: Option<&phoenix_model::User>) -> gpui::Div {
    if user.is_some_and(phoenix_model::User::is_system) {
        return bot_tag_label(true, phoenix_i18n::t!("sys.official"));
    }
    bot_tag_label(user.is_some_and(|u| u.verified_bot), phoenix_i18n::t!("common.app"))
}

pub fn bot_tag_label(verified: bool, label: gpui::SharedString) -> gpui::Div {
    div()
        .flex_none()
        .ml(z(4.))
        .mt(z(1.6))
        .px(z(4.4))
        .h(z(15.))
        .rounded(z(4.))
        .bg(phoenix_theme::c(phoenix_theme::tok(phoenix_theme::generated::idx::BACKGROUND_BRAND)))
        .flex()
        .items_center()
        .text_size(z(12.8))
        .line_height(z(15.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(gpui::white())
        .when(verified, |d| d.child(verified_check().mt(z(-0.32)).ml(z(-3.2))))
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_backend::types::presence::{Activity, ActivityKind};

    #[test]
    fn member_row_shows_typing_only_for_the_open_channel_and_online_members() {
        let mut typing = std::collections::HashMap::new();
        typing.insert(Id(10), vec![(Id(1), std::time::Instant::now())]);
        assert!(member_typing(&typing, Some(Id(10)), Id(1), false));
        assert!(!member_typing(&typing, Some(Id(10)), Id(1), true));
        assert!(!member_typing(&typing, Some(Id(10)), Id(2), false));
        assert!(!member_typing(&typing, Some(Id(11)), Id(1), false));
        assert!(!member_typing(&typing, None, Id(1), false));
    }

    fn act(kind: ActivityKind, name: &str, app_id: Option<&str>, state: Option<&str>) -> Activity {
        Activity {
            kind,
            name: name.to_owned().into(),
            details: None,
            state: state.map(|s| s.to_owned().into()),
            emoji: None,
            url: None,
            display_type: None,
            image: None,
            start: None,
            application_id: app_id.map(|s| s.to_owned().into()),
            party: None,
            platform: None,
            flags: 0,
            ..Default::default()
        }
    }

    fn total(acts: &[Activity], go_live: bool, in_voice: bool) -> usize {
        SubText::of(acts, go_live).map_or(0, |s| s.count) + usize::from(in_voice)
    }

    #[test]
    fn game_and_custom_status_has_no_counter() {
        let custom = act(ActivityKind::Custom, "Custom Status", None, Some("Intensely doing nothing"));
        let game = act(ActivityKind::Playing, "VALORANT", Some("700136079562375258"), None);
        let s = SubText::of(&[custom.clone(), game.clone()], false).unwrap();
        assert_eq!(s.count, 1);
        assert!(s.custom.is_some());
        assert_eq!(total(&[custom.clone(), game.clone()], false, false), 1);
        assert_eq!(total(&[game, custom], false, false), 1);
    }

    #[test]
    fn same_application_or_same_name_counts_once() {
        let game = act(ActivityKind::Playing, "VALORANT", Some("1"), None);
        let same_app = act(ActivityKind::Playing, "VALORANT RPC", Some("1"), None);
        let same_name = act(ActivityKind::Playing, "VALORANT", None, None);
        let other_case = act(ActivityKind::Playing, "valorant", None, None);
        let spotify = act(ActivityKind::Listening, "Spotify", None, Some("Track"));
        assert_eq!(total(&[game.clone(), same_app, same_name], false, false), 1);
        assert_eq!(total(&[game.clone(), other_case], false, false), 2);
        assert_eq!(total(&[game, spotify], false, false), 2);
    }

    #[test]
    fn missing_application_ids_do_not_merge_different_names() {
        let a = act(ActivityKind::Playing, "Minecraft", None, None);
        let b = act(ActivityKind::Playing, "Terraria", None, None);
        assert_eq!(total(&[a, b], false, false), 2);
    }

    #[test]
    fn voice_channel_adds_one() {
        let game = act(ActivityKind::Playing, "VALORANT", Some("1"), None);
        assert_eq!(total(std::slice::from_ref(&game), false, true), 2);
        assert_eq!(total(&[], false, true), 1);
    }

    #[test]
    fn go_live_replaces_the_streamed_game() {
        let custom = act(ActivityKind::Custom, "Custom Status", None, Some("hi"));
        let game = act(ActivityKind::Playing, "VALORANT", Some("1"), None);
        let spotify = act(ActivityKind::Listening, "Spotify", None, Some("Track"));
        let s = SubText::of(&[custom.clone(), game.clone()], true).unwrap();
        assert_eq!(s.count, 0);
        assert_eq!(s.main.map(|m| m.0.to_string()).as_deref(), Some("VALORANT"));
        assert_eq!(total(&[custom, game.clone()], true, true), 1);
        assert_eq!(total(&[game, spotify], true, true), 2);
    }
}
