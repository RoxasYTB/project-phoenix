use phoenix_backend::perms::{ADMINISTRATOR, MANAGE_CHANNELS, MANAGE_ROLES, MUTE_MEMBERS};
use phoenix_backend::backend::Backend;
use phoenix_backend::voice_flags::flags;
use phoenix_host::AppHost;
use phoenix_model::{Channel, ChannelKind, Id, VoiceFlags};

pub use phoenix_backend::stage::{MENTION_EVERYONE, REQUEST_TO_SPEAK, Rts, STAGE_MODERATOR, rts};

pub const SIDEBAR_W: f32 = 320.;

pub const TOPIC_MAX: usize = 120;

pub const NOTIFY_MEMBER_LIMIT: u32 = 50_000;

pub fn has_all(perms: u64, bits: u64) -> bool {
    perms & ADMINISTRATOR != 0 || perms & bits == bits
}

pub fn can_manage_requests(perms: u64) -> bool {
    perms & ADMINISTRATOR != 0 || perms & (MANAGE_CHANNELS | MANAGE_ROLES) != 0
}

pub fn everyone_can_request(everyone: u64) -> bool {
    everyone & REQUEST_TO_SPEAK == REQUEST_TO_SPEAK
}

pub fn toggled_overwrite(allow: u64, deny: u64, perm: u64, on: bool) -> (u64, u64) {
    if on { (allow | perm, deny & !perm) } else { (allow & !perm, deny | perm) }
}

pub fn notify_by_default(member_count: Option<u32>) -> bool {
    member_count.is_some_and(|n| n <= NOTIFY_MEMBER_LIMIT)
}

pub fn request_order(users: &[(Id, VoiceFlags)]) -> Vec<Id> {
    let mut v: Vec<(i64, u64)> = users
        .iter()
        .filter(|(_, f)| matches!(rts(*f), Rts::Requested | Rts::Awaiting))
        .map(|(u, f)| (f.hand.unwrap_or_default(), u.0))
        .collect();
    v.sort();
    v.into_iter().map(|(_, u)| Id(u)).collect()
}

pub fn stage_channel<H: AppHost>(app: &H, ch: Id) -> Option<&Channel> {
    app.channel(ch).filter(|c| c.kind == ChannelKind::Stage)
}

pub fn perms<H: AppHost>(app: &H, ch: &Channel) -> u64 {
    app.backend().channel_permissions(ch.id).unwrap_or_else(|| ch.guild.map_or(0, |g| app.backend().guild_permissions(g)))
}

pub fn can_mute<H: AppHost>(app: &H, ch: &Channel) -> bool {
    has_all(perms(app, ch), MUTE_MEMBERS)
}

pub fn is_moderator<H: AppHost>(app: &H, ch: &Channel) -> bool {
    has_all(perms(app, ch), STAGE_MODERATOR)
}

pub fn can_request<H: AppHost>(app: &H, ch: &Channel) -> bool {
    has_all(perms(app, ch), REQUEST_TO_SPEAK)
}

pub fn speakers(ch: &Channel) -> Vec<Id> {
    ch.voice_users.iter().copied().filter(|u| rts(flags(*u)) == Rts::OnStage).collect()
}

pub fn requests(ch: &Channel) -> Vec<Id> {
    let users: Vec<(Id, VoiceFlags)> = ch.voice_users.iter().map(|u| (*u, flags(*u))).collect();
    request_order(&users)
}

pub fn pending(ch: &Channel) -> usize {
    ch.voice_users.iter().filter(|u| rts(flags(**u)) == Rts::Requested).count()
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Music {
    pub muted: bool,
    pub forced: bool,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Room {
    pub connected: bool,
    pub deaf: bool,
    pub live: bool,
    pub speaking: bool,
}

impl Room {
    fn waiting(self) -> bool {
        self.connected && !self.live && !self.speaking
    }
}

pub fn music_plays(m: Music, r: Room) -> bool {
    r.connected && !r.deaf && (m.forced || (!r.live && !m.muted && !r.speaking))
}

pub fn music_on(m: Music, r: Room) -> bool {
    if r.waiting() { !m.muted } else { m.forced }
}

pub fn music_toggle(m: Music, r: Room) -> Music {
    if r.waiting() { Music { muted: !m.muted, forced: false } } else { Music { forced: !m.forced, ..m } }
}

pub fn header_title(topic: Option<String>, name: String) -> String {
    topic.unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_music_follows_the_client() {
        let waiting = Room { connected: true, ..Default::default() };
        let spoken = Room { speaking: true, ..waiting };
        let live = Room { live: true, ..waiting };
        let m = Music::default();
        assert!(music_plays(m, waiting));
        assert!(!music_plays(m, spoken));
        assert!(!music_plays(m, live));
        assert!(!music_plays(m, Room { deaf: true, ..waiting }));
        assert!(!music_plays(m, Room { connected: false, ..waiting }));
        assert!(music_on(m, waiting));
        let muted = music_toggle(m, waiting);
        assert_eq!(muted, Music { muted: true, forced: false });
        assert!(!music_plays(muted, waiting));
        assert!(!music_on(m, live));
        let forced = music_toggle(muted, live);
        assert_eq!(forced, Music { muted: true, forced: true });
        assert!(music_plays(forced, live));
        assert!(music_plays(forced, spoken));
        assert!(!music_plays(music_toggle(forced, live), live));
    }

    #[test]
    fn the_stage_header_title_is_the_topic_when_there_is_one() {
        assert_eq!(header_title(Some("Sujet".into()), "Scène".into()), "Sujet");
        assert_eq!(header_title(None, "Scène".into()), "Scène");
    }
}
