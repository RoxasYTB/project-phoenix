use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::Duration;

use futures::channel::mpsc::UnboundedSender;
use serde_json::{Value, json};
use tungstenite::handshake::server::{Callback, ErrorResponse, Request, Response};
use tungstenite::protocol::CloseFrame;
use tungstenite::protocol::frame::coding::CloseCode;

use super::{Message, PROTOCOL};

pub const BASE_PORT: u16 = 6463;
pub const PORT_SPAN: u16 = 10;

const READ_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_MESSAGE: usize = 64 * 1024;

const CLOSE_INVALID_CLIENTID: u16 = 4000;
const CLOSE_INVALID_VERSION: u16 = 4004;
const CLOSE_INVALID_ENCODING: u16 = 4005;
const CLOSE_UNSUPPORTED: u16 = 1003;

const ERR_INVALID_PAYLOAD: u16 = 4000;
const ERR_INVALID_COMMAND: u16 = 4002;
const ERR_INVALID_INVITE: u16 = 4011;
const ERR_INVALID_GUILD_TEMPLATE: u16 = 4017;

pub fn trusted_origin(origin: &str) -> bool {
    let Some(host) = origin.strip_prefix("https://") else { return false };
    let root = |h: &str| h == "discord.com" || h == "discordapp.com";
    if root(host) {
        return true;
    }
    host.split_once('.').is_some_and(|(sub, rest)| !sub.is_empty() && sub.bytes().all(|b| b.is_ascii_lowercase()) && root(rest))
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Handshake {
    pub origin: String,
    pub version: Option<u32>,
    pub encoding: String,
    pub client_id: String,
}

pub fn parse_handshake(query: &str, origin: &str) -> Handshake {
    let mut h = Handshake { origin: origin.to_owned(), encoding: "json".into(), ..Handshake::default() };
    for (k, v) in query.split('&').filter_map(|p| p.split_once('=')) {
        match k {
            "v" => h.version = v.parse().ok(),
            "encoding" => h.encoding = v.to_owned(),
            "client_id" => h.client_id = v.to_owned(),
            _ => {}
        }
    }
    h
}

pub fn reject(h: &Handshake) -> Option<(u16, &'static str)> {
    if h.encoding != "json" {
        return Some((CLOSE_INVALID_ENCODING, "Invalid Encoding"));
    }
    if h.version != Some(1) {
        return Some((CLOSE_INVALID_VERSION, "Invalid Version"));
    }
    if !h.client_id.is_empty() {
        return Some((CLOSE_INVALID_CLIENTID, "Invalid Client ID"));
    }
    if !trusted_origin(&h.origin) {
        return Some((CLOSE_INVALID_CLIENTID, "No Client ID Specified"));
    }
    None
}

pub fn ready() -> Value {
    json!({
        "cmd": "DISPATCH",
        "evt": "READY",
        "nonce": null,
        "data": { "v": 1, "config": { "cdn_host": "cdn.discordapp.com", "api_endpoint": "//discord.com/api", "environment": "production" } },
    })
}

fn error(cmd: &Value, nonce: &Value, code: u16, message: &str) -> Value {
    json!({ "cmd": cmd, "evt": "ERROR", "nonce": nonce, "data": { "code": code, "message": message } })
}

fn reply(cmd: &Value, nonce: &Value, data: Value) -> Value {
    json!({ "cmd": cmd, "evt": null, "nonce": nonce, "data": data })
}

fn code_arg(args: &Value) -> Option<String> {
    let code = args.get("code")?.as_str()?.trim();
    let ok = !code.is_empty() && code.len() <= 128 && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then(|| code.to_owned())
}

fn id_arg(v: &Value, key: &str) -> Option<String> {
    let s = match v.get(key)? {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    s.parse::<u64>().ok().filter(|v| *v > 0).map(|v| v.to_string())
}

pub fn handle(payload: &Value) -> (Value, Option<String>) {
    let cmd = payload.get("cmd").cloned().unwrap_or(Value::Null);
    let nonce = payload.get("nonce").cloned().unwrap_or(Value::Null);
    if nonce.is_null() || nonce.as_str() == Some("") {
        return (error(&cmd, &Value::Null, ERR_INVALID_PAYLOAD, "Payload requires a nonce"), None);
    }
    let args = payload.get("args").cloned().unwrap_or(Value::Null);
    match cmd.as_str().unwrap_or_default() {
        "INVITE_BROWSER" => match code_arg(&args) {
            Some(code) => {
                let event = id_arg(&args, "guildScheduledEventId").or_else(|| id_arg(&args, "guild_scheduled_event_id"));
                let url = match event {
                    Some(e) => format!("{PROTOCOL}://-/invite/{code}?event={e}"),
                    None => format!("{PROTOCOL}://-/invite/{code}"),
                };
                (reply(&cmd, &nonce, json!({ "code": code })), Some(url))
            }
            None => (error(&cmd, &nonce, ERR_INVALID_INVITE, "Invalid invite id"), None),
        },
        "GUILD_TEMPLATE_BROWSER" => match code_arg(&args) {
            Some(code) => (reply(&cmd, &nonce, json!({ "code": code })), Some(format!("{PROTOCOL}://-/template/{code}"))),
            None => (error(&cmd, &nonce, ERR_INVALID_GUILD_TEMPLATE, "Invalid guild template"), None),
        },
        "DEEP_LINK" => {
            let params = args.get("params").cloned().unwrap_or(Value::Null);
            let url = match args.get("type").and_then(Value::as_str) {
                Some("CHANNEL") => id_arg(&params, "channelId").map(|c| {
                    let guild = id_arg(&params, "guildId").unwrap_or_else(|| "@me".into());
                    match id_arg(&params, "messageId") {
                        Some(m) => format!("{PROTOCOL}://-/channels/{guild}/{c}/{m}"),
                        None => format!("{PROTOCOL}://-/channels/{guild}/{c}"),
                    }
                }),
                Some("GUILD" | "GUILD_CHANNEL") => id_arg(&params, "guildId").map(|g| format!("{PROTOCOL}://-/channels/{g}")),
                _ => None,
            };
            (reply(&cmd, &nonce, Value::Null), url)
        }
        other => (error(&cmd, &nonce, ERR_INVALID_COMMAND, &format!("Invalid command: {other}")), None),
    }
}

fn close(ws: &mut tungstenite::WebSocket<TcpStream>, code: u16, reason: &str) {
    let _ = ws.close(Some(CloseFrame { code: CloseCode::from(code), reason: reason.to_owned().into() }));
    let _ = ws.flush();
}

fn send(ws: &mut tungstenite::WebSocket<TcpStream>, v: &Value) -> bool {
    ws.send(tungstenite::Message::text(v.to_string())).is_ok()
}

struct Capture<'a>(&'a mut Handshake);

impl Callback for Capture<'_> {
    fn on_request(self, req: &Request, res: Response) -> Result<Response, ErrorResponse> {
        let origin = req.headers().get("origin").and_then(|v| v.to_str().ok()).unwrap_or_default();
        *self.0 = parse_handshake(req.uri().query().unwrap_or_default(), origin);
        Ok(res)
    }
}

