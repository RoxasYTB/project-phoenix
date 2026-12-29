use parking_lot::RwLock;


#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountInfo {
    pub email: Option<String>,
    pub phone: Option<String>,
    pub mfa: bool,
    pub sms: bool,
    pub adult: Option<bool>,
    pub verified: bool,
    pub age_status: Option<u32>,
    pub recent: bool,
    pub age_gated: bool,
}

static INFO: RwLock<Option<AccountInfo>> = RwLock::new(None);

const MFA_SMS: u64 = 1 << 4;
const DISCORD_EPOCH_MS: u64 = 1_420_070_400_000;
const AGE_GATE_SINCE_MS: u64 = 1_592_265_600_000;

pub fn set_from_user(u: &phoenix_api::models::User) {
    *INFO.write() = Some(AccountInfo {
        email: u.email.clone().filter(|e| !e.is_empty()),
        phone: u.phone.clone().filter(|p| !p.is_empty()),
        mfa: u.mfa_enabled.unwrap_or(false),
        sms: u.flags.unwrap_or(0) & MFA_SMS != 0,
        adult: u.nsfw_allowed,
        verified: u.verified.unwrap_or(false),
        age_status: u.age_verification_status,
        recent: (u.id.0 >> 22) + DISCORD_EPOCH_MS > AGE_GATE_SINCE_MS,
        age_gated: false,
    });
}

pub fn update_from_user(u: &phoenix_api::models::User) {
    let known = info();
    set_from_user(u);
    if u.nsfw_allowed.is_none() {
        set_adult(known.adult);
    }
    set_age_gated(known.age_gated);
    if u.age_verification_status.is_none() {
        INFO.write().get_or_insert_with(AccountInfo::default).age_status = known.age_status;
    }
}

pub fn set_adult(adult: Option<bool>) {
    INFO.write().get_or_insert_with(AccountInfo::default).adult = adult;
}

pub fn set_age_gated(age_gated: bool) {
    INFO.write().get_or_insert_with(AccountInfo::default).age_gated = age_gated;
}

pub fn set_recent(recent: bool) {
    INFO.write().get_or_insert_with(AccountInfo::default).recent = recent;
}

pub fn info() -> AccountInfo {
    INFO.read().clone().unwrap_or_default()
}

pub fn age_may_block(nsfw_level: u8) -> bool {
    matches!(nsfw_level, 1 | 3) && !matches!(info().age_status, Some(3 | 4))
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
        assert!(!info().recent);
        set_age_gated(true);
        user.id = phoenix_api::models::Snowflake(800_000_000_000_000_000);
        update_from_user(&user);
        assert!(info().recent && info().age_gated);
    }
}
