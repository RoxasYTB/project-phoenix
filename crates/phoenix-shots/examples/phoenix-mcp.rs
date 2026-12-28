#[cfg(unix)]
mod imp {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use phoenix_app::automation::transport;
    use serde_json::{Value, json};

    const PROTOCOL: &str = "2025-06-18";

    struct Link {
        reader: BufReader<UnixStream>,
        writer: UnixStream,
        token: String,
        session: String,
        next: u64,
    }

    fn candidates() -> anyhow::Result<Vec<PathBuf>> {
        if let Ok(t) = std::env::var("PHX_MCP_TARGET") {
            if t.contains('/') {
                return Ok(vec![PathBuf::from(t)]);
            }
            let dir = transport::dir().ok_or_else(|| anyhow::anyhow!("XDG_RUNTIME_DIR is not set"))?;
            return Ok(vec![dir.join(format!("{t}.sock"))]);
        }
        if let Some(p) = std::env::var_os("PHX_AUTOMATION_SOCKET") {
            return Ok(vec![PathBuf::from(p)]);
        }
        let dir = transport::dir().ok_or_else(|| anyhow::anyhow!("XDG_RUNTIME_DIR is not set"))?;
        if let Ok(name) = std::env::var("PHX_AUTOMATION_NAME") {
            return Ok(vec![dir.join(format!("{name}.sock"))]);
        }
        let shared = dir.join("demo.sock");
        if shared.exists() || dir.join("demo.token").exists() {
            return Ok(vec![shared]);
        }
        let mut socks: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "sock"))
            .map(|p| (p.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
            .collect();
        socks.sort();
        Ok(socks.into_iter().rev().map(|(_, p)| p).collect())
    }

    fn default_session() -> String {
        if std::env::args().nth(1).as_deref() == Some("call") {
            format!("cli-{}", std::os::unix::process::parent_id())
        } else {
            format!("mcp-{}", std::process::id())
        }
    }

    impl Link {
        fn open() -> anyhow::Result<Self> {
            let mut last = anyhow::anyhow!("no Phoenix automation socket found, start Phoenix with PHX_AUTOMATION=1");
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                let socks = candidates()?;
                for sock in &socks {
                    match UnixStream::connect(sock) {
                        Ok(s) => {
                            let token = std::fs::read_to_string(transport::token_path(sock))?.trim().to_owned();
                            let session = std::env::var("PHX_MCP_SESSION").unwrap_or_else(|_| default_session());
                            return Ok(Self { reader: BufReader::new(s.try_clone()?), writer: s, token, session, next: 0 });
                        }
                        Err(e) => last = anyhow::anyhow!("{}: {e}", sock.display()),
                    }
                }
                if socks.len() != 1 || Instant::now() >= deadline {
                    return Err(last);
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }

        fn call(&mut self, tool: &str, args: &Value) -> Result<Value, String> {
            self.next += 1;
            let msg = json!({ "id": self.next, "token": self.token, "session": self.session, "tool": tool, "args": args });
            let mut line = msg.to_string();
            line.push('\n');
            self.writer.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
            let mut reply = String::new();
            self.reader.read_line(&mut reply).map_err(|e| e.to_string())?;
            let v: Value = serde_json::from_str(&reply).map_err(|_| "Phoenix closed the connection".to_string())?;
            if v.get("ok").and_then(Value::as_bool) == Some(true) {
                Ok(v.get("result").cloned().unwrap_or(Value::Null))
            } else {
                Err(v.get("error").and_then(Value::as_str).unwrap_or("unknown error").to_owned())
            }
        }
    }

    fn found(tree: &Value, id: Option<&str>, text: Option<&str>) -> bool {
        let Some(els) = tree.get("elements").and_then(Value::as_array) else { return false };
        els.iter().any(|e| {
            let id_ok = id.is_none_or(|w| {
                    let have = e.get("id").and_then(Value::as_str).unwrap_or_default();
                    match w.split_once("#-") {
                        Some((list, _)) => have.strip_prefix(list).is_some_and(|r| r.starts_with('#')),
                        None => have == w,
                    }
                });
            let text_ok = text.is_none_or(|w| e.get("text").and_then(Value::as_str).is_some_and(|t| t.to_lowercase().contains(&w.to_lowercase())));
            id_ok && text_ok
        })
    }

    fn wait_for(link: &mut Link, args: &Value) -> Result<Value, String> {
        let id = args.get("id").and_then(Value::as_str);
        let text = args.get("text").and_then(Value::as_str);
        let state = args.get("state").and_then(Value::as_object);
        if id.is_none() && text.is_none() && state.is_none() {
            return Err("give id, text or state".into());
        }
        let timeout = Duration::from_millis(args.get("timeout_ms").and_then(Value::as_u64).unwrap_or(5000).min(120_000));
        let t0 = Instant::now();
        loop {
            let tree_ok = if id.is_some() || text.is_some() { found(&link.call("ui_tree", &json!({}))?, id, text) } else { true };
            let state_ok = match state {
                Some(want) => {
                    let s = link.call("state", &json!({}))?;
                    want.iter().all(|(k, v)| k.split('.').try_fold(&s, |cur, part| cur.get(part)) == Some(v))
                }
                None => true,
            };
            if tree_ok && state_ok {
                return Ok(json!({ "found": true, "after_ms": t0.elapsed().as_millis() as u64 }));
            }
            if t0.elapsed() >= timeout {
                return Err(format!("not found after {} ms", timeout.as_millis()));
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    fn target_props() -> Value {
        json!({
            "id": { "type": "string", "description": "Element id from ui_tree, e.g. chat#12, sidebar#3, chat#-1 for the last message" },
            "corner": { "type": "string", "enum": ["c", "tl", "tr", "bl", "br", "t", "b", "l", "r"] },
            "x": { "type": "number" }, "y": { "type": "number" },
            "dx": { "type": "number" }, "dy": { "type": "number" },
            "modifiers": { "type": "array", "items": { "type": "string", "enum": ["ctrl", "alt", "shift", "super"] } }
        })
    }

    fn tool(name: &str, description: &str, props: Value, required: &[&str]) -> Value {
        json!({ "name": name, "description": description, "inputSchema": { "type": "object", "properties": props, "required": required } })
    }

    fn tools() -> Value {
        let t = target_props();
        let mut drag = serde_json::Map::new();
        for (k, v) in t.as_object().into_iter().flatten() {
            if k != "modifiers" {
                drag.insert(format!("from_{k}"), v.clone());
                drag.insert(format!("to_{k}"), v.clone());
            }
        }
        let mut scroll = t.clone();
        scroll["delta_x"] = json!({ "type": "number" });
        scroll["delta_y"] = json!({ "type": "number", "description": "Pixels, positive scrolls content up (towards older messages)" });
        json!([
            tool("screenshot", "PNG of the Phoenix window (or of an element or region) at the real device resolution, read from the rendered frame", json!({
                "id": { "type": "string" },
                "region": { "type": "array", "items": { "type": "number" }, "description": "[x, y, width, height] in window pixels" },
                "path": { "type": "string", "description": "Also save the PNG to this file" }
            }), &[]),
            tool("ui_tree", "Interactive elements with id, role, text and bounds [x, y, w, h] in window pixels", json!({
                "filter": { "type": "string", "description": "Keep elements whose id or text contains this" },
                "accessibility": { "type": "boolean", "description": "Add the GPUI AccessKit tree when an assistive technology made it available" }
            }), &[]),
            tool("click", "Left click an element or a point", t.clone(), &[]),
            tool("right_click", "Right click an element or a point (opens context menus)", t.clone(), &[]),
            tool("double_click", "Double click an element or a point", t.clone(), &[]),
            tool("hover", "Move the pointer over an element or a point", t.clone(), &[]),
            tool("scroll", "Wheel scroll over an element or a point", scroll, &[]),
            tool("drag", "Drag from one element or point to another", Value::Object(drag), &[]),
            tool("key", "Press keys, e.g. \"escape\", \"ctrl-k\", [\"down\", \"enter\"]", json!({ "keys": { "type": ["string", "array"] } }), &["keys"]),
            tool("type_text", "Type text into the focused field", json!({ "text": { "type": "string" } }), &["text"]),
            tool("attach_file", "Attach a file from the QA assets dir to the open channel composer", json!({ "path": { "type": "string" } }), &["path"]),
            tool("navigate", "Open a route: home, settings, settings:<page label as shown, e.g. Compte or Apparence>, /channels/<guild>/<channel>, /channels/@me/<dm>", json!({ "route": { "type": "string" } }), &["route"]),
            tool("state", "Current route, guild, channel, open menus and modal, focus, version, fps, frame time and RSS", json!({}), &[]),
            tool("wait_for", "Wait until an element id or text is on screen, or until state fields match (dotted keys, e.g. {\"menus.message\": true})", json!({
                "id": { "type": "string" }, "text": { "type": "string" }, "state": { "type": "object" },
                "timeout_ms": { "type": "integer" }
            }), &[]),
            tool("switch_account", "Switch the shared instance to the Phoenix Demo account (local demo data, no network). Only \"demo\" is accepted: agents never switch to or sign out the user's real account", json!({ "account": { "type": "string", "enum": ["demo"] } }), &[]),
            tool("logs", "Last lines of the Phoenix log, redacted", json!({ "lines": { "type": "integer" } }), &[]),
            tool("release", "Release this session's hold on the shared instance so other agents can use it", json!({}), &[]),
            tool("restart", "Restart the shared offscreen instance (the service brings it back on the current binary)", json!({}), &[])
        ])
    }

    fn call_tool(link: &mut Link, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "wait_for" => wait_for(link, args),
            "screenshot" => {
                let v = link.call(name, args)?;
                if let Some(path) = args.get("path").and_then(Value::as_str) {
                    let b64 = v.get("png_base64").and_then(Value::as_str).unwrap_or_default();
                    use base64::Engine;
                    let png = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
                    std::fs::write(path, png).map_err(|e| format!("{path}: {e}"))?;
                }
                Ok(v)
            }
            _ => link.call(name, args),
        }
    }

    fn content(name: &str, r: Result<Value, String>) -> Value {
        match r {
            Ok(mut v) if name == "screenshot" => {
                let data = v.as_object_mut().and_then(|o| o.remove("png_base64")).unwrap_or(Value::Null);
                json!({ "content": [
                    { "type": "image", "data": data, "mimeType": "image/png" },
                    { "type": "text", "text": v.to_string() }
                ] })
            }
            Ok(v) => json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default() }] }),
            Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
        }
    }

    fn serve() -> anyhow::Result<()> {
        let mut link: Option<Link> = None;
        let stdin = std::io::stdin();
        let mut out = std::io::stdout();
        for line in stdin.lock().lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                writeln!(out, "{}", json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "parse error" } }))?;
                out.flush()?;
                continue;
            };
            let Some(id) = msg.get("id").cloned() else { continue };
            let method = msg.get("method").and_then(Value::as_str).unwrap_or_default();
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            let result = match method {
                "initialize" => Ok(json!({
                    "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL),
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "phoenix", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": "Drives the Discord Phoenix client. Call ui_tree to find element ids, then click, hover or right_click them, and screenshot to check the result. Writes to Discord are refused outside the test channels. Call release when done so other agents can use the shared instance."
                })),
                "ping" => Ok(json!({})),
                "tools/list" => Ok(json!({ "tools": tools() })),
                "tools/call" => {
                    let name = params.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
                    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                    if link.is_none() {
                        link = Link::open().map_err(|e| eprintln!("phoenix-mcp: {e}")).ok();
                    }
                    let r = match link.as_mut() {
                        Some(l) => call_tool(l, &name, &args),
                        None => Err("Phoenix is not running with PHX_AUTOMATION=1 (no socket found)".into()),
                    };
                    if r.as_ref().is_err_and(|e| e.contains("closed the connection") || e.contains("Broken pipe")) {
                        link = None;
                    }
                    Ok(content(&name, r))
                }
                _ => Err(json!({ "code": -32601, "message": format!("method not found: {method}") })),
            };
            let reply = match result {
                Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
                Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
            };
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
        if let Some(l) = link.as_mut() {
            let _ = l.call("release", &json!({}));
        }
        Ok(())
    }

    pub fn main() -> anyhow::Result<()> {

        let args: Vec<String> = std::env::args().skip(1).collect();
        match args.first().map(String::as_str) {
            Some("call") => {
                let name = args.get(1).ok_or_else(|| anyhow::anyhow!("usage: phoenix-mcp call <tool> [json args]"))?;
                let params: Value = match args.get(2) {
                    Some(s) => serde_json::from_str(s)?,
                    None => json!({}),
                };
                let mut link = Link::open()?;
                let r = call_tool(&mut link, name, &params);
                match r {
                    Ok(mut v) => {
                        if let Some(o) = v.as_object_mut()
                            && o.remove("png_base64").is_some()
                        {
                            o.insert("png".into(), json!("omitted, pass a path to save it"));
                        }
                        println!("{}", serde_json::to_string_pretty(&v)?);
                        Ok(())
                    }
                    Err(e) => anyhow::bail!(e),
                }
            }
            Some("tools") => {
                println!("{}", serde_json::to_string_pretty(&tools())?);
                Ok(())
            }
            Some(other) if other != "serve" => anyhow::bail!("usage: phoenix-mcp [serve | tools | call <tool> [json args]]"),
            _ => serve(),
        }
    }
}

#[cfg(unix)]
fn main() -> anyhow::Result<()> {
    imp::main()
}

#[cfg(not(unix))]
fn main() {
    eprintln!("phoenix-mcp needs a Unix socket, it is not available on this platform");
}
