use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use phoenix_api::RestClient;
use phoenix_api::gateway::events as api_ready;
use phoenix_api::rest::science;
use serde_json::{Value, json};

const THROTTLE_PERIOD: Duration = Duration::from_secs(15 * 60);

struct State {
    token: Option<String>,
    user_id: u64,
    seq: u64,
    init_ms: u64,
    queue: Vec<Value>,
    drain_scheduled: bool,
    test_header_sent: bool,
    last_guild: Option<u64>,
    throttled: HashMap<String, Instant>,
}

pub struct ScienceSession {
    rest: RestClient,
    state: Mutex<State>,
    uuid: science::ClientUuid,
    heartbeat: Mutex<Option<tokio::task::AbortHandle>>,
}

pub fn apply_consents(consents: Option<&Value>) -> Option<bool> {
    let on = consents.and_then(science::usage_statistics_consented)?;
    science::set_usage_statistics(on);
    Some(on)
}

impl ScienceSession {
    pub fn start(rest: RestClient, ready: &api_ready::Ready) -> Arc<Self> {
        let had_consent = apply_consents(ready.consents.as_ref()).is_some();
        let this = Arc::new(Self {
            rest: rest.clone(),
            state: Mutex::new(State {
                token: ready.analytics_token.clone(),
                user_id: ready.user.id.0,
                seq: 0,
                init_ms: science::now_ms(),
                queue: Vec::new(),
                drain_scheduled: false,
                test_header_sent: false,
                last_guild: None,
                throttled: HashMap::new(),
            }),
            uuid: science::ClientUuid::new(),
            heartbeat: Mutex::new(None),
        });
        if !phoenix_api::rest::guard::agent_session() {
            if !had_consent {
                let r = rest;
                tokio::spawn(async move {
                    if let Ok(v) = r.get_consent().await {
                        apply_consents(Some(&v));
                    }
                });
            }
            let weak = Arc::downgrade(&this);
            let handle = tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(science::HEARTBEAT_INTERVAL_SECS));
                loop {
                    tick.tick().await;
                    let Some(s) = weak.upgrade() else { return };
                    s.track_heartbeat();
                }
            })
            .abort_handle();
            *this.heartbeat.lock() = Some(handle);
        }
        this
    }

    pub fn on_ready(&self, ready: &api_ready::Ready) {
        apply_consents(ready.consents.as_ref());
        let mut st = self.state.lock();
        if let Some(t) = &ready.analytics_token {
            st.token = Some(t.clone());
        }
        st.user_id = ready.user.id.0;
    }

    pub fn shutdown(&self) {
        if let Some(h) = self.heartbeat.lock().take() {
            h.abort();
        }
    }

    pub fn track_heartbeat(self: &Arc<Self>) {
        let init_ms = self.state.lock().init_ms;
        self.track("client_heartbeat", science::heartbeat_properties(init_ms, false, 0, false));
    }

    pub fn track_channel_opened(self: &Arc<Self>, channel_id: u64, channel_type: u8, guild_id: Option<u64>) {
        let mut props = json!({
            "channel_id": channel_id.to_string(),
            "channel_type": channel_type,
        });
        if let Some(g) = guild_id {
            props["guild_id"] = json!(g.to_string());
            props["selected_guild_id"] = json!(g.to_string());
        }
        self.track("channel_opened", props);
        if let Some(g) = guild_id {
            let changed = {
                let mut st = self.state.lock();
                if st.last_guild == Some(g) {
                    false
                } else {
                    st.last_guild = Some(g);
                    true
                }
            };
            if changed {
                self.track_throttled("guild_viewed", format!("guild_viewed:{g}"), THROTTLE_PERIOD, json!({ "guild_id": g.to_string() }));
            }
        }
    }

    pub fn track_ack(self: &Arc<Self>, channel_id: u64, guild_id: Option<u64>) {
        let mut props = json!({ "channel_id": channel_id.to_string() });
        if let Some(g) = guild_id {
            props["guild_id"] = json!(g.to_string());
        }
        self.track_throttled("ack_messages", format!("ack:{channel_id}"), THROTTLE_PERIOD, props);
    }

    fn track_throttled(self: &Arc<Self>, kind: &'static str, key: String, period: Duration, properties: Value) {
        let now = Instant::now();
        {
            let mut st = self.state.lock();
            if st.throttled.get(&key).is_some_and(|until| *until > now) {
                return;
            }
            st.throttled.insert(key, now + period);
        }
        self.track(kind, properties);
    }

    pub fn track(self: &Arc<Self>, kind: &'static str, properties: Value) {
        if !science::enabled() {
            return;
        }
        let session = self.rest.properties().client_heartbeat_session_id.clone();
        let schedule = {
            let mut st = self.state.lock();
            if st.token.is_none() {
                return;
            }
            st.seq += 1;
            let seq = st.seq;
            let client_uuid = self.uuid.generate(st.user_id);
            let ev = science::event_with_meta(kind, &session, seq, Some(&client_uuid), properties, science::now_ms());
            st.queue.push(ev);
            if st.queue.len() > science::MAX_QUEUE {
                let drop_n = st.queue.len() - science::MAX_QUEUE;
                st.queue.drain(..drop_n);
            }
            if st.drain_scheduled {
                false
            } else {
                st.drain_scheduled = true;
                true
            }
        };
        if schedule {
            let weak = Arc::downgrade(self);
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(science::DRAIN_TIMEOUT_MS)).await;
                let Some(s) = weak.upgrade() else { return };
                s.flush().await;
            });
        }
    }

    async fn flush(&self) {
        let (token, events, send_test_header) = {
            let mut st = self.state.lock();
            st.drain_scheduled = false;
            if st.queue.is_empty() || !science::enabled() {
                st.queue.clear();
                return;
            }
            let Some(token) = st.token.clone() else {
                return;
            };
            let events = std::mem::take(&mut st.queue);
            let first = !st.test_header_sent;
            if first {
                st.test_header_sent = true;
            }
            (token, events, first)
        };
        let mut extra = Vec::new();
        if send_test_header {
            extra.push((science::SCIENCE_TEST_HEADER, science::science_test_id()));
        }
        if let Err(e) = self.rest.track_with_headers(Some(&token), events, &extra).await {
            tracing::debug!(error = %e, "science batch flush failed");
        }
    }
}

