use std::collections::HashMap;
use std::sync::OnceLock;

use phoenix_model::{FLAG_EPHEMERAL, FLAG_LOADING, Id, Message, SendState, ThreadRef};

use crate::history::ChannelMessages;

const MAX_CACHED_CHANNELS: usize = 32;
pub const MAX_BG_CHANNEL_MSGS: usize = 200;
const FULL_HISTORY_CHANNELS: usize = 2;

pub const PAGE_LEN: usize = 50;

pub fn local_only(e: &ChannelMessages) -> bool {
    e.msgs.iter().any(|m| m.send_state != SendState::Sent || m.flags & (FLAG_EPHEMERAL | FLAG_LOADING) != 0)
}

pub fn unload_left(messages: &mut HashMap<Id, ChannelMessages>, shown: &[Id], reloadable: impl Fn(Id, &ChannelMessages) -> bool) {
    let previous = messages.iter().filter(|(k, _)| !shown.contains(k)).max_by_key(|(_, e)| e.last_used).map(|(k, _)| *k);
    messages.retain(|k, e| {
        let keep = shown.contains(k) || Some(*k) == previous || e.loading || e.detached || !e.loaded_once || local_only(e) || !reloadable(*k, e);
        if !keep {
            crate::rendered::invalidate_channel(*k);
        }
        keep
    });
}

fn env_usize(name: &str, default: usize, min: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(default).max(min)
}

fn max_cached_channels() -> usize {
    static V: OnceLock<usize> = OnceLock::new();
    *V.get_or_init(|| env_usize("PHX_HISTORY_CHANNELS", MAX_CACHED_CHANNELS, 2))
}

pub fn max_bg_msgs() -> usize {
    static V: OnceLock<usize> = OnceLock::new();
    *V.get_or_init(|| env_usize("PHX_BG_MSG_CAP", MAX_BG_CHANNEL_MSGS, 20))
}

fn full_history_channels() -> usize {
    static V: OnceLock<usize> = OnceLock::new();
    *V.get_or_init(|| env_usize("PHX_FULL_HISTORY_CHANNELS", FULL_HISTORY_CHANNELS, 1))
}

pub fn trim(messages: &mut HashMap<Id, ChannelMessages>, current: Id, open_thread: Option<Id>) {
    let protected = |k: Id| k == current || Some(k) == open_thread;
    let cap = max_cached_channels();
    if messages.len() > cap {
        let evict = messages
            .iter()
            .filter(|(k, e)| !protected(**k) && !e.loading)
            .min_by_key(|(_, e)| e.last_used)
            .map(|(k, _)| *k);
        if let Some(old) = evict {
            messages.remove(&old);
            crate::rendered::invalidate_channel(old);
        }
    }
    trim_old_histories(messages, protected);
}

fn trim_old_histories(messages: &mut HashMap<Id, ChannelMessages>, protected: impl Fn(Id) -> bool) {
    let mut recent: Vec<u64> = messages.iter().filter(|(k, _)| !protected(**k)).map(|(_, e)| e.last_used).collect();
    let keep_full = full_history_channels();
    if recent.len() <= keep_full {
        return;
    }
    recent.sort_unstable_by_key(|u| std::cmp::Reverse(*u));
    let cutoff = recent[keep_full - 1];
    let bg_cap = max_bg_msgs();
    for (k, e) in messages.iter_mut() {
        let keep = protected(*k) || e.detached || e.loading || e.last_used >= cutoff;
        if keep {
            continue;
        }
        if e.msgs.len() > bg_cap {
            let drop_n = e.msgs.len() - bg_cap;
            e.msgs.drain(..drop_n);
            e.msgs.shrink_to_fit();
            e.reached_start = false;
            crate::rendered::invalidate_channel(*k);
        }
    }
}

