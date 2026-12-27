use phoenix_backend::types::friends::Affinity;
use phoenix_backend::types::presence::{MainProfile, Profile};
use phoenix_model::{Id, User};

use crate::demo_media::PEOPLE;

pub const BIO: &str = "Building a native Discord client in Rust and GPUI.\nLikes fast frame times, crisp text and tiny binaries.\nCurrently measuring every popout against the 2026 CSS.\nAsk me about line clamps, affinities and animated banners.\nThis fifth line should never be visible in the popout.";

const MUTUAL: [u64; 5] = [3, 4, 5, 6, 7];

const PROBABILITY: [(u64, f64); 5] = [(6, 0.91), (4, 0.62), (7, 0.35), (3, 0.12), (8, 0.05)];

pub fn banner() -> String {
    PEOPLE.iter().find(|p| p.avatar.1.starts_with("a_")).map(|p| p.avatar_url()).unwrap_or_default()
}

pub fn profile(user: Id, users: &[User]) -> Profile {
    let parity = crate::parity::load().filter(|_| user != crate::ME);
    let bot = users.iter().any(|u| u.id == user && u.bot);
    let mutual_friends: Vec<User> = if bot { Vec::new() } else { MUTUAL.iter().filter(|id| **id != user.0).filter_map(|id| users.iter().find(|u| u.id.0 == *id).cloned()).collect() };
    Profile {
        user,
        banner: Some(banner().into()),
        accent: Some(0x5865f2),
        pronouns: parity.and_then(|d| d.get("profile")?.get("pronouns")?.as_str()).unwrap_or("they/them").into(),
        bio: parity
            .and_then(|d| d.get("profile")?.get("bio")?.as_str())
            .or_else(|| (user == crate::ME).then(|| crate::parity::account("bio")).flatten())
            .unwrap_or(BIO)
            .into(),
        created: 1_600_000_000,
        joined: Some(1_650_000_000),
        mutual_guilds: 2,
        mutual_friends_count: mutual_friends.len(),
        mutual_friends,
        mutual_guild_ids: vec![Id(100), Id(101)],
        premium_since: Some(1_620_000_000),
        theme: parity.is_none().then_some((0x2b1a5e, 0x8a3ffc)),
        badges: crate::parity::badges(user),
        decoration: users.iter().find(|u| u.id == user).and_then(|u| u.decoration.clone()),
        popular_commands: if bot { crate::demo_commands::POPULAR.iter().map(|id| Id(*id)).collect() } else { Vec::new() },
        ..Default::default()
    }
}

pub const SERVER_PROFILE_USER: Id = Id(5);

pub fn server_profile(p: &mut Profile) {
    if p.user != SERVER_PROFILE_USER {
        return;
    }
    p.main = Some(Box::new(MainProfile {
        banner: p.banner.clone(),
        accent: p.accent,
        pronouns: p.pronouns.clone(),
        bio: p.bio.clone(),
        theme: p.theme,
        effect_sku: p.effect_sku,
        frame_sku: p.frame_sku,
    }));
    p.nick = Some("Nelly of this server".into());
    p.pronouns = "she/her".into();
    p.bio = "Server profile: I look after this server's build channel.".into();
    p.banner = None;
    p.accent = Some(0x2fbf71);
    p.theme = p.theme.map(|_| (0x123d2b, 0x2fbf71));
}

pub fn affinities() -> Vec<Affinity> {
    PROBABILITY
        .iter()
        .enumerate()
        .map(|(rank, (id, p))| Affinity { user: Id(*id), communication_rank: rank as u32 + 1, communication_probability: *p, vc_probability: 0. })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_demo_member_has_a_server_profile() {
        let users: Vec<User> = (0..9).map(crate::user).collect();
        let mut other = profile(Id(2), &users);
        server_profile(&mut other);
        assert!(other.main.is_none());
        let global = profile(SERVER_PROFILE_USER, &users);
        let mut p = global.clone();
        server_profile(&mut p);
        let main = p.main_view().unwrap();
        assert_eq!((&main.bio, &main.pronouns, main.theme, &main.banner, &main.nick), (&global.bio, &global.pronouns, global.theme, &global.banner, &None));
        assert_ne!(p.bio, main.bio);
    }

    #[test]
    fn demo_profile_is_complete() {
        let users: Vec<User> = (0..9).map(crate::user).collect();
        let p = profile(Id(2), &users);
        assert!(p.bio.lines().count() > 3);
        assert_eq!(p.mutual_friends.len(), 5);
        assert!(p.banner.as_deref().is_some_and(|b| b.contains(".gif")));
        assert!(p.theme.is_some());
        assert!(affinities().windows(2).all(|w| w[0].communication_probability > w[1].communication_probability));
    }
}
