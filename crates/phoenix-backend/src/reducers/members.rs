use std::{
    borrow::Cow,
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::atomic::{AtomicU64, Ordering},
};

use gpui::SharedString;
use phoenix_model::{Guild, Id, ImageRef, Member, Role, User, member_index};

use crate::role_gradient::{self, RoleGradient};

type TopRole = Option<(Id, Option<u32>)>;

static ROLES_GEN: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static TOP_ROLES: RefCell<HashMap<(Id, u64, u64), TopRole>> = RefCell::new(HashMap::new());
}

const TOP_ROLES_CAP: usize = 8_192;

pub fn roles_changed() {
    ROLES_GEN.fetch_add(1, Ordering::Relaxed);
    TOP_ROLES.with_borrow_mut(|c| c.clear());
}

pub fn cached_role_style(guild: Id, roles: &[Role], member_roles: &[Id]) -> (Option<u32>, Option<RoleGradient>) {
    let mut h = DefaultHasher::new();
    member_roles.hash(&mut h);
    let key = (guild, h.finish(), ROLES_GEN.load(Ordering::Relaxed));
    let top = TOP_ROLES.with_borrow(|c| c.get(&key).copied()).unwrap_or_else(|| {
        let top = role_gradient::highest_colored_role(roles, member_roles).map(|r| (r.id, r.color));
        TOP_ROLES.with_borrow_mut(|c| {
            if c.len() >= TOP_ROLES_CAP {
                c.clear();
            }
            c.insert(key, top);
        });
        top
    });
    match top {
        Some((id, color)) => (color.map(phoenix_theme::user_color), role_gradient::get(id)),
        None => (None, None),
    }
}

pub fn member_in(members: &HashMap<Id, Vec<Member>>, guild: Option<Id>, user: Id) -> Option<&Member> {
    let g = guild?;
    member_index::find(members.get(&g)?, g, user)
}

pub fn member_user<'a>(users: &'a HashMap<Id, User>, members: &HashMap<Id, Vec<Member>>, guild: Option<Id>, user: Id) -> Option<Cow<'a, User>> {
    let u = users.get(&user)?;
    match member_in(members, guild, user) {
        Some(m) if m.avatar.is_some() || m.decoration.is_some() || m.nameplate.is_some() => {
            let mut u = u.clone();
            if let Some(a) = &m.avatar {
                u.avatar = ImageRef::Url(a.clone());
            }
            if m.decoration.is_some() {
                u.decoration = m.decoration.clone();
            }
            if m.nameplate.is_some() {
                u.nameplate = m.nameplate.clone();
            }
            Some(Cow::Owned(u))
        }
        _ => Some(Cow::Borrowed(u)),
    }
}

pub fn role_icon(roles: &[Role], member: &Member) -> Option<(SharedString, SharedString)> {
    let r = roles.iter().filter(|r| member.roles.contains(&r.id) && r.icon.is_some()).max_by_key(|r| r.position)?;
    Some((r.icon.clone()?, r.name.clone()))
}

pub fn set_role(roles: &mut Vec<Id>, role: Id, on: bool) {
    roles.retain(|r| *r != role);
    if on {
        roles.push(role);
    }
}

pub fn toggle_role(roles: &mut Vec<Id>, role: Id, add: bool) {
    if !add {
        roles.retain(|r| *r != role);
    } else if !roles.contains(&role) {
        roles.push(role);
    }
}

pub fn member_mut(members: &mut HashMap<Id, Vec<Member>>, guild: Id, user: Id) -> Option<&mut Member> {
    members.get_mut(&guild).and_then(|m| m.iter_mut().find(|m| m.user == user))
}

pub fn highest_role(roles: Option<&[Role]>, members: Option<&[Member]>, user: Id) -> Option<i32> {
    members
        .and_then(|m| m.iter().find(|m| m.user == user))
        .map(|m| m.roles.iter().filter_map(|r| roles.and_then(|rs| rs.iter().find(|x| x.id == *r))).map(|r| r.position).max().unwrap_or(0))
}

pub fn guild_owner(guilds: &[Guild], guild: Id) -> Option<Id> {
    guilds.iter().find(|g| g.id == guild).and_then(|g| g.owner)
}

pub struct Hierarchy<'a> {
    pub me: Id,
    pub owner: Option<Id>,
    pub roles: Option<&'a [Role]>,
    pub members: Option<&'a [Member]>,
}