pub fn merge_live_tail<T>(page: &mut Vec<T>, live: Vec<T>, id: impl Fn(&T) -> Id) {
    let newest = page.iter().map(|m| id(m).0).max().unwrap_or(0);
    page.extend(live.into_iter().filter(|m| id(m).0 > newest));
}

pub fn attach_thread(msgs: &mut [Message], msg: Id, thread: ThreadRef) -> Option<usize> {
    let ix = msgs.iter().position(|m| m.id == msg)?;
    if msgs[ix].thread.is_none() {
        msgs[ix].thread = Some(thread);
    }
    Some(ix)
}

#[cfg(test)]
mod live_tail_tests {
    use super::*;

    #[test]
    fn keeps_messages_sent_after_the_page_was_requested() {
        let mut page = Vec::<u64>::new();
        merge_live_tail(&mut page, vec![7], |m| Id(*m));
        assert_eq!(page, vec![7]);
    }

    #[test]
    fn drops_live_messages_already_in_the_page() {
        let mut page = vec![3, 5];
        merge_live_tail(&mut page, vec![5, 9], |m| Id(*m));
        assert_eq!(page, vec![3, 5, 9]);
    }

    #[test]
    fn attaches_new_thread_under_its_source_message() {
        let mut msgs = vec![Message { id: Id(1), ..Default::default() }, Message { id: Id(2), ..Default::default() }];
        let ix = attach_thread(&mut msgs, Id(2), ThreadRef { id: Id(2), name: "Plan".into(), message_count: 0 });
        assert_eq!(ix, Some(1));
        assert_eq!(msgs[1].thread.as_ref().map(|t| t.id), Some(Id(2)));
        assert!(msgs[0].thread.is_none());
        assert_eq!(attach_thread(&mut msgs, Id(9), ThreadRef { id: Id(9), name: "x".into(), message_count: 0 }), None);
    }
}

#[cfg(test)]
mod unload_tests {
    use super::*;

    fn loaded(used: u64, msgs: Vec<Message>) -> ChannelMessages {
        ChannelMessages { msgs, loaded_once: true, last_used: used, ..Default::default() }
    }

    fn msg(id: u64) -> Message {
        Message { id: Id(id), ..Default::default() }
    }

    #[test]
    fn keeps_only_what_is_shown_and_the_previous_channel() {
        let mut m = HashMap::new();
        m.insert(Id(1), loaded(1, vec![msg(10)]));
        m.insert(Id(2), loaded(2, vec![msg(20)]));
        m.insert(Id(3), loaded(3, vec![msg(30)]));
        m.insert(Id(4), loaded(4, vec![msg(40)]));
        unload_left(&mut m, &[Id(4)], |_, _| true);
        let mut left: Vec<u64> = m.keys().map(|k| k.0).collect();
        left.sort_unstable();
        assert_eq!(left, vec![3, 4]);
    }

    #[test]
    fn keeps_what_cannot_come_back_without_a_request() {
        let mut m = HashMap::new();
        m.insert(Id(1), loaded(1, vec![msg(10)]));
        m.insert(Id(2), ChannelMessages { detached: true, ..loaded(2, vec![msg(20)]) });
        m.insert(Id(3), loaded(3, vec![Message { send_state: SendState::Failed, ..msg(30) }]));
        m.insert(Id(4), loaded(4, vec![Message { flags: FLAG_EPHEMERAL, ..msg(40) }]));
        m.insert(Id(5), ChannelMessages { loading: true, ..loaded(5, Vec::new()) });
        m.insert(Id(6), loaded(6, vec![msg(60)]));
        m.insert(Id(7), loaded(7, vec![msg(70)]));
        m.insert(Id(8), loaded(8, vec![msg(80)]));
        unload_left(&mut m, &[Id(8)], |k, _| k != Id(1));
        let mut left: Vec<u64> = m.keys().map(|k| k.0).collect();
        left.sort_unstable();
        assert_eq!(left, vec![1, 2, 3, 4, 5, 7, 8]);
    }
}