impl Drop for ScienceSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_consents_reads_usage_statistics() {
        assert_eq!(apply_consents(None), None);
        assert_eq!(apply_consents(Some(&json!({}))), None);
        assert_eq!(science::usage_statistics_consented(&json!({"usage_statistics": {"consented": true}})), Some(true));
        assert_eq!(science::usage_statistics_consented(&json!({"usage_statistics": {"consented": false}})), Some(false));
    }

    #[test]
    fn disabled_science_drops_events_without_queuing() {
        let rest = RestClient::with_base(Some("t".into()), phoenix_api::ClientProperties::linux_desktop(), "http://127.0.0.1:9");
        let ready = api_ready::Ready {
            analytics_token: Some("tok".into()),
            ..Default::default()
        };
        let s = Arc::new(ScienceSession {
            rest,
            state: Mutex::new(State {
                token: ready.analytics_token,
                user_id: 42,
                seq: 0,
                init_ms: 100,
                queue: Vec::new(),
                drain_scheduled: false,
                test_header_sent: false,
                last_guild: None,
                throttled: HashMap::new(),
            }),
            uuid: science::ClientUuid::with_parts(1, 100),
            heartbeat: Mutex::new(None),
        });
        assert!(!science::enabled());
        s.track_channel_opened(10, 0, Some(20));
        s.track_ack(10, Some(20));
        assert!(s.state.lock().queue.is_empty());
    }
}
