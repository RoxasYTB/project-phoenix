use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Body, MOBILE_NETWORK_TYPE, RestClient, context, moderation::rfc3339};
use crate::error::Result;
use crate::models::{Channel, ChannelId, GuildId, Message, MessageId, ReactionEmoji, Snowflake};

pub const REFERENCE_FORWARD: u8 = 1;

pub fn emoji_source_path(emoji: u64) -> String {
    format!("/emojis/{emoji}/source")
}

#[derive(Serialize)]
struct ForwardReference {
    #[serde(skip_serializing_if = "Option::is_none")]
    guild_id: Option<GuildId>,
    channel_id: ChannelId,
    message_id: MessageId,
    #[serde(rename = "type")]
    kind: u8,
}

#[derive(Serialize)]
struct ForwardWire {
    mobile_network_type: &'static str,
    content: &'static str,
    nonce: String,
    tts: bool,
    message_reference: ForwardReference,
    flags: u64,
}

fn forward_wire(channel: ChannelId, message: MessageId, guild: Option<GuildId>, nonce: u64) -> ForwardWire {
    ForwardWire {
        mobile_network_type: MOBILE_NETWORK_TYPE,
        content: "",
        nonce: nonce.to_string(),
        tts: false,
        message_reference: ForwardReference { guild_id: guild, channel_id: channel, message_id: message, kind: REFERENCE_FORWARD },
        flags: 0,
    }
}

pub fn forward_body(channel: ChannelId, message: MessageId, guild: Option<GuildId>, nonce: u64) -> Value {
    serde_json::to_value(forward_wire(channel, message, guild, nonce)).unwrap_or_default()
}

pub fn greet_body(sticker: Snowflake, channel: ChannelId, message: MessageId, guild: Option<GuildId>) -> Value {
    let mut r = json!({ "channel_id": channel, "message_id": message });
    if let Some(g) = guild {
        r["guild_id"] = json!(g);
    }
    json!({ "sticker_ids": [sticker], "message_reference": r })
}

pub fn wave_body(sticker: Snowflake) -> Value {
    json!({ "sticker_ids": [sticker] })
}

pub fn thread_body(name: &str) -> Value {
    let name: String = name.trim().chars().take(100).collect();
    json!({ "name": if name.is_empty() { "New Thread".to_owned() } else { name }, "auto_archive_duration": 4320, "location": "Message" })
}

pub fn saved_message_path(channel: ChannelId, message: MessageId) -> String {
    format!("/users/@me/saved-messages/{channel}/{message}")
}

pub fn reminder_body(channel: ChannelId, message: MessageId, due_unix: u64) -> Value {
    json!({ "channel_id": channel, "message_id": message, "due_at": rfc3339(due_unix), "save_data": { "type": 0 } })
}

#[derive(Debug, Clone)]
pub struct Reminder {
    pub message: Option<Message>,
    pub channel_id: Option<Snowflake>,
    pub message_id: Option<Snowflake>,
    pub due_at: String,
}

pub fn parse_reminders(v: &Value) -> Vec<Reminder> {
    let mut out = Vec::new();
    let mut scan = |arr: Option<&Vec<Value>>, need_due: bool| {
        for e in arr.into_iter().flatten() {
            let due = e
                .get("due_at")
                .or_else(|| e.get("save_data").and_then(|s| s.get("due_at")))
                .and_then(Value::as_str)
                .map(str::to_owned);
            if need_due && due.is_none() {
                continue;
            }
            let sd = e.get("save_data").unwrap_or(e);
            let idf = |k: &str| e.get(k).or_else(|| sd.get(k)).and_then(Value::as_str).and_then(|s| s.parse().ok()).map(Snowflake);
            out.push(Reminder {
                message: e.get("message").and_then(|m| serde_json::from_value(m.clone()).ok()),
                channel_id: idf("channel_id"),
                message_id: idf("message_id"),
                due_at: due.unwrap_or_default(),
            });
        }
    };
    scan(v.get("reminders").and_then(Value::as_array), false);
    scan(v.get("results").and_then(Value::as_array), true);
    out
}

