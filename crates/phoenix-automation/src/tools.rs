use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Entity, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point, px,
};
use serde_json::{Value, json};

use crate::AutomationHost;

pub enum Step {
    Input(PlatformInput),
    Key(Keystroke),
    Text(String),
}

pub enum Outcome {
    Done(Value),
    Steps(Vec<Step>, Value),
    Screenshot(Option<Bounds<Pixels>>),
}

pub struct Ctx<H: AutomationHost> {
    pub win: AnyWindowHandle,
    pub app: Entity<H>,
    pub offline: bool,
}

pub struct Element {
    pub id: String,
    pub role: &'static str,
    pub text: Option<String>,
    pub bounds: Bounds<Pixels>,
    pub style: Option<phoenix_ui_kit::tag::NodeStyle>,
}

pub fn style_json(s: &phoenix_ui_kit::tag::NodeStyle) -> Value {
    use phoenix_ui_kit::tag::{css_color, css_px};
    json!({
        "background": s.background.map(css_color),
        "color": s.color.map(css_color),
        "font_size": s.font_size.map(css_px),
        "font_weight": s.font_weight.map(|w| w.round() as i64),
        "font_family": s.font_family,
        "radius": s.radius.map(css_px),
        "opacity": s.opacity,
    })
}

impl Element {
    fn json(&self) -> Value {
        let b = self.bounds;
        let mut v = json!({
            "id": self.id,
            "role": self.role,
            "text": self.text,
            "bounds": [f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height)],
        });
        if let Some(s) = &self.style {
            v["style"] = style_json(s);
        }
        v
    }
}

fn arg_f32(a: &Value, k: &str) -> Option<f32> {
    a.get(k).and_then(Value::as_f64).map(|v| v as f32)
}

fn arg_str<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a.get(k).and_then(Value::as_str)
}

pub fn tree<H: AutomationHost>(cx: &Ctx<H>, app: &mut App) -> Result<Vec<Element>, String> {
    let (vp, zoom) = app.update_window(cx.win, |_, w, _| (w.viewport_size(), w.page_zoom())).map_err(|e| e.to_string())?;
    let scaled = |b: Bounds<Pixels>| Bounds { origin: point(b.origin.x * zoom, b.origin.y * zoom), size: gpui::size(b.size.width * zoom, b.size.height * zoom) };
    let visible = |b: &Bounds<Pixels>| b.size.width > px(0.) && b.size.height > px(0.) && b.origin.y < vp.height * zoom && b.origin.y + b.size.height > px(0.);
    let tagged = phoenix_ui_kit::tag::nodes();
    let a = cx.app.read(app);
    let covered = a.main_covered();
    let chat_tagged = tagged.iter().any(|n| {
        n.id.strip_prefix("chat-messages-").and_then(|r| r.rsplit('-').next()).and_then(|m| m.parse::<u64>().ok()).is_some_and(|m| a.message_index(m).is_some())
    });
    let mut out = vec![Element { id: "window".into(), role: "window", text: None, bounds: Bounds { origin: point(px(0.), px(0.)), size: vp }, style: None }];
    for view in a.lists().into_iter().filter(|_| !covered) {
        let (name, role, list) = (view.name, view.role, view.state);
        let view = scaled(list.viewport_bounds());
        if !visible(&view) {
            continue;
        }
        out.push(Element { id: name.into(), role: "list", text: None, bounds: view, style: None });
        if name == "chat" && chat_tagged {
            continue;
        }
        let n = list.item_count();
        for ix in 0..n {
            let Some(b) = list.bounds_for_item(ix).map(scaled).filter(visible) else { continue };
            let (role, text) = match name {
                "chat" if n == a.message_count() => (role, a.message_line(ix)),
                _ => a.row(name, ix).unwrap_or((role, None)),
            };
            out.push(Element { id: format!("{name}#{ix}"), role, text, bounds: b, style: None });
        }
    }
    let mut seen: std::collections::HashSet<String> = out.iter().map(|e| e.id.clone()).collect();
    let has_chat_rows = out.iter().any(|e| e.id.starts_with("chat#"));
    let side_thread = a.side_thread();
    let chat_view = out.iter().find(|e| e.id == "chat").map(|e| e.bounds);
    let mut extra = Vec::new();
    let layers = if covered { tagged.iter().rposition(|n| n.id == phoenix_ui_kit::tag::LAYERS).unwrap_or(0) } else { 0 };
    for node in tagged.into_iter().skip(layers).rev() {
        let (id, b) = (node.id, scaled(node.bounds));
        if !visible(&b) || !seen.insert(id.clone()) || id == phoenix_ui_kit::tag::LAYERS {
            continue;
        }
        if covered && is_main_nav(&id) {
            continue;
        }
        if !has_chat_rows
            && let Some(mid) = id.strip_prefix("chat-messages-").and_then(|r| r.rsplit('-').next()).and_then(|m| m.parse::<u64>().ok())
            && let Some(ix) = a.message_index(mid)
        {
            extra.push(Element { id: format!("chat#{}", ix + 1), role: "message", text: a.message_line(ix), bounds: b, style: Some(node.style.clone()) });
        }
        if let Some(mid) = side_thread.and_then(|t| thread_message_of(&id, t))
            && !chat_view.is_some_and(|v| v.contains(&b.center()))
            && let Some((ix, line)) = a.thread_message_line(mid)
        {
            extra.push(Element { id: format!("thread-msg-{}", ix + 1), role: "message", text: Some(line), bounds: b, style: Some(node.style.clone()) });
        }
        extra.push(Element { role: node.role.unwrap_or_else(|| tag_role(&id)), text: tagged_text(&id, |c| a.channel_name(c)), id, bounds: b, style: Some(node.style) });
    }
    extra.reverse();
    out.extend(extra);
    if let Some(b) = a.settings_bounds() {
        let b = scaled(b);
        if visible(&b) {
            out.push(Element { id: "settings".into(), role: "page", text: None, bounds: b, style: None });
        }
    }
    Ok(out)
}

