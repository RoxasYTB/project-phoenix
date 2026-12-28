use std::collections::HashMap;
use std::sync::OnceLock;

use phoenix_backend::types::commands::{ForumPost, ForumTag};
use phoenix_backend::types::home::ChannelExtra;
use phoenix_backend::types::search::{SearchPage, SearchRequest, SortOrder};
use phoenix_model::*;

pub const HELP_TAGS: [(u64, &str, &str); 4] = [(9_150_101, "Question", "❓"), (9_150_102, "Bug", "🐛"), (9_150_103, "Solved", "✅"), (9_150_104, "Wayland", "🐧")];

const HELP_POSTS: [(&str, &str, &[u64], &[&str]); 5] = [
    (
        "Window stays blank after resume on Wayland",
        "After waking the laptop the window is blank until I resize it. KDE 6, NVIDIA 580. Anyone else?",
        &[9_150_102, 9_150_104],
        &["same here on GNOME, a resize fixes it", "fixed on main, pull and rebuild", "confirmed, thanks!"],
    ),
    ("How do I build with mold?", "Is there a recommended linker setup for faster debug builds?", &[9_150_101], &["set the linker in .cargo/config.toml", "works, link time went from 9 s to 1 s"]),
    (
        "Custom status does not clear",
        "I set a status that clears after 1 hour but it is still there the next day.",
        &[9_150_102, 9_150_103],
        &["the expiry is read from the settings proto now", "solved after updating"],
    ),
    ("Best way to report a crash?", "Where should crash logs go, here or on GitHub?", &[9_150_101], &["GitHub issue with the log attached please"]),
    ("Fractional scaling looks blurry", "125 % scale renders text slightly blurry compared to 100 %.", &[9_150_104], &[]),
];

pub fn epoch() -> i64 {
    static E: OnceLock<i64> = OnceLock::new();
    *E.get_or_init(crate::now)
}

pub fn snowflake(secs: i64) -> u64 {
    ((secs * 1000 - 1_420_070_400_000).max(0) as u64) << 22
}

pub fn help_tags() -> Vec<ForumTag> {
    HELP_TAGS.iter().map(|(id, name, emoji)| ForumTag { id: Id(*id), name: (*name).into(), emoji: Some((*emoji).to_owned()), moderated: false }).collect()
}

fn help_thread(k: usize) -> (Id, i64) {
    let at = epoch() - 3_600 * (k as i64 * 9 + 1);
    (Id(snowflake(at) + 1 + k as u64), at)
}

fn author(users: &[Id], k: usize) -> Id {
    users.get(k % users.len().saturating_sub(1).max(1) + 1).copied().unwrap_or(crate::ME)
}

fn help_history(users: &[Id], k: usize) -> Vec<Message> {
    let (thread, at) = help_thread(k);
    let (_, body, _, replies) = HELP_POSTS[k];
    let first = Message { id: thread, channel: thread, author: author(users, k), timestamp: at, content: body.into(), ..Default::default() };
    let mut out = vec![first];
    for (n, r) in replies.iter().enumerate() {
        let ts = at + 600 * (n as i64 + 1);
        out.push(Message { id: Id(snowflake(ts) + 1), channel: thread, author: author(users, k + n + 1), timestamp: ts, content: (*r).into(), ..Default::default() });
    }
    out
}

pub fn help_posts(users: &[Id]) -> Vec<ForumPost> {
    (0..HELP_POSTS.len())
        .map(|k| {
            let h = help_history(users, k);
            let (title, _, tags, _) = HELP_POSTS[k];
            let owner = h[0].author;
            ForumPost {
                thread: h[0].id,
                title: title.to_owned(),
                tags: tags.iter().map(|t| Id(*t)).collect(),
                message_count: h.len() as u32 - 1,
                last_message: h.last().map(|m| m.id),
                member_ids_preview: h.iter().map(|m| m.author).fold(Vec::new(), |mut v, a| {
                    if !v.contains(&a) {
                        v.push(a);
                    }
                    v
                }),
                member_count: h.len().min(4) as u32,
                first_message: h.into_iter().next(),
                owner: Some(owner),
                pinned: false,
                archived: false,
                locked: false,
            }
        })
        .collect()
}

