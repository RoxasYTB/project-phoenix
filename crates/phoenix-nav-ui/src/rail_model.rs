use gpui::SharedString;
use phoenix_backend::{backend::Backend as _, voice_flags::flags};
use phoenix_host::AppHost;
use phoenix_model::{ChannelKind, Guild, Id, VoiceFlags};

use crate::rail::*;
use crate::rail_host::RailEntry;

pub trait RailSource: AppHost + phoenix_home_ui::slices::UiSlices {
    fn guild_channel_ids(&self, guild: Id) -> Option<&[Id]>;
    fn rail_dm_ids(&self) -> &[Id];
    fn call_users(&self, dm: Id) -> &[Id];
}

fn self_live<H: RailSource>(app: &H) -> bool {
    app.voice().own_stream.is_some() || app.own_stream_pending()
}

enum RailItem<'a> {
    Guild(&'a Guild),
    Folder { id: u64, name: SharedString, color: u32, guilds: Vec<&'a Guild>, open: bool },
}

fn rail<H: RailSource>(app: &H) -> Vec<RailItem<'_>> {
    let by_id = |g: Id| app.guilds().iter().find(|x| x.id == g);
    let in_folders: std::collections::HashSet<Id> =
        app.nav().folders.iter().flat_map(|f| f.guilds.iter().copied()).collect();
    let mut out: Vec<RailItem> =
        app.guilds().iter().filter(|g| !in_folders.contains(&g.id)).map(RailItem::Guild).collect();
    for f in &app.nav().folders {
        let guilds: Vec<&Guild> = f.guilds.iter().filter_map(|g| by_id(*g)).collect();
        match f.id {
            Some(id) if !guilds.is_empty() => {
                let name = f.name.clone().unwrap_or_else(|| {
                    guilds.iter().map(|g| g.name.as_ref()).collect::<Vec<_>>().join(", ").into()
                });
                out.push(RailItem::Folder {
                    id,
                    name,
                    color: f.color.filter(|c| *c != 0).unwrap_or(FOLDER_DEFAULT),
                    open: app.nav().expanded_folders.contains(&id),
                    guilds,
                });
            }
            _ => out.extend(guilds.into_iter().map(RailItem::Guild)),
        }
    }
    out
}

pub fn flat_guild_order<H: RailSource>(app: &H) -> Vec<Id> {
    rail(app)
        .into_iter()
        .flat_map(|item| match item {
            RailItem::Guild(g) => vec![g.id],
            RailItem::Folder { guilds, .. } => guilds.iter().map(|g| g.id).collect(),
        })
        .collect()
}

pub fn collect_guild_tooltip<H: RailSource>(app: &H, g: &Guild) -> GuildTooltipState {
    let prefs = app.backend().notify_prefs();
    let guild_muted = prefs.as_ref().is_some_and(|p| p.is_guild_muted(Some(g.id.0)));
    let muted_until = prefs.as_ref().and_then(|p| p.guilds.get(&g.id.0)).and_then(|p| p.until).filter(|_| guild_muted);
    let Some(chans) = app.guild_channel_ids(g.id) else {
        return GuildTooltipState { muted: guild_muted, muted_until, ..Default::default() };
    };
    let connected = app.vc().voice_channel.is_some_and(|v| chans.contains(&v));
    let me = app.me().id;
    let self_stream = connected && (self_live(app) || flags(me).stream);
    let mut participants = Vec::new();
    for ch in chans.iter().filter_map(|c| app.channel(*c)) {
        if ch.voice_users.is_empty() {
            continue;
        }
        let eligible = ch.kind != ChannelKind::Stage && g.afk_channel != Some(ch.id);
        let channel_muted = prefs.as_ref().is_some_and(|p| p.is_channel_muted(Some(g.id.0), ch.id.0));
        for &u in &ch.voice_users {
            let hidden_user = app.nav().is_blocked(u) || app.nav().is_ignored(u);
            let streaming = flags(u).stream || (u == me && self_stream);
            participants.push(TooltipParticipant { user: u, eligible, channel_muted, hidden_user, streaming });
        }
    }
    let live = phoenix_model::guild_live::get(g.id.0);
    let mut activity_users = Vec::new();
    for a in live.activities.values() {
        for &u in &a.users {
            if !hidden(app, u) {
                activity_users.push(Id(u));
            }
        }
    }
    let mut stage = Vec::new();
    for ch in chans.iter().filter(|c| live.stages.values().any(|s| *s == c.0) && g.afk_channel != Some(**c)).filter_map(|c| app.channel(*c)) {
        for &u in &ch.voice_users {
            let hidden_user = app.nav().is_blocked(u) || app.nav().is_ignored(u);
            stage.push(StageParticipant { user: u, speaker: !flags(u).suppress, hidden_user });
        }
    }
    let (speakers, listeners) = stage_row(&stage);
    GuildTooltipState { stage: speakers, listeners, muted_until, ..guild_tooltip_state(guild_muted, &participants, &activity_users) }
}