pub fn is_main_nav(id: &str) -> bool {
    ["channels___", "private-channels___", "guildsnav___"].iter().any(|p| id.starts_with(p))
}

pub fn thread_message_of(tag: &str, thread: u64) -> Option<u64> {
    let (ch, mid) = tag.strip_prefix("chat-messages-")?.split_once('-')?;
    (ch.parse::<u64>().ok()? == thread).then(|| mid.parse().ok()).flatten()
}

pub fn tag_role(id: &str) -> &'static str {
    const ROLES: [(&str, &str); 20] = [
        ("chat-messages-", "message"),
        ("message-avatar-", "avatar"),
        ("message-username-", "username"),
        ("message-timestamp-", "timestamp"),
        ("message-content-", "content"),
        ("message-accessories-", "accessories"),
        ("message-reactions-", "reactions"),
        ("guildsnav___folder-", "folder"),
        ("guildsnav___", "guild"),
        ("private-channels___", "dm"),
        ("channels___", "channel"),
        ("menu-item-", "menuitem"),
        ("autocomplete-item-", "option"),
        ("autocomplete", "listbox"),
        ("settings-nav-", "tab"),
        ("hdr-", "button"),
        ("settings-", "page"),
        ("menu", "menu"),
        ("-popout", "popout"),
        ("modal-card", "dialog"),
    ];
    ROLES.iter().find(|(p, _)| if p.starts_with('-') { id.ends_with(p) } else { id.starts_with(p) }).map_or("region", |(_, r)| r)
}

fn corner(b: Bounds<Pixels>, c: &str) -> Point<Pixels> {
    let (l, t, r, bt) = (b.origin.x + px(1.), b.origin.y + px(1.), b.origin.x + b.size.width - px(1.), b.origin.y + b.size.height - px(1.));
    let (mx, my) = (b.origin.x + b.size.width * 0.5, b.origin.y + b.size.height * 0.5);
    match c {
        "tl" => point(l, t),
        "tr" => point(r, t),
        "bl" => point(l, bt),
        "br" => point(r, bt),
        "t" => point(mx, t),
        "b" => point(mx, bt),
        "l" => point(l, my),
        "r" => point(r, my),
        _ => point(mx, my),
    }
}

fn resolve_id<H: AutomationHost>(cx: &Ctx<H>, app: &mut App, id: &str) -> Result<Bounds<Pixels>, String> {
    let els = tree(cx, app)?;
    let wanted = match id.split_once('#') {
        Some((list, ix)) if ix.starts_with('-') => {
            let back: usize = ix[1..].parse().map_err(|_| format!("bad element id {id}"))?;
            let prefix = format!("{list}#");
            let mut items: Vec<&Element> = els.iter().filter(|e| e.id.starts_with(&prefix)).collect();
            items.sort_by_key(|e| e.id[prefix.len()..].parse::<usize>().unwrap_or(0));
            return items.len().checked_sub(back).and_then(|i| items.get(i)).map(|e| e.bounds).ok_or_else(|| format!("no element {id} on screen"));
        }
        _ => id,
    };
    els.iter().find(|e| e.id == wanted).map(|e| e.bounds).ok_or_else(|| format!("no element {id} on screen, see ui_tree"))
}