pub fn thread_history(users: &[Id], channel: Id) -> Option<Vec<Message>> {
    (0..HELP_POSTS.len()).find(|k| help_thread(*k).0 == channel).map(|k| help_history(users, k))
}

pub fn list_posts(mut posts: Vec<ForumPost>, tags: &[Id], match_all: bool, by_creation: bool, offset: u32) -> Vec<ForumPost> {
    if !tags.is_empty() {
        posts.retain(|p| if match_all { tags.iter().all(|t| p.tags.contains(t)) } else { tags.iter().any(|t| p.tags.contains(t)) });
    }
    if by_creation {
        posts.sort_by_key(|p| std::cmp::Reverse(p.thread.0));
    } else {
        posts.sort_by_key(|p| std::cmp::Reverse(p.last_message.unwrap_or(p.thread).0));
    }
    posts.sort_by_key(|p| !p.pinned);
    posts.into_iter().skip(offset as usize).collect()
}

pub fn new_post(title: &str, content: &str, tags: Vec<Id>) -> (ForumPost, Message) {
    let ts = crate::now();
    let thread = Id(snowflake(ts) + 7);
    let first = Message { id: thread, channel: thread, author: crate::ME, timestamp: ts, content: content.to_owned().into(), ..Default::default() };
    (
        ForumPost {
            thread,
            title: title.to_owned(),
            tags,
            message_count: 0,
            first_message: Some(first.clone()),
            owner: Some(crate::ME),
            last_message: Some(thread),
            member_ids_preview: vec![crate::ME],
            member_count: 1,
            pinned: false,
            archived: false,
            locked: false,
        },
        first,
    )
}

pub fn group_dm(users: &[User], picked: &[Id]) -> (Channel, ChannelExtra) {
    let id = Id(snowflake(crate::now()) + 3);
    let name: Vec<&str> = picked.iter().filter_map(|p| users.iter().find(|u| u.id == *p)).map(|u| u.display_name.as_ref()).collect();
    let mut members = vec![crate::ME];
    members.extend(picked.iter().copied());
    (
        Channel {
            id,
            guild: None,
            parent: None,
            name: name.join(", ").into(),
            topic: None,
            kind: ChannelKind::Text,
            position: -1,
            unread: false,
            muted: false,
            mentions: 0,
            voice_users: picked.to_vec(),
        },
        ChannelExtra { recipients: picked.len(), members, owner: Some(crate::ME), ..Default::default() },
    )
}

fn mentions_me(m: &Message) -> bool {
    m.mention_everyone || m.mention_users.contains(&crate::ME) || m.content.contains("<@1>") || m.content.contains("@everyone") || m.content.contains("@here")
}

pub fn mentions(history: &HashMap<Id, Vec<Message>>, guild_of: impl Fn(Id) -> Option<Id>, before: Option<Id>, guild: Option<Id>, everyone: bool) -> Vec<Message> {
    let mut out: Vec<Message> = history
        .values()
        .flatten()
        .filter(|m| m.author != crate::ME && mentions_me(m))
        .filter(|m| everyone || !(m.content.contains("@everyone") || m.content.contains("@here")) || m.content.contains("<@1>"))
        .filter(|m| before.is_none_or(|b| m.id.0 < b.0))
        .filter(|m| guild.is_none() || guild_of(m.channel) == guild)
        .cloned()
        .collect();
    out.sort_by_key(|m| std::cmp::Reverse(m.id.0));
    out.truncate(25);
    out
}

fn has(m: &Message, what: &str) -> bool {
    let kinds = |k: fn(&AttachmentKind) -> bool| m.attachments.iter().any(|a| k(&a.kind));
    match what {
        "link" => m.content.contains("http://") || m.content.contains("https://"),
        "embed" => !m.embeds.is_empty(),
        "file" => !m.attachments.is_empty(),
        "image" => kinds(|k| matches!(k, AttachmentKind::Image)),
        "video" => kinds(|k| matches!(k, AttachmentKind::Video)),
        "sound" => kinds(|k| matches!(k, AttachmentKind::Audio)),
        "sticker" => kinds(|k| matches!(k, AttachmentKind::Sticker(_))),
        "forward" => m.forward.is_some(),
        _ => true,
    }
}

