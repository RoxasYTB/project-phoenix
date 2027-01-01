pub const KICK_MEMBERS: u64 = 1 << 1;
pub const BAN_MEMBERS: u64 = 1 << 2;
pub const CREATE_INSTANT_INVITE: u64 = 1 << 0;
pub const ADMINISTRATOR: u64 = 1 << 3;
pub const MANAGE_CHANNELS: u64 = 1 << 4;
pub const MANAGE_GUILD: u64 = 1 << 5;
pub const STREAM: u64 = 1 << 9;
pub const SEND_MESSAGES: u64 = 1 << 11;
pub const MANAGE_MESSAGES: u64 = 1 << 13;
pub const MUTE_MEMBERS: u64 = 1 << 22;
pub const DEAFEN_MEMBERS: u64 = 1 << 23;
pub const VIEW_CHANNEL: u64 = 1 << 10;
pub const CONNECT: u64 = 1 << 20;
pub const MOVE_MEMBERS: u64 = 1 << 24;
pub const MANAGE_NICKNAMES: u64 = 1 << 27;
pub const MANAGE_ROLES: u64 = 1 << 28;
pub const MANAGE_GUILD_EXPRESSIONS: u64 = 1 << 30;
pub const CREATE_PUBLIC_THREADS: u64 = 1 << 35;
pub const MODERATE_MEMBERS: u64 = 1 << 40;

pub fn has_perm(perms: u64, bit: u64) -> bool {
    perms & ADMINISTRATOR != 0 || perms & bit != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_and_bits() {
        assert!(has_perm(ADMINISTRATOR, BAN_MEMBERS));
        assert!(has_perm(KICK_MEMBERS, KICK_MEMBERS));
        assert!(!has_perm(KICK_MEMBERS, MODERATE_MEMBERS));
    }

    #[test]
    fn administrator_grants_everything() {
        assert!(has_perm(ADMINISTRATOR, MANAGE_ROLES));
        assert!(has_perm(MANAGE_ROLES, MANAGE_ROLES));
        assert!(!has_perm(MANAGE_MESSAGES, MANAGE_ROLES));
    }
}

#[cfg(test)]
mod moved_tests {
    use super::*;

    #[test]
    fn perms() {
        assert!(has_perm(ADMINISTRATOR, BAN_MEMBERS));
        assert!(has_perm(KICK_MEMBERS, KICK_MEMBERS));
        assert!(!has_perm(KICK_MEMBERS, MODERATE_MEMBERS));
    }
}
