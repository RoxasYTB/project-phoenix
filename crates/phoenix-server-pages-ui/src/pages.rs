use gpui::{AnyElement, Context, Window, prelude::*};
use gpui_component::input::{InputState, TextareaState};
use phoenix_model::Id;

use crate::*;

pub fn prepare<H: Host>(window: &mut Window, cx: &mut Context<H>) {
    tag_colors::sync_hex(window, cx);
    let areas = with(|s| std::mem::take(&mut s.want_area));
    for (g, k, init, rows) in areas {
        let e = cx.new(|cx| TextareaState::new(window, cx).auto_grow(rows.max(1), 12).default_value(init));
        let sub = cx.observe(&e, |_, _, cx| cx.notify());
        with(|s| {
            s.areas.insert((g, k), e);
            s.subs.push(sub);
        });
    }
    for (g, k, init) in with(|s| std::mem::take(&mut s.reseed)) {
        let Some(e) = with(|s| s.inputs.get(&(g, k.clone())).cloned()) else { continue };
        e.update(cx, |s, cx| s.set_value(init.clone(), window, cx));
        with(|s| s.seeded.insert((g, k), init));
    }
    let want = with(|s| std::mem::take(&mut s.want));
    if want.is_empty() {
        return;
    }
    for (g, k, init) in want {
        with(|s| s.seeded.insert((g, k.clone()), init.clone()));
        let e = cx.new(|cx| {
            let st = InputState::new(window, cx).masked(k == "delete-mfa-code");
            if k == "tag" { st.placeholder(tag::PLACEHOLDER) } else { st }
        });
        if !init.is_empty() {
            e.update(cx, |s, cx| s.set_value(init, window, cx));
        }
        let enter_key = (g, k.clone());
        let sub = cx.subscribe_in(&e, window, move |_, st, ev: &gpui_component::input::InputEvent, w, cx| match ev {
            gpui_component::input::InputEvent::Change if enter_key.1 == "tag" => {
                let v = st.read(cx).value().to_string();
                let clamped = tag::clamp_tag(&v);
                if clamped != v {
                    st.update(cx, |s, cx| s.set_value(clamped, w, cx));
                }
                cx.notify();
            }
            gpui_component::input::InputEvent::Change => cx.notify(),
            gpui_component::input::InputEvent::PressEnter { .. } if enter_key.1.starts_with("am-rx:") => {
                let v = st.read(cx).value().trim().to_owned();
                if !v.is_empty() {
                    automod::add_regex(&v);
                    st.update(cx, |s, cx| s.set_value("", w, cx));
                }
                cx.notify();
            }
            _ => {}
        });
        with(|s| {
            s.inputs.insert((g, k), e);
            s.subs.push(sub);
        });
    }
    cx.notify();
}

pub fn open_sub<H: Host>(guild: Id, s: &str) {
    match s {
        "verification" => {
            set_sub(guild, safety::SECTION, Sub::DmSpam);
            open_modal(guild, "verification");
        }
        "wizard" => set_flag(guild, "onboarding-wizard", true),
        w if w.starts_with("community-wizard") => community::request_wizard(w.split(':').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0)),
        w if w.starts_with("upload-sticker") || w.starts_with("upload-sound") => {
            let (kind, path) = w.split_once('=').unwrap_or((w, ""));
            if kind == "upload-sound" {
                expr_upload::open_sound(guild);
            } else {
                expr_upload::open_sticker(guild, kind == "upload-sticker-partnered");
            }
            let (path, play) = path.split_once("#play=").map_or((path, None), |(p, ms)| (p, ms.parse::<f64>().ok()));
            if !path.is_empty() {
                expr_upload::load_path(std::path::Path::new(path));
            }
            if let Some(ms) = play {
                expr_upload::play_silent_from::<H>(ms);
            }
        }
        w if w.starts_with("wizard:") => {
            set_flag(guild, "onboarding-wizard", true);
            let mut parts = w.split(':').skip(1);
            onboarding::set_step(guild, parts.next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).saturating_sub(1));
            match parts.next() {
                Some("tip") => {}
                Some(spec) => {
                    onboarding::dismiss_tips(guild);
                    guide_editors::request(guild, spec);
                }
                None => onboarding::dismiss_tips(guild),
            }
        }
        _ => {
            if let Some((section, sub)) = parse_sub(s) {
                set_sub(guild, section, sub);
            }
        }
    }
}

pub fn content<H: Host>(app: &H, guild: Id, key: &str, cx: &mut Context<H>) -> Option<AnyElement> {
    let page = match key {
        "menu.gs.tag" => tag::render(app, guild, cx),
        "menu.gs.boost_perks" => boost::render(app, guild, cx),
        "menu.gs.integrations" => integrations::render(app, guild, cx),
        "menu.gs.safety" => safety::render(app, guild, cx),
        "menu.gs.community" => community::render(app, guild, cx),
        "menu.gs.onboarding" => community::onboarding(app, guild, cx),
        "menu.gs.analytics" => analytics::render(app, guild, cx),
        "menu.gs.discovery" => presence::render(app, guild, cx),
        "menu.gs.templates" => template::render(app, guild, cx),
        "menu.gs.delete" => delete::render(app, guild, cx),
        _ => return None,
    };
    Some(page)
}

pub fn notice<H: Host>(app: &H, guild: Id, key: &str, cx: &mut Context<H>) -> Option<AnyElement> {
    match key {
        "menu.gs.onboarding" => onboarding::notice(app, guild, cx),
        "menu.gs.community" => community::notice(app, guild, cx),
        "menu.gs.tag" => tag::notice(app, guild, cx),
        _ => None,
    }
}

pub fn modal<H: Host>(app: &H, cx: &mut Context<H>) -> Option<AnyElement> {
    if let Some(m) = expr_upload::render(cx) {
        return Some(m);
    }
    if let Some((guild, m)) = with(|s| s.menu.clone()) {
        return Some(automod::rule_menu(guild, m, cx));
    }
    let (guild, which) = with(|s| s.modal)?;
    match which {
        "delete" => Some(delete::modal(app, guild, cx)),
        "verification" => Some(safety::verification_modal(app, guild, cx)),
        "obw-editor" => guide_editors::modal(app, guild, cx),
        "community-wizard" => community::wizard_modal(app, cx),
        "community-disable" => Some(community::disable_modal(guild, cx)),
        _ => None,
    }
}

pub fn escape() -> bool {
    if let Some((guild, "delete")) = with(|s| s.modal) {
        delete::cancel(guild);
        return true;
    }
    with(|s| s.menu.take().is_some() || s.modal.take().is_some())
}