fn target<H: AutomationHost>(cx: &Ctx<H>, app: &mut App, a: &Value, prefix: &str) -> Result<Point<Pixels>, String> {
    let key = |k: &str| format!("{prefix}{k}");
    let mut p = if let Some(id) = arg_str(a, &key("id")) {
        corner(resolve_id(cx, app, id)?, arg_str(a, &key("corner")).unwrap_or("c"))
    } else {
        match (arg_f32(a, &key("x")), arg_f32(a, &key("y"))) {
            (Some(x), Some(y)) => point(px(x), px(y)),
            _ => return Err(format!("give {} or {} and {}", key("id"), key("x"), key("y"))),
        }
    };
    p.x += px(arg_f32(a, &key("dx")).unwrap_or(0.));
    p.y += px(arg_f32(a, &key("dy")).unwrap_or(0.));
    Ok(p)
}

fn modifiers(a: &Value) -> Modifiers {
    let list: Vec<&str> = a.get("modifiers").and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    Modifiers {
        control: list.contains(&"ctrl"),
        alt: list.contains(&"alt"),
        shift: list.contains(&"shift"),
        platform: list.contains(&"super") || list.contains(&"cmd"),
        ..Default::default()
    }
}

fn mv(at: Point<Pixels>, pressed: Option<MouseButton>, m: Modifiers) -> Step {
    Step::Input(PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: pressed, modifiers: m }))
}

fn press(at: Point<Pixels>, b: MouseButton, m: Modifiers, count: usize, out: &mut Vec<Step>) {
    out.push(Step::Input(PlatformInput::MouseDown(MouseDownEvent { button: b, position: at, modifiers: m, click_count: count, first_mouse: false })));
    out.push(Step::Input(PlatformInput::MouseUp(MouseUpEvent { button: b, position: at, modifiers: m, click_count: count })));
}

fn channel_allows_writes<H: AutomationHost>(cx: &Ctx<H>, app: &App) -> bool {
    cx.offline || cx.app.read(app).channel_allows_writes()
}

pub const QA_ASSETS: &str = "/mnt/windata/project-phoenix/qa/assets";

pub fn qa_asset(path: &str) -> Result<std::path::PathBuf, String> {
    let root = std::fs::canonicalize(QA_ASSETS).map_err(|_| format!("{QA_ASSETS} does not exist"))?;
    let p = std::fs::canonicalize(path).map_err(|_| format!("{path} does not exist"))?;
    if !p.starts_with(&root) || !p.is_file() {
        return Err(format!("only files under {QA_ASSETS} can be attached"));
    }
    Ok(p)
}

fn enter_is_read_only<H: AutomationHost>(cx: &Ctx<H>, app: &mut App) -> bool {
    let entity = cx.app.clone();
    app.update_window(cx.win, |_, window, cx| H::enter_is_read_only(&entity, window, cx)).unwrap_or(false)
}

fn known_key(k: &str) -> bool {
    k.chars().count() == 1
        || matches!(
            k,
            "backspace" | "delete" | "insert" | "left" | "right" | "up" | "down" | "pageup" | "pagedown" | "home" | "end" | "escape" | "enter"
                | "tab" | "space" | "menu" | "back" | "forward"
        )
        || k.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=35).contains(&n))
}

fn sends(ks: &Keystroke) -> bool {
    ks.key == "enter" && !ks.modifiers.shift
}

