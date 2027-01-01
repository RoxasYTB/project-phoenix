use reqwest::Method;
use serde_json::Value;

use super::RestClient;
use crate::error::Result;

pub const ANNOUNCEMENT_COMPOSER: &str = "2026-02-announcement-composer";
pub const SOUNDBOARD_NEW_SOUNDS_BADGE: &str = "2026-10-soundboard-new-sounds-badge";
pub const A11Y_TARGET_SIZE: &str = "2026-09-a11y-chassis-target-size";
pub const NOTIFY_FRIENDS_ON_CUSTOM_STATUS: &str = "2026-11-notify-friends-on-custom-status-update";
pub const GIFT_CARDS_MARKETING: &str = "2026-10-gift-cards-in-app-marketing";
pub const SINGLE_SKU_WIDE_HEADER: &str = "2026-10-slayer-storefront-single-sku-wide-header";

pub const AGE_GATE_INVITE: &str = "2026-08-tiny-bronco";
pub const GUEST_VOICE_INVITES: &str = "2023-02_guest_voice_invites";

pub fn murmur3(key: &str) -> u32 {
    let data = key.as_bytes();
    let (c1, c2) = (0xcc9e_2d51u32, 0x1b87_3593u32);
    let mut h = 0u32;
    let (chunks, tail) = data.as_chunks::<4>();
    for c in chunks {
        let k = u32::from_le_bytes(*c).wrapping_mul(c1).rotate_left(15).wrapping_mul(c2);
        h = (h ^ k).rotate_left(13).wrapping_mul(5).wrapping_add(0xe654_6b64);
    }
    let mut k = 0u32;
    for (i, b) in tail.iter().enumerate() {
        k ^= u32::from(*b) << (8 * i);
    }
    if !tail.is_empty() {
        h ^= k.wrapping_mul(c1).rotate_left(15).wrapping_mul(c2);
    }
    h ^= data.len() as u32;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

pub fn assignments(v: &Value) -> Vec<(u32, i64)> {
    v.get("assignments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let a = a.as_array()?;
            let hash = u32::try_from(a.first()?.as_u64()?).ok()?;
            Some((hash, a.get(2)?.as_i64()?))
        })
        .collect()
}

pub fn apex_assignments(v: &Value) -> Vec<(u32, i64)> {
    v.get("assignments")
        .and_then(|a| a.get("1"))
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|units| units.values())
        .filter_map(|u| u.get("assignments").and_then(Value::as_array))
        .flatten()
        .filter_map(|a| {
            let a = a.as_array()?;
            let hash = u32::try_from(a.first()?.as_u64()?).ok()?;
            Some((hash, a.get(1)?.as_i64()?))
        })
        .collect()
}

static APEX: std::sync::RwLock<Vec<(u32, i64)>> = std::sync::RwLock::new(Vec::new());

pub fn set_apex(v: Option<&Value>) {
    let list = v.map(apex_assignments).unwrap_or_default();
    if let Ok(mut a) = APEX.write() {
        *a = list;
    }
}

pub fn apex() -> Vec<(u32, i64)> {
    APEX.read().map(|a| a.clone()).unwrap_or_default()
}

pub fn bucket(list: &[(u32, i64)], name: &str) -> i64 {
    let h = murmur3(name);
    list.iter().find(|(x, _)| *x == h).map_or(0, |(_, b)| *b)
}

pub struct GuildTraits<'a> {
    pub id: u64,
    pub features: &'a [String],
    pub member_count: Option<u32>,
}

static GUILD: std::sync::RwLock<Value> = std::sync::RwLock::new(Value::Null);

pub fn set_guild(v: Option<&Value>) {
    if let Ok(mut g) = GUILD.write() {
        *g = v.cloned().unwrap_or_default();
    }
}

pub fn guild_experiment(name: &str, guild: &GuildTraits) -> i64 {
    GUILD.read().map_or(0, |g| guild_bucket(&g, name, guild))
}

pub fn guild_bucket(list: &Value, name: &str, guild: &GuildTraits) -> i64 {
    guild_descriptor(list, murmur3(name), name, guild, 0).unwrap_or(0)
}

fn guild_descriptor(list: &Value, hash: u32, name: &str, guild: &GuildTraits, depth: u8) -> Option<i64> {
    let entry = list.as_array()?.iter().filter_map(Value::as_array).find(|e| e.first().and_then(Value::as_u64) == Some(u64::from(hash)))?;
    let forced = items(entry.get(4)).find(|o| items(o.get("k")).any(|k| snowflake(k) == Some(guild.id)));
    if let Some(bucket) = forced.and_then(|o| o.get("b")?.as_i64()) {
        return (bucket != -1).then_some(bucket);
    }
    let key = entry.get(1).and_then(Value::as_str).unwrap_or(name);
    let position = u64::from(murmur3(&format!("{key}:{}", guild.id)) % 10_000);
    if let Some(bucket) = items(entry.get(5)).find_map(|p| population_bucket(p, guild, position)) {
        return Some(bucket);
    }
    let bucket = population_bucket(entry.get(3)?, guild, position)?;
    let holdout = entry.get(6).and_then(Value::as_str).filter(|h| *h != name && depth == 0);
    if let (Some(holdout), Some(control)) = (holdout, entry.get(7).and_then(Value::as_i64))
        && guild_descriptor(list, murmur3(holdout), holdout, guild, depth + 1) == Some(control)
    {
        return None;
    }
    Some(bucket)
}

