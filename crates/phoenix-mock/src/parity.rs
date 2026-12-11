use std::collections::HashMap;

use phoenix_model::{Channel, Guild, Id, Member, Message, Presence, Reaction, Role, User, acronym};
use phoenix_backend::types::synced::SyncedSettings;
use serde_json::Value;

pub const ENV: &str = "PHX_MOCK_PARITY";

pub fn load() -> Option<&'static Value> {
    static DATA: std::sync::OnceLock<Option<Value>> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        let path = std::env::var_os(ENV)?;
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    })
    .as_ref()
}

pub fn shop(key: &str) -> Value {
    load()
        .and_then(|d| d.get("shop")?.get(key)?.as_str().map(str::to_owned))
        .and_then(|path| serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok())
        .unwrap_or(Value::Null)
}

pub fn guild_permissions(guild: Id) -> u64 {
    load().filter(|_| guild == crate::PARITY_GUILD).and_then(|d| d.get("permissions")).and_then(Value::as_u64).unwrap_or(0)
}

pub const CHANNEL: Id = Id(1006);
pub const EMOJI_MESSAGE: Id = Id(19_000_001);
pub const LINK_MESSAGE: Id = Id(19_000_002);

pub fn messages(channel: Id, ts: i64) -> Vec<Message> {
    if channel != CHANNEL || load().is_none() {
        return Vec::new();
    }
    let at = |id: Id, k: i64, content: &str| Message { id, channel, author: Id(2), timestamp: ts + k * 60, content: content.to_owned().into(), ..Default::default() };
    let mut link = at(LINK_MESSAGE, 2, "https://discord.com");
    link.reactions.push(Reaction { emoji: "👍".into(), count: 2, ..Default::default() });
    vec![at(EMOJI_MESSAGE, 1, "wow <:Keo_Wow:1144000000000000001>"), link]
}

fn strs(v: &Value, key: &str) -> Vec<String> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

pub fn apply(data: &Value, users: &mut [User], guilds: &mut [Guild], channels: &mut [Channel], roles: &mut [(Id, Vec<Role>)], settings: &mut SyncedSettings) {
    settings.developer_mode = data.get("developer_mode").and_then(Value::as_bool).unwrap_or(true);
    let unread: Vec<u64> = data.get("unread").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
    for c in channels.iter_mut().filter(|c| unread.contains(&c.id.0)) {
        c.unread = true;
    }
    for (g, name) in guilds.iter_mut().zip(strs(data, "guilds")) {
        g.acronym = acronym(&name);
        g.name = name.into();
    }
    if let Some(map) = data.get("channels").and_then(Value::as_object) {
        for c in channels.iter_mut() {
            if let Some(n) = map.get(c.name.as_ref()).and_then(Value::as_str) {
                c.name = n.to_owned().into();
            }
        }
    }
    if let Some(list) = data.get("users").and_then(Value::as_array) {
        for (u, p) in users.iter_mut().skip(1).zip(list) {
            if let Some(d) = p.get("display").and_then(Value::as_str) {
                u.display_name = d.to_owned().into();
            }
            if let Some(n) = p.get("name").and_then(Value::as_str) {
                u.name = n.to_owned().into();
            }
        }
    }
    let names = strs(data, "roles");
    if names.is_empty() {
        return;
    }
    if let Some((gid, list)) = roles.first_mut() {
        let top = names.len() as i32;
        let mut out = Vec::with_capacity(names.len());
        for (k, name) in names.into_iter().enumerate() {
            let mut r = list.get(k).cloned().unwrap_or_else(|| Role { id: Id(gid.0 * 1000 + k as u64), name: Default::default(), color: None, position: 0, hoist: false, icon: None, managed: false, connection: false });
            r.name = name.into();
            r.position = top - k as i32;
            out.push(r);
        }
        *list = out;
    }
}

