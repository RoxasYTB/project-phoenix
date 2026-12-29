use phoenix_model::{Id, Message};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Messages,
    Forum,
    GuildEvents,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub channel: Id,
    pub guild: Option<Id>,
    pub kind: Kind,
    pub oldest_read: Id,
    pub newest: Id,
    pub mentions: u32,
    pub sort: u8,
}

const DISCORD_EPOCH_MS: u64 = 1_420_070_400_000;
const NEW_CHANNEL_MS: u64 = 7 * 24 * 3600 * 1000;
const DAY_MS: u64 = 86_400_000;
pub const FETCH_LIMIT: u32 = 30;
pub const SHOWN: usize = 25;
pub const SORT_NO_NOTIFICATIONS: u8 = 7;
pub const SORT_REALLY_OLD: u8 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Notify {
    All,
    #[default]
    Default,
    Nothing,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub channel: Id,
    pub guild: Option<Id>,
    pub private: bool,
    pub thread: bool,
    pub kind: Kind,
    pub muted: bool,
    pub has_unread: bool,
    pub mentions: u32,
    pub ack: Option<u64>,
    pub joined: Option<u64>,
    pub last_message: Option<u64>,
    pub can_read_history: bool,
    pub favorite: bool,
    pub unreads_all: bool,
    pub notify: Notify,
}

pub fn snowflake_ms(id: u64) -> u64 {
    (id >> 22) + DISCORD_EPOCH_MS
}

pub fn is_recent_channel(channel: u64, joined_ms: u64, now_ms: u64) -> bool {
    let created = (channel >> 22) + DISCORD_EPOCH_MS;
    created > now_ms.saturating_sub(NEW_CHANNEL_MS) && created > joined_ms
}

pub fn snowflake_from_ms(ms: u64) -> u64 {
    ms.saturating_sub(DISCORD_EPOCH_MS) << 22
}

fn sort_order(c: &Candidate, last: u64, now_ms: u64) -> u8 {
    if c.kind == Kind::GuildEvents {
        return 5;
    }
    if c.favorite {
        return 0;
    }
    if c.private {
        return 1;
    }
    if c.mentions > 0 {
        return 2;
    }
    let age = now_ms.saturating_sub(snowflake_ms(last));
    if age > 10 * DAY_MS {
        return SORT_REALLY_OLD;
    }
    if age > 2 * DAY_MS {
        return 6;
    }
    match c.notify {
        Notify::All => 4,
        Notify::Nothing => SORT_NO_NOTIFICATIONS,
        Notify::Default => 5,
    }
}

pub fn build(cands: impl IntoIterator<Item = Candidate>, now_ms: u64) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for c in cands {
        if c.muted {
            continue;
        }
        if c.private {
            if c.mentions == 0 {
                continue;
            }
        } else {
            if !(c.has_unread && c.unreads_all) && c.mentions == 0 {
                continue;
            }
            if !c.can_read_history {
                continue;
            }
        }
        let Some(ack) = c.ack.or(c.joined) else { continue };
        let Some(last) = c.last_message else { continue };
        if ack >= last {
            continue;
        }
        out.push(Entry {
            channel: c.channel,
            guild: c.guild,
            kind: c.kind,
            oldest_read: Id(ack),
            newest: Id(last),
            mentions: c.mentions,
            sort: sort_order(&c, last, now_ms),
        });
    }
    out.sort_by_key(|e| e.sort);
    out
}

pub fn shown_messages(e: &Entry, mut fetched: Vec<Message>) -> (Vec<Message>, bool) {
    fetched.retain(|m| m.id.0 > e.oldest_read.0 && m.id.0 <= e.newest.0);
    fetched.sort_by_key(|m| m.id.0);
    fetched.dedup_by_key(|m| m.id.0);
    fetched.truncate(SHOWN);
    let more = fetched.last().is_some_and(|m| m.id.0 < e.newest.0);
    (fetched, more)
}

pub fn muted_in_inbox(channel: Id, lookup: impl Fn(Id) -> Option<(Option<Id>, Option<Id>, bool)>, guild_muted: impl Fn(Id) -> bool) -> bool {
    let mut cur = lookup(channel);
    if let Some((Some(g), _, _)) = cur
        && guild_muted(g)
    {
        return true;
    }
    for _ in 0..3 {
        let Some((_, parent, muted)) = cur else { return false };
        if muted {
            return true;
        }
        cur = parent.and_then(&lookup);
    }
    false
}

