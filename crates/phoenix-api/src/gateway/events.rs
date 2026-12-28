use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::*;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Ready {
    #[serde(default)]
    pub v: u8,
    pub user: User,
    pub session_id: String,
    #[serde(default)]
    pub resume_gateway_url: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub guilds: Vec<Guild>,
    #[serde(default, deserialize_with = "null_default")]
    pub private_channels: Vec<Channel>,
    #[serde(default, deserialize_with = "null_default")]
    pub connected_accounts: Vec<serde_json::Value>,
    #[serde(default, deserialize_with = "null_default")]
    pub relationships: Vec<Relationship>,
    #[serde(default)]
    pub game_relationships: Option<Value>,
    #[serde(default, deserialize_with = "null_default")]
    pub users: Vec<User>,
    #[serde(default, deserialize_with = "null_default")]
    pub merged_members: Vec<Vec<Member>>,
    #[serde(default)]
    pub read_state: Option<Value>,
    #[serde(default)]
    pub user_guild_settings: Option<Value>,
    #[serde(default)]
    pub notification_settings: Option<Value>,
    #[serde(default)]
    pub user_settings: Option<Value>,
    #[serde(default)]
    pub user_settings_proto: Option<String>,
    #[serde(default)]
    pub sessions: Option<Value>,
    #[serde(default)]
    pub apex_experiments: Option<Value>,
    #[serde(default)]
    pub country_code: Option<String>,
    #[serde(default)]
    pub auth_session_id_hash: Option<String>,
    #[serde(default)]
    pub static_client_session_id: Option<String>,
    #[serde(default)]
    pub ad_personalization_toggles_disabled: Option<bool>,
    #[serde(default)]
    pub swp_message_promotion_locked: Option<bool>,
    #[serde(default)]
    pub swp_message_promotion_default_opted_out: Option<bool>,
    #[serde(default)]
    pub regional_feature_config: Option<Value>,
    #[serde(default)]
    pub qos_token: Option<String>,
    #[serde(default)]
    pub analytics_token: Option<String>,
    #[serde(default)]
    pub consents: Option<Value>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SupplementalGuild {
    pub id: GuildId,
    #[serde(default, deserialize_with = "null_default")]
    pub voice_states: Vec<VoiceState>,
    #[serde(default, deserialize_with = "null_default")]
    pub activity_instances: Vec<Value>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ReadySupplemental {
    #[serde(default, deserialize_with = "null_default")]
    pub guilds: Vec<SupplementalGuild>,
    #[serde(default)]
    pub merged_presences: Option<Value>,
    #[serde(default)]
    pub merged_members: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MessageDelete {
    pub id: MessageId,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MessageDeleteBulk {
    pub ids: Vec<MessageId>,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReactionEvent {
    pub user_id: UserId,
    pub channel_id: ChannelId,
    pub message_id: MessageId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub member: Option<Member>,
    pub emoji: ReactionEmoji,
    #[serde(default)]
    pub burst: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub burst_colors: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReactionBatch {
    pub emoji: ReactionEmoji,
    #[serde(default, deserialize_with = "null_default")]
    pub users: Vec<UserId>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReactionAddMany {
    pub channel_id: ChannelId,
    pub message_id: MessageId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default, deserialize_with = "null_default")]
    pub reactions: Vec<ReactionBatch>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReactionRemoveAll {
    pub channel_id: ChannelId,
    pub message_id: MessageId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub emoji: Option<ReactionEmoji>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TypingStart {
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub user_id: UserId,
    #[serde(default)]
    pub timestamp: u64,
    #[serde(default)]
    pub member: Option<Member>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UnavailableGuild {
    pub id: GuildId,
    #[serde(default)]
    pub unavailable: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GuildMemberRemove {
    pub guild_id: GuildId,
    pub user: User,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GuildMembersChunk {
    pub guild_id: GuildId,
    #[serde(default)]
    pub members: Vec<Member>,
    #[serde(default)]
    pub chunk_index: u32,
    #[serde(default)]
    pub chunk_count: u32,
    #[serde(default)]
    pub not_found: Vec<UserId>,
    #[serde(default)]
    pub presences: Vec<Value>,
    #[serde(default)]
    pub nonce: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GuildRoleEvent {
    pub guild_id: GuildId,
    pub role: Role,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GuildRoleDelete {
    pub guild_id: GuildId,
    pub role_id: RoleId,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GuildEmojisUpdate {
    pub guild_id: GuildId,
    pub emojis: Vec<Emoji>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MessageAck {
    pub channel_id: ChannelId,
    pub message_id: MessageId,
    #[serde(default)]
    pub version: Option<u64>,
    #[serde(default)]
    pub manual: bool,
    #[serde(default)]
    pub mention_count: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PresenceUser {
    pub id: UserId,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub global_name: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub discriminator: Option<String>,
}

impl PresenceUser {
    pub fn merge_into(&self, u: &mut crate::models::User) -> bool {
        let Some(name) = &self.username else { return false };
        u.username = name.clone();
        u.global_name = self.global_name.clone();
        u.avatar = self.avatar.clone();
        if let Some(d) = &self.discriminator {
            u.discriminator = d.clone();
        }
        true
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PresenceUpdate {
    pub user: PresenceUser,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub activities: Vec<Value>,
    #[serde(default)]
    pub client_status: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemberListItem {
    Group { id: String, #[serde(default)] count: u32 },
    Member(Box<MemberListMember>),
}

#[derive(Debug, Clone)]
pub struct MemberListMember {
    pub member: Member,
    pub presence: Option<Value>,
}

impl<'de> Deserialize<'de> for MemberListMember {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct PresenceOnly {
            #[serde(default)]
            presence: Option<Value>,
        }
        let raw = Box::<serde_json::value::RawValue>::deserialize(d)?;
        let member = serde_json::from_str(raw.get()).map_err(<D::Error as serde::de::Error>::custom)?;
        let p: PresenceOnly = serde_json::from_str(raw.get()).map_err(<D::Error as serde::de::Error>::custom)?;
        Ok(Self { member, presence: p.presence })
    }
}

#[derive(Debug, Clone)]
pub enum MemberListOp {
    Sync { range: [u32; 2], items: Vec<MemberListItem> },
    Insert { index: u32, item: MemberListItem },
    Update { index: u32, item: MemberListItem },
    Delete { index: u32 },
    Invalidate { range: [u32; 2] },
}

impl<'de> Deserialize<'de> for MemberListOp {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "UPPERCASE")]
        enum Kind {
            Sync,
            Insert,
            Update,
            Delete,
            Invalidate,
        }
        #[derive(Deserialize)]
        struct Fields {
            op: Kind,
            #[serde(default)]
            range: Option<[u32; 2]>,
            #[serde(default)]
            items: Option<Vec<MemberListItem>>,
            #[serde(default)]
            index: Option<u32>,
            #[serde(default)]
            item: Option<MemberListItem>,
        }
        let f = Fields::deserialize(d)?;
        let range = || f.range.ok_or_else(|| <D::Error as serde::de::Error>::missing_field("range"));
        let index = || f.index.ok_or_else(|| <D::Error as serde::de::Error>::missing_field("index"));
        Ok(match f.op {
            Kind::Sync => MemberListOp::Sync { range: range()?, items: f.items.unwrap_or_default() },
            Kind::Insert => MemberListOp::Insert { index: index()?, item: f.item.ok_or_else(|| <D::Error as serde::de::Error>::missing_field("item"))? },
            Kind::Update => MemberListOp::Update { index: index()?, item: f.item.ok_or_else(|| <D::Error as serde::de::Error>::missing_field("item"))? },
            Kind::Delete => MemberListOp::Delete { index: index()? },
            Kind::Invalidate => MemberListOp::Invalidate { range: range()? },
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct MemberListGroup {
    pub id: String,
    #[serde(default)]
    pub count: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GuildMemberListUpdate {
    pub guild_id: GuildId,
    pub id: String,
    #[serde(default)]
    pub member_count: u32,
    #[serde(default)]
    pub online_count: u32,
    #[serde(default)]
    pub groups: Vec<MemberListGroup>,
    #[serde(default)]
    pub ops: Vec<MemberListOp>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct PassiveChannel {
    pub id: ChannelId,
    #[serde(default)]
    pub last_message_id: Option<MessageId>,
    #[serde(default)]
    pub last_pin_timestamp: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct PassiveUpdateV2 {
    pub guild_id: GuildId,
    #[serde(default, deserialize_with = "null_default")]
    pub updated_members: Vec<Member>,
    #[serde(default, deserialize_with = "null_default")]
    pub updated_channels: Vec<PassiveChannel>,
    #[serde(default, deserialize_with = "null_default")]
    pub updated_voice_states: Vec<VoiceState>,
    #[serde(default, deserialize_with = "null_default")]
    pub removed_voice_states: Vec<UserId>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct VoiceStateBatch {
    #[serde(default, deserialize_with = "null_default")]
    pub voice_states: Vec<VoiceState>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct DeletedEntityIds {
    pub guild_id: GuildId,
    #[serde(default)]
    pub channels: Option<Vec<ChannelId>>,
    #[serde(default)]
    pub roles: Option<Vec<RoleId>>,
    #[serde(default)]
    pub emojis: Option<Vec<EmojiId>>,
    #[serde(default)]
    pub stickers: Option<Vec<Snowflake>>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct ChannelMemberCount {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub presence_count: Option<u32>,
    #[serde(default)]
    pub member_count: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct ForumUnreadThread {
    pub thread_id: ChannelId,
    #[serde(default)]
    pub missing: bool,
    #[serde(default)]
    pub count: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct ForumUnreads {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(default)]
    pub permission_denied: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub threads: Vec<ForumUnreadThread>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct LastMessages {
    pub guild_id: GuildId,
    #[serde(default, deserialize_with = "null_default")]
    pub messages: Vec<Value>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct SoundboardSoundDelete {
    pub guild_id: GuildId,
    pub sound_id: Snowflake,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct PollVoteBatch {
    pub answer_id: u32,
    #[serde(default, deserialize_with = "null_default")]
    pub users: Vec<UserId>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct PollVoteAddMany {
    pub channel_id: ChannelId,
    pub message_id: MessageId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default, deserialize_with = "null_default")]
    pub votes: Vec<PollVoteBatch>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct StateUpdate {
    #[serde(default)]
    pub apex_experiments: Option<Value>,
}

#[derive(Debug, Clone)]
pub enum GatewayEvent {
    Connected { heartbeat_interval: Duration },
    HeartbeatAck { latency: Duration },
    Disconnected { code: Option<u16>, reason: String },
    Reconnecting { attempt: u32, delay: Duration, resume: bool },
    SessionReset,
    Fatal { code: u16, reason: String },

    Ready(Box<Ready>),
    ReadySupplemental(Box<ReadySupplemental>),
    Resumed,
    UserUpdate(Box<User>),

    GuildCreate(Box<Guild>),
    GuildUpdate(Box<Guild>),
    GuildDelete(UnavailableGuild),
    GuildMemberAdd(Box<Member>),
    GuildMemberUpdate(Box<Member>),
    GuildMemberRemove(Box<GuildMemberRemove>),
    GuildMembersChunk(Box<GuildMembersChunk>),
    GuildMemberListUpdate(Box<GuildMemberListUpdate>),
    GuildRoleCreate(GuildRoleEvent),
    GuildRoleUpdate(GuildRoleEvent),
    GuildRoleDelete(GuildRoleDelete),
    GuildEmojisUpdate(GuildEmojisUpdate),

    ChannelCreate(Box<Channel>),
    ChannelUpdate(Box<Channel>),
    ChannelDelete(Box<Channel>),
    ThreadCreate(Box<Channel>),
    ThreadUpdate(Box<Channel>),
    ThreadDelete(Box<Channel>),

    MessageCreate(Box<Message>),
    MessageUpdate(Box<Value>),
    MessageDelete(MessageDelete),
    MessageDeleteBulk(MessageDeleteBulk),
    MessageReactionAdd(Box<ReactionEvent>),
    MessageReactionRemove(Box<ReactionEvent>),
    MessageReactionAddMany(Box<ReactionAddMany>),
    MessageReactionRemoveAll(ReactionRemoveAll),
    MessageReactionRemoveEmoji(ReactionRemoveAll),
    MessageAck(MessageAck),
    TypingStart(Box<TypingStart>),
    PresenceUpdate(Box<PresenceUpdate>),

    RelationshipAdd(Box<Relationship>),
    RelationshipRemove(Box<Relationship>),

    VoiceStateUpdate(Box<VoiceState>),
    VoiceServerUpdate(VoiceServerUpdate),
    SoundboardSounds(Box<SoundboardSounds>),
    SoundboardSoundUpsert(Box<SoundboardSound>),
    SoundboardSoundDelete(SoundboardSoundDelete),
    VoiceChannelEffectSend(Box<VoiceChannelEffectSend>),
    StreamCreate(Box<StreamCreate>),
    StreamUpdate(Box<StreamCreate>),
    StreamServerUpdate(Box<StreamServerUpdate>),
    StreamDelete(Box<StreamDelete>),
    PassiveUpdate(Box<PassiveUpdateV2>),
    ChannelUnreads { guild_id: GuildId, channels: Vec<PassiveChannel> },
    VoiceStateUpdateBatch(Box<VoiceStateBatch>),
    PresencesReplace(Vec<PresenceUpdate>),
    PresencesReset { keep: Vec<UserId> },
    DeletedEntityIds(Box<DeletedEntityIds>),
    StateUpdate(Box<StateUpdate>),
    LastMessages(Box<LastMessages>),
    ChannelMemberCountUpdate(ChannelMemberCount),
    ForumUnreads(Box<ForumUnreads>),
    PollVoteAddMany(Box<PollVoteAddMany>),

    Unknown { name: String, data: Value },
}

pub fn expand(ev: GatewayEvent) -> Vec<GatewayEvent> {
    let p = match ev {
        GatewayEvent::PassiveUpdate(p) => p,
        GatewayEvent::VoiceStateUpdateBatch(b) => {
            return b.voice_states.into_iter().map(|v| GatewayEvent::VoiceStateUpdate(Box::new(v))).collect();
        }
        GatewayEvent::PresencesReplace(list) => {
            let mut out = Vec::with_capacity(list.len() + 1);
            out.push(GatewayEvent::PresencesReset { keep: list.iter().map(|p| p.user.id).collect() });
            out.extend(list.into_iter().map(|mut p| {
                p.guild_id = None;
                GatewayEvent::PresenceUpdate(Box::new(p))
            }));
            return out;
        }
        ev => return vec![ev],
    };
    let PassiveUpdateV2 { guild_id, updated_members, updated_channels, updated_voice_states, removed_voice_states } = *p;
    let mut out = Vec::with_capacity(updated_members.len() + updated_voice_states.len() + removed_voice_states.len() + 1);
    for mut m in updated_members {
        m.guild_id = Some(guild_id);
        out.push(GatewayEvent::GuildMemberUpdate(Box::new(m)));
    }
    if !updated_channels.is_empty() {
        out.push(GatewayEvent::ChannelUnreads { guild_id, channels: updated_channels });
    }
    for mut v in updated_voice_states {
        v.guild_id = Some(guild_id);
        out.push(GatewayEvent::VoiceStateUpdate(Box::new(v)));
    }
    for user_id in removed_voice_states {
        out.push(GatewayEvent::VoiceStateUpdate(Box::new(VoiceState { guild_id: Some(guild_id), user_id, ..Default::default() })));
    }
    out
}

macro_rules! parse_events {
    ($name:expr, $raw:expr, { $($ev:literal => $variant:ident $(($wrap:path))?),* $(,)? }) => {
        match $name {
            $( $ev => serde_json::from_str($raw).map(|v| GatewayEvent::$variant($($wrap)?(v))), )*
            _ => return GatewayEvent::Unknown { name: $name.to_owned(), data: serde_json::from_str($raw).unwrap_or(Value::Null) },
        }
    };
}

pub fn parse_dispatch(name: &str, raw: &str) -> GatewayEvent {
    if name == "RESUMED" {
        return GatewayEvent::Resumed;
    }
    let res: Result<GatewayEvent, serde_json::Error> = parse_events!(name, raw, {
        "READY" => Ready(Box::new),
        "READY_SUPPLEMENTAL" => ReadySupplemental(Box::new),
        "USER_UPDATE" => UserUpdate(Box::new),
        "GUILD_CREATE" => GuildCreate(Box::new),
        "INITIAL_GUILD" => GuildCreate(Box::new),
        "GUILD_UPDATE" => GuildUpdate(Box::new),
        "GUILD_DELETE" => GuildDelete,
        "GUILD_MEMBER_ADD" => GuildMemberAdd(Box::new),
        "GUILD_MEMBER_UPDATE" => GuildMemberUpdate(Box::new),
        "GUILD_MEMBER_REMOVE" => GuildMemberRemove,
        "GUILD_MEMBERS_CHUNK" => GuildMembersChunk(Box::new),
        "GUILD_MEMBER_LIST_UPDATE" => GuildMemberListUpdate(Box::new),
        "GUILD_ROLE_CREATE" => GuildRoleCreate,
        "GUILD_ROLE_UPDATE" => GuildRoleUpdate,
        "GUILD_ROLE_DELETE" => GuildRoleDelete,
        "GUILD_EMOJIS_UPDATE" => GuildEmojisUpdate,
        "SOUNDBOARD_SOUNDS" => SoundboardSounds(Box::new),
        "GUILD_SOUNDBOARD_SOUNDS_UPDATE" => SoundboardSounds(Box::new),
        "GUILD_SOUNDBOARD_SOUND_CREATE" => SoundboardSoundUpsert(Box::new),
        "GUILD_SOUNDBOARD_SOUND_UPDATE" => SoundboardSoundUpsert(Box::new),
        "GUILD_SOUNDBOARD_SOUND_DELETE" => SoundboardSoundDelete,
        "VOICE_CHANNEL_EFFECT_SEND" => VoiceChannelEffectSend(Box::new),
        "STREAM_CREATE" => StreamCreate(Box::new),
        "STREAM_UPDATE" => StreamUpdate(Box::new),
        "STREAM_SERVER_UPDATE" => StreamServerUpdate(Box::new),
        "STREAM_DELETE" => StreamDelete(Box::new),
        "CHANNEL_CREATE" => ChannelCreate(Box::new),
        "CHANNEL_UPDATE" => ChannelUpdate(Box::new),
        "CHANNEL_DELETE" => ChannelDelete(Box::new),
        "THREAD_CREATE" => ThreadCreate(Box::new),
        "THREAD_UPDATE" => ThreadUpdate(Box::new),
        "THREAD_DELETE" => ThreadDelete(Box::new),
        "MESSAGE_CREATE" => MessageCreate(Box::new),
        "MESSAGE_UPDATE" => MessageUpdate(Box::new),
        "MESSAGE_DELETE" => MessageDelete,
        "MESSAGE_DELETE_BULK" => MessageDeleteBulk,
        "MESSAGE_REACTION_ADD" => MessageReactionAdd(Box::new),
        "MESSAGE_REACTION_REMOVE" => MessageReactionRemove(Box::new),
        "MESSAGE_REACTION_ADD_MANY" => MessageReactionAddMany(Box::new),
        "MESSAGE_REACTION_REMOVE_ALL" => MessageReactionRemoveAll,
        "MESSAGE_REACTION_REMOVE_EMOJI" => MessageReactionRemoveEmoji,
        "MESSAGE_ACK" => MessageAck,
        "TYPING_START" => TypingStart(Box::new),
        "PRESENCE_UPDATE" => PresenceUpdate(Box::new),
        "RELATIONSHIP_ADD" => RelationshipAdd(Box::new),
        "RELATIONSHIP_REMOVE" => RelationshipRemove(Box::new),
        "VOICE_STATE_UPDATE" => VoiceStateUpdate(Box::new),
        "VOICE_SERVER_UPDATE" => VoiceServerUpdate,
        "PASSIVE_UPDATE_V2" => PassiveUpdate(Box::new),
        "VOICE_STATE_UPDATE_BATCH" => VoiceStateUpdateBatch(Box::new),
        "PRESENCES_REPLACE" => PresencesReplace,
        "DELETED_ENTITY_IDS" => DeletedEntityIds(Box::new),
        "STATE_UPDATE" => StateUpdate(Box::new),
        "LAST_MESSAGES" => LastMessages(Box::new),
        "CHANNEL_MEMBER_COUNT_UPDATE" => ChannelMemberCountUpdate,
        "FORUM_UNREADS" => ForumUnreads(Box::new),
        "MESSAGE_POLL_VOTE_ADD_MANY" => PollVoteAddMany(Box::new),
    });
    match res {
        Ok(ev) => ev,
        Err(e) => {
            tracing::warn!(event = name, error = %e, "failed to parse dispatch; passing through raw");
            GatewayEvent::Unknown { name: name.to_owned(), data: serde_json::from_str(raw).unwrap_or(Value::Null) }
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UpdateVoiceState {
    pub guild_id: Option<GuildId>,
    pub channel_id: Option<ChannelId>,
    pub self_mute: bool,
    pub self_deaf: bool,
    pub self_video: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UpdatePresence {
    pub since: u64,
    pub activities: Vec<Value>,
    pub status: String,
    pub afk: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SoundboardSounds {
    pub guild_id: GuildId,
    #[serde(default, deserialize_with = "null_default")]
    pub soundboard_sounds: Vec<SoundboardSound>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct EffectEmoji {
    #[serde(default)]
    pub id: Option<crate::models::EmojiId>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub animated: bool,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct VoiceChannelEffectSend {
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub user_id: UserId,
    #[serde(default)]
    pub emoji: Option<EffectEmoji>,
    #[serde(default)]
    pub animation_type: Option<u8>,
    #[serde(default)]
    pub animation_id: Option<u32>,
    #[serde(default)]
    pub sound_id: Option<crate::models::Snowflake>,
    #[serde(default)]
    pub sound_volume: Option<f64>,
    #[serde(default)]
    pub source_guild_id: Option<GuildId>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct StreamCreate {
    pub stream_key: String,
    #[serde(default)]
    pub rtc_server_id: Option<String>,
    #[serde(default)]
    pub viewer_ids: Vec<UserId>,
    #[serde(default)]
    pub paused: bool,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct StreamServerUpdate {
    pub stream_key: String,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub token: String,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct StreamDelete {
    pub stream_key: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct RequestSoundboardSounds {
    pub guild_ids: Vec<GuildId>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct RequestGuildMembers {
    pub guild_id: Vec<GuildId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    pub limit: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_ids: Option<Vec<UserId>>,
    pub presences: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nonce: Option<String>,
}

pub type Ranges = Vec<[u32; 2]>;

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct LazyGuildRequest {
    pub guild_id: GuildId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threads: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activities: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<UserId>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub channels: std::collections::BTreeMap<ChannelId, Ranges>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub thread_member_lists: Vec<ChannelId>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct GuildSubscription {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threads: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activities: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub members: Option<Vec<UserId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_updates: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<std::collections::BTreeMap<ChannelId, Ranges>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_member_lists: Option<Vec<ChannelId>>,
}

impl GuildSubscription {
    pub fn focused(channel: Option<ChannelId>) -> Self {
        let mut s = Self { typing: Some(true), threads: Some(true), activities: Some(true), ..Default::default() };
        if let Some(c) = channel {
            s.channels = Some([(c, vec![[0, 99]])].into_iter().collect());
        }
        s
    }

    pub fn cleared(threads: bool) -> Self {
        Self {
            typing: Some(false),
            threads: Some(threads),
            activities: Some(false),
            members: Some(Vec::new()),
            member_updates: Some(false),
            channels: Some(Default::default()),
            thread_member_lists: Some(Vec::new()),
        }
    }
}

#[cfg(test)]
mod voice_effect_tests {
    use super::*;

    #[test]
    fn parses_soundboard_effect() {
        let raw = r#"{"user_id":"7","sound_volume":0.5,"sound_id":"42","source_guild_id":"9","guild_id":"9","emoji":{"name":"🦆","id":null},"channel_id":"5","animation_type":null,"animation_id":null}"#;
        let GatewayEvent::VoiceChannelEffectSend(e) = parse_dispatch("VOICE_CHANNEL_EFFECT_SEND", raw) else { panic!("not parsed") };
        assert_eq!(e.sound_id, Some(Snowflake(42)));
        assert_eq!(e.sound_volume, Some(0.5));
        assert_eq!(e.emoji.and_then(|e| e.name).as_deref(), Some("🦆"));
        assert_eq!(e.channel_id, Snowflake(5));
    }
}

#[cfg(test)]
mod passive_tests {
    use super::*;

    #[test]
    fn passive_update_v2_expands_like_the_client_dispatcher() {
        let raw = r#"{"guild_id":"9","updated_members":[{"user":{"id":"7","username":"a"},"roles":["3"]}],"updated_channels":[{"id":"5","last_message_id":"50","last_pin_timestamp":null}],"updated_voice_states":[{"user_id":"7","channel_id":"6","session_id":"x","self_stream":true}],"removed_voice_states":["8"]}"#;
        let GatewayEvent::PassiveUpdate(p) = parse_dispatch("PASSIVE_UPDATE_V2", raw) else { panic!("not parsed") };
        assert_eq!(p.updated_channels, vec![PassiveChannel { id: Snowflake(5), last_message_id: Some(Snowflake(50)), last_pin_timestamp: None }]);
        let evs = expand(GatewayEvent::PassiveUpdate(p));
        assert_eq!(evs.len(), 4);
        let GatewayEvent::GuildMemberUpdate(m) = &evs[0] else { panic!("member first") };
        assert_eq!((m.guild_id, m.user_id()), (Some(Snowflake(9)), Some(Snowflake(7))));
        let GatewayEvent::ChannelUnreads { guild_id, channels } = &evs[1] else { panic!("channels second") };
        assert_eq!((*guild_id, channels.len()), (Snowflake(9), 1));
        let GatewayEvent::VoiceStateUpdate(v) = &evs[2] else { panic!("voice third") };
        assert_eq!((v.guild_id, v.channel_id, v.self_stream), (Some(Snowflake(9)), Some(Snowflake(6)), Some(true)));
        let GatewayEvent::VoiceStateUpdate(gone) = &evs[3] else { panic!("removal last") };
        assert_eq!((gone.guild_id, gone.user_id, gone.channel_id), (Some(Snowflake(9)), Snowflake(8), None));
    }

    #[test]
    fn stream_update_carries_viewers_and_pause() {
        let raw = r#"{"stream_key":"guild:1:2:3","viewer_ids":["4","5"],"paused":true,"region":"rotterdam"}"#;
        let GatewayEvent::StreamUpdate(u) = parse_dispatch("STREAM_UPDATE", raw) else { panic!("not parsed") };
        assert_eq!((u.stream_key.as_str(), u.viewer_ids.len(), u.paused), ("guild:1:2:3", 2, true));
    }

    #[test]
    fn passive_update_v2_tolerates_null_lists() {
        let raw = r#"{"guild_id":"9","updated_members":null,"updated_channels":null,"updated_voice_states":null,"removed_voice_states":null}"#;
        assert!(expand(parse_dispatch("PASSIVE_UPDATE_V2", raw)).is_empty());
        assert_eq!(expand(GatewayEvent::Resumed).len(), 1);
    }
}

#[cfg(test)]
mod resync_tests {
    use super::*;

    #[test]
    fn initial_guild_is_a_guild_create() {
        let raw = r#"{"id":"9","data_mode":"full","properties":{"id":"9","name":"g"},"channels":[{"id":"5","type":0}],"voice_states":[{"user_id":"7","channel_id":"6","session_id":"s"}]}"#;
        let GatewayEvent::GuildCreate(g) = parse_dispatch("INITIAL_GUILD", raw) else { panic!("not parsed") };
        assert_eq!((g.id, g.channels.len(), g.voice_states.len()), (Snowflake(9), 1, 1));
    }

    #[test]
    fn voice_state_batch_expands_to_updates() {
        let raw = r#"{"voice_states":[{"guild_id":"9","user_id":"7","channel_id":"6","session_id":"a"},{"guild_id":"9","user_id":"8","channel_id":null,"session_id":"b"}]}"#;
        let evs = expand(parse_dispatch("VOICE_STATE_UPDATE_BATCH", raw));
        assert_eq!(evs.len(), 2);
        let GatewayEvent::VoiceStateUpdate(v) = &evs[1] else { panic!("voice") };
        assert_eq!((v.guild_id, v.user_id, v.channel_id), (Some(Snowflake(9)), Snowflake(8), None));
    }

    #[test]
    fn presences_replace_resets_then_updates_global_presences() {
        let raw = r#"[{"user":{"id":"7"},"status":"online","activities":[],"client_status":{"desktop":"online"}},{"user":{"id":"8","username":"b"},"status":"idle","activities":[]}]"#;
        let evs = expand(parse_dispatch("PRESENCES_REPLACE", raw));
        assert_eq!(evs.len(), 3);
        let GatewayEvent::PresencesReset { keep } = &evs[0] else { panic!("reset first") };
        assert_eq!(keep, &vec![Snowflake(7), Snowflake(8)]);
        let GatewayEvent::PresenceUpdate(p) = &evs[2] else { panic!("update") };
        assert_eq!((p.user.id, p.status.as_str(), p.guild_id), (Snowflake(8), "idle", None));
    }

    #[test]
    fn session_sync_dispatches_parse() {
        let GatewayEvent::StateUpdate(s) = parse_dispatch("STATE_UPDATE", r#"{"apex_experiments":{"a":1}}"#) else { panic!("state") };
        assert!(s.apex_experiments.is_some());
        let GatewayEvent::LastMessages(l) = parse_dispatch("LAST_MESSAGES", r#"{"guild_id":"9","messages":[{"id":"50","channel_id":"5"}]}"#) else { panic!("last") };
        assert_eq!((l.guild_id, l.messages.len()), (Snowflake(9), 1));
        let GatewayEvent::ChannelMemberCountUpdate(c) = parse_dispatch("CHANNEL_MEMBER_COUNT_UPDATE", r#"{"guild_id":"9","channel_id":"5","presence_count":3,"member_count":12}"#) else { panic!("count") };
        assert_eq!((c.presence_count, c.member_count), (Some(3), Some(12)));
        let GatewayEvent::ForumUnreads(f) = parse_dispatch("FORUM_UNREADS", r#"{"guild_id":"9","channel_id":"5","threads":[{"thread_id":"11","missing":false,"count":4},{"thread_id":"12","missing":true}]}"#) else { panic!("forum") };
        assert_eq!(f.threads, vec![ForumUnreadThread { thread_id: Snowflake(11), missing: false, count: Some(4) }, ForumUnreadThread { thread_id: Snowflake(12), missing: true, count: None }]);
    }

    #[test]
    fn soundboard_and_poll_live_updates_parse() {
        let raw = r#"{"guild_id":"9","sound_id":"42","name":"quack","volume":0.8,"emoji_id":null,"emoji_name":"🦆","user_id":"7","user":{"id":"7","username":"a"},"available":true}"#;
        let GatewayEvent::SoundboardSoundUpsert(s) = parse_dispatch("GUILD_SOUNDBOARD_SOUND_CREATE", raw) else { panic!("create") };
        assert_eq!((s.sound_id, s.guild_id, s.name.as_str()), (Snowflake(42), Some(Snowflake(9)), "quack"));
        let GatewayEvent::SoundboardSoundDelete(d) = parse_dispatch("GUILD_SOUNDBOARD_SOUND_DELETE", r#"{"guild_id":"9","sound_id":"42"}"#) else { panic!("delete") };
        assert_eq!(d.sound_id, Snowflake(42));
        let GatewayEvent::SoundboardSounds(all) = parse_dispatch("GUILD_SOUNDBOARD_SOUNDS_UPDATE", r#"{"guild_id":"9","soundboard_sounds":[{"sound_id":"1","name":"a"}]}"#) else { panic!("bulk") };
        assert_eq!(all.soundboard_sounds.len(), 1);
        let GatewayEvent::PollVoteAddMany(p) = parse_dispatch("MESSAGE_POLL_VOTE_ADD_MANY", r#"{"channel_id":"5","message_id":"6","guild_id":"9","votes":[{"answer_id":1,"users":["7","8"]},{"answer_id":2,"users":["9"]}]}"#) else { panic!("votes") };
        assert_eq!(p.votes, vec![PollVoteBatch { answer_id: 1, users: vec![Snowflake(7), Snowflake(8)] }, PollVoteBatch { answer_id: 2, users: vec![Snowflake(9)] }]);
    }
}

#[cfg(test)]
mod member_list_tests {
    use super::*;

    const RAW: &str = r#"{"guild_id":"9","id":"everyone","member_count":3,"online_count":2,"groups":[{"id":"online","count":2}],"ops":[
        {"op":"SYNC","range":[0,99],"items":[{"group":{"id":"online","count":2}},{"member":{"user":{"id":"7","username":"a"},"roles":["3"],"nick":"n","presence":{"status":"online","activities":[]}}}]},
        {"items":null,"op":"SYNC","range":[100,199]},
        {"index":1,"op":"UPDATE","item":{"member":{"user":{"id":"7","username":"a"},"roles":[]}}},
        {"op":"INSERT","index":2,"item":{"group":{"id":"offline"}}},
        {"op":"DELETE","index":5},
        {"op":"INVALIDATE","range":[100,199]}]}"#;

    fn check(l: &GuildMemberListUpdate) {
        assert_eq!(l.ops.len(), 6);
        let MemberListOp::Sync { range, items } = &l.ops[0] else { panic!("sync first") };
        assert_eq!(*range, [0, 99]);
        let MemberListItem::Member(m) = &items[1] else { panic!("member second") };
        assert_eq!((m.member.user_id(), m.member.nick.as_deref(), m.member.roles.len()), (Some(Snowflake(7)), Some("n"), 1));
        assert_eq!(m.presence.as_ref().and_then(|p| p.get("status")).and_then(Value::as_str), Some("online"));
        assert!(matches!(&l.ops[1], MemberListOp::Sync { range: [100, 199], items } if items.is_empty()));
        let MemberListOp::Update { index: 1, item: MemberListItem::Member(u) } = &l.ops[2] else { panic!("update third") };
        assert!(u.presence.is_none() && u.member.roles.is_empty());
        assert!(matches!(&l.ops[3], MemberListOp::Insert { index: 2, item: MemberListItem::Group { count: 0, .. } }));
        assert!(matches!(l.ops[4], MemberListOp::Delete { index: 5 }));
        assert!(matches!(l.ops[5], MemberListOp::Invalidate { range: [100, 199] }));
    }

    #[test]
    fn member_list_ops_decode_from_text_and_values() {
        let GatewayEvent::GuildMemberListUpdate(l) = parse_dispatch("GUILD_MEMBER_LIST_UPDATE", RAW) else { panic!("not parsed") };
        check(&l);
        let v: Value = serde_json::from_str(RAW).unwrap();
        check(&serde_json::from_value::<GuildMemberListUpdate>(v).unwrap());
    }

    #[test]
    fn member_list_ops_reject_what_the_tagged_enum_rejected() {
        for bad in [r#"{"op":"SYNC"}"#, r#"{"op":"UPDATE","index":1}"#, r#"{"op":"DELETE"}"#, r#"{"op":"MOVE","index":1}"#, r#"{"index":1}"#] {
            assert!(serde_json::from_str::<MemberListOp>(bad).is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<MemberListMember>(r#"{"roles":"x"}"#).is_err());
    }
}