fn serve_socket(stream: TcpStream, tx: UnboundedSender<Message>) {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let mut hs = Handshake::default();
    let config = tungstenite::protocol::WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
    let Ok(mut ws) = tungstenite::accept_hdr_with_config(stream, Capture(&mut hs), Some(config)) else { return };
    if let Some((code, reason)) = reject(&hs) {
        return close(&mut ws, code, reason);
    }
    if !send(&mut ws, &ready()) {
        return;
    }
    loop {
        let msg = match ws.read() {
            Ok(m) => m,
            Err(_) => return,
        };
        let text = match msg {
            tungstenite::Message::Text(t) => t.to_string(),
            tungstenite::Message::Close(_) => return,
            tungstenite::Message::Ping(_) | tungstenite::Message::Pong(_) | tungstenite::Message::Frame(_) => continue,
            tungstenite::Message::Binary(_) => return close(&mut ws, CLOSE_UNSUPPORTED, "Payload not json"),
        };
        let Ok(payload) = serde_json::from_str::<Value>(&text) else {
            return close(&mut ws, CLOSE_UNSUPPORTED, "Payload not json");
        };
        let (out, url) = handle(&payload);
        if let Some(url) = url
            && tx.unbounded_send(Message { token: None, url: Some(url) }).is_err()
        {
            return;
        }
        if !send(&mut ws, &out) {
            return;
        }
    }
}

pub fn bind() -> Option<TcpListener> {
    (0..PORT_SPAN).find_map(|i| TcpListener::bind((Ipv4Addr::LOCALHOST, BASE_PORT + i)).ok())
}