pub fn merged<T>(mut current: Vec<T>, key: impl Fn(&T) -> Id, fresh: Vec<Entry>, make: impl Fn(Entry) -> T) -> Vec<T> {
    let mut out = Vec::with_capacity(current.len().max(fresh.len()));
    for e in fresh {
        match current.iter().position(|c| key(c) == e.channel) {
            Some(ix) => out.push(current.remove(ix)),
            None => out.push(make(e)),
        }
    }
    out.extend(current);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muted_guilds_categories_and_channels_hide_their_entries() {
        let chans = |id: Id| match id.0 {
            10 => Some((Some(Id(1)), Some(Id(20)), false)),
            11 => Some((Some(Id(2)), Some(Id(21)), false)),
            12 => Some((Some(Id(2)), None, true)),
            13 => Some((Some(Id(2)), Some(Id(11)), false)),
            20 => Some((Some(Id(1)), None, false)),
            21 => Some((Some(Id(2)), None, true)),
            _ => None,
        };
        let guild_one_muted = |g: Id| g == Id(1);
        assert!(muted_in_inbox(Id(10), chans, guild_one_muted));
        assert!(muted_in_inbox(Id(11), chans, |_| false));
        assert!(muted_in_inbox(Id(12), chans, |_| false));
        assert!(muted_in_inbox(Id(13), chans, |_| false));
        assert!(!muted_in_inbox(Id(10), chans, |_| false));
        assert!(!muted_in_inbox(Id(99), chans, guild_one_muted));
    }

    #[test]
    fn unmuting_brings_back_entries_in_order_and_keeps_loaded_ones() {
        let e = |c: u64| Entry { channel: Id(c), guild: None, kind: Kind::Messages, oldest_read: Id(0), newest: Id(c), mentions: 0, sort: 5 };
        let current = vec![(e(1), true), (e(3), true)];
        let out = merged(current, |c| c.0.channel, vec![e(1), e(2), e(3)], |x| (x, false));
        let got: Vec<(u64, bool)> = out.iter().map(|(x, loaded)| (x.channel.0, *loaded)).collect();
        assert_eq!(got, vec![(1, true), (2, false), (3, true)]);
        let kept = merged(vec![(e(4), true)], |c| c.0.channel, vec![e(2)], |x| (x, false));
        assert_eq!(kept.iter().map(|c| c.0.channel.0).collect::<Vec<_>>(), vec![2, 4]);
    }

    const NOW: u64 = 1_795_000_000_000;

    fn cand(id: u64) -> Candidate {
        let last = snowflake_from_ms(NOW - 3_600_000);
        Candidate {
            channel: Id(id),
            guild: Some(Id(1)),
            private: false,
            thread: false,
            kind: Kind::Messages,
            muted: false,
            has_unread: true,
            mentions: 0,
            ack: Some(last - (1 << 22)),
            joined: None,
            last_message: Some(last),
            can_read_history: true,
            favorite: false,
            unreads_all: true,
            notify: Notify::Default,
        }
    }

    fn ids(v: &[Entry]) -> Vec<u64> {
        v.iter().map(|e| e.channel.0).collect()
    }

    #[test]
    fn muted_and_read_channels_are_skipped() {
        let muted = Candidate { muted: true, ..cand(2) };
        let read = Candidate { ack: cand(3).last_message, ..cand(3) };
        let no_perm = Candidate { can_read_history: false, ..cand(4) };
        assert_eq!(ids(&build([cand(1), muted, read, no_perm], NOW)), vec![1]);
    }

    #[test]
    fn dms_need_a_mention_and_come_first() {
        let dm = |id, mentions| Candidate { private: true, guild: None, mentions, ..cand(id) };
        let out = build([cand(10), dm(20, 0), dm(21, 2)], NOW);
        assert_eq!(ids(&out), vec![21, 10]);
        assert_eq!(out[0].sort, 1);
    }

    #[test]
    fn priority_order_is_stable() {
        let all = Candidate { notify: Notify::All, ..cand(2) };
        let nothing = Candidate { notify: Notify::Nothing, ..cand(3) };
        let mention = Candidate { mentions: 1, ..cand(4) };
        let fav = Candidate { favorite: true, ..cand(5) };
        let old = |id, days: u64| {
            let last = snowflake_from_ms(NOW - days * DAY_MS);
            Candidate { last_message: Some(last), ack: Some(last - (1 << 22)), ..cand(id) }
        };
        let out = build([cand(1), all, nothing, mention, fav, old(6, 3), old(7, 11), cand(8)], NOW);
        assert_eq!(ids(&out), vec![5, 4, 2, 1, 8, 6, 3, 7]);
    }

    #[test]
    fn only_mentions_setting_needs_a_mention() {
        let quiet = Candidate { unreads_all: false, ..cand(2) };
        let pinged = Candidate { unreads_all: false, mentions: 3, ..cand(3) };
        assert_eq!(ids(&build([quiet, pinged], NOW)), vec![3]);
    }

    #[test]
    fn never_read_falls_back_to_the_join_date() {
        let last = cand(2).last_message.unwrap();
        let joined_before = Candidate { ack: None, joined: Some(last - 10), ..cand(2) };
        let joined_after = Candidate { ack: None, joined: Some(last + 10), ..cand(3) };
        let no_join = Candidate { ack: None, joined: None, ..cand(4) };
        let out = build([joined_before, joined_after, no_join], NOW);
        assert_eq!(ids(&out), vec![2]);
        assert_eq!(out[0].oldest_read, Id(last - 10));
    }

    #[test]
    fn shown_messages_keep_the_unread_window() {
        let e = Entry { channel: Id(1), guild: None, kind: Kind::Messages, oldest_read: Id(100), newest: Id(140), mentions: 0, sort: 5 };
        let msg = |id| Message { id: Id(id), ..Default::default() };
        let (shown, more) = shown_messages(&e, vec![msg(90), msg(100), msg(120), msg(110), msg(140), msg(150)]);
        assert_eq!(shown.iter().map(|m| m.id.0).collect::<Vec<_>>(), vec![110, 120, 140]);
        assert!(!more);
        let many: Vec<Message> = (101..=140).map(msg).collect();
        let (shown, more) = shown_messages(&e, many);
        assert_eq!(shown.len(), SHOWN);
        assert!(more);
    }
}

#[cfg(test)]
mod new_channel_tests {
    use super::{is_recent_channel, snowflake_from_ms};

    #[test]
    fn a_channel_is_recent_for_a_week_after_joining() {
        let now = 1_800_000_000_000;
        let day = 24 * 3600 * 1000;
        let id = snowflake_from_ms(now - 2 * day);
        assert!(is_recent_channel(id, now - 30 * day, now));
        assert!(!is_recent_channel(id, now - day, now));
        assert!(!is_recent_channel(snowflake_from_ms(now - 8 * day), now - 30 * day, now));
    }
}
