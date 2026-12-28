use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use reqwest::Method;
use serde_json::{Value, json};

use super::{Body, RestClient};
use crate::error::Result;

pub const HEARTBEAT_INTERVAL_SECS: u64 = 15 * 60;
pub const HEARTBEAT_VERSION: u32 = 31;
pub const DRAIN_TIMEOUT_MS: u64 = 1500;
pub const MAX_QUEUE: usize = 10_000;
pub const SCIENCE_TEST_HEADER: &str = "x-science-test";

static RELEASED: AtomicBool = AtomicBool::new(false);
static USAGE_STATISTICS: AtomicBool = AtomicBool::new(false);

pub fn permitted(released: bool, usage_statistics: bool, agent: bool) -> bool {
    released && usage_statistics && !agent
}

pub fn set_released(on: bool) {
    RELEASED.store(on, Ordering::SeqCst);
}

pub fn set_usage_statistics(on: bool) {
    USAGE_STATISTICS.store(on, Ordering::SeqCst);
}

pub fn usage_statistics() -> bool {
    USAGE_STATISTICS.load(Ordering::SeqCst)
}

pub fn enabled() -> bool {
    permitted(RELEASED.load(Ordering::SeqCst), USAGE_STATISTICS.load(Ordering::SeqCst), super::guard::agent_session())
}

pub fn usage_statistics_consented(consents: &Value) -> Option<bool> {
    consents.get("usage_statistics")?.get("consented")?.as_bool()
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or_default()
}

pub fn science_test_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub struct ClientUuid {
    random_prefix: u32,
    creation_time_ms: u64,
    sequence: AtomicU32,
}

impl ClientUuid {
    pub fn new() -> Self {
        let bytes = *uuid::Uuid::new_v4().as_bytes();
        let random_prefix = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        Self::with_parts(random_prefix, now_ms())
    }

    pub fn with_parts(random_prefix: u32, creation_time_ms: u64) -> Self {
        Self { random_prefix, creation_time_ms, sequence: AtomicU32::new(0) }
    }

    pub fn generate(&self, user_id: u64) -> String {
        let seq = self.sequence.fetch_add(1, Ordering::Relaxed);
        let mut buf = [0u8; 24];
        buf[0..4].copy_from_slice(&(user_id as u32).to_le_bytes());
        buf[4..8].copy_from_slice(&((user_id >> 32) as u32).to_le_bytes());
        buf[8..12].copy_from_slice(&self.random_prefix.to_le_bytes());
        buf[12..16].copy_from_slice(&(self.creation_time_ms as u32).to_le_bytes());
        buf[16..20].copy_from_slice(&((self.creation_time_ms >> 32) as u32).to_le_bytes());
        buf[20..24].copy_from_slice(&seq.to_le_bytes());
        base64::engine::general_purpose::STANDARD.encode(buf)
    }
}

impl Default for ClientUuid {
    fn default() -> Self {
        Self::new()
    }
}

pub fn heartbeat_properties(init_ms: u64, idle: bool, idle_duration_ms: u64, afk: bool) -> Value {
    json!({
        "client_heartbeat_initialization_timestamp": init_ms,
        "client_heartbeat_version": HEARTBEAT_VERSION,
        "is_idle": idle,
        "idle_duration_ms": idle_duration_ms,
        "is_afk": afk,
        "is_system_suspended": false,
        "is_system_locked": false,
    })
}

pub fn event(kind: &str, heartbeat_session: &str, mut properties: Value, at_ms: u64) -> Value {
    if let Some(m) = properties.as_object_mut() {
        m.insert("client_track_timestamp".into(), at_ms.into());
        m.insert("client_heartbeat_session_id".into(), heartbeat_session.into());
    }
    json!({ "type": kind, "properties": properties })
}

pub fn event_with_meta(
    kind: &str,
    heartbeat_session: &str,
    seq: u64,
    client_uuid: Option<&str>,
    mut properties: Value,
    at_ms: u64,
) -> Value {
    if let Some(m) = properties.as_object_mut() {
        m.insert("client_track_timestamp".into(), at_ms.into());
        m.insert("client_heartbeat_session_id".into(), heartbeat_session.into());
        m.insert("event_sequence_number".into(), seq.into());
        if let Some(u) = client_uuid {
            m.insert("client_uuid".into(), u.into());
        }
    }
    json!({ "type": kind, "properties": properties })
}

