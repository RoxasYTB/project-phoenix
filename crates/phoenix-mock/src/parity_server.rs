use std::collections::HashMap;

use phoenix_backend::backend::ReadyData;
use phoenix_backend::types::notify_prefs::NotifyPrefs;
use phoenix_backend::types::commands::SlashCommand;
use phoenix_backend::types::presence::{Activity, ActivityKind, Profile};
use phoenix_model::{Channel, ChannelKind, Guild, Id, ImageRef, Member, Message, Presence, Role, User, acronym};
use serde_json::Value;

fn server() -> Option<&'static Value> {
    crate::parity::load()?.get("server")
}

pub fn loaded() -> bool {
    server().is_some()
}

fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

fn num(v: &Value, key: &str) -> Option<u64> {
    v.get(key).and_then(|x| x.as_u64().or_else(|| x.as_str()?.parse().ok()))
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn presence(v: &Value) -> Presence {
    match v.get("presence").and_then(Value::as_str) {
        Some("online") => Presence::Online,
        Some("idle") => Presence::Idle,
        Some("dnd") => Presence::Dnd,
        _ => Presence::Offline,
    }
}

fn api_user(v: &Value) -> Option<User> {
    serde_json::from_value::<phoenix_api::models::User>(v.clone()).ok().map(|u| phoenix_discord::convert::user(&u))
}

fn users_from(data: &Value, me: &User) -> Vec<User> {
    let mut users: Vec<User> = list(data, "users").filter_map(api_user).collect();
    let mine = users.iter().position(|u| u.id == crate::ME).map(|k| users.remove(k));
    users.insert(0, mine.unwrap_or_else(|| me.clone()));
    users
}

fn guilds_from(data: &Value, template: &Guild) -> Vec<Guild> {
    list(data, "guilds")
        .enumerate()
        .map(|(k, g)| {
            let name = text(g, "name").unwrap_or_default();
            let mut out = template.clone();
            out.id = Id(crate::PARITY_GUILD.0 + k as u64);
            out.acronym = acronym(&name);
            out.name = name.into();
            out.icon = text(g, "icon").map_or(ImageRef::Default(0), |u| ImageRef::Url(u.into()));
            out.owner = num(g, "owner").map(Id);
            out.rules_channel = num(g, "rules_channel").map(Id);
            out.unread = flag(g, "unread");
            out.mentions = num(g, "mentions").unwrap_or(0) as u32;
            out.boosts = 0;
            out.boost_tier = 0;
            out.banner_color = None;
            out.community = list(g, "features").any(|f| f.as_str() == Some("COMMUNITY"));
            out.discoverable = false;
            out
        })
        .collect()
}

fn channel(c: &Value, guild: Option<Id>, position: i32) -> Option<Channel> {
    Some(Channel {
        id: Id(num(c, "id")?),
        guild,
        parent: num(c, "parent").map(Id),
        name: text(c, "name")?.into(),
        topic: text(c, "topic").map(Into::into),
        kind: match c.get("kind").and_then(Value::as_str) {
            Some("category") => ChannelKind::Category,
            Some("voice") => ChannelKind::Voice,
            _ => ChannelKind::Text,
        },
        position,
        unread: flag(c, "unread"),
        muted: false,
        mentions: num(c, "mentions").unwrap_or(0) as u32,
        voice_users: list(c, "users").filter_map(Value::as_u64).map(Id).collect(),
    })
}

fn channels_from(data: &Value) -> Vec<Channel> {
    list(data, "channels").enumerate().filter_map(|(k, c)| channel(c, Some(crate::PARITY_GUILD), k as i32)).collect()
}

fn roles_from(data: &Value) -> Vec<Role> {
    list(data, "roles")
        .enumerate()
        .filter_map(|(k, r)| {
            Some(Role {
                id: Id(num(r, "id")?),
                name: text(r, "name")?.into(),
                color: num(r, "color").map(|c| c as u32),
                position: 100 - k as i32,
                hoist: flag(r, "hoist"),
                icon: None,
                managed: flag(r, "managed"),
                connection: false,
            })
        })
        .collect()
}

fn members_from(data: &Value) -> Vec<Member> {
    list(data, "members")
        .filter_map(|m| {
            Some(Member {
                user: Id(num(m, "user")?),
                roles: list(m, "roles").filter_map(Value::as_u64).map(Id).collect(),
                presence: presence(m),
                activity: text(m, "activity").map(Into::into),
                nick: None,
                avatar: None,
                decoration: None,
                nameplate: None,
                joined_at: None,
                rejoined: false,
                premium_since: None,
            })
        })
        .collect()
}

pub fn apply(users: &mut Vec<User>, guilds: &mut Vec<Guild>, channels: &mut Vec<Channel>, roles: &mut Vec<(Id, Vec<Role>)>, members: &mut HashMap<Id, Vec<Member>>) {
    let Some(data) = server() else { return };
    let (Some(me), Some(template)) = (users.first(), guilds.first()) else { return };
    *users = users_from(data, me);
    *guilds = guilds_from(data, template);
    *channels = channels_from(data);
    *roles = vec![(crate::PARITY_GUILD, roles_from(data))];
    *members = HashMap::from([(crate::PARITY_GUILD, members_from(data))]);
}

pub fn ready(ready: &mut ReadyData) {
    let Some(data) = server() else { return };
    ready.dm_channels = list(data, "dms")
        .enumerate()
        .filter_map(|(k, d)| {
            let mut c = channel(d, None, k as i32)?;
            c.voice_users = num(d, "user").map(Id).into_iter().collect();
            Some(c)
        })
        .collect();
    let members = members_from(data);
    ready.presences = members.iter().map(|m| (m.user, m.presence)).collect();
}

pub fn features(guild: Id) -> Option<Vec<String>> {
    let guild = list(server()?, "guilds").nth(usize::try_from(guild.0.checked_sub(crate::PARITY_GUILD.0)?).ok()?)?;
    Some(list(guild, "features").filter_map(|f| f.as_str().map(str::to_owned)).collect())
}

pub fn profile(p: &mut Profile) {
    let Some(data) = server().and_then(|d| d.get("profiles")?.get(p.user.0.to_string())) else { return };
    p.bio = text(data, "bio").unwrap_or_default().into();
    p.pronouns = text(data, "pronouns").unwrap_or_default().into();
    p.discriminator = text(data, "discriminator").map(Into::into);
    p.accent = num(data, "accent").map(|c| c as u32);
    p.banner = None;
    p.theme = None;
    p.badges = Vec::new();
    p.mutual_guild_ids = list(data, "mutual_guilds").filter_map(Value::as_u64).map(Id).collect();
    p.mutual_guilds = p.mutual_guild_ids.len();
    p.popular_commands = commands(p.user).iter().filter_map(|c| c.id.parse().ok().map(Id)).collect();
}

pub fn commands(bot: Id) -> Vec<SlashCommand> {
    let Some(data) = server().and_then(|d| d.get("profiles")?.get(bot.0.to_string())) else { return Vec::new() };
    list(data, "commands")
        .enumerate()
        .filter_map(|(k, name)| crate::demo_commands::named(bot, bot.0 * 100 + k as u64, name.as_str()?))
        .collect()
}

pub fn guild_commands() -> Vec<SlashCommand> {
    server().into_iter().flat_map(|d| list(d, "users")).filter_map(|u| num(u, "id")).flat_map(|id| commands(Id(id))).collect()
}

pub fn notify_prefs() -> Option<std::sync::Arc<NotifyPrefs>> {
    static PREFS: std::sync::OnceLock<std::sync::Arc<NotifyPrefs>> = std::sync::OnceLock::new();
    server()?;
    Some(PREFS.get_or_init(Default::default).clone())
}

pub fn is_new(channel: Id) -> bool {
    server().is_some_and(|s| {
        s.get("channels").and_then(|c| c.as_array()).is_some_and(|list| {
            list.iter().any(|c| c.get("new").and_then(|n| n.as_bool()) == Some(true) && c.get("id").and_then(|i| i.as_u64()) == Some(channel.0))
        })
    })
}

pub fn developer_mode() -> Option<bool> {
    server()?;
    crate::parity::load()?.get("developer_mode")?.as_bool()
}

pub fn own_presence() -> Option<Presence> {
    members_from(server()?).iter().find(|m| m.user == crate::ME).map(|m| m.presence)
}

pub fn activities() -> Vec<(Id, Activity)> {
    let Some(data) = server() else { return Vec::new() };
    list(data, "members")
        .filter_map(|m| {
            let activity = Activity { kind: ActivityKind::Custom, name: "Custom Status".into(), state: Some(text(m, "activity")?.into()), ..Default::default() };
            Some((Id(num(m, "user")?), activity))
        })
        .collect()
}

pub fn history(channel: Id) -> Option<Vec<Message>> {
    let messages = server()?.get("messages")?.get(channel.0.to_string())?;
    Some(messages_from(messages))
}

fn messages_from(messages: &Value) -> Vec<Message> {
    messages
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| serde_json::from_value::<phoenix_api::models::Message>(m.clone()).ok())
        .map(|m| phoenix_discord::convert::message(&m))
        .collect()
}