pub fn guild_media<H: RailSource>(app: &H, g: &Guild) -> MediaState {
    let Some(chans) = app.guild_channel_ids(g.id) else { return MediaState::default() };
    if let Some(v) = app.vc().voice_channel.filter(|v| chans.contains(v)) {
        let users = app.channel(v).map(|c| c.voice_users.as_slice()).unwrap_or_default();
        let me = app.me().id;
        let here = Here {
            channel_has_video: users.iter().any(|u| flags(*u).video),
            self_stream: self_live(app) || flags(me).stream,
        };
        let stage = app.channel(v).is_some_and(|c| c.kind == ChannelKind::Stage);
        let live = phoenix_model::guild_live::get(g.id.0);
        return media_state(Some(here), false, &[])
            .with_live(&live, false, Some((v.0, stage)), |_| true)
            .with_activities(&live, false, |u| hidden(app, u), |_| true);
    }
    let live = phoenix_model::guild_live::get(g.id.0);
    let quiet = live.stages.is_empty() && live.events.is_empty() && live.activities.is_empty();
    if quiet && chans.iter().filter_map(|c| app.channel(*c)).all(|ch| ch.voice_users.is_empty()) {
        return MediaState::default();
    }
    let prefs = app.backend().notify_prefs();
    let guild_muted = prefs.as_ref().is_some_and(|p| p.is_guild_muted(Some(g.id.0)));
    let mut presences = Vec::new();
    for ch in chans.iter().filter_map(|c| app.channel(*c)) {
        if ch.voice_users.is_empty() {
            continue;
        }
        let eligible = ch.kind != ChannelKind::Stage && g.afk_channel != Some(ch.id);
        let channel_muted = prefs.as_ref().is_some_and(|p| p.is_channel_muted(Some(g.id.0), ch.id.0));
        for &u in &ch.voice_users {
            let hidden_user = app.nav().is_blocked(u) || app.nav().is_ignored(u);
            presences.push(Presence { eligible, channel_muted, hidden_user, flags: flags(u) });
        }
    }
    let visible = |c: u64| chans.contains(&Id(c));
    media_state(None, guild_muted, &presences)
        .with_live(&live, guild_muted, None, visible)
        .with_activities(&live, guild_muted, |u| hidden(app, u), |c| activity_channel(app, Id(c)))
}

fn hidden<H: RailSource>(app: &H, u: u64) -> bool {
    app.nav().is_blocked(Id(u)) || app.nav().is_ignored(Id(u))
}

const USE_EMBEDDED_ACTIVITIES: u64 = 1 << 39;

fn activity_channel<H: RailSource>(app: &H, id: Id) -> bool {
    let Some(ch) = app.channel(id) else { return false };
    let top_level = ch.parent.and_then(|p| app.channel(p)).is_none_or(|p| p.kind == ChannelKind::Category);
    let vocal = matches!(ch.kind, ChannelKind::Voice | ChannelKind::Stage);
    let launchable = top_level
        && matches!(ch.kind, ChannelKind::Text | ChannelKind::Voice)
        && app.backend().channel_permissions(id).is_none_or(|p| p & USE_EMBEDDED_ACTIVITIES != 0);
    vocal || launchable || !top_level
}

pub fn folder_media<H: RailSource>(app: &H, guilds: &[&Guild]) -> MediaState {
    guilds
        .iter()
        .map(|g| guild_media(app, g))
        .find(|s| s.connected)
        .map(|s| MediaState { audio: !s.video, live_stage: false, active_event: false, activity: false, ..s })
        .unwrap_or_default()
}

pub fn dm_media<H: RailSource>(app: &H, id: Id) -> MediaState {
    let here = app.vc().voice_channel == Some(id);
    let tracked = here || app.selected_channel() == Some(id);
    let users: Vec<VoiceFlags> =
        app.call_users(id).iter().map(|u| flags(*u)).collect();
    dm_media_state(here, tracked, here && self_live(app), &users)
}

pub fn rail_entries<H: RailSource>(app: &H) -> Vec<RailEntry> {
    rail(app)
        .into_iter()
        .map(|item| match item {
            RailItem::Guild(g) => RailEntry::Guild(g.id),
            RailItem::Folder { id, name, color, guilds, open } => RailEntry::Folder { id, name, color, guilds: guilds.iter().map(|g| g.id).collect(), open },
        })
        .collect()
}

pub fn unread_dm_ids<H: RailSource>(app: &H) -> Vec<Id> {
    let call_dm = app.vc().voice_channel.filter(|v| app.channel(*v).is_some_and(|c| c.guild.is_none()));
    let requests = |d: Id| app.nav().message_requests.contains(&d) || app.nav().spam_requests.contains(&d);
    let prefs = app.backend().notify_prefs();
    let favorite = |d: Id| prefs.as_ref().is_some_and(|p| p.is_messages_favorite(d.0));
    rail_dm_ids(app.rail_dm_ids(), |d| app.channel(d).map(|c| c.mentions), requests, favorite, call_dm)
}