pub fn member_groups(data: &Value, users: &mut [User], roles: &mut [(Id, Vec<Role>)], members: &mut HashMap<Id, Vec<Member>>) {
    let Some(groups) = data.get("member_groups").and_then(Value::as_array).filter(|g| !g.is_empty()) else { return };
    let Some((gid, list)) = roles.iter_mut().find(|(g, _)| *g == crate::PARITY_GUILD) else { return };
    let Some(ms) = members.get_mut(gid) else { return };
    let top = groups.len() as i32 + list.len() as i32;
    let mut placed: Vec<(Id, Id)> = Vec::new();
    let mut next = 1;
    for (k, g) in groups.iter().enumerate() {
        let name = g.get("role").and_then(Value::as_str).unwrap_or_default();
        let ix = list.iter().position(|r| r.name.as_ref() == name).unwrap_or_else(|| {
            list.push(Role { id: Id(gid.0 * 1000 + 500 + k as u64), name: name.to_owned().into(), color: None, position: 0, hoist: true, icon: None, managed: false, connection: false });
            list.len() - 1
        });
        list[ix].hoist = true;
        list[ix].position = top - k as i32;
        let role = list[ix].id;
        for who in strs(g, "members") {
            let found = users.iter().position(|u| u.display_name.as_ref() == who && !placed.iter().any(|(id, _)| *id == u.id));
            let free = |k: usize| users[k].id != crate::ME && !placed.iter().any(|(id, _)| *id == users[k].id);
            let spare = (next..users.len()).find(|&k| free(k));
            let Some(u) = found.or(spare) else { break };
            if found.is_none() {
                next = u + 1;
            }
            users[u].display_name = who.into();
            placed.push((users[u].id, role));
        }
    }
    let mut rest = top - groups.len() as i32;
    for r in list.iter_mut().filter(|r| !groups.iter().any(|g| g.get("role").and_then(Value::as_str) == Some(r.name.as_ref()))) {
        r.hoist = false;
        r.position = rest.max(1);
        rest -= 1;
    }
    let order: Vec<Id> = placed.iter().map(|(u, _)| *u).collect();
    for m in ms.iter_mut() {
        match placed.iter().find(|(u, _)| *u == m.user) {
            Some((_, role)) => {
                m.roles = vec![*role];
                m.presence = Presence::Online;
            }
            None => {
                m.roles.clear();
                if m.user != crate::ME {
                    m.presence = Presence::Offline;
                }
            }
        }
    }
    ms.sort_by_key(|m| order.iter().position(|u| *u == m.user).unwrap_or(usize::MAX));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parity_names_replace_the_demo_ones() {
        let mut b = crate::MockBackend::new();
        let data = serde_json::json!({"guilds": ["Aperture"], "channels": {"general": "discussion"}, "users": [{"display": "Fox"}], "roles": ["A", "B", "C", "D"], "unread": [1006]});
        let inner = std::sync::Arc::get_mut(&mut b.inner).unwrap().get_mut().unwrap();
        apply(&data, &mut inner.users, &mut inner.guilds, &mut inner.channels, &mut inner.roles, &mut inner.settings);
        assert!(inner.settings.developer_mode);
        assert!(inner.channels.iter().any(|c| c.id == Id(1006) && c.unread));
        assert_eq!(inner.guilds[0].name.as_ref(), "Aperture");
        assert!(inner.channels.iter().any(|c| c.name.as_ref() == "discussion"));
        assert_eq!(inner.users[1].display_name.as_ref(), "Fox");
        let r = &inner.roles[0].1;
        assert_eq!(r.iter().map(|r| r.name.as_ref()).collect::<Vec<_>>(), ["A", "B", "C", "D"]);
        assert_eq!(r[0].position, 4);
        assert_eq!(r[0].id, Id(1001));
    }

    #[test]
    fn parity_member_groups_follow_the_dump_order() {
        let mut b = crate::MockBackend::new();
        let data = serde_json::json!({"member_groups": [{"role": "Lead", "members": ["Ann", "Bob"]}, {"role": "Art", "members": ["Cy"]}]});
        let inner = std::sync::Arc::get_mut(&mut b.inner).unwrap().get_mut().unwrap();
        member_groups(&data, &mut inner.users, &mut inner.roles, &mut inner.members);
        let roles = &inner.roles.iter().find(|(g, _)| *g == crate::PARITY_GUILD).unwrap().1;
        let role = |n: &str| roles.iter().find(|r| r.name.as_ref() == n).unwrap().clone();
        let (lead, art) = (role("Lead"), role("Art"));
        assert!(lead.hoist && art.hoist && lead.position > art.position);
        assert!(roles.iter().filter(|r| r.id != lead.id && r.id != art.id).all(|r| !r.hoist && r.position < art.position));
        let ms = &inner.members[&crate::PARITY_GUILD];
        let name = |m: &Member| inner.users.iter().find(|u| u.id == m.user).unwrap().display_name.to_string();
        assert_eq!(ms[..3].iter().map(name).collect::<Vec<_>>(), ["Ann", "Bob", "Cy"]);
        assert_eq!(ms[0].roles, [lead.id]);
        assert_eq!(ms[2].roles, [art.id]);
        assert!(ms[3..].iter().all(|m| m.roles.is_empty()));
        assert!(ms.iter().all(|m| m.user != crate::ME || m.presence == Presence::Online));
    }

    #[test]
    fn parity_messages_stay_out_of_other_channels() {
        assert!(messages(Id(1003), 0).is_empty());
    }
}