#[derive(Debug, Clone, Deserialize)]
struct Created {
    id: Snowflake,
}

impl RestClient {
    pub async fn forward_message(&self, to: ChannelId, from: ChannelId, message: MessageId, guild: Option<GuildId>) -> Result<Message> {
        let wire = forward_wire(from, message, guild, Snowflake::next_nonce().0);
        let body = Body::Ordered(serde_json::to_value(&wire)?, serde_json::to_vec(&wire)?);
        let extra = context::location(Some("forwarding"));
        let _queue = self.inner.send_queue.lock().await;
        let (_, bytes) = self.raw_with(Method::POST, &format!("/channels/{to}/messages"), body, 0, &extra).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn greet(&self, sticker: Snowflake, channel: ChannelId, message: MessageId, guild: Option<GuildId>) -> Result<Message> {
        let extra = context::location(Some("greet"));
        let (_, bytes) = self.raw_with(Method::POST, &format!("/channels/{channel}/greet"), Body::Json(greet_body(sticker, channel, message, guild)), 0, &extra).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn greet_wave(&self, channel: ChannelId, sticker: Snowflake) -> Result<Message> {
        let extra = context::location(Some("send_wave"));
        let (_, bytes) = self.raw_with(Method::POST, &format!("/channels/{channel}/greet"), Body::Json(wave_body(sticker)), 0, &extra).await?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn create_thread_from_message(&self, channel: ChannelId, message: MessageId, name: &str) -> Result<Channel> {
        self.call(Method::POST, &format!("/channels/{channel}/messages/{message}/threads"), Body::Json(thread_body(name))).await
    }

    pub async fn set_reminder(&self, channel: ChannelId, message: MessageId, due_unix: u64) -> Result<()> {
        self.call_empty(Method::PUT, &saved_message_path(channel, message), Body::Json(reminder_body(channel, message, due_unix))).await
    }

    pub async fn get_reminders(&self) -> Result<Vec<Reminder>> {
        let v: Value = self.call(Method::GET, "/users/@me/saved-messages", Body::None).await?;
        Ok(parse_reminders(&v))
    }

    pub async fn get_emoji_source(&self, emoji: u64) -> Result<Value> {
        self.call(Method::GET, &emoji_source_path(emoji), Body::None).await
    }

    pub async fn remove_reactions(&self, channel: ChannelId, message: MessageId, emoji: Option<&ReactionEmoji>) -> Result<()> {
        self.call_empty(Method::DELETE, &reactions_path(channel, message, emoji), Body::None).await
    }

    pub async fn post_for_id(&self, path: &str, body: Value) -> Result<Snowflake> {
        let c: Created = self.call(Method::POST, path, Body::Json(body)).await?;
        Ok(c.id)
    }
}

pub fn reactions_path(channel: ChannelId, message: MessageId, emoji: Option<&ReactionEmoji>) -> String {
    let base = format!("/channels/{channel}/messages/{message}/reactions");
    match emoji {
        Some(e) => {
            let enc = super::emoji_segment(e);
            format!("{base}/{enc}")
        }
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greet_replies_to_the_welcome_message() {
        assert_eq!(wave_body(Snowflake(9)), json!({ "sticker_ids": ["9"] }));
        let v = greet_body(Snowflake(7), Snowflake(1), Snowflake(2), Some(Snowflake(3)));
        assert_eq!(v, json!({ "sticker_ids": ["7"], "message_reference": { "channel_id": "1", "message_id": "2", "guild_id": "3" } }));
        assert!(v.get("allowed_mentions").is_none());
    }

    #[test]
    fn forward() {
        let v = forward_body(Snowflake(1), Snowflake(2), Some(Snowflake(3)), 42);
        assert_eq!(v["mobile_network_type"], "unknown");
        assert_eq!(v["message_reference"]["type"], 1);
        assert_eq!(v["message_reference"]["message_id"], "2");
        assert_eq!(v["message_reference"]["channel_id"], "1");
        assert_eq!(v["message_reference"]["guild_id"], "3");
        assert_eq!(v["nonce"], "42");
        assert_eq!(v["tts"], false);
        assert_eq!(v["flags"], 0);
        assert!(forward_body(Snowflake(1), Snowflake(2), None, 1)["message_reference"].get("guild_id").is_none());
        let wire = String::from_utf8(serde_json::to_vec(&forward_wire(Snowflake(1), Snowflake(2), Some(Snowflake(3)), 42)).unwrap()).unwrap();
        assert_eq!(
            wire,
            r#"{"mobile_network_type":"unknown","content":"","nonce":"42","tts":false,"message_reference":{"guild_id":"3","channel_id":"1","message_id":"2","type":1},"flags":0}"#
        );
    }

    #[tokio::test]
    async fn forward_message_uses_discord_epoch_nonce_and_forwarding_context() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            let (head, len) = loop {
                let n = sock.read(&mut chunk).await.unwrap();
                buf.extend_from_slice(&chunk[..n]);
                if let Some(h) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..h]).into_owned();
                    let len = head
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if buf.len() >= h + 4 + len {
                        break (head, len);
                    }
                }
            };
            let start = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
            let body = buf[start..start + len].to_vec();
            let msg = r#"{"id":"99","channel_id":"7","content":"","author":{"id":"1","username":"me"},"timestamp":"2026-12-08T00:00:00+00:00","attachments":[]}"#;
            let resp = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{msg}", msg.len());
            sock.write_all(resp.as_bytes()).await.unwrap();
            (head, body)
        });
        let rest = RestClient::with_base(Some("t".into()), crate::ClientProperties::linux_desktop(), format!("http://{addr}"));
        let m = rest.forward_message(Snowflake(7), Snowflake(1), Snowflake(2), Some(Snowflake(3))).await.unwrap();
        assert_eq!(m.id, Snowflake(99));
        let (head, body) = server.await.unwrap();
        assert!(head.contains("eyJsb2NhdGlvbiI6ImZvcndhcmRpbmcifQ=="), "{head}");
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["mobile_network_type"], "unknown");
        let n: u64 = v["nonce"].as_str().unwrap().parse().unwrap();
        let ms = Snowflake(n).timestamp_ms();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        assert!(now.abs_diff(ms) < 5_000, "forward nonce timestamp drifted: {ms} vs {now}");
    }

    #[test]
    fn thread_and_reminder() {
        assert_eq!(thread_body("  hi ")["name"], "hi");
        assert_eq!(thread_body("")["name"], "New Thread");
        assert_eq!(thread_body(&"x".repeat(300))["name"].as_str().unwrap().len(), 100);
        let r = reminder_body(Snowflake(1), Snowflake(2), 60);
        assert_eq!(r["due_at"], "1970-01-01T00:01:00Z");
        assert_eq!(r["message_id"], "2");
        assert_eq!(saved_message_path(Snowflake(1), Snowflake(2)), "/users/@me/saved-messages/1/2");
    }

    #[test]
    fn reminders_parse() {
        let v: Value = serde_json::from_str(
            r#"{"results":[{"save_data":{"channel_id":"5","message_id":"6","due_at":"2026-01-01T00:00:00Z"}},{"save_data":{"type":0}}],
                "reminders":[{"channel_id":"7","message_id":"8","due_at":"x"}]}"#,
        )
        .unwrap();
        let r = parse_reminders(&v);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].message_id, Some(Snowflake(8)));
        assert_eq!(r[1].channel_id, Some(Snowflake(5)));
        assert_eq!(r[1].due_at, "2026-01-01T00:00:00Z");
    }

    #[test]
    fn reaction_paths() {
        assert_eq!(reactions_path(Snowflake(1), Snowflake(2), None), "/channels/1/messages/2/reactions");
        let e = ReactionEmoji { id: Some(Snowflake(9)), name: Some("cat".into()), animated: false };
        assert_eq!(reactions_path(Snowflake(1), Snowflake(2), Some(&e)), "/channels/1/messages/2/reactions/cat:9");
    }
}
