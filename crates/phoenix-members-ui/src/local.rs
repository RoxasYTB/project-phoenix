use std::collections::HashMap;

use phoenix_backend::state::lists::MemberRow;
use phoenix_i18n::t;
use phoenix_model::{Id, Member, Presence, Role, User};

const WEEK_MS: i64 = 7 * 86_400_000;

pub fn local_rows(roles: &[Role], members: &[Member], users: &HashMap<Id, User>) -> Vec<MemberRow> {
    let mut hoisted: Vec<&Role> = roles.iter().filter(|r| r.hoist).collect();
    hoisted.sort_by_key(|r| -r.position);
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); hoisted.len() + 2];
    for (i, m) in members.iter().enumerate() {
        let b = if m.presence == Presence::Offline {
            hoisted.len() + 1
        } else {
            hoisted
                .iter()
                .position(|r| m.roles.contains(&r.id))
                .unwrap_or(hoisted.len())
        };
        buckets[b].push(i);
    }
    let mut rows = Vec::new();
    for (bi, mut b) in buckets.into_iter().enumerate() {
        if b.is_empty() {
            continue;
        }
        b.sort_by_cached_key(|x| {
            let m = &members[*x];
            m.nick.as_ref().or_else(|| users.get(&m.user).map(|u| &u.display_name)).map(|n| n.to_lowercase())
        });
        let role = hoisted.get(bi).copied();
        let count = b.len();
        rows.push(match role {
            Some(role) => MemberRow::Header(local_member_header(Some(role), false, count).into()),
            None => MemberRow::Presence { offline: bi > hoisted.len(), count },
        });
        rows.extend(b.into_iter().map(MemberRow::Member));
    }
    rows
}

pub fn local_member_header(role: Option<&Role>, offline: bool, count: usize) -> String {
    let title = match role {
        Some(role) => role.name.clone(),
        None if offline => t!("status.offline"),
        None => t!("status.online"),
    };
    format!("{title} — {count}")
}

pub fn is_new_member(guild: Id, member: &Member, bot: bool, now_ms: i64) -> bool {
    let guild_ms = (guild.0 >> 22) as i64 + 1_420_070_400_000;
    !member.rejoined && !bot && now_ms - guild_ms >= WEEK_MS && member.joined_at.is_some_and(|j| (0..=WEEK_MS).contains(&(now_ms - j * 1000)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_offline_header_uses_the_presence_label() {
        assert_eq!(
            local_member_header(None, true, 1),
            format!("{} — 1", t!("status.offline")),
        );
    }

    #[test]
    fn local_role_header_preserves_the_role_name() {
        let role = Role {
            id: Id(1),
            name: "Demo Moderators".into(),
            color: None,
            position: 1,
            hoist: true,
            icon: None,
            managed: false,
            connection: false,
        };
        assert_eq!(local_member_header(Some(&role), false, 2), "Demo Moderators — 2");
    }

    #[test]
    fn presence_header_is_translated_when_rendered() {
        let row = MemberRow::Presence { offline: false, count: 8 };
        assert_eq!(row.header_text().as_deref(), Some(format!("{} — 8", t!("status.online")).as_str()));
    }

    #[test]
    fn local_rows_sort_by_the_server_nickname() {
        let member = |id, nick: Option<&'static str>| Member {
            user: Id(id),
            roles: Vec::new(),
            presence: Presence::Online,
            activity: None,
            nick: nick.map(Into::into),
            avatar: None,
            decoration: None,
            nameplate: None,
            joined_at: None,
            rejoined: false,
            premium_since: None,
        };
        let user = |id, name: &'static str| {
            (Id(id), User {
                id: Id(id),
                name: name.into(),
                display_name: name.into(),
                avatar: phoenix_model::ImageRef::Default(0),
                bot: false,
                verified_bot: false,
                tag: None,
                tag_guild: None,
                nameplate: None,
                name_style: None,
                decoration: None,
                flags: 0,
            })
        };
        let users = HashMap::from([user(1, "Zed"), user(2, "Bob")]);
        let rows = local_rows(&[], &[member(1, Some("Al")), member(2, None)], &users);
        let order: Vec<usize> = rows.iter().filter_map(|r| match r {
            MemberRow::Member(i) => Some(*i),
            _ => None,
        }).collect();
        assert_eq!(order, [0, 1]);
    }
}