pub fn listen(tx: UnboundedSender<Message>) -> Option<u16> {
    let listener = bind()?;
    let port = listener.local_addr().ok()?.port();
    std::thread::Builder::new()
        .name("phoenix-rpc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let tx = tx.clone();
                let _ = std::thread::Builder::new().name("phoenix-rpc-socket".into()).spawn(move || serve_socket(stream, tx));
            }
        })
        .ok()?;
    Some(port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_discord_web_origins_are_trusted() {
        assert!(trusted_origin("https://discord.com"));
        assert!(trusted_origin("https://ptb.discord.com"));
        assert!(trusted_origin("https://canary.discord.com"));
        assert!(trusted_origin("https://discordapp.com"));
        assert!(!trusted_origin("http://discord.com"));
        assert!(!trusted_origin("https://discord.com.evil.io"));
        assert!(!trusted_origin("https://evildiscord.com"));
        assert!(!trusted_origin("https://a.b.discord.com"));
        assert!(!trusted_origin(""));
    }

    #[test]
    fn handshake_needs_json_v1_and_a_trusted_origin_without_client_id() {
        let ok = parse_handshake("v=1&encoding=json", "https://discord.com");
        assert_eq!(reject(&ok), None);
        assert_eq!(reject(&parse_handshake("v=1", "https://discord.com")), None);
        assert_eq!(reject(&parse_handshake("v=1&encoding=etf", "https://discord.com")).map(|r| r.0), Some(CLOSE_INVALID_ENCODING));
        assert_eq!(reject(&parse_handshake("v=2", "https://discord.com")).map(|r| r.0), Some(CLOSE_INVALID_VERSION));
        assert_eq!(reject(&parse_handshake("v=1&client_id=123", "https://discord.com")).map(|r| r.0), Some(CLOSE_INVALID_CLIENTID));
        assert_eq!(reject(&parse_handshake("v=1", "https://example.com")).map(|r| r.0), Some(CLOSE_INVALID_CLIENTID));
    }

    #[test]
    fn browser_commands_become_deep_links() {
        let (out, url) = handle(&json!({ "cmd": "INVITE_BROWSER", "nonce": "n1", "args": { "code": "abc-1" } }));
        assert_eq!(url.as_deref(), Some("discord://-/invite/abc-1"));
        assert_eq!(out["data"]["code"], "abc-1");
        assert_eq!(out["nonce"], "n1");
        let (_, url) = handle(&json!({ "cmd": "INVITE_BROWSER", "nonce": "n", "args": { "code": "ev", "guildScheduledEventId": "77" } }));
        assert_eq!(url.as_deref(), Some("discord://-/invite/ev?event=77"));
        let (out, url) = handle(&json!({ "cmd": "INVITE_BROWSER", "nonce": "n", "args": { "code": "../x" } }));
        assert_eq!(url, None);
        assert_eq!(out["evt"], "ERROR");
        let (_, url) = handle(&json!({ "cmd": "GUILD_TEMPLATE_BROWSER", "nonce": "n", "args": { "code": "tpl" } }));
        assert_eq!(url.as_deref(), Some("discord://-/template/tpl"));
        let (_, url) = handle(&json!({ "cmd": "DEEP_LINK", "nonce": "n", "args": { "type": "CHANNEL", "params": { "guildId": "1", "channelId": "2", "messageId": "3" } } }));
        assert_eq!(url.as_deref(), Some("discord://-/channels/1/2/3"));
        let (_, url) = handle(&json!({ "cmd": "DEEP_LINK", "nonce": "n", "args": { "type": "CHANNEL", "params": { "channelId": "9" } } }));
        assert_eq!(url.as_deref(), Some("discord://-/channels/@me/9"));
        let (out, url) = handle(&json!({ "cmd": "AUTHORIZE", "nonce": "n", "args": {} }));
        assert_eq!((out["data"]["code"].as_u64(), url), (Some(u64::from(ERR_INVALID_COMMAND)), None));
        let (out, _) = handle(&json!({ "cmd": "INVITE_BROWSER", "args": { "code": "x" } }));
        assert_eq!(out["data"]["code"].as_u64(), Some(u64::from(ERR_INVALID_PAYLOAD)));
    }

    #[test]
    fn a_browser_socket_receives_ready_then_forwards_the_invite() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = super::super::channel();
        std::thread::spawn(move || {
            if let Some(s) = listener.incoming().flatten().next() {
                serve_socket(s, tx);
            }
        });
        let mut req = tungstenite::client::IntoClientRequest::into_client_request(format!("ws://127.0.0.1:{port}/?v=1&encoding=json")).unwrap();
        req.headers_mut().insert("origin", "https://discord.com".parse().unwrap());
        let (mut ws, _) = tungstenite::client::connect(req).unwrap();
        let first: Value = serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(first["evt"], "READY");
        ws.send(tungstenite::Message::text(json!({ "cmd": "INVITE_BROWSER", "nonce": "a", "args": { "code": "phx" } }).to_string())).unwrap();
        let second: Value = serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
        assert_eq!(second["data"]["code"], "phx");
        let got = futures::executor::block_on(futures::StreamExt::into_future(rx)).0;
        assert_eq!(got.and_then(|m| m.url).as_deref(), Some("discord://-/invite/phx"));
    }
}