pub fn plan<H: AutomationHost>(cx: &Ctx<H>, tool: &str, a: &Value, app: &mut App) -> Result<Outcome, String> {
    let m = modifiers(a);
    let point_json = |p: Point<Pixels>| json!({ "x": f32::from(p.x), "y": f32::from(p.y) });
    Ok(match tool {
        "ui_tree" => {
            let filter = arg_str(a, "filter").map(str::to_lowercase);
            let els = tree(cx, app)?;
            let keep = |e: &&Element| filter.as_ref().is_none_or(|f| e.id.contains(f.as_str()) || e.text.as_ref().is_some_and(|t| t.to_lowercase().contains(f.as_str())));
            let zoom = app.update_window(cx.win, |_, w, _| w.page_zoom()).unwrap_or(1.);
            let mut out = json!({ "zoom": zoom, "elements": els.iter().filter(keep).map(Element::json).collect::<Vec<_>>() });
            if a.get("accessibility").and_then(Value::as_bool) == Some(true) {
                let raw = app.update_window(cx.win, |_, w, _| w.debug_a11y_tree_json()).ok().flatten();
                out["accessibility"] = raw.and_then(|r| serde_json::from_str::<Value>(&r).ok()).unwrap_or(Value::Null);
            }
            Outcome::Done(out)
        }
        "screenshot" => {
            let region = match (arg_str(a, "id"), a.get("region").and_then(Value::as_array)) {
                (Some(id), _) => Some(resolve_id(cx, app, id)?),
                (None, Some(r)) if r.len() == 4 => {
                    let v: Vec<f32> = r.iter().filter_map(Value::as_f64).map(|v| v as f32).collect();
                    (v.len() == 4).then(|| Bounds { origin: point(px(v[0]), px(v[1])), size: gpui::size(px(v[2]), px(v[3])) })
                }
                _ => None,
            };
            Outcome::Screenshot(region)
        }
        "hover" => {
            let p = target(cx, app, a, "")?;
            Outcome::Steps(vec![mv(p, None, m)], point_json(p))
        }
        "click" | "right_click" | "double_click" => {
            let p = target(cx, app, a, "")?;
            let b = match (tool, arg_str(a, "button")) {
                ("right_click", _) | (_, Some("right")) => MouseButton::Right,
                (_, Some("middle")) => MouseButton::Middle,
                _ => MouseButton::Left,
            };
            let mut steps = vec![mv(p, None, m)];
            press(p, b, m, 1, &mut steps);
            if tool == "double_click" {
                press(p, b, m, 2, &mut steps);
            }
            Outcome::Steps(steps, point_json(p))
        }
        "scroll" => {
            let p = target(cx, app, a, "")?;
            let (dx, dy) = (arg_f32(a, "delta_x").unwrap_or(0.), arg_f32(a, "delta_y").unwrap_or(0.));
            let n = 10;
            let mut steps = vec![mv(p, None, m)];
            for _ in 0..n {
                steps.push(Step::Input(PlatformInput::Scroll(ScrollEvent {
                    position: p,
                    delta: ScrollDelta::Pixels(point(px(dx / n as f32), px(dy / n as f32))),
                    modifiers: m,
                    touch_phase: TouchPhase::Moved,
                    source: ScrollSource::Pointer,
                })));
            }
            Outcome::Steps(steps, point_json(p))
        }
        "drag" => {
            let from = target(cx, app, a, "from_")?;
            let to = target(cx, app, a, "to_")?;
            let mut steps = vec![mv(from, None, m)];
            steps.push(Step::Input(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: from, modifiers: m, click_count: 1, first_mouse: false })));
            for i in 1..=12 {
                let t = i as f32 / 12.;
                steps.push(mv(point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t), Some(MouseButton::Left), m));
            }
            steps.push(Step::Input(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: to, modifiers: m, click_count: 1 })));
            Outcome::Steps(steps, json!({ "from": point_json(from), "to": point_json(to) }))
        }
        "key" => {
            let keys: Vec<&str> = match a.get("keys") {
                Some(Value::Array(v)) => v.iter().filter_map(Value::as_str).collect(),
                Some(Value::String(s)) => s.split_whitespace().collect(),
                _ => return Err("give keys, for example \"ctrl-k\" or [\"escape\"]".into()),
            };
            let lone = keys.len() == 1;
            let mut steps = Vec::new();
            for k in keys {
                let ks = Keystroke::parse_with_os(k, gpui::OperatingSystem::Linux).map_err(|e| format!("bad keystroke {k}: {e:?}"))?;
                if !known_key(&ks.key) {
                    return Err(format!("unknown key {} in {k}, use names like pageup, pagedown, escape, enter or f5", ks.key));
                }
                if sends(&ks) && !channel_allows_writes(cx, app) && !(lone && enter_is_read_only(cx, app)) {
                    return Err("refused: Enter could send a message outside the test channel".into());
                }
                steps.push(Step::Key(ks));
            }
            Outcome::Steps(steps, json!({}))
        }
        "type_text" => {
            let text = arg_str(a, "text").ok_or("give text")?.to_owned();
            if text.contains('\n') && !channel_allows_writes(cx, app) && !enter_is_read_only(cx, app) {
                return Err("refused: a newline could send a message outside the test channel".into());
            }
            Outcome::Steps(vec![Step::Text(text)], json!({}))
        }
        "navigate" => Outcome::Done(navigate(cx, arg_str(a, "route").ok_or("give route")?, app)?),
        "state" => Outcome::Done(state(cx, app)?),
        "switch_account" => Outcome::Done(switch_account(cx, arg_str(a, "account").unwrap_or("demo"), app)?),
        "attach_file" => {
            let path = qa_asset(arg_str(a, "path").ok_or("give path")?)?;
            if !channel_allows_writes(cx, app) {
                return Err("attach_file only works in the test channels".into());
            }
            let shown = path.display().to_string();
            cx.app.update(app, |a, cx| a.attach_paths(vec![path], cx));
            Outcome::Done(json!({ "attached": shown }))
        }
        "logs" => Outcome::Done(json!({ "lines": H::log_lines(a.get("lines").and_then(Value::as_u64).unwrap_or(100).min(2000) as usize) })),
        _ => return Err(format!("unknown tool {tool}")),
    })
}