pub fn media(url: &str) -> Option<(&'static str, Vec<u8>)> {
    let path = media_path(crate::parity::load()?, url)?;
    let mime = match path.rsplit_once('.').map(|p| p.1) {
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        Some("mp4") => "video/mp4",
        _ => "image/png",
    };
    Some((mime, std::fs::read(path).ok()?))
}

fn media_path<'a>(data: &'a Value, url: &str) -> Option<&'a str> {
    ["server", "shop"].iter().find_map(|k| data.get(k)?.get("media")?.get(url)?.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_files_come_from_the_server_dump_or_the_shop_data() {
        let data = serde_json::json!({"server": {"media": {"a": "/a.svg"}}, "shop": {"media": {"b": "/b.mp4"}}});
        assert_eq!(media_path(&data, "a"), Some("/a.svg"));
        assert_eq!(media_path(&data, "b"), Some("/b.mp4"));
        assert_eq!(media_path(&data, "c"), None);
    }

    #[test]
    fn a_dumped_server_reads_users_channels_and_messages() {
        let data = serde_json::json!({
            "users": [{"id": "7", "username": "bot", "discriminator": "0", "bot": true}],
            "channels": [{"id": 5, "name": "text", "kind": "category"}, {"id": 6, "name": "chat", "parent": 5, "unread": true}],
        });
        let me = crate::user(0);
        let users = users_from(&data, &me);
        assert_eq!(users.iter().map(|u| u.id).collect::<Vec<_>>(), [me.id, Id(7)]);
        let channels = channels_from(&data);
        assert_eq!((channels[1].parent, channels[1].unread), (Some(Id(5)), true));
        let messages = messages_from(&serde_json::json!([{"id": "9", "channel_id": "6", "type": 0, "content": "hi", "timestamp": "2026-01-01T00:00:00+00:00", "author": {"id": "7", "username": "bot", "discriminator": "0"}}]));
        assert_eq!(messages[0].content.as_ref(), "hi");
    }
}