pub fn batch(analytics_token: Option<&str>, events: Vec<Value>, sent_ms: u64) -> Value {
    let events: Vec<Value> = events
        .into_iter()
        .map(|mut e| {
            if let Some(p) = e.get_mut("properties").and_then(Value::as_object_mut) {
                p.insert("client_send_timestamp".into(), sent_ms.into());
            }
            e
        })
        .collect();
    match analytics_token {
        Some(t) => json!({ "token": t, "events": events }),
        None => json!({ "events": events }),
    }
}

impl RestClient {
    pub async fn track(&self, analytics_token: Option<&str>, events: Vec<Value>) -> Result<bool> {
        self.track_with_headers(analytics_token, events, &[]).await
    }

    pub async fn track_with_headers(
        &self,
        analytics_token: Option<&str>,
        events: Vec<Value>,
        extra: &[(&'static str, String)],
    ) -> Result<bool> {
        if !enabled() || events.is_empty() {
            return Ok(false);
        }
        let body = batch(analytics_token, events, now_ms());
        self.raw_with(Method::POST, "/science", Body::Json(body), 0, extra).await.map(|_| true)
    }

    pub async fn track_heartbeat(&self, analytics_token: Option<&str>) -> Result<bool> {
        let session = self.properties().client_heartbeat_session_id.clone();
        let now = now_ms();
        self.track(analytics_token, vec![event("client_heartbeat", &session, heartbeat_properties(now, false, 0, false), now)]).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn science_needs_release_consent_and_no_agent() {
        assert!(permitted(true, true, false));
        assert!(!permitted(false, true, false));
        assert!(!permitted(true, false, false));
        assert!(!permitted(true, true, true));
        assert!(!enabled());
    }

    #[test]
    fn batches_carry_the_token_and_timestamps() {
        let e = event("client_heartbeat", "hs", json!({}), 10);
        let b = batch(Some("tok"), vec![e], 20);
        assert_eq!(b["token"], "tok");
        assert_eq!(b["events"][0]["type"], "client_heartbeat");
        assert_eq!(b["events"][0]["properties"]["client_track_timestamp"], 10);
        assert_eq!(b["events"][0]["properties"]["client_send_timestamp"], 20);
        assert_eq!(b["events"][0]["properties"]["client_heartbeat_session_id"], "hs");
        assert!(batch(None, vec![], 0).get("token").is_none());
    }

    #[test]
    fn client_uuid_matches_24_byte_little_endian_layout() {
        let ids = ClientUuid::with_parts(0x1122_3344, 0x0195_0000_0000_0001);
        let uid: u64 = 0x0102_0304_0506_0708;
        let first = ids.generate(uid);
        let second = ids.generate(uid);
        let raw0 = base64::engine::general_purpose::STANDARD.decode(&first).unwrap();
        let raw1 = base64::engine::general_purpose::STANDARD.decode(&second).unwrap();
        assert_eq!(raw0.len(), 24);
        assert_eq!(u32::from_le_bytes(raw0[0..4].try_into().unwrap()), 0x0506_0708);
        assert_eq!(u32::from_le_bytes(raw0[4..8].try_into().unwrap()), 0x0102_0304);
        assert_eq!(u32::from_le_bytes(raw0[8..12].try_into().unwrap()), 0x1122_3344);
        assert_eq!(u32::from_le_bytes(raw0[12..16].try_into().unwrap()), 0x0000_0001);
        assert_eq!(u32::from_le_bytes(raw0[16..20].try_into().unwrap()), 0x0195_0000);
        assert_eq!(u32::from_le_bytes(raw0[20..24].try_into().unwrap()), 0);
        assert_eq!(u32::from_le_bytes(raw1[20..24].try_into().unwrap()), 1);
    }

    #[test]
    fn event_meta_and_consent_helpers() {
        assert_eq!(usage_statistics_consented(&json!({"usage_statistics": {"consented": true}})), Some(true));
        assert_eq!(usage_statistics_consented(&json!({"usage_statistics": {"consented": false}})), Some(false));
        assert_eq!(usage_statistics_consented(&json!({})), None);
        let hp = heartbeat_properties(100, false, 0, false);
        assert_eq!(hp["client_heartbeat_initialization_timestamp"], 100);
        assert_eq!(hp["client_heartbeat_version"], 31);
        assert_eq!(hp["is_idle"], false);
        let e = event_with_meta("channel_opened", "hs", 7, Some("uuid=="), json!({"channel_id": "42"}), 123);
        assert_eq!(e["type"], "channel_opened");
        assert_eq!(e["properties"]["event_sequence_number"], 7);
        assert_eq!(e["properties"]["client_uuid"], "uuid==");
        assert_eq!(e["properties"]["channel_id"], "42");
        assert_eq!(e["properties"]["client_track_timestamp"], 123);
    }
}