pub fn apply<H: AutomationHost>(cx: &Ctx<H>, step: Step, app: &mut App) {
    let target = cx.app.clone();
    let _ = app.update_window(cx.win, |_, window, cx| {
        match step {
            Step::Input(ev) => {
                window.dispatch_event(ev, cx);
            }
            Step::Key(ks) => {
                window.dispatch_keystroke(ks, cx);
            }
            Step::Text(text) => {
                for ch in text.chars().filter(|c| *c != '\n') {
                    let key = if ch == ' ' { "space".to_string() } else { ch.to_lowercase().to_string() };
                    let modifiers = Modifiers { shift: ch.is_uppercase(), ..Default::default() };
                    window.dispatch_keystroke(Keystroke { modifiers, key, key_char: Some(ch.to_string()) }, cx);
                }
                if text.contains('\n') {
                    window.dispatch_keystroke(Keystroke { modifiers: Modifiers::default(), key: "enter".into(), key_char: None }, cx);
                }
            }
        }
        target.update(cx, |_, cx| cx.notify());
        window.refresh();
    });
}

fn navigate<H: AutomationHost>(cx: &Ctx<H>, route: &str, app: &mut App) -> Result<Value, String> {
    let route = route.trim();
    let url = match route {
        "home" | "@me" | "/channels/@me" => {
            cx.app.update(app, |a, cx| a.go_home(cx));
            return Ok(json!({ "route": "home" }));
        }
        "settings" => {
            cx.app.update(app, |a, cx| a.open_settings(cx));
            return Ok(json!({ "route": "settings" }));
        }
        r if r.starts_with("settings:") => {
            let page = cx.app.update(app, |a, cx| a.open_settings_page(&r["settings:".len()..], cx))?;
            return Ok(json!({ "route": "settings", "page": page }));
        }
        "/store" | "/shop" | "/quest-home" | "/discovery" | "/discovery/applications" => {
            cx.app.update(app, |a, cx| a.open_home_page(&route[1..], cx))?;
            return Ok(json!({ "route": route }));
        }
        r if r.ends_with("/customize-community") || r.ends_with("/channel-browser") => {
            let g = r.trim_start_matches("/channels/").split('/').next().and_then(|g| g.parse::<u64>().ok()).ok_or_else(|| format!("unknown route {route}"))?;
            let browse = r.ends_with("/channel-browser");
            cx.app.update(app, |a, cx| a.open_community(g, browse, cx));
            return Ok(json!({ "route": route }));
        }
        r => r,
    };
    let url = H::channel_link(url)?;
    cx.app.update(app, |a, cx| a.open_link(&url, cx));
    Ok(json!({ "route": url }))
}

fn rss_mb() -> Option<f64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: f64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4096. / 1_048_576.)
}

pub fn switch_account_allowed(offline: bool, demo_active: bool, target: &str) -> Result<bool, String> {
    if target != "demo" {
        return Err("refused: agents may only use the Phoenix Demo account".into());
    }
    if demo_active {
        return Ok(false);
    }
    if !offline {
        return Err("refused: agents never switch the user's own Phoenix, only the user can pick Phoenix Demo in the account menu".into());
    }
    Ok(true)
}