fn items(v: Option<&Value>) -> impl Iterator<Item = &Value> {
    v.and_then(Value::as_array).into_iter().flatten()
}

fn snowflake(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

fn population_bucket(populations: &Value, guild: &GuildTraits, position: u64) -> Option<i64> {
    let population = items(Some(populations)).find(|p| items(p.get(1)).all(|f| filter_passes(f, guild)))?;
    let inside = |range: &Value| {
        range.get("s").and_then(Value::as_u64).is_some_and(|s| position >= s) && range.get("e").and_then(Value::as_u64).is_some_and(|e| position < e)
    };
    let bucket = items(population.get(0))
        .find(|rollout| items(rollout.get(1)).any(inside))
        .and_then(|rollout| rollout.get(0)?.as_i64())
        .unwrap_or(0);
    (bucket != -1).then_some(bucket)
}

fn filter_passes(filter: &Value, guild: &GuildTraits) -> bool {
    let kind = filter.get(0).and_then(Value::as_u64);
    let is = |name: &str| kind == Some(u64::from(murmur3(name)));
    let arg = |name: &str| items(filter.get(1)).find(|a| a.get(0).and_then(Value::as_u64) == Some(u64::from(murmur3(name)))).and_then(|a| a.get(1));
    let first = || filter.get(1).and_then(|a| a.get(0)).and_then(|a| a.get(1));
    let within = |v: u64| arg("min_id").and_then(snowflake).is_none_or(|min| v >= min) && arg("max_id").and_then(snowflake).is_none_or(|max| v <= max);
    if is("guild_ids") {
        items(arg("guild_ids")).any(|k| snowflake(k) == Some(guild.id))
    } else if is("guild_id_range") {
        within(guild.id)
    } else if is("guild_age_range_days") {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        within(now.saturating_sub((guild.id >> 22) + 1_420_070_400_000) / 86_400_000)
    } else if is("guild_member_count_range") {
        guild.member_count.is_some_and(|n| within(u64::from(n)))
    } else if is("guild_has_feature") {
        items(first()).filter_map(Value::as_str).any(|f| guild.features.iter().any(|g| g == f))
    } else if is("guild_in_range_by_hash") {
        let key = arg("hash_key").and_then(Value::as_str).unwrap_or_default();
        let target = arg("target").and_then(snowflake).unwrap_or(0);
        u64::from(murmur3(&format!("{key}:{}", guild.id))) * 2 % 10_000 < target
    } else {
        false
    }
}

pub const PATH: &str = "/experiments?with_guild_experiments=true";

impl RestClient {
    pub fn experiments_context(&self) -> Vec<(&'static str, String)> {
        let route = super::context::route_location(&self.referer_route());
        super::context::location(Some(&route))
    }

    pub async fn fetch_experiments(&self) -> Result<Value> {
        self.inner
            .experiments
            .get_or_try_init(|| async { self.request_json_with(Method::GET, PATH, None, &self.experiments_context()).await })
            .await
            .cloned()
    }

    pub async fn user_experiments(&self) -> Result<Vec<(u32, i64)>> {
        let mut out = apex();
        match self.fetch_experiments().await {
            Ok(v) => {
                set_guild(v.get("guild_experiments"));
                out.extend(assignments(&v));
            }
            Err(e) if out.is_empty() => return Err(e),
            Err(_) => {}
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn serve(listener: &tokio::net::TcpListener, body: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = sock.read(&mut chunk).await.unwrap();
            assert!(n > 0);
            buf.extend_from_slice(&chunk[..n]);
        }
        let resp = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
        sock.write_all(resp.as_bytes()).await.unwrap();
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[tokio::test]
    async fn experiments_request_matches_the_client_template() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { serve(&listener, r#"{"fingerprint":null,"assignments":[[5,0,1,-1,0]]}"#).await });
        let rest = RestClient::with_base(Some("t".into()), crate::ClientProperties::linux_desktop(), format!("http://{addr}"));
        rest.set_referer_route("/channels/@me/42");
        let first = rest.user_experiments().await.unwrap();
        let again = rest.user_experiments().await.unwrap();
        assert_eq!(first, again);
        let head = server.await.unwrap();
        assert!(head.starts_with("GET /experiments?with_guild_experiments=true HTTP/1.1\r\n"), "{head}");
        let lower = head.to_ascii_lowercase();
        assert!(lower.contains("x-context-properties: ") && head.contains(": eyJsb2NhdGlvbiI6Ii9jaGFubmVscy9AbWUvNDIifQ==\r\n"), "{head}");
        assert!(lower.contains("referer: https://discord.com/channels/@me/42\r\n"), "{head}");
        assert!(lower.contains("x-super-properties: "));
    }

    #[test]
    fn logged_out_context_is_the_login_location() {
        let rest = RestClient::unauthenticated(crate::ClientProperties::linux_desktop());
        assert_eq!(rest.referer_route(), "/login");
        assert_eq!(rest.experiments_context(), [("x-context-properties", "eyJsb2NhdGlvbiI6IkxvZ2luIn0=".to_owned())]);
    }

    #[test]
    fn apex_assignments_read_the_user_unit_variant() {
        let v = serde_json::json!({"assignments": {"1": {"42": {"evaluation_id": "x", "assignments": [[3012809029u64, 1, 0, 2], [2094783262u64, 1, 2, 1], [7, 0, 0, 3]]}}, "2": {"9": {"assignments": [[5, 1, 0, 1]]}}}});
        let list = apex_assignments(&v);
        assert_eq!(list, vec![(3_012_809_029, 1), (2_094_783_262, 1), (7, 0)]);
        assert_eq!(murmur3(A11Y_TARGET_SIZE), 3_012_809_029);
        assert_eq!(murmur3(SOUNDBOARD_NEW_SOUNDS_BADGE), 2_094_783_262);
        assert_eq!(bucket(&list, A11Y_TARGET_SIZE), 1);
    }

    #[test]
    fn hash_matches_the_client_murmur3() {
        assert_eq!(murmur3(ANNOUNCEMENT_COMPOSER), 2_988_495_041);
        assert_eq!(murmur3(""), 0);
    }

    #[test]
    fn assignments_read_hash_and_bucket() {
        let v: Value = serde_json::from_str(r#"{"assignments":[[3013881204,5,11,-1,1,4765,0,0,null],[2988495041,1,1,-1,0,10,0,0]]}"#).unwrap();
        let list = assignments(&v);
        assert_eq!(list, vec![(3_013_881_204, 11), (2_988_495_041, 1)]);
        assert_eq!(bucket(&list, ANNOUNCEMENT_COMPOSER), 1);
        assert_eq!(bucket(&list[..1], ANNOUNCEMENT_COMPOSER), 0);
    }

    #[test]
    fn guild_experiments_follow_overrides_filters_and_rollouts() {
        let h = |s: &str| murmur3(s);
        let features = vec!["COMMUNITY".to_owned()];
        let guild = GuildTraits { id: 100, features: &features, member_count: Some(50) };
        let entry = |populations: Value, overrides: Value| serde_json::json!([[h(GUEST_VOICE_INVITES), null, 0, populations, overrides, [], null, null, 0, 0]]);
        let all = serde_json::json!([[[1, [{"s": 0, "e": 10000}]]], []]);
        let bucket = |list: &Value| guild_bucket(list, GUEST_VOICE_INVITES, &guild);
        assert_eq!(bucket(&Value::Null), 0);
        assert_eq!(bucket(&entry(serde_json::json!([all]), serde_json::json!([]))), 1);
        assert_eq!(bucket(&entry(serde_json::json!([all]), serde_json::json!([{"b": -1, "k": ["100"]}]))), 0);
        assert_eq!(bucket(&entry(serde_json::json!([]), serde_json::json!([{"b": 1, "k": ["100"]}]))), 1);
        let need = |feature: &str| serde_json::json!([[[[1, [{"s": 0, "e": 10000}]]], [[h("guild_has_feature"), [[h("guild_features"), [feature]]]]]]]);
        assert_eq!(bucket(&entry(need("COMMUNITY"), serde_json::json!([]))), 1);
        assert_eq!(bucket(&entry(need("PARTNERED"), serde_json::json!([]))), 0);
        let members = |min: u64| serde_json::json!([[[[1, [{"s": 0, "e": 10000}]]], [[h("guild_member_count_range"), [[h("min_id"), min], [h("max_id"), null]]]]]]);
        assert_eq!(bucket(&entry(members(10), serde_json::json!([]))), 1);
        assert_eq!(bucket(&entry(members(100), serde_json::json!([]))), 0);
        for unknown in ["guild_hub_types", "guild_has_vanity_url", "guild_filter_from_the_future"] {
            let filtered = serde_json::json!([[[[1, [{"s": 0, "e": 10000}]]], [[h(unknown), [[h(unknown), true]]]]]]);
            assert_eq!(bucket(&entry(filtered, serde_json::json!([]))), 0, "{unknown}");
        }
    }
}
