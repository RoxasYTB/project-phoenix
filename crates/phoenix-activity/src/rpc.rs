use std::collections::BTreeSet;

use serde_json::{Value, json};

pub mod op {
    pub const HANDSHAKE: u64 = 0;
    pub const FRAME: u64 = 1;
    pub const CLOSE: u64 = 2;
    pub const HELLO: u64 = 3;
}

pub mod code {
    pub const UNKNOWN_ERROR: u64 = 1000;
    pub const INVALID_PAYLOAD: u64 = 4000;
    pub const INVALID_COMMAND: u64 = 4002;
    pub const INVALID_EVENT: u64 = 4004;
    pub const INVALID_CLIENTID: u64 = 4007;
    pub const OAUTH2_ERROR: u64 = 5000;
    pub const CLOSE_NORMAL: u64 = 1000;
    pub const CLOSE_UNSUPPORTED: u64 = 1003;
    pub const CLOSE_INVALID_CLIENTID: u64 = 4000;
}

pub const EVENTS: &[&str] = &[
    "READY",
    "ERROR",
    "VOICE_STATE_UPDATE",
    "SPEAKING_START",
    "SPEAKING_STOP",
    "ACTIVITY_LAYOUT_MODE_UPDATE",
    "ORIENTATION_UPDATE",
    "CURRENT_USER_UPDATE",
    "CURRENT_GUILD_MEMBER_UPDATE",
    "ENTITLEMENT_CREATE",
    "THERMAL_STATE_UPDATE",
    "ACTIVITY_INSTANCE_PARTICIPANTS_UPDATE",
    "RELATIONSHIP_UPDATE",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Context {
    pub application_id: u64,
    pub instance_id: String,
    pub user: Value,
    pub channel: Value,
    pub participants: Vec<Value>,
    pub locale: String,
    pub permissions: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    Authorize { nonce: String, args: Value },
    Authenticate { nonce: String, token: String },
    OpenLink { nonce: String, url: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    Post(Value),
    Call(Call),
    Close,
}

#[derive(Debug, Default)]
pub struct Bridge {
    pub ctx: Context,
    connected: bool,
    subscriptions: BTreeSet<String>,
    pub activity: Option<Value>,
}

pub fn frame(cmd: &str, nonce: Option<&str>, evt: Option<&str>, data: Value) -> Value {
    json!([op::FRAME, { "cmd": cmd, "nonce": nonce, "evt": evt, "data": data }])
}

pub fn reply(cmd: &str, nonce: &str, data: Value) -> Value {
    frame(cmd, Some(nonce), None, data)
}

pub fn error(cmd: &str, nonce: Option<&str>, code: u64, message: &str) -> Value {
    frame(cmd, nonce, Some("ERROR"), json!({ "code": code, "message": message }))
}

pub fn close(code: u64, message: &str) -> Value {
    json!([op::CLOSE, { "code": code, "message": message }])
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str)
}

impl Bridge {
    pub fn new(ctx: Context) -> Self {
        Self { ctx, ..Default::default() }
    }

    pub fn connected(&self) -> bool {
        self.connected
    }

    pub fn subscribed(&self, evt: &str) -> bool {
        self.subscriptions.contains(evt)
    }

    pub fn ready(&self) -> Value {
        frame(
            "DISPATCH",
            None,
            Some("READY"),
            json!({
                "v": 1,
                "config": { "cdn_host": "cdn.discordapp.com", "api_endpoint": "//discord.com/api", "environment": "production" },
                "user": self.ctx.user,
            }),
        )
    }

    pub fn dispatch(&self, evt: &str, data: Value) -> Option<Value> {
        self.subscribed(evt).then(|| frame("DISPATCH", None, Some(evt), data))
    }

    pub fn set_participants(&mut self, participants: Vec<Value>) -> Option<Value> {
        if self.ctx.participants == participants {
            return None;
        }
        self.ctx.participants = participants;
        self.dispatch("ACTIVITY_INSTANCE_PARTICIPANTS_UPDATE", json!({ "participants": self.ctx.participants }))
    }

    pub fn handle(&mut self, message: &Value) -> Vec<Out> {
        let (Some(opcode), Some(payload)) = (message.get(0).and_then(Value::as_u64), message.get(1)) else {
            return Vec::new();
        };
        match opcode {
            op::HANDSHAKE => self.handshake(payload),
            op::FRAME if self.connected => self.command(payload),
            op::CLOSE => {
                self.connected = false;
                vec![Out::Close]
            }
            _ => Vec::new(),
        }
    }

    fn handshake(&mut self, p: &Value) -> Vec<Out> {
        let version = p.get("v").and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
        if version != Some(1) || p.get("encoding").and_then(Value::as_str).is_some_and(|e| e != "json") {
            return vec![Out::Post(close(code::CLOSE_UNSUPPORTED, "Unsupported RPC version or encoding")), Out::Close];
        }
        let client = p.get("client_id").and_then(Value::as_str).and_then(|s| s.parse::<u64>().ok());
        if client != Some(self.ctx.application_id) {
            return vec![Out::Post(close(code::CLOSE_INVALID_CLIENTID, "Invalid Client ID")), Out::Close];
        }
        self.connected = true;
        vec![Out::Post(self.ready())]
    }

    fn command(&mut self, p: &Value) -> Vec<Out> {
        let cmd = p.get("cmd").and_then(Value::as_str).unwrap_or_default().to_owned();
        let Some(nonce) = p.get("nonce").and_then(Value::as_str).map(str::to_owned) else {
            return vec![Out::Post(error(&cmd, None, code::INVALID_PAYLOAD, "Missing nonce"))];
        };
        let args = p.get("args").cloned().unwrap_or(Value::Null);
        let ok = |data: Value| vec![Out::Post(reply(&cmd, &nonce, data))];
        match cmd.as_str() {
            "AUTHORIZE" => {
                let client = str_arg(&args, "client_id").and_then(|s| s.parse::<u64>().ok());
                if client.is_some_and(|c| c != self.ctx.application_id) {
                    return vec![Out::Post(error(&cmd, Some(&nonce), code::INVALID_CLIENTID, "Invalid Client ID"))];
                }
                vec![Out::Call(Call::Authorize { nonce, args })]
            }
            "AUTHENTICATE" => match str_arg(&args, "access_token") {
                Some(t) if !t.is_empty() => vec![Out::Call(Call::Authenticate { nonce, token: t.to_owned() })],
                _ => vec![Out::Post(error(&cmd, Some(&nonce), code::INVALID_PAYLOAD, "Missing access token"))],
            },
            "OPEN_EXTERNAL_LINK" => match str_arg(&args, "url") {
                Some(u) if u.starts_with("https://") || u.starts_with("http://") => vec![Out::Call(Call::OpenLink { nonce, url: u.to_owned() })],
                _ => vec![Out::Post(error(&cmd, Some(&nonce), code::INVALID_PAYLOAD, "Invalid URL"))],
            },
            "SUBSCRIBE" | "UNSUBSCRIBE" => {
                let evt = p.get("evt").and_then(Value::as_str).unwrap_or_default();
                if !EVENTS.contains(&evt) {
                    return vec![Out::Post(error(&cmd, Some(&nonce), code::INVALID_EVENT, "Invalid event"))];
                }
                if cmd == "SUBSCRIBE" {
                    self.subscriptions.insert(evt.to_owned());
                } else {
                    self.subscriptions.remove(evt);
                }
                ok(json!({ "evt": evt }))
            }
            "GET_CHANNEL" => {
                let wanted = str_arg(&args, "channel_id");
                let ours = self.ctx.channel.get("id").and_then(Value::as_str);
                if wanted.is_some() && wanted != ours {
                    return vec![Out::Post(error(&cmd, Some(&nonce), 4005, "Invalid channel"))];
                }
                ok(self.ctx.channel.clone())
            }
            "GET_CHANNEL_PERMISSIONS" => ok(json!({ "permissions": self.ctx.permissions })),
            "GET_INSTANCE_CONNECTED_PARTICIPANTS" => ok(json!({ "participants": self.ctx.participants })),
            "GET_ACTIVITY_INSTANCE_CONNECTED_PARTICIPANTS" => ok(json!({ "participants": self.ctx.participants })),
            "SET_ACTIVITY" => {
                let activity = args.get("activity").cloned().unwrap_or(Value::Null);
                self.activity = (!activity.is_null()).then(|| activity.clone());
                let mut data = activity;
                if let Some(o) = data.as_object_mut() {
                    o.entry("type").or_insert(json!(0));
                    o.insert("application_id".into(), json!(self.ctx.application_id.to_string()));
                }
                ok(data)
            }
            "SET_CONFIG" => ok(json!({ "use_interactive_pip": args.get("use_interactive_pip").and_then(Value::as_bool).unwrap_or(false) })),
            "USER_SETTINGS_GET_LOCALE" => ok(json!({ "locale": self.ctx.locale })),
            "ENCOURAGE_HW_ACCELERATION" => ok(json!({ "enabled": true })),
            "GET_PLATFORM_BEHAVIORS" => ok(json!({ "iosKeyboardResizesView": false })),
            "SET_ORIENTATION_LOCK_STATE" | "CAPTURE_LOG" | "SEND_ANALYTICS_EVENT" | "SET_CERTIFIED_DEVICES" => ok(Value::Null),
            "GET_SKUS" | "GET_SKUS_EMBEDDED" => ok(json!({ "skus": [] })),
            "GET_ENTITLEMENTS" | "GET_ENTITLEMENTS_EMBEDDED" => ok(json!({ "entitlements": [] })),
            "GET_RELATIONSHIPS" => ok(json!({ "relationships": [] })),
            "GET_QUEST_ENROLLMENT_STATUS" => ok(json!({ "quest_id": str_arg(&args, "quest_id"), "is_enrolled": false, "enrolled_at": null })),
            _ => vec![Out::Post(error(&cmd, Some(&nonce), code::INVALID_COMMAND, "Unsupported command"))],
        }
    }
}

pub fn authorize_query(application_id: u64, args: &Value) -> Vec<(String, String)> {
    let mut q = vec![("client_id".to_owned(), application_id.to_string())];
    q.push(("response_type".to_owned(), str_arg(args, "response_type").filter(|s| !s.is_empty()).unwrap_or("code").to_owned()));
    let scopes = args.get("scope").or_else(|| args.get("scopes"));
    let scope = match scopes {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" "),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    q.push(("scope".to_owned(), scope));
    for key in ["code_challenge", "code_challenge_method", "state", "nonce"] {
        if let Some(v) = str_arg(args, key).filter(|s| !s.is_empty()) {
            q.push((key.to_owned(), v.to_owned()));
        }
    }
    q
}

pub fn code_from_location(location: &str) -> Option<String> {
    let query = location.rsplit(['?', '#']).next()?;
    for pair in query.split('&') {
        if let Some(v) = pair.strip_prefix("code=") {
            return Some(v.to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bridge() -> Bridge {
        Bridge::new(Context {
            application_id: 42,
            instance_id: "i".into(),
            user: json!({ "id": "7", "username": "me" }),
            channel: json!({ "id": "9", "type": 2, "name": "vocal" }),
            participants: vec![json!({ "id": "7" })],
            locale: "fr".into(),
            permissions: "0".into(),
        })
    }

    fn posted(out: &[Out]) -> &Value {
        match out.first() {
            Some(Out::Post(v)) => v,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_handshake_sends_ready_only_for_the_launched_application() {
        let mut b = bridge();
        let out = b.handle(&json!([0, { "v": 1, "encoding": "json", "client_id": "43", "frame_id": "f" }]));
        assert_eq!(posted(&out)[0], 2);
        assert!(!b.connected());
        let out = b.handle(&json!([0, { "v": 1, "encoding": "json", "client_id": "42", "frame_id": "f" }]));
        let ready = posted(&out);
        assert_eq!(ready[1]["evt"], "READY");
        assert_eq!(ready[1]["data"]["config"]["api_endpoint"], "//discord.com/api");
        assert_eq!(ready[1]["data"]["user"]["id"], "7");
        assert!(b.connected());
    }

    #[test]
    fn commands_need_a_handshake_and_answer_with_their_nonce() {
        let mut b = bridge();
        assert!(b.handle(&json!([1, { "cmd": "GET_CHANNEL", "nonce": "n1", "args": {} }])).is_empty());
        b.handle(&json!([0, { "v": 1, "client_id": "42" }]));
        let out = b.handle(&json!([1, { "cmd": "GET_CHANNEL", "nonce": "n1", "args": { "channel_id": "9" } }]));
        let r = posted(&out);
        assert_eq!(r[1]["nonce"], "n1");
        assert_eq!(r[1]["evt"], Value::Null);
        assert_eq!(r[1]["data"]["name"], "vocal");
        let out = b.handle(&json!([1, { "cmd": "NOPE", "nonce": "n2", "args": {} }]));
        assert_eq!(posted(&out)[1]["data"]["code"], code::INVALID_COMMAND);
    }

    #[test]
    fn oauth_commands_go_to_the_host() {
        let mut b = bridge();
        b.handle(&json!([0, { "v": 1, "client_id": "42" }]));
        let out = b.handle(&json!([1, { "cmd": "AUTHORIZE", "nonce": "a", "args": { "client_id": "42", "scope": ["identify", "guilds"] } }]));
        let Some(Out::Call(Call::Authorize { nonce, args })) = out.first() else { panic!() };
        assert_eq!(nonce, "a");
        let q = authorize_query(42, args);
        assert!(q.contains(&("scope".into(), "identify guilds".into())));
        assert!(q.contains(&("response_type".into(), "code".into())));
        let out = b.handle(&json!([1, { "cmd": "AUTHENTICATE", "nonce": "b", "args": { "access_token": "t" } }]));
        assert_eq!(out, vec![Out::Call(Call::Authenticate { nonce: "b".into(), token: "t".into() })]);
        assert_eq!(code_from_location("https://x.discordsays.com/?code=abc&state=s"), Some("abc".into()));
    }

    #[test]
    fn participant_updates_reach_only_subscribers() {
        let mut b = bridge();
        b.handle(&json!([0, { "v": 1, "client_id": "42" }]));
        assert_eq!(b.set_participants(vec![json!({ "id": "8" })]), None);
        let out = b.handle(&json!([1, { "cmd": "SUBSCRIBE", "nonce": "s", "evt": "ACTIVITY_INSTANCE_PARTICIPANTS_UPDATE", "args": {} }]));
        assert_eq!(posted(&out)[1]["data"]["evt"], "ACTIVITY_INSTANCE_PARTICIPANTS_UPDATE");
        let ev = b.set_participants(vec![json!({ "id": "8" }), json!({ "id": "7" })]).unwrap();
        assert_eq!(ev[1]["evt"], "ACTIVITY_INSTANCE_PARTICIPANTS_UPDATE");
        assert_eq!(ev[1]["data"]["participants"].as_array().unwrap().len(), 2);
    }
}