fn switch_account<H: AutomationHost>(cx: &Ctx<H>, target: &str, app: &mut App) -> Result<Value, String> {
    H::demo_available()?;
    let changed = switch_account_allowed(cx.offline, H::demo_active(), target)?;
    if changed {
        cx.app.update(app, |a, cx| a.enter_demo(cx));
    }
    Ok(json!({ "account": "demo", "changed": changed }))
}

fn state<H: AutomationHost>(cx: &Ctx<H>, app: &mut App) -> Result<Value, String> {
    let entity = cx.app.clone();
    let mut out = app.update_window(cx.win, |_, window, cx| H::state(&entity, window, cx)).map_err(|e| e.to_string())?;
    let (fps, frame_ms) = super::frame_stats();
    out["fps"] = json!(fps);
    out["frame_ms"] = json!(frame_ms);
    out["rss_mb"] = json!(rss_mb());
    Ok(out)
}

pub fn channel_row_id(id: &str) -> Option<u64> {
    id.strip_prefix("channels___")?.parse().ok()
}

fn tagged_text(id: &str, channel_name: impl FnOnce(u64) -> Option<String>) -> Option<String> {
    super::text_of(id).filter(|t| !t.is_empty()).or_else(|| channel_row_id(id).and_then(channel_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_account_is_limited_to_the_demo_account_and_never_touches_the_user_instance() {
        assert_eq!(switch_account_allowed(true, true, "demo"), Ok(false));
        assert_eq!(switch_account_allowed(true, false, "demo"), Ok(true));
        assert!(switch_account_allowed(false, false, "demo").is_err());
        assert!(switch_account_allowed(true, true, "real").is_err());
        assert!(switch_account_allowed(false, true, "123").is_err());
    }

    #[test]
    fn only_a_plain_enter_counts_as_a_send() {
        let k = |s: &str| Keystroke::parse_with_os(s, gpui::OperatingSystem::Linux).unwrap();
        assert!(sends(&k("enter")));
        assert!(!sends(&k("shift-enter")));
        assert!(!sends(&k("escape")));
    }

    #[test]
    fn tagged_ids_get_the_role_of_their_dom_counterpart() {
        assert_eq!(tag_role("chat-messages-1006-42"), "message");
        assert_eq!(tag_role("message-username-42"), "username");
        assert_eq!(tag_role("guildsnav___folder-3"), "folder");
        assert_eq!(tag_role("guildsnav___home"), "guild");
        assert_eq!(tag_role("private-channels___9"), "dm");
        assert_eq!(tag_role("pins-popout"), "popout");
        assert_eq!(tag_role("composer"), "region");
    }

    #[test]
    fn only_messages_of_the_open_thread_become_thread_rows() {
        assert_eq!(thread_message_of("chat-messages-77-42", 77), Some(42));
        assert_eq!(thread_message_of("chat-messages-1006-42", 77), None);
        assert_eq!(thread_message_of("chat-messages-77-x", 77), None);
        assert_eq!(thread_message_of("message-content-42", 77), None);
    }

    #[test]
    fn channel_rows_carry_the_channel_name() {
        assert_eq!(channel_row_id("channels___1574900893613039696"), Some(1574900893613039696));
        assert_eq!(channel_row_id("private-channels___9"), None);
        assert_eq!(channel_row_id("channels___x"), None);
        let name = |c: u64| (c == 7).then(|| "phoenix-vocal".to_owned());
        assert_eq!(tagged_text("channels___7", name).as_deref(), Some("phoenix-vocal"));
        assert_eq!(tagged_text("channels___8", name), None);
        assert_eq!(tagged_text("private-channels___7", name), None);
    }

    #[test]
    fn attachments_stay_in_the_qa_assets_dir() {
        assert!(qa_asset("/etc/passwd").is_err());
        assert!(qa_asset(&format!("{QA_ASSETS}/../../../../etc/passwd")).is_err());
    }

    #[test]
    fn corners_stay_inside_the_element() {
        let b = Bounds { origin: point(px(10.), px(20.)), size: gpui::size(px(100.), px(40.)) };
        assert_eq!(corner(b, "c"), point(px(60.), px(40.)));
        assert_eq!(corner(b, "tl"), point(px(11.), px(21.)));
        assert_eq!(corner(b, "br"), point(px(109.), px(59.)));
    }
}
