use parking_lot::RwLock;


#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountInfo {
    pub email: Option<String>,
    pub phone: Option<String>,
    pub mfa: bool,
    pub sms: bool,
    pub adult: Option<bool>,
    pub verified: bool,
}

static INFO: RwLock<Option<AccountInfo>> = RwLock::new(None);

const MFA_SMS: u64 = 1 << 4;

pub fn set_from_user(u: &phoenix_api::models::User) {
    *INFO.write() = Some(AccountInfo {
        email: u.email.clone().filter(|e| !e.is_empty()),
        phone: u.phone.clone().filter(|p| !p.is_empty()),
        mfa: u.mfa_enabled.unwrap_or(false),
        sms: u.flags.unwrap_or(0) & MFA_SMS != 0,
        adult: u.nsfw_allowed,
        verified: u.verified.unwrap_or(false),
    });
}

pub fn update_from_user(u: &phoenix_api::models::User) {
    let known = info().adult;
    set_from_user(u);
    if u.nsfw_allowed.is_none() {
        set_adult(known);
    }
}

pub fn set_adult(adult: Option<bool>) {
    INFO.write().get_or_insert_with(AccountInfo::default).adult = adult;
}

pub fn info() -> AccountInfo {
    INFO.read().clone().unwrap_or_default()
}

static ACTIVITY_RESTRICTED: RwLock<Vec<u64>> = RwLock::new(Vec::new());

pub fn set_activity_restricted(ids: Vec<u64>) {
    *ACTIVITY_RESTRICTED.write() = ids;
}

pub fn activity_restricted() -> Vec<u64> {
    ACTIVITY_RESTRICTED.read().clone()
}

static DM_RESTRICTED: RwLock<Vec<u64>> = RwLock::new(Vec::new());

pub fn set_dm_restricted(ids: Vec<u64>) {
    *DM_RESTRICTED.write() = ids;
}

pub fn dm_restricted() -> Vec<u64> {
    DM_RESTRICTED.read().clone()
}

pub fn restrict_guild(guild: u64, dms: Option<bool>, activity: Option<bool>) {
    for (list, allowed) in [(&DM_RESTRICTED, dms), (&ACTIVITY_RESTRICTED, activity)] {
        let Some(allowed) = allowed else { continue };
        let mut ids = list.write();
        ids.retain(|id| *id != guild);
        if !allowed {
            ids.push(guild);
        }
    }
}

static CONNECTIONS: RwLock<Option<usize>> = RwLock::new(None);

pub fn set_connections(n: usize) {
    *CONNECTIONS.write() = Some(n);
}

pub fn connections() -> Option<usize> {
    *CONNECTIONS.read()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_without_the_age_keeps_the_known_one() {
        let mut user = phoenix_api::models::User { nsfw_allowed: Some(true), ..Default::default() };
        set_from_user(&user);
        user.nsfw_allowed = None;
        user.verified = Some(true);
        update_from_user(&user);
        assert_eq!((info().adult, info().verified), (Some(true), true));
        user.nsfw_allowed = Some(false);
        update_from_user(&user);
        assert_eq!(info().adult, Some(false));
    }
}