pub fn search(history: &HashMap<Id, Vec<Message>>, guild_of: impl Fn(Id) -> Option<Id>, req: &SearchRequest) -> SearchPage {
    let q = req.content.clone().unwrap_or_default().to_lowercase();
    let mut hits: Vec<Message> = history
        .iter()
        .filter(|(ch, _)| {
            if !req.channels.is_empty() {
                return req.channels.contains(ch);
            }
            if let Some(c) = req.channel {
                return **ch == c;
            }
            req.guild.is_none() || guild_of(**ch) == req.guild
        })
        .flat_map(|(_, h)| h.iter())
        .filter(|m| q.is_empty() || m.content.to_lowercase().contains(&q))
        .filter(|m| req.authors.is_empty() || req.authors.contains(&m.author))
        .filter(|m| req.mentions.is_empty() || req.mentions.iter().any(|u| m.mention_users.contains(u) || m.content.contains(&format!("<@{}>", u.0))))
        .filter(|m| req.has.iter().all(|h| has(m, h)))
        .filter(|m| req.pinned.is_none_or(|p| m.pinned == p))
        .filter(|m| req.min_id.is_none_or(|a| m.id.0 > a.0) && req.max_id.is_none_or(|b| m.id.0 < b.0))
        .cloned()
        .collect();
    match req.sort {
        SortOrder::Oldest => hits.sort_by_key(|m| m.id.0),
        _ => hits.sort_by_key(|m| std::cmp::Reverse(m.id.0)),
    }
    let total = hits.len() as u32;
    let messages = hits.into_iter().skip(req.offset as usize).take(25).collect();
    SearchPage { total, messages, indexing: None, threads: Vec::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_posts_open_to_their_own_history() {
        let users = [Id(1), Id(2), Id(3), Id(4)];
        let posts = help_posts(&users);
        assert_eq!(posts.len(), HELP_POSTS.len());
        for p in &posts {
            let h = thread_history(&users, p.thread).unwrap();
            assert_eq!(h[0].id, p.thread);
            assert_eq!(p.message_count as usize, h.len() - 1);
        }
        let bugs = list_posts(posts.clone(), &[Id(9_150_102)], false, true, 0);
        assert_eq!(bugs.len(), 2);
        assert!(list_posts(posts, &[Id(9_150_102), Id(9_150_104)], true, true, 0).len() == 1);
    }

    #[test]
    fn search_honours_author_scope_and_paging() {
        let m = |id: u64, ch: u64, author: u64, text: &str| Message { id: Id(id), channel: Id(ch), author: Id(author), content: text.to_owned().into(), ..Default::default() };
        let mut h = HashMap::new();
        h.insert(Id(10), (0..30).map(|i| m(100 + i, 10, 2 + i % 2, "rust is fast")).collect::<Vec<_>>());
        h.insert(Id(20), vec![m(500, 20, 2, "rust elsewhere")]);
        let guild = |c: Id| Some(if c == Id(10) { Id(1) } else { Id(2) });
        let req = SearchRequest { guild: Some(Id(1)), content: Some("rust".into()), authors: vec![Id(2)], ..Default::default() };
        let page = search(&h, guild, &req);
        assert_eq!(page.total, 15);
        assert!(page.messages.iter().all(|x| x.author == Id(2) && x.channel == Id(10)));
        let next = search(&h, guild, &SearchRequest { offset: 25, ..SearchRequest { guild: Some(Id(1)), content: Some("rust".into()), ..Default::default() } });
        assert_eq!((next.total, next.messages.len()), (30, 5));
        let oldest = search(&h, guild, &SearchRequest { sort: SortOrder::Oldest, guild: Some(Id(1)), content: Some("rust".into()), ..Default::default() });
        assert_eq!(oldest.messages[0].id, Id(100));
    }
}