impl<'a> Hierarchy<'a> {
    pub fn of(me: Id, guilds: &[Guild], roles: &'a HashMap<Id, Vec<Role>>, members: &'a HashMap<Id, Vec<Member>>, guild: Id) -> Self {
        Self { me, owner: guild_owner(guilds, guild), roles: roles.get(&guild).map(Vec::as_slice), members: members.get(&guild).map(Vec::as_slice) }
    }

    pub fn can_manage_user(&self, user: Id) -> bool {
        if self.owner == Some(self.me) {
            return true;
        }
        if self.owner == Some(user) {
            return false;
        }
        match (highest_role(self.roles, self.members, self.me), highest_role(self.roles, self.members, user)) {
            (Some(mine), Some(theirs)) => mine > theirs,
            _ => true,
        }
    }

    pub fn can_grant_role(&self, my_roles: Option<&[Id]>, role: &Role) -> bool {
        let mine = match my_roles {
            Some(ids) => Some(self.roles.into_iter().flatten().filter(|r| ids.contains(&r.id)).map(|r| r.position).max().unwrap_or(0)),
            None => highest_role(self.roles, self.members, self.me),
        };
        !role.managed && (self.owner == Some(self.me) || mine.is_some_and(|mine| mine > role.position))
    }

    pub fn can_manage_role(&self, role: &Role) -> bool {
        !role.managed && (self.owner == Some(self.me) || highest_role(self.roles, self.members, self.me).is_none_or(|mine| mine > role.position))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(user: u64, roles: &[u64]) -> Member {
        Member {
            user: Id(user),
            roles: roles.iter().map(|r| Id(*r)).collect(),
            presence: phoenix_model::Presence::Offline,
            activity: None,
            nick: None,
            avatar: None,
            decoration: None,
            nameplate: None,
            joined_at: None,
            rejoined: false,
            premium_since: None,
        }
    }

    fn role(id: u64, position: i32, managed: bool) -> Role {
        Role { id: Id(id), name: "r".into(), color: None, position, hoist: false, icon: None, managed, connection: false }
    }

    #[test]
    fn hierarchy_follows_the_top_role() {
        let roles = vec![role(10, 5, false), role(11, 2, false)];
        let members = vec![member(2, &[10]), member(3, &[11]), member(9, &[])];
        let h = Hierarchy { me: Id(2), owner: Some(Id(9)), roles: Some(&roles), members: Some(&members) };
        assert!(h.can_manage_user(Id(3)));
        assert!(!h.can_manage_user(Id(9)));
        assert!(h.can_manage_role(&role(11, 2, false)));
        assert!(!h.can_manage_role(&role(10, 5, false)));
        assert!(!h.can_manage_role(&role(1, 0, true)));
        let h = Hierarchy { me: Id(3), ..h };
        assert!(!h.can_manage_user(Id(2)));
        let h = Hierarchy { me: Id(9), ..h };
        assert!(h.can_manage_user(Id(2)));
    }

    #[test]
    fn granting_needs_a_known_rank_above_the_role() {
        let roles = vec![role(10, 5, false), role(11, 2, false)];
        let h = Hierarchy { me: Id(2), owner: Some(Id(9)), roles: Some(&roles), members: None };
        assert!(!h.can_grant_role(None, &role(11, 2, false)));
        assert!(h.can_grant_role(Some(&[Id(10)]), &role(11, 2, false)));
        assert!(!h.can_grant_role(Some(&[Id(10)]), &role(10, 5, false)));
        assert!(!h.can_grant_role(Some(&[]), &role(11, 2, false)));
        let members = vec![member(2, &[10])];
        assert!(Hierarchy { members: Some(&members), ..h }.can_grant_role(None, &role(11, 2, false)));
        assert!(Hierarchy { me: Id(9), ..h }.can_grant_role(None, &role(10, 5, false)));
    }

    #[test]
    fn role_edits_keep_one_copy() {
        let mut roles = vec![Id(1)];
        toggle_role(&mut roles, Id(1), true);
        assert_eq!(roles, vec![Id(1)]);
        set_role(&mut roles, Id(2), true);
        set_role(&mut roles, Id(1), false);
        assert_eq!(roles, vec![Id(2)]);
        toggle_role(&mut roles, Id(2), false);
        assert!(roles.is_empty());
    }
}
