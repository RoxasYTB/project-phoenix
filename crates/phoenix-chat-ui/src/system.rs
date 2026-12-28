use gpui::SharedString;
use phoenix_model::{Message, MessageKind};

use crate::icons::ChatIcon;

pub fn join_text(id: u64) -> (SharedString, SharedString) {
    let n = (id >> 22) as usize % 6;
    (phoenix_i18n::t(&format!("sys.join{n}.before"), &[]), phoenix_i18n::t(&format!("sys.join{n}.after"), &[]))
}

pub const ASSET_JOIN: &str = "https://discord.com/assets/8b9de960da063cb9.svg";
pub const ASSET_LEAVE: &str = "https://discord.com/assets/53e42368b1409f1a.svg";
pub const ASSET_CALL: &str = "https://discord.com/assets/61ccab047dad737a.svg";
pub const ASSET_CALL_MISSED: &str = "https://discord.com/assets/6f076a64de25de4b.svg";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SysIcon {
    Asset(&'static str),
    Glyph(ChatIcon, u32),
    Named(&'static str, f32, Option<usize>),
    Live,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Humanized {
    Seconds,
    Minute,
    Minutes(i64),
    Hour,
    Hours(i64),
    Day,
    Days(i64),
    Month,
    Months(i64),
    Year,
    Years(i64),
}

pub fn humanize(ms: i64) -> Humanized {
    let ms = ms.abs() as f64;
    let days_f = ms / 86_400_000.;
    let months_f = days_f * 4800. / 146_097.;
    let (s, m, h, d, mo, y) = (
        (ms / 1000.).round() as i64,
        (ms / 60_000.).round() as i64,
        (ms / 3_600_000.).round() as i64,
        days_f.round() as i64,
        months_f.round() as i64,
        (months_f / 12.).round() as i64,
    );
    if s <= 44 {
        Humanized::Seconds
    } else if m <= 1 {
        Humanized::Minute
    } else if m < 45 {
        Humanized::Minutes(m)
    } else if h <= 1 {
        Humanized::Hour
    } else if h < 22 {
        Humanized::Hours(h)
    } else if d <= 1 {
        Humanized::Day
    } else if d < 26 {
        Humanized::Days(d)
    } else if mo <= 1 {
        Humanized::Month
    } else if mo < 11 {
        Humanized::Months(mo)
    } else if y <= 1 {
        Humanized::Year
    } else {
        Humanized::Years(y)
    }
}

pub fn humanize_text(ms: i64) -> SharedString {
    humanize_in(phoenix_i18n::locale(), ms)
}

pub fn humanize_in(code: &str, ms: i64) -> SharedString {
    let (key, n) = match humanize(ms) {
        Humanized::Seconds => ("sys.dur.s", None),
        Humanized::Minute => ("sys.dur.m", None),
        Humanized::Minutes(n) => ("sys.dur.mm", Some(n)),
        Humanized::Hour => ("sys.dur.h", None),
        Humanized::Hours(n) => ("sys.dur.hh", Some(n)),
        Humanized::Day => ("sys.dur.d", None),
        Humanized::Days(n) => ("sys.dur.dd", Some(n)),
        Humanized::Month => ("sys.dur.mo", None),
        Humanized::Months(n) => ("sys.dur.mos", Some(n)),
        Humanized::Year => ("sys.dur.y", None),
        Humanized::Years(n) => ("sys.dur.yy", Some(n)),
    };
    match n {
        Some(n) => phoenix_i18n::t_in(code, key, &[("n", &n.to_string())]),
        None => phoenix_i18n::t_in(code, key, &[]),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallState {
    Missed,
    Started,
    Joinable,
}

pub fn call_state(call: Option<&phoenix_model::CallInfo>, active: bool, me: phoenix_model::Id, in_this_call: bool) -> CallState {
    if !active && call.is_some_and(|c| !c.participants.contains(&me)) {
        CallState::Missed
    } else if active && !in_this_call {
        CallState::Joinable
    } else {
        CallState::Started
    }
}

pub const ASSET_DISCOVERY_OUT: &str = "https://discord.com/assets/49dd33256719a93e.svg";
pub const ASSET_DISCOVERY_BACK: &str = "https://discord.com/assets/5c56b22c17556059.svg";

pub const FALLBACK_TYPES: [u8; 3] = [35, 50, 64];

pub const AUTOMOD_TYPES: [u8; 4] = [36, 37, 38, 39];

pub const AUTOMOD_AVATAR: &str = "https://discord.com/assets/32336875baac6ac1.png";

pub const INTEGRATIONS_ARTICLE: &str = "15104189280151";

#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Text(String),
    Author,
    Strong(String),
    Name(String),
    Link(usize, String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SysLink {
    EditGroup,
    Guild,
    GuildSettings,
    Followed,
    JoinStream,
    HelpCenter,
    Learn,
    Inert,
}

#[derive(Clone, Debug, Default)]
pub struct SysCtx<'a> {
    pub type_id: u8,
    pub content: &'a str,
    pub group_dm: bool,
    pub forum_post: bool,
    pub guild_name: Option<&'a str>,
    pub data: Option<&'a phoenix_model::SysData>,
    pub stream: Option<StreamRef>,
    pub mine: bool,
    pub other: Option<String>,
    pub time: String,
    pub names: Vec<String>,
    pub call_ms: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamRef {
    pub channel: String,
    pub activity: Option<String>,
    pub ended_ms: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Generic {
    pub icon: SysIcon,
    pub segs: Vec<Seg>,
    pub links: &'static [SysLink],
    pub strong_text: bool,
}

pub fn parse_template(tpl: &str, vars: &[(&str, String)]) -> Vec<Seg> {
    let fill = |s: &str| {
        let mut o = String::new();
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            o.push_str(&rest[..i]);
            let tail = &rest[i..];
            match tail.find('}').and_then(|j| vars.iter().find(|(k, _)| **k == tail[1..j]).map(|(_, v)| (j, v))) {
                Some((j, v)) => {
                    o.push_str(v);
                    rest = &tail[j + 1..];
                }
                None => {
                    o.push('{');
                    rest = &tail[1..];
                }
            }
        }
        o.push_str(rest);
        o
    };
    let mut out = Vec::new();
    let mut rest = tpl;
    let mut links = 0;
    while !rest.is_empty() {
        let next = ["{u}", "**", "<", "["].iter().filter_map(|m| rest.find(m).map(|i| (i, *m))).min_by_key(|(i, _)| *i);
        let Some((i, m)) = next else {
            out.push(Seg::Text(fill(rest)));
            break;
        };
        if i > 0 {
            out.push(Seg::Text(fill(&rest[..i])));
        }
        rest = &rest[i + m.len()..];
        let close = match m {
            "{u}" => {
                out.push(Seg::Author);
                continue;
            }
            "**" => "**",
            "<" => ">",
            _ => "]",
        };
        let end = rest.find(close).unwrap_or(rest.len());
        let inner = fill(&rest[..end]);
        out.push(match m {
            "**" => Seg::Strong(inner),
            "<" => Seg::Name(inner),
            _ => {
                links += 1;
                Seg::Link(links - 1, inner)
            }
        });
        rest = rest.get(end + close.len()..).unwrap_or("");
    }
    out.retain(|s| !matches!(s, Seg::Text(t) if t.is_empty()));
    out
}

pub fn boost_count(content: &str) -> u32 {
    match content.trim().parse::<f64>() {
        Ok(n) if n.is_finite() && n >= 1. => n as u32,
        _ => 1,
    }
}

pub fn effective_type(msg: &Message) -> u8 {
    match msg.kind {
        MessageKind::Boost(t) => 8 + t.min(3),
        MessageKind::ChannelNameChange => 4,
        MessageKind::StageStart => 27,
        MessageKind::StageEnd => 28,
        MessageKind::StageSpeaker => 29,
        MessageKind::StageTopic => 31,
        _ => msg.type_id,
    }
}

pub fn generic_in(code: &str, ctx: &SysCtx) -> Option<Generic> {
    use phoenix_theme::generated::idx;
    use SysLink::*;
    let tr = |k: &str| phoenix_i18n::t_in(code, k, &[]).to_string();
    let pen = SysIcon::Named("chat/edit", 12., None);
    let stage = |tint: Option<usize>| SysIcon::Named("stage", 24., tint);
    let warn = SysIcon::Named("settings/circle-error", 16., Some(idx::TEXT_FEEDBACK_WARNING));
    let guild = ctx.guild_name.unwrap_or("this server").to_string();
    let n = boost_count(ctx.content);
    let mut vars: Vec<(&str, String)> = vec![("c", ctx.content.to_string()), ("g", guild), ("n", n.to_string())];
    let (icon, key, links, strong_text): (SysIcon, &str, &'static [SysLink], bool) = match ctx.type_id {
        4 if ctx.group_dm && ctx.content.is_empty() => (pen, "sys.rename_group_clear", &[EditGroup], false),
        4 if ctx.group_dm => (pen, "sys.rename_group", &[EditGroup], false),
        4 if ctx.forum_post => (pen, "sys.rename_post", &[], false),
        4 => (pen, "sys.rename", &[], false),
        5 => (pen, "sys.group_icon", &[EditGroup], false),
        8..=11 => {
            let gem = SysIcon::Named("chat/boost", 16., Some(idx::GUILD_BOOSTING_PINK));
            let tier = ctx.type_id - 8;
            if tier == 0 || ctx.guild_name.is_none() {
                (gem, if n > 1 { "sys.boost_n" } else { "sys.boost" }, &[], false)
            } else {
                vars.push(("t", tr(&format!("sys.boost_tier{tier}"))));
                (gem, if n > 1 { "sys.boost_tier_n" } else { "sys.boost_tier" }, &[], false)
            }
        }
        12 => (SysIcon::Asset(ASSET_JOIN), "sys.follow_add", &[Followed], false),
        14 => (SysIcon::Asset(ASSET_DISCOVERY_OUT), "sys.discovery_out", &[Guild, GuildSettings], false),
        15 => (SysIcon::Asset(ASSET_DISCOVERY_BACK), "sys.discovery_back", &[], false),
        16 => (warn, "sys.discovery_warn1", &[Guild], false),
        17 => (warn, "sys.discovery_warn3", &[Guild], false),
        27 => (stage(Some(idx::GREEN_360)), "sys.stage_start", &[], true),
        28 => (stage(None), "sys.stage_end", &[], true),
        29 => (SysIcon::Named("sys/mic-arrow-right", 24., None), "sys.stage_speaker", &[], true),
        30 => (SysIcon::Named("sys/hand-request-speak", 24., None), "sys.stage_hand", &[], true),
        31 => (stage(None), "sys.stage_topic", &[], true),
        13 => {
            let st = ctx.stream.as_ref()?;
            vars.push(("ch", st.channel.clone()));
            match st.ended_ms {
                Some(ms) => {
                    vars.push(("d", humanize_in(code, ms).to_string()));
                    (SysIcon::Named("voice/screen-x", 20., None), "sys.stream_ended", &[], false)
                }
                None => {
                    vars.push(("act", st.activity.clone().unwrap_or_else(|| "unknown".into())));
                    (SysIcon::Live, "sys.stream_live", &[JoinStream], false)
                }
            }
        }
        25 => {
            let d = ctx.data?;
            vars.push(("t", d.tier_name.as_deref().unwrap_or_default().to_string()));
            vars.push(("m", d.months.to_string()));
            let key = match (d.months > 0, d.renewal) {
                (true, true) if d.months == 1 => "sys.role_sub_renew_months1",
                (true, true) => "sys.role_sub_renew_months",
                (true, false) if d.months == 1 => "sys.role_sub_months1",
                (true, false) => "sys.role_sub_months",
                (false, true) => "sys.role_sub_renew",
                (false, false) => "sys.role_sub",
            };
            (SysIcon::Asset(ASSET_JOIN), key, &[Inert], false)
        }
        32 => match ctx.data.and_then(|d| d.app_name.as_deref()) {
            Some(a) => {
                vars.push(("a", a.to_string()));
                (SysIcon::Named("sys/ticket", 24., None), "sys.app_premium", &[], false)
            }
            None => (SysIcon::Named("sys/ticket", 24., None), "sys.app_premium_deleted", &[], false),
        },
        33 | 34 => {
            let added = ctx.type_id == 33;
            let icon = SysIcon::Asset(if added { ASSET_JOIN } else { ASSET_LEAVE });
            match ctx.data.and_then(|d| d.app_name.as_deref()) {
                Some(a) => {
                    vars.push(("a", a.to_string()));
                    (icon, if added { "sys.app_added" } else { "sys.app_removed" }, &[Inert, HelpCenter], false)
                }
                None => (icon, if added { "sys.app_added_deleted" } else { "sys.app_removed_deleted" }, &[HelpCenter], false),
            }
        }
        36 => {
            vars.push(("time", ctx.time.clone()));
            (SysIcon::Asset(AUTOMOD_AVATAR), "sys.alert_on", &[], false)
        }
        37 => (SysIcon::Asset(AUTOMOD_AVATAR), "sys.alert_off", &[], false),
        38 => (SysIcon::Asset(AUTOMOD_AVATAR), "sys.alert_raid", &[], false),
        39 => (SysIcon::Asset(AUTOMOD_AVATAR), "sys.alert_resolved", &[], false),
        44 => {
            vars.push(("p", ctx.data.and_then(|d| d.product.as_deref())?.to_string()));
            (SysIcon::Asset(ASSET_JOIN), "sys.purchase", &[Inert], false)
        }
        52 => (SysIcon::Asset(ASSET_JOIN), "sys.join_request_approved", &[], false),
        53 => (SysIcon::Asset(ASSET_LEAVE), "sys.join_request_rejected", &[], false),
        54 => (SysIcon::Asset(ASSET_LEAVE), "sys.join_request_withdrawn", &[], false),
        58..=62 => {
            let (icon, key) = match ctx.type_id {
                58 => ("chat/trash", "sys.report_deleted"),
                59 => ("mod/clock-warning", "sys.report_timeout"),
                60 => ("mod/user-minus", "sys.report_kick"),
                61 => ("mod/hammer", "sys.report_ban"),
                _ => ("check-small", "sys.report_closed"),
            };
            vars.push(("o", ctx.other.clone().unwrap_or_default()));
            (SysIcon::Named(icon, 20., None), key, &[], false)
        }
        49 => {
            vars.push(("a", ctx.data.and_then(|d| d.app_name.as_deref())?.to_string()));
            (SysIcon::Named("refresh", 18., Some(idx::STATUS_POSITIVE)), "sys.lobby_linked", &[Learn], false)
        }
        51 => {
            vars.push(("a", ctx.data.and_then(|d| d.app_name.as_deref())?.to_string()));
            (SysIcon::Named("game-controller", 18., None), "sys.in_game_nux", &[Learn], false)
        }
        65 => {
            let icon = SysIcon::Named("speaker", 24., Some(idx::STATUS_POSITIVE));
            match ctx.call_ms {
                None => (icon, "sys.vs_started", &[Inert], false),
                Some(ms) => {
                    vars.push(("d", humanize_in(code, ms).to_string()));
                    let n = ctx.names.len();
                    for (k, v) in ["a", "b"].into_iter().zip(ctx.names.iter()) {
                        vars.push((k, v.clone()));
                    }
                    vars.push(("o", n.saturating_sub(1).to_string()));
                    let key = match n {
                        0 => "sys.vs_1",
                        1 => "sys.vs_2",
                        2 => "sys.vs_3",
                        _ => "sys.vs_n",
                    };
                    (icon, key, &[], false)
                }
            }
        }
        67 => {
            vars.push(("o", ctx.other.clone()?));
            vars.push(("note", ctx.content.to_string()));
            let key = match (ctx.mine, ctx.content.is_empty()) {
                (true, false) => "sys.friend_accepted_by_me_note",
                (false, false) => "sys.friend_accepted_note",
                (true, true) => "sys.friend_accepted_by_me",
                (false, true) => "sys.friend_accepted",
            };
            (SysIcon::Named("user-check", 18., Some(idx::STATUS_POSITIVE)), key, &[], false)
        }
        _ => return None,
    };
    Some(Generic { icon, segs: parse_template(&tr(key), &vars), links, strong_text })
}

pub fn split_words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_space = false;
    for ch in text.chars() {
        let breaking = ch.is_whitespace() && ch != '\u{a0}';
        if breaking {
            in_space = true;
        } else if in_space {
            out.push(std::mem::take(&mut cur));
            in_space = false;
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn split_punct(w: String) -> Vec<String> {
    let core = w.trim_end();
    let space = &w[core.len()..];
    let word = core.trim_end_matches(|ch: char| ch.is_ascii_punctuation() || matches!(ch, '،' | '؛' | '؟' | '…'));
    let punct = &core[word.len()..];
    [word, punct, space].into_iter().filter(|p| !p.is_empty()).map(str::to_owned).collect()
}


pub fn format_alert(code: &str, t: chrono::NaiveDateTime) -> String {
    if phoenix_i18n::month_first(code) { t.format("%m/%d/%Y, %-I:%M %p").to_string() } else { t.format("%d/%m/%Y %H:%M").to_string() }
}

pub fn alert_time(content: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(content.trim())
        .ok()
        .map(|d| format_alert(phoenix_i18n::locale(), d.with_timezone(&chrono::Local).naive_local()))
        .unwrap_or_default()
}

pub fn is_system(kind: MessageKind) -> bool {
    !matches!(kind, MessageKind::Default | MessageKind::Reply)
}

pub const SUPPRESS_JOIN_NOTIFICATION_REPLIES: u64 = 1 << 3;

pub const WAVE_STICKERS: [(u64, bool); 6] = [
    (749054660769218631, false),
    (751606379340365864, false),
    (754108890559283200, false),
    (781291131828699156, true),
    (816087792291282944, false),
    (819128604311027752, false),
];

pub fn wave_sticker(me: u64, msg: u64) -> (u64, bool) {
    WAVE_STICKERS[((me >> 22) + (msg >> 22)) as usize % WAVE_STICKERS.len()]
}

pub fn poll_field<'a>(msg: &'a Message, name: &str) -> Option<&'a str> {
    msg.embeds.first()?.fields.iter().find(|f| f.name.as_ref() == name).map(|f| f.value.as_ref())
}

pub fn truncate_question(q: &str) -> String {
    if q.chars().count() > 50 { q.chars().take(49).collect::<String>() + "\u{2026}" } else { q.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(g: &Generic) -> String {
        g.segs
            .iter()
            .map(|s| match s {
                Seg::Text(t) => t.clone(),
                Seg::Author => "@U".into(),
                Seg::Strong(t) => format!("**{t}**"),
                Seg::Name(t) => format!("<{t}>"),
                Seg::Link(i, t) => format!("[{i}:{t}]"),
            })
            .collect::<String>()
            .replace('\u{a0}', " ")
    }

    fn sys_gen(code: &str, type_id: u8, content: &str) -> Generic {
        generic_in(code, &SysCtx { type_id, content, guild_name: Some("Aperture"), ..Default::default() }).unwrap()
    }

    #[test]
    fn template_parser_keeps_user_text_literal() {
        let v = vec![("c", "**{g}** [x] <y>".to_string()), ("g", "G".to_string())];
        assert_eq!(
            parse_template("{u} a: **{c}** [{g}] <{c}>", &v),
            vec![
                Seg::Author,
                Seg::Text(" a: ".into()),
                Seg::Strong("**{g}** [x] <y>".into()),
                Seg::Text(" ".into()),
                Seg::Link(0, "G".into()),
                Seg::Text(" ".into()),
                Seg::Name("**{g}** [x] <y>".into()),
            ]
        );
        assert_eq!(split_words("a b\u{a0}: c"), vec!["a ", "b\u{a0}: ", "c"]);
        assert_eq!(split_punct("الآن. ".into()), vec!["الآن", ".", " "]);
        assert_eq!(split_punct(". ".into()), vec![".", " "]);
        assert_eq!(split_punct("تتم".into()), vec!["تتم"]);
    }

    #[test]
    fn channel_and_group_renames_follow_the_client() {
        let g = sys_gen("fr", 4, "général");
        assert_eq!(g.icon, SysIcon::Named("chat/edit", 12., None));
        assert_eq!(plain(&g), "@U a changé le nom du salon : **général**");
        assert_eq!(plain(&sys_gen("en", 4, "general")), "@U changed the channel name: **general**");
        let post = generic_in("fr", &SysCtx { type_id: 4, content: "Idée", forum_post: true, ..Default::default() }).unwrap();
        assert_eq!(plain(&post), "@U a changé le titre du post : **Idée**");
        let group = generic_in("fr", &SysCtx { type_id: 4, content: "Les amis", group_dm: true, ..Default::default() }).unwrap();
        assert_eq!(plain(&group), "@U a changé le nom du groupe : <Les amis>. [0:Modifier le groupe]");
        assert_eq!(group.links, &[SysLink::EditGroup]);
        let cleared = generic_in("en", &SysCtx { type_id: 4, content: "", group_dm: true, ..Default::default() }).unwrap();
        assert_eq!(plain(&cleared), "@U removed the custom group name. [0:Edit Group]");
        let icon = sys_gen("fr", 5, "");
        assert_eq!(plain(&icon), "@U a changé l'icône du groupe. [0:Modifier le groupe]");
        assert_eq!(icon.icon, SysIcon::Named("chat/edit", 12., None));
    }

    #[test]
    fn boosts_follow_the_client() {
        use phoenix_theme::generated::idx;
        let b = sys_gen("fr", 8, "");
        assert_eq!(b.icon, SysIcon::Named("chat/boost", 16., Some(idx::GUILD_BOOSTING_PINK)));
        assert_eq!(plain(&b), "@U vient de booster le serveur !");
        assert_eq!(plain(&sys_gen("fr", 8, "3")), "@U vient de booster le serveur **3** fois !");
        assert_eq!(plain(&sys_gen("fr", 9, "")), "@U vient de booster le serveur ! Aperture a atteint **Niveau 1 !**");
        assert_eq!(plain(&sys_gen("fr", 10, "2")), "@U vient de booster le serveur **2** fois ! Aperture a atteint le niveau **Niveau 2 !**");
        assert_eq!(plain(&sys_gen("en", 11, "")), "@U just boosted the server! Aperture has achieved **Level 3!**");
        let no_guild = generic_in("en", &SysCtx { type_id: 11, content: "", ..Default::default() }).unwrap();
        assert_eq!(plain(&no_guild), "@U just boosted the server!");
        assert_eq!(boost_count("0"), 1);
        assert_eq!(boost_count("x"), 1);
        assert_eq!(boost_count(" 4 "), 4);
    }

    #[test]
    fn follow_and_discovery_follow_the_client() {
        use phoenix_theme::generated::idx;
        let f = sys_gen("fr", 12, "Phoenix #annonces");
        assert_eq!(f.icon, SysIcon::Asset(ASSET_JOIN));
        assert_eq!(plain(&f), "@U a ajouté [0:Phoenix #annonces] dans ce salon. Les mises à jour les plus importantes s'afficheront ici.");
        let out = sys_gen("en", 14, "");
        assert_eq!(out.icon, SysIcon::Asset(ASSET_DISCOVERY_OUT));
        assert_eq!(out.links, &[SysLink::Guild, SysLink::GuildSettings]);
        assert!(plain(&out).starts_with("[0:Aperture] has been removed from Server Discovery"));
        assert!(plain(&out).contains("Check [1:Server Settings] for more details."));
        let back = sys_gen("fr", 15, "");
        assert_eq!(back.icon, SysIcon::Asset(ASSET_DISCOVERY_BACK));
        assert!(!back.segs.contains(&Seg::Author));
        let w = generic_in("en", &SysCtx { type_id: 16, ..Default::default() }).unwrap();
        assert_eq!(w.icon, SysIcon::Named("settings/circle-error", 16., Some(idx::TEXT_FEEDBACK_WARNING)));
        assert!(plain(&w).starts_with("[0:this server] has failed Discovery activity requirements for 1 week."));
        assert!(plain(&sys_gen("fr", 17, "")).contains("pendant 3 semaines d'affilée"));
    }

    #[test]
    fn stage_messages_follow_the_client() {
        use phoenix_theme::generated::idx;
        let s = sys_gen("fr", 27, "Réunion");
        assert_eq!(s.icon, SysIcon::Named("stage", 24., Some(idx::GREEN_360)));
        assert!(s.strong_text);
        assert_eq!(plain(&s), "@U a commencé **Réunion**");
        assert_eq!(plain(&sys_gen("fr", 28, "Réunion")), "@U a mis fin à **Réunion**");
        assert_eq!(plain(&sys_gen("en", 29, "")), "@U is now a speaker.");
        assert_eq!(sys_gen("en", 30, "").icon, SysIcon::Named("sys/hand-request-speak", 24., None));
        assert_eq!(plain(&sys_gen("fr", 30, "")), "@U a demandé à prendre la parole.");
        assert_eq!(plain(&sys_gen("fr", 31, "Sujet")), "@U a changé le sujet de la conférence : **Sujet**");
    }

    #[test]
    fn role_subscription_app_and_purchase_messages_follow_the_client() {
        let d = phoenix_model::SysData { app_name: Some("Bot".into()), tier_name: Some("Or".into()), months: 3, product: Some("Pack".into()), ..Default::default() };
        let one = phoenix_model::SysData { months: 1, ..d.clone() };
        let renew = phoenix_model::SysData { months: 0, renewal: true, ..d.clone() };
        let bare = phoenix_model::SysData::default();
        let g = |code: &str, type_id: u8, data: &phoenix_model::SysData| generic_in(code, &SysCtx { type_id, guild_name: Some("Aperture"), data: Some(data), ..Default::default() });
        let sub = g("fr", 25, &d).unwrap();
        assert_eq!(sub.icon, SysIcon::Asset(ASSET_JOIN));
        assert_eq!(plain(&sub), "@U a un abonnement **Or** à [0:Aperture] depuis 3 mois !");
        assert_eq!(plain(&g("en", 25, &one).unwrap()), "@U joined **Or** and has been a subscriber of [0:Aperture] for 1 month!");
        assert_eq!(plain(&g("en", 25, &renew).unwrap()), "@U renewed **Or** in their [0:Aperture] membership!");
        assert!(generic_in("fr", &SysCtx { type_id: 25, ..Default::default() }).is_none());
        let premium = g("fr", 32, &d).unwrap();
        assert_eq!(premium.icon, SysIcon::Named("sys/ticket", 24., None));
        assert_eq!(plain(&premium), "@U a fait passer Bot à la version premium sur ce serveur ! 🎉");
        assert_eq!(plain(&g("en", 32, &bare).unwrap()), "@U upgraded a deleted application to premium for this server! 🎉");
        let added = g("en", 33, &d).unwrap();
        assert_eq!(plain(&added), "@U added the [0:Bot] app. See our [1:help center] for more info.");
        assert_eq!(added.links, &[SysLink::Inert, SysLink::HelpCenter]);
        let removed = g("fr", 34, &bare).unwrap();
        assert_eq!(removed.icon, SysIcon::Asset(ASSET_LEAVE));
        assert_eq!(plain(&removed), "@U a enlevé une application supprimée. Visite notre [0:centre d'aide] pour plus d'informations.");
        assert_eq!(removed.links, &[SysLink::HelpCenter]);
        assert_eq!(plain(&g("fr", 44, &d).unwrap()), "@U a acheté [0:Pack] !");
        assert!(g("fr", 44, &bare).is_none());
    }

    #[test]
    fn join_requests_and_reports_follow_the_client() {
        let ok = sys_gen("fr", 52, "");
        assert_eq!(ok.icon, SysIcon::Asset(ASSET_JOIN));
        assert_eq!(plain(&ok), "Cette candidature a été approuvée ! Bienvenue !");
        assert_eq!(sys_gen("en", 53, "").icon, SysIcon::Asset(ASSET_LEAVE));
        assert_eq!(plain(&sys_gen("en", 53, "")), "This application was rejected.");
        assert_eq!(plain(&sys_gen("fr", 54, "")), "Cette candidature a été retirée.");
        let r = |t: u8| generic_in("en", &SysCtx { type_id: t, other: Some("Bob".into()), ..Default::default() }).unwrap();
        assert_eq!(plain(&r(61)), "@U banned <Bob>");
        assert_eq!(r(61).icon, SysIcon::Named("mod/hammer", 20., None));
        assert_eq!(plain(&r(60)), "@U kicked <Bob>");
        assert_eq!(r(60).icon, SysIcon::Named("mod/user-minus", 20., None));
        assert_eq!(plain(&r(59)), "@U timed out <Bob>");
        assert_eq!(r(59).icon, SysIcon::Named("mod/clock-warning", 20., None));
        assert_eq!(plain(&r(58)), "@U deleted the message");
        assert_eq!(r(58).icon, SysIcon::Named("chat/trash", 20., None));
        assert_eq!(plain(&r(62)), "@U resolved this flag");
        assert_eq!(r(62).icon, SysIcon::Named("check-small", 20., None));
    }

    #[test]
    fn streams_follow_the_client() {
        assert!(generic_in("en", &SysCtx { type_id: 13, ..Default::default() }).is_none());
        let live = StreamRef { channel: "Salon".into(), activity: None, ended_ms: None };
        let g = generic_in("fr", &SysCtx { type_id: 13, stream: Some(live.clone()), ..Default::default() }).unwrap();
        assert_eq!(g.icon, SysIcon::Live);
        assert_eq!(plain(&g), "@U is live! Now streaming unknown. [0:Join Stream]");
        assert_eq!(g.links, &[SysLink::JoinStream]);
        let game = StreamRef { activity: Some("Portal 2".into()), ..live.clone() };
        assert_eq!(plain(&generic_in("en", &SysCtx { type_id: 13, stream: Some(game), ..Default::default() }).unwrap()), "@U is live! Now streaming Portal 2. [0:Join Stream]");
        let ended = StreamRef { ended_ms: Some(23 * 60_000), ..live };
        let e = generic_in("en", &SysCtx { type_id: 13, stream: Some(ended), ..Default::default() }).unwrap();
        assert_eq!(e.icon, SysIcon::Named("voice/screen-x", 20., None));
        assert_eq!(plain(&e), "@U was live for 23 minutes in Salon");
    }

    #[test]
    fn safety_alerts_and_friend_requests_follow_the_client() {
        let on = generic_in("en", &SysCtx { type_id: 36, time: "11/25/2026, 9:30 PM".into(), ..Default::default() }).unwrap();
        assert_eq!(plain(&on), "@U enabled security actions until 11/25/2026, 9:30 PM.");
        assert_eq!(plain(&sys_gen("fr", 37, "")), "@U a désactivé les actions de cybersécurité.");
        assert_eq!(plain(&sys_gen("en", 38, "")), "@U reported a raid in Aperture.");
        assert_eq!(plain(&sys_gen("fr", 39, "")), "@U a résolu une alerte d'activité.");
        for t in AUTOMOD_TYPES {
            assert!(!FALLBACK_TYPES.contains(&t));
        }
        let t = chrono::NaiveDate::from_ymd_opt(2026, 11, 25).unwrap().and_hms_opt(21, 30, 0).unwrap();
        assert_eq!(format_alert("fr", t), "25/11/2026 21:30");
        assert_eq!(format_alert("en-US", t), "11/25/2026, 9:30 PM");
        assert_eq!(format_alert("en-GB", t), "25/11/2026 21:30");
        assert_eq!(alert_time("pas une date"), "");
        let f = |code: &str, mine: bool, content: &str| generic_in(code, &SysCtx { type_id: 67, mine, content, other: Some("Bob".into()), ..Default::default() }).unwrap();
        assert_eq!(plain(&f("fr", true, "salut")), "Tu as accepté la demande d'ami envoyée par <Bob>. Il/Elle a dit : <salut>");
        assert_eq!(plain(&f("en", false, "")), "<Bob> accepted your friend request.");
        assert_eq!(plain(&f("en", true, "")), "You accepted <Bob>'s friend request.");
        assert_eq!(plain(&f("fr", false, "yo")), "<Bob> a accepté ta demande d'ami. Tu as dit : <yo>");
        assert_eq!(f("fr", false, "").icon, SysIcon::Named("user-check", 18., Some(phoenix_theme::generated::idx::STATUS_POSITIVE)));
        assert!(generic_in("fr", &SysCtx { type_id: 67, ..Default::default() }).is_none());
    }

    #[test]
    fn voice_session_lobby_and_in_game_cards() {
        let vs = |code: &str, names: &[&str], ms: Option<i64>| {
            plain(&generic_in(code, &SysCtx { type_id: 65, names: names.iter().map(|n| n.to_string()).collect(), call_ms: ms, ..Default::default() }).unwrap())
        };
        assert_eq!(vs("fr", &[], None), "@U a lancé [0:une discussion vocale].");
        assert_eq!(vs("en", &[], Some(120_000)), "@U was hanging out for 2 minutes.");
        assert_eq!(vs("fr", &["Bob"], Some(3_600_000)), "@U et <Bob> étaient en discussion vocale pendant une heure.");
        assert_eq!(vs("en", &["Bob", "Eve"], Some(30_000)), "@U, <Bob>, and <Eve> were hanging out for a few seconds.");
        assert_eq!(vs("fr", &["Bob", "Eve", "Joe"], Some(30_000)), "@U, <Bob>, et <2 autres> étaient en discussion vocale pendant quelques secondes.");
        let g = generic_in("fr", &SysCtx { type_id: 65, ..Default::default() }).unwrap();
        assert_eq!(g.icon, SysIcon::Named("speaker", 24., Some(phoenix_theme::generated::idx::STATUS_POSITIVE)));
        let app = phoenix_model::SysData { app_name: Some("Jeu".into()), ..Default::default() };
        let lobby = generic_in("en", &SysCtx { type_id: 49, data: Some(&app), ..Default::default() }).unwrap();
        assert_eq!(plain(&lobby), "@U has linked this channel to <Jeu>. Messages are now syncing. [0:Learn More]");
        assert_eq!(lobby.links, &[SysLink::Learn]);
        assert!(generic_in("en", &SysCtx { type_id: 49, ..Default::default() }).is_none());
        let nux = generic_in("fr", &SysCtx { type_id: 51, data: Some(&app), ..Default::default() }).unwrap();
        assert!(plain(&nux).starts_with("@U t'a envoyé un message depuis <Jeu>. "));
        assert!(generic_in("fr", &SysCtx { type_id: 51, ..Default::default() }).is_none());
        for t in [24u8, 48, 49, 51, 65] {
            assert!(!FALLBACK_TYPES.contains(&t));
        }
    }

    #[test]
    fn hidden_and_user_types() {
        for t in [0u8, 19, 20, 22, 40, 42, 55, 56, 57, 63] {
            assert!(generic_in("fr", &SysCtx { type_id: t, ..Default::default() }).is_none(), "{t}");
            assert!(!FALLBACK_TYPES.contains(&t));
        }
        let m = Message { kind: MessageKind::Boost(2), ..Default::default() };
        assert_eq!(effective_type(&m), 10);
        let m = Message { kind: MessageKind::OtherSystem, type_id: 30, ..Default::default() };
        assert_eq!(effective_type(&m), 30);
    }

    #[test]
    fn call_durations_follow_moment_humanize() {
        let s = 1000;
        let m = 60 * s;
        let h = 60 * m;
        let d = 24 * h;
        assert_eq!(humanize(0), Humanized::Seconds);
        assert_eq!(humanize(44 * s + 499), Humanized::Seconds);
        assert_eq!(humanize(44 * s + 500), Humanized::Minute);
        assert_eq!(humanize(89 * s), Humanized::Minute);
        assert_eq!(humanize(90 * s), Humanized::Minutes(2));
        assert_eq!(humanize(44 * m + 29 * s), Humanized::Minutes(44));
        assert_eq!(humanize(44 * m + 30 * s), Humanized::Hour);
        assert_eq!(humanize(89 * m), Humanized::Hour);
        assert_eq!(humanize(90 * m), Humanized::Hours(2));
        assert_eq!(humanize(21 * h + 29 * m), Humanized::Hours(21));
        assert_eq!(humanize(21 * h + 30 * m), Humanized::Day);
        assert_eq!(humanize(36 * h), Humanized::Days(2));
        assert_eq!(humanize(25 * d + 11 * h), Humanized::Days(25));
        assert_eq!(humanize(26 * d), Humanized::Month);
        assert_eq!(humanize(46 * d), Humanized::Months(2));
        assert_eq!(humanize(320 * d), Humanized::Year);
        assert_eq!(humanize(600 * d), Humanized::Years(2));
        assert_eq!(humanize(-5 * s), Humanized::Seconds);
    }

    #[test]
    fn call_states_follow_the_client() {
        use phoenix_model::{CallInfo, Id};
        let me = Id(1);
        let ended = CallInfo { participants: vec![Id(2)], duration_ms: Some(5000) };
        assert_eq!(call_state(Some(&ended), false, me, false), CallState::Missed);
        let joined = CallInfo { participants: vec![Id(2), me], duration_ms: Some(5000) };
        assert_eq!(call_state(Some(&joined), false, me, false), CallState::Started);
        assert_eq!(call_state(None, false, me, false), CallState::Started);
        let ongoing = CallInfo { participants: vec![Id(2)], duration_ms: None };
        assert_eq!(call_state(Some(&ongoing), true, me, false), CallState::Joinable);
        assert_eq!(call_state(Some(&ongoing), true, me, true), CallState::Started);
    }

    #[test]
    fn poll_result_title_is_cut_like_the_client() {
        let q = "[Test Phoenix] envoyé depuis le client Rust (Phoenix) — sondage de test : quelle réponse ?";
        assert_eq!(super::truncate_question(q), "[Test Phoenix] envoyé depuis le client Rust (Phoe\u{2026}");
        assert_eq!(super::truncate_question("court"), "court");
    }

    #[test]
    fn join_text_is_stable() {
        assert_eq!(join_text(1 << 22), join_text(1 << 22));
        assert!(is_system(MessageKind::Join));
        assert!(!is_system(MessageKind::Reply));
        assert_eq!(wave_sticker(0, 0).0, 749054660769218631);
        assert_eq!(wave_sticker(3 << 22, 0), (781291131828699156, true));
    }
}
