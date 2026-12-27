# Actions and cross-client sync inventory

Every action the official client can perform (REST `Endpoints` map), every gateway
dispatch event it handles, and every gateway opcode it sends, compared with Phoenix.

Source: client bundle `web.55063002a61599e3.js` from the local cache
(`~/discord-phoenix-ref/current-client/js-extra2/`, 25/11). Regenerate after a client
update or a Phoenix change:

    python3 -I scripts/parity/actions_inventory.py --md docs/parity/ACTIONS.md [--client-js <web.*.js>] [--json out.json]

Only the part between the GENERATED markers is rewritten; the sections above are kept.

## How the comparison works (and its limits)

- Client REST: the run of `KEY:"/path"` / `KEY:(a)=>\`/path/${a}\`` pairs that contains
  `USER_GUILD_SETTINGS` (the `Endpoints` constant). A few templates with inline
  conditionals (`${null!=e?...}`) are cut at the conditional.
- Client dispatch: the socket handler registry (`R[name]={preload,dispatch}` filled by
  two helpers). An event missing from this registry is ignored by the client, so it is
  not listed.
- Client opcodes: the opcode enum (the one with `HELLO=10`), restricted to opcodes the
  socket actually `send`s.
- Phoenix: path substrings and `let base = format!(...)` + `format!("{base}/x")` in
  `crates/*/src` (unit tests, `agent_scope.rs` allow-list and `trap.rs` excluded);
  event names as string literals; opcodes as `op::NAME` uses or literal `op: N`.
  A client `{}` segment matches a literal Phoenix segment; `/channels/{}/pins` counts
  for the newer `/channels/{}/messages/pins`.
- "not needed": feature categories a desktop chat client does not need (billing, shop,
  Nitro purchase, quests, developer portal, activities SDK, telemetry, ads, AI,
  age checks, family centre...). This is a category rule, not a per-row decision;
  rows in those categories that Phoenix does implement still show "done".
- Priority is heuristic (P0 = core daily path: messages, read states, settings sync,
  session sync; P1 = visible features; P2 = account; P3 = out of scope). A string
  match proves the route is called somewhere, not that the whole feature is 1:1.

## Counts (30/11)

| kind | done | missing | not needed |
|---|---|---|---|
| REST endpoints (906) | 209 | 215 | 482 |
| Dispatch events (201) | 83 | 59 | 59 |
| Opcodes sent (24) | 14 | 10 | 0 |

## Top 20 missing, by user impact

| # | What | Client items | Effect for the user |
|---|---|---|---|
| 1 | CDN link refresh | `ATTACHMENTS_REFRESH_URLS` `/attachments/refresh-urls` | Old attachments/images with expired signed URLs stay broken. |
| 2 | Mention dismissed elsewhere | dispatch `RECENT_MENTION_DELETE` | Inbox mention removed on phone stays in Phoenix's inbox. |
| 3 | Notification centre ("For you") | `NOTIF_CENTER_ITEMS`, `..._ITEMS_ACK`, `..._BULK_ACK`; dispatch `NOTIFICATION_CENTER_ITEM_CREATE/DELETE/COMPLETED`, `NOTIFICATION_CENTER_ITEMS_ACK` | No "For you" tab items, and no dismissal sync. |
| 4 | Session resync after reconnect | dispatch `INITIAL_GUILD`, `STATE_UPDATE`, `DELETED_ENTITY_IDS`, `PRESENCES_REPLACE`, `VOICE_STATE_UPDATE_BATCH`; op 30 `GET_DELETED_ENTITY_IDS_NOT_MATCHING_HASH`, op 38 `GUILD_CHANNELS_RESYNC` | After a long sleep/resume, deleted channels/roles and presences can stay stale until restart. |
| 5 | Bulk read acks | `BULK_ACK` `/read-states/ack-bulk` | "Mark as read" on several channels/folder is not one call as in the client (Phoenix uses `/guilds/{}/ack` per guild). |
| 6 | Non-channel read states | `USER_NON_CHANNEL_ACK` REST + dispatch, `GUILD_FEATURE_ACK` REST + dispatch | Guild events / guild home unread badges not acked or synced. |
| 7 | Pins unread | `PINS_ACK` `/channels/{}/pins/ack` | Pins-unread state not cleared cross-client. |
| 8 | Notes sync | dispatch `USER_NOTE_UPDATE`, `NOTES` `/users/@me/notes` | A note edited on another client is not reflected until reopening. |
| 9 | Forum unreads | op 28 `REQUEST_FORUM_UNREADS`, dispatch `FORUM_UNREADS` | Forum post unread markers differ from the client. |
| 10 | Last messages for channel list | op 34 `REQUEST_LAST_MESSAGES`, dispatch `LAST_MESSAGES` | Previews/unread of not-yet-loaded channels. |
| 11 | DM call connect | op 13 `CALL_CONNECT` | Joining an existing DM call path differs from the client. |
| 12 | Soundboard live updates | dispatch `GUILD_SOUNDBOARD_SOUND_CREATE/UPDATE/DELETE`, `GUILD_SOUNDBOARD_SOUNDS_UPDATE`; `SOUNDBOARD_SOUNDS_CATALOG` | Sounds added on another client do not appear. |
| 13 | Scheduled events | `GUILD_EVENTS_FOR_GUILD`, `GUILD_EVENT`, `GUILD_EVENT_USER_COUNTS`, dispatch `GUILD_SCHEDULED_EVENT_USER_ADD/REMOVE`, `..._EXCEPTION_*` | Events list, interested count and RSVP not live. |
| 14 | Poll bulk votes | dispatch `MESSAGE_POLL_VOTE_ADD_MANY` | Poll counts drift on busy polls. |
| 15 | Sticker browse | `STICKER_PACKS`, `STICKER_PACK`, `STICKER`, `STICKER_GUILD_DATA` | Standard sticker packs / sticker popout source missing. |
| 16 | Channel member count | op 39 `REQUEST_CHANNEL_MEMBER_COUNT`, dispatch `CHANNEL_MEMBER_COUNT_UPDATE`; op 43 `REQUEST_CHANNEL_INFO` | Member counts / voice channel info shown by the client. |
| 17 | Member search in mentions | op 35 `SEARCH_RECENT_MEMBERS` | `@` autocomplete for members not yet loaded. |
| 18 | Bans live | dispatch `GUILD_BAN_ADD/REMOVE`, `GUILD_BULK_BAN_UPDATE`; `GUILD_BANS_SEARCH` | Ban list in server settings not live/searchable. |
| 19 | Guild settings bulk | `USER_GUILD_SETTINGS_BULK` `/users/@me/guilds/settings` | Bulk notification changes (e.g. folder mute) need N calls. |
| 20 | Channel ack without message | `CHANNEL_ACK` `/channels/{}/messages/ack` | Forum/voice-text acks used by the client. |

## Cross-client sync

| Behaviour | Official client | Phoenix |
|---|---|---|
| Read states / acks | `MESSAGE_ACK` REST + dispatch, `/read-states/ack-bulk`, guild ack, non-channel acks (`USER_NON_CHANNEL_ACK`), pins ack; READY `read_state` with `VERSIONED_READ_STATES` capability. | Message ack, guild ack, `MESSAGE_ACK` and `CHANNEL_PINS_ACK` dispatch: done. Bulk ack, non-channel ack, pins ack, `RECENT_MENTION_DELETE`: missing. |
| Settings (proto) | `USER_SETTINGS_PROTO` type 1 (preferences) and 2 (frecency) via `/users/@me/settings-proto/{type}`, dispatch `USER_SETTINGS_PROTO_UPDATE` (partial flag). | GET/PATCH types 1 and 2 and the dispatch: done. |
| Guild notification settings | `USER_GUILD_SETTINGS` PATCH, `USER_GUILD_SETTINGS_BULK`, dispatch `USER_GUILD_SETTINGS_UPDATE`, `NOTIFICATION_SETTINGS_UPDATE`; snapshots `/users/@me/notification-settings/snapshots`. | Single PATCH and `USER_GUILD_SETTINGS_UPDATE`: done. Bulk: done 30/11, guild writes go to `PATCH /users/@me/guilds/settings` `{guilds: {id: body}}` like `saveUserGuildSettings` (module 931260), `@me` keeps its own route; category collapse sync: done 30/11, like module 931260: a toggle restarts a 15 s timer, then one `PATCH /users/@me/guilds/settings` `{guilds: {id: {channel_overrides: {cat: {collapsed}}}}}` with only the categories changed since the last sync; READY and `USER_GUILD_SETTINGS_UPDATE` `collapsed` overrides fold or unfold the sidebar. The client also flushes pending collapse changes into any other guild settings save; Phoenix sends them separately. Account notification settings, snapshots, `NOTIFICATION_SETTINGS_UPDATE`: missing. |
| Typing | `TYPING` POST, dispatch `TYPING_START`. | Done. |
| Presence | op 3 `PRESENCE_UPDATE` with all sessions; dispatch `PRESENCE_UPDATE`, `SESSIONS_REPLACE`, `PRESENCES_REPLACE`. | op 3, `PRESENCE_UPDATE`, `SESSIONS_REPLACE`, `PRESENCES_REPLACE`: done. |
| Drafts | `DraftStore` is a `PersistedStore` (local storage): drafts are **not** synced between clients. | Not needed (local only is 1:1). |
| Voice state | op 4 `VOICE_STATE_UPDATE`, dispatch `VOICE_STATE_UPDATE`, `VOICE_STATE_UPDATE_BATCH`, `VOICE_CHANNEL_STATUS_UPDATE`; op 13 `CALL_CONNECT` for DM calls. | op 4, `VOICE_STATE_UPDATE` and `VOICE_STATE_UPDATE_BATCH` (one update per entry, like the client `eW`): done. op 13: missing. |
| Notifications dismissal | Notification centre items + acks (REST and dispatch); mention removal via `RECENT_MENTION_DELETE`. | Missing (see top 20 #2, #3). |
| Lazy guild subscriptions | op 37 `GUILD_SUBSCRIPTIONS_BULK` (op 14 is in the enum but not sent by this build), dispatch `GUILD_MEMBER_LIST_UPDATE`. | op 37 and member list: done. |
| Session resync | op 30, op 38, `DELETED_ENTITY_IDS`, `STATE_UPDATE`, `INITIAL_GUILD`. | Done 30/11: `INITIAL_GUILD` is a `GUILD_CREATE`, `DELETED_ENTITY_IDS` becomes `CHANNEL_DELETE` / `GUILD_ROLE_DELETE` / `GUILD_EMOJIS_UPDATE` / `GUILD_STICKERS_UPDATE` for every entity missing from the list (module 74362 `EntityVersionsManager`), op 30 hashes are murmur3 x86_32 seed 0 of the ids sorted as strings and joined with `,` (module 181370). |

<!-- BEGIN GENERATED -->
<!-- generated by scripts/parity/actions_inventory.py from web.55063002a61599e3.js; do not edit by hand -->

| kind | done | missing | not needed |
|---|---|---|---|
| rest | 209 | 215 | 482 |
| dispatch | 83 | 59 | 59 |
| opcode | 14 | 10 | 0 |

### Gateway opcodes sent by the client

| key | path | feature | priority | Phoenix |
|---|---|---|---|---|
| `CALL_CONNECT (13)` |  | Gateway | P1 | missing |
| `GET_DELETED_ENTITY_IDS_NOT_MATCHING_HASH (30)` |  | Gateway | P1 | done (sender + murmur3 hashes; the client only sends it for partial guilds, Phoenix identifies with empty `guild_versions`, so never partial) |
| `GUILD_CHANNELS_RESYNC (38)` |  | Gateway | P1 | done (sender only: the 2026 client defines it but never calls it) |
| `REMOTE_COMMAND (29)` |  | Gateway | P1 | missing |
| `REQUEST_CHANNEL_INFO (43)` |  | Gateway | P1 | done |
| `REQUEST_CHANNEL_MEMBER_COUNT (39)` |  | Gateway | P1 | done (sender; no caller in the cached client chunks) |
| `REQUEST_FORUM_UNREADS (28)` |  | Gateway | P1 | done |
| `REQUEST_LAST_MESSAGES (34)` |  | Gateway | P1 | done (sender; client uses it for message previews Phoenix does not draw) |
| `SEARCH_RECENT_MEMBERS (35)` |  | Gateway | P1 | done (sender; client calls it from the server settings member search) |
| `UPDATE_TIME_SPENT_SESSION_ID (41)` |  | Gateway | P1 | missing |
| `GUILD_SUBSCRIPTIONS_BULK (37)` |  | Gateway | P1 | done |
| `IDENTIFY (2)` |  | Gateway | P1 | done |
| `PRESENCE_UPDATE (3)` |  | Gateway | P1 | done |
| `QOS_HEARTBEAT (40)` |  | Gateway | P1 | done |
| `REQUEST_GUILD_MEMBERS (8)` |  | Gateway | P1 | done |
| `REQUEST_SOUNDBOARD_SOUNDS (31)` |  | Gateway | P1 | done |
| `RESUME (6)` |  | Gateway | P1 | done |
| `STREAM_CREATE (18)` |  | Gateway | P1 | done |
| `STREAM_DELETE (19)` |  | Gateway | P1 | done |
| `STREAM_PING (21)` |  | Gateway | P1 | done |
| `STREAM_SET_PAUSED (22)` |  | Gateway | P1 | done |
| `STREAM_WATCH (20)` |  | Gateway | P1 | done |
| `VOICE_SERVER_PING (5)` |  | Gateway | P1 | done |
| `VOICE_STATE_UPDATE (4)` |  | Gateway | P1 | done |

### Gateway dispatch events handled by the client

| key | path | feature | priority | Phoenix |
|---|---|---|---|---|
| `AUTO_MODERATION_MENTION_RAID_DETECTION` |  | Messaging | P0 | missing |
| `CHANNEL_MEMBER_COUNT_UPDATE` |  | Gateway session sync | P0 | done (parsed) |
| `CHANNEL_SYNC` |  | Gateway session sync | P0 | missing |
| `DELETED_ENTITY_IDS` |  | Gateway session sync | P0 | done |
| `FORUM_UNREADS` |  | Gateway session sync | P0 | done |
| `GUILD_FEATURE_ACK` |  | Messaging | P0 | missing |
| `GUILD_SOUNDBOARD_SOUNDS_UPDATE` |  | Messaging | P0 | done |
| `GUILD_SOUNDBOARD_SOUND_CREATE` |  | Messaging | P0 | done |
| `GUILD_SOUNDBOARD_SOUND_DELETE` |  | Messaging | P0 | done |
| `GUILD_SOUNDBOARD_SOUND_UPDATE` |  | Messaging | P0 | done |
| `INITIAL_GUILD` |  | Gateway session sync | P0 | done |
| `LAST_MESSAGES` |  | Gateway session sync | P0 | done (parsed) |
| `MESSAGE_POLL_VOTE_ADD_MANY` |  | Messaging | P0 | done |
| `MESSAGE_REQUEST_NOTIFICATION_SENT` |  | Messaging | P0 | missing |
| `NOTIFICATION_CENTER_ITEMS_ACK` |  | Messaging | P0 | missing |
| `NOTIFICATION_CENTER_ITEM_COMPLETED` |  | Notifications | P0 | missing |
| `NOTIFICATION_CENTER_ITEM_CREATE` |  | Notifications | P0 | missing |
| `NOTIFICATION_CENTER_ITEM_DELETE` |  | Notifications | P0 | missing |
| `NOTIFICATION_SETTINGS_UPDATE` |  | Gateway session sync | P0 | missing |
| `PRESENCES_REPLACE` |  | Gateway session sync | P0 | done |
| `REACTION_NOTIFICATION_SENT` |  | Messaging | P0 | missing |
| `RECENT_MENTION_DELETE` |  | Gateway session sync | P0 | missing |
| `STATE_UPDATE` |  | Gateway session sync | P0 | done (parsed; apex experiments unused) |
| `USER_NON_CHANNEL_ACK` |  | Gateway session sync | P0 | missing |
| `USER_NOTE_UPDATE` |  | Gateway session sync | P0 | done |
| `VOICE_STATE_UPDATE_BATCH` |  | Gateway session sync | P0 | done |
| `ACTIVITY_USER_ACTION` |  | Users / friends / profiles / settings | P1 | missing |
| `AUTO_MODERATION_CONTENT_DELETED` |  | Servers / members / moderation | P1 | missing |
| `DM_SETTINGS_UPSELL_SHOW` |  | Channels / DMs / invites | P1 | missing |
| `FRIEND_SUGGESTION_CREATE` |  | Users / friends / profiles / settings | P1 | missing |
| `FRIEND_SUGGESTION_DELETE` |  | Users / friends / profiles / settings | P1 | missing |
| `GENERIC_PUSH_NOTIFICATION_SENT` |  | Notifications | P1 | missing |
| `GUILD_BAN_ADD` |  | Servers / members / moderation | P1 | done |
| `GUILD_BAN_REMOVE` |  | Servers / members / moderation | P1 | done |
| `GUILD_BULK_BAN_UPDATE` |  | Servers / members / moderation | P1 | missing |
| `GUILD_INTEGRATIONS_UPDATE` |  | Servers / members / moderation | P1 | missing |
| `GUILD_PRUNE_UPDATE` |  | Servers / members / moderation | P1 | missing |
| `GUILD_ROOM_CONNECT` |  | Servers / members / moderation | P1 | missing |
| `GUILD_ROOM_DISCONNECT` |  | Servers / members / moderation | P1 | missing |
| `GUILD_ROOM_UPDATE` |  | Servers / members / moderation | P1 | missing |
| `GUILD_SCHEDULED_EVENT_EXCEPTION_CREATE` |  | Servers / members / moderation | P1 | missing |
| `GUILD_SCHEDULED_EVENT_EXCEPTION_DELETE` |  | Servers / members / moderation | P1 | missing |
| `GUILD_SCHEDULED_EVENT_EXCEPTION_UPDATE` |  | Servers / members / moderation | P1 | missing |
| `GUILD_SCHEDULED_EVENT_USER_ADD` |  | Users / friends / profiles / settings | P1 | missing |
| `GUILD_SCHEDULED_EVENT_USER_REMOVE` |  | Users / friends / profiles / settings | P1 | missing |
| `INTEGRATION_CREATE` |  | Servers / members / moderation | P1 | missing |
| `INTEGRATION_DELETE` |  | Servers / members / moderation | P1 | missing |
| `INTEGRATION_UPDATE` |  | Servers / members / moderation | P1 | missing |
| `USER_REQUIRED_ACTION_UPDATE` |  | Users / friends / profiles / settings | P1 | missing |
| `AUTHENTICATOR_CREATE` |  | Account / auth | P2 | missing |
| `AUTHENTICATOR_DELETE` |  | Account / auth | P2 | missing |
| `AUTHENTICATOR_UPDATE` |  | Account / auth | P2 | missing |
| `AUTH_SESSION_CHANGE` |  | Account / auth | P2 | missing |
| `GUILD_JOIN_REQUEST_CREATE` |  | Account / auth | P2 | missing |
| `GUILD_JOIN_REQUEST_DELETE` |  | Account / auth | P2 | missing |
| `GUILD_JOIN_REQUEST_UPDATE` |  | Account / auth | P2 | missing |
| `OAUTH2_TOKEN_CREATE` |  | Other | P2 | missing |
| `OAUTH2_TOKEN_DELETE` |  | Other | P2 | missing |
| `OAUTH2_TOKEN_REVOKE` |  | Other | P2 | missing |
| `CHANNEL_CREATE` |  | Channels / DMs / invites | P0 | done |
| `CHANNEL_DELETE` |  | Channels / DMs / invites | P0 | done |
| `CHANNEL_PINS_ACK` |  | Messaging | P0 | done |
| `CHANNEL_PINS_UPDATE` |  | Messaging | P0 | done |
| `CHANNEL_UPDATE` |  | Channels / DMs / invites | P0 | done |
| `GUILD_CREATE` |  | Servers / members / moderation | P0 | done |
| `GUILD_DELETE` |  | Servers / members / moderation | P0 | done |
| `GUILD_EMOJIS_UPDATE` |  | Messaging | P0 | done |
| `GUILD_MEMBER_LIST_UPDATE` |  | Servers / members / moderation | P0 | done |
| `GUILD_STICKERS_UPDATE` |  | Messaging | P0 | done |
| `GUILD_UPDATE` |  | Servers / members / moderation | P0 | done |
| `MESSAGE_ACK` |  | Messaging | P0 | done |
| `MESSAGE_CREATE` |  | Messaging | P0 | done |
| `MESSAGE_DELETE` |  | Messaging | P0 | done |
| `MESSAGE_DELETE_BULK` |  | Messaging | P0 | done |
| `MESSAGE_POLL_VOTE_ADD` |  | Messaging | P0 | done |
| `MESSAGE_POLL_VOTE_REMOVE` |  | Messaging | P0 | done |
| `MESSAGE_REACTION_ADD` |  | Messaging | P0 | done |
| `MESSAGE_REACTION_ADD_MANY` |  | Messaging | P0 | done |
| `MESSAGE_REACTION_REMOVE` |  | Messaging | P0 | done |
| `MESSAGE_REACTION_REMOVE_ALL` |  | Messaging | P0 | done |
| `MESSAGE_REACTION_REMOVE_EMOJI` |  | Messaging | P0 | done |
| `MESSAGE_UPDATE` |  | Messaging | P0 | done |
| `PRESENCE_UPDATE` |  | Users / friends / profiles / settings | P0 | done |
| `RELATIONSHIP_ADD` |  | Users / friends / profiles / settings | P0 | done |
| `RELATIONSHIP_REMOVE` |  | Users / friends / profiles / settings | P0 | done |
| `RELATIONSHIP_UPDATE` |  | Users / friends / profiles / settings | P0 | done |
| `SAVED_MESSAGE_CREATE` |  | Messaging | P0 | done |
| `SAVED_MESSAGE_DELETE` |  | Messaging | P0 | done |
| `SESSIONS_REPLACE` |  | Account / auth | P0 | done |
| `SOUNDBOARD_SOUNDS` |  | Messaging | P0 | done |
| `THREAD_CREATE` |  | Messaging | P0 | done |
| `THREAD_DELETE` |  | Messaging | P0 | done |
| `THREAD_LIST_SYNC` |  | Messaging | P0 | done |
| `THREAD_MEMBERS_UPDATE` |  | Messaging | P0 | done |
| `THREAD_MEMBER_LIST_UPDATE` |  | Messaging | P0 | done |
| `THREAD_MEMBER_UPDATE` |  | Messaging | P0 | done |
| `THREAD_UPDATE` |  | Messaging | P0 | done |
| `TYPING_START` |  | Messaging | P0 | done |
| `USER_GUILD_SETTINGS_UPDATE` |  | Users / friends / profiles / settings | P0 | done |
| `USER_SETTINGS_PROTO_UPDATE` |  | Users / friends / profiles / settings | P0 | done |
| `USER_UPDATE` |  | Users / friends / profiles / settings | P0 | done |
| `VOICE_STATE_UPDATE` |  | Voice / calls / streams | P0 | done |
| `CALL_CREATE` |  | Voice / calls / streams | P1 | done |
| `CALL_DELETE` |  | Voice / calls / streams | P1 | done |
| `CALL_UPDATE` |  | Voice / calls / streams | P1 | done |
| `CHANNEL_INFO` |  | Channels / DMs / invites | P1 | done |
| `CHANNEL_RECIPIENT_ADD` |  | Channels / DMs / invites | P1 | done |
| `CHANNEL_RECIPIENT_REMOVE` |  | Channels / DMs / invites | P1 | done |
| `GUILD_MEMBERS_CHUNK` |  | Servers / members / moderation | P1 | done |
| `GUILD_MEMBER_ADD` |  | Servers / members / moderation | P1 | done |
| `GUILD_MEMBER_REMOVE` |  | Servers / members / moderation | P1 | done |
| `GUILD_MEMBER_UPDATE` |  | Servers / members / moderation | P1 | done |
| `GUILD_ROLE_CREATE` |  | Servers / members / moderation | P1 | done |
| `GUILD_ROLE_DELETE` |  | Servers / members / moderation | P1 | done |
| `GUILD_ROLE_UPDATE` |  | Servers / members / moderation | P1 | done |
| `GUILD_SCHEDULED_EVENT_CREATE` |  | Servers / members / moderation | P1 | done |
| `GUILD_SCHEDULED_EVENT_DELETE` |  | Servers / members / moderation | P1 | done |
| `GUILD_SCHEDULED_EVENT_UPDATE` |  | Servers / members / moderation | P1 | done |
| `STAGE_INSTANCE_CREATE` |  | Voice / calls / streams | P1 | done |
| `STAGE_INSTANCE_DELETE` |  | Voice / calls / streams | P1 | done |
| `STAGE_INSTANCE_UPDATE` |  | Voice / calls / streams | P1 | done |
| `STREAM_CREATE` |  | Voice / calls / streams | P1 | done |
| `STREAM_DELETE` |  | Voice / calls / streams | P1 | done |
| `STREAM_SERVER_UPDATE` |  | Voice / calls / streams | P1 | done |
| `STREAM_UPDATE` |  | Voice / calls / streams | P1 | done |
| `VOICE_CHANNEL_EFFECT_SEND` |  | Voice / calls / streams | P1 | done |
| `VOICE_CHANNEL_START_TIME_UPDATE` |  | Voice / calls / streams | P1 | done |
| `VOICE_CHANNEL_STATUS_UPDATE` |  | Voice / calls / streams | P1 | done |
| `VOICE_SERVER_UPDATE` |  | Voice / calls / streams | P1 | done |
| `ACTIVITY_START` |  | Other | P2 | done |
| `INTERACTION_CREATE` |  | Other | P2 | done |
| `INTERACTION_FAILURE` |  | Other | P2 | done |
| `INTERACTION_MODAL_CREATE` |  | Other | P2 | done |
| `INTERACTION_SUCCESS` |  | Other | P2 | done |
| `PASSIVE_UPDATE_V2` |  | Other | P2 | done |
| `READY` |  | Other | P2 | done |
| `READY_SUPPLEMENTAL` |  | Other | P2 | done |
| `RESUMED` |  | Other | P2 | done |
| `APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE` |  | Apps / Activities / Connections / Hubs | P3 | done |
| `EMBEDDED_ACTIVITY_UPDATE_V2` |  | Apps / Activities / Connections / Hubs | P3 | done |
| `GAME_RELATIONSHIP_ADD` |  | Apps / Activities / Connections / Hubs | P3 | done |
| `GAME_RELATIONSHIP_REMOVE` |  | Apps / Activities / Connections / Hubs | P3 | done |
| `APPLICATION_COMMAND_PERMISSIONS_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_FRAME_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `BILLING_POPUP_BRIDGE_CALLBACK` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_REFERRAL_TRIAL_OFFER_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CLIPS_REMOTE_TRIGGER` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURING_PROJECT_CREATE_PROGRESS` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURING_PROJECT_UPDATE` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURING_TURN_SETTLED` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONSOLE_COMMAND_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `CONTENT_INVENTORY_INBOX_STALE` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONVERSATION_SUMMARY_UPDATE` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CREATOR_MONETIZATION_RESTRICTIONS_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `ENTITLEMENT_CREATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `ENTITLEMENT_DELETE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `ENTITLEMENT_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `EXPERIMENT_SESSION_OVERRIDE_CREATE` |  | Telemetry / reports | P3 | not needed |
| `EXPERIMENT_SESSION_OVERRIDE_DELETE` |  | Telemetry / reports | P3 | not needed |
| `GAME_SERVER_CREATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_SERVER_DELETE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_SERVER_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GIFT_CODE_CREATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GIFT_CODE_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_APPLICATION_COMMAND_INDEX_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_APPLIED_BOOSTS_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_DIRECTORY_ENTRY_CREATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_DIRECTORY_ENTRY_DELETE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_DIRECTORY_ENTRY_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_OFFICIAL_GAME_APPLICATIONS_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_POWERUP_ENTITLEMENTS_CREATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_POWERUP_ENTITLEMENTS_DELETE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `INTERACTION_IFRAME_MODAL_CREATE` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `LIBRARY_APPLICATION_UPDATE` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ORBS_ARCADE_GAME_STATE_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `ORDER_UPDATE` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `PAYMENT_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `PREMIUM_MARKETING_PREVIEW` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_USER_COMPLETION_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_USER_STATUS_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUEST_PREVIEW_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `SOCIAL_LAYER_SKU_PURCHASE_ELIGIBILITY_RESPONSE` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `USER_APPLICATION_IDENTITY_REMOVE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `USER_APPLICATION_IDENTITY_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `USER_APPLICATION_REMOVE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `USER_APPLICATION_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `USER_BADGE_STATE_UPDATE` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `USER_CONNECTIONS_CALLBACK` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `USER_CONNECTIONS_LINK_CALLBACK` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `USER_CONNECTIONS_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `USER_DISCORD_ACHIEVEMENT_STATE_UPDATE` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `USER_PAYMENT_BROWSER_CHECKOUT_DONE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_PAYMENT_CLIENT_ADD` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_PAYMENT_SOURCES_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_PREMIUM_GUILD_SUBSCRIPTION_SLOT_CREATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_PREMIUM_GUILD_SUBSCRIPTION_SLOT_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_SUBSCRIPTIONS_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `VIRTUAL_CURRENCY_BALANCE_UPDATE` |  | Billing / Nitro / Shop / Quests | P3 | not needed |
| `WALLET_BALANCE_UPDATE` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `WEBHOOKS_UPDATE` |  | Apps / Activities / Connections / Hubs | P3 | not needed |
| `WISHLIST_ITEM_PURCHASED` |  | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |

### REST endpoints (client `Endpoints` map)

| key | path | feature | priority | Phoenix |
|---|---|---|---|---|
| `ATTACHMENTS_REFRESH_URLS` | `/attachments/refresh-urls` | Messaging | P0 | missing |
| `BULK_ACK` | `/read-states/ack-bulk` | Messaging | P0 | missing |
| `CHANNEL_ACK` | `/channels/{}/messages/ack` | Messaging | P0 | missing |
| `CHANNEL_BLOCKED_USER_WARNING_ACK` | `/channels/{}/blocked-user-warning-dismissal` | Messaging | P0 | missing |
| `CHANNEL_CONVERSATION_MESSAGES` | `/channels/{}/conversations/{}/messages` | Messaging | P0 | missing |
| `CHANNEL_FOLLOWER_MESSAGE_STATS` | `/channels/{}/follower-message-stats` | Messaging | P0 | missing |
| `DM_SETTINGS_UPSELL_ACK` | `/users/@me/guilds/{}/member/ack-dm-upsell-settings` | Messaging | P0 | missing |
| `EMOJI` | `/emojis/{}.{}` | Messaging | P0 | missing |
| `EMOJI_GUILD_DATA` | `/emojis/{}/guild` | Messaging | P0 | missing |
| `EMOJI_PACKS` | `/emoji-packs` | Messaging | P0 | missing |
| `EXPLICIT_MEDIA_SCAN_MESSAGES` | `/channels/{}/explicit-media` | Messaging | P0 | missing |
| `EXPLICIT_MEDIA_SCAN_MULTI_CHANNEL_MESSAGES` | `/messages/explicit-media` | Messaging | P0 | missing |
| `FORUM_POSTS` | `/channels/{}/post-data` | Messaging | P0 | missing |
| `GET_BOOKMARKS` | `/users/@me/saved-messages/bookmarks` | Messaging | P0 | missing |
| `GUILD_BANS_SEARCH` | `/guilds/{}/bans/search` | Messaging | P0 | missing |
| `GUILD_FEATURE_ACK` | `/guilds/{}/ack/{}/{}` | Messaging | P0 | missing |
| `GUILD_MIGRATE_PIN_PERMISSION` | `/guilds/{}/migrate-pin-permission` | Messaging | P0 | missing |
| `GUILD_OFFICIAL_MESSAGES` | `/guilds/{}/messages/official` | Messaging | P0 | missing |
| `GUILD_PRODUCT_ATTACHMENT_DOWNLOAD` | `/guilds/{}/products/listings/{}/attachments/{}/download` | Messaging | P0 | missing |
| `GUILD_PRODUCT_CREATE_ATTACHMENT_UPLOAD` | `/guilds/{}/products/attachments` | Messaging | P0 | missing |
| `GUILD_TOP_READ_CHANNELS` | `/guilds/{}/top-read-channels` | Messaging | P0 | missing |
| `MESSAGES_ANNOUNCEMENT` | `/channels/{}/messages/announcement` | Messaging | P0 | missing |
| `MESSAGE_INTERACTION_DATA` | `/channels/{}/messages/{}/interaction-data` | Messaging | P0 | missing |
| `MESSAGE_PREVIEWS` | `/channels/preload-messages` | Messaging | P0 | missing |
| `MESSAGE_REQUESTS_SUPPLEMENTAL_DATA` | `/users/@me/message-requests/supplemental-data` | Messaging | P0 | missing |
| `NOTIFICATION_SNAPSHOT` | `/users/@me/notification-settings/snapshots/{}` | Notifications | P0 | missing |
| `NOTIFICATION_SNAPSHOTS` | `/users/@me/notification-settings/snapshots` | Notifications | P0 | missing |
| `ORB_USER_CHALLENGES_UNREAD_STATE_ACK` | `/users/@me/achievements/unread-ack` | Messaging | P0 | missing |
| `PINS_ACK` | `/channels/{}/pins/ack` | Messaging | P0 | missing |
| `SEARCH_TABS_CHANNEL` | `/channels/{}/messages/search/tabs` | Messaging | P0 | missing |
| `SEARCH_TABS_GUILD` | `/guilds/{}/messages/search/tabs` | Messaging | P0 | missing |
| `SEND_SOUNDBOARD_ECHO` | `/channels/{}/send-soundboard-echo` | Messaging | P0 | missing |
| `SMART_SEARCH` | `/guilds/{}/intelligence/search` | Messaging | P0 | missing |
| `SOUNDBOARD_SOUND` | `/soundboard-sounds/{}` | Messaging | P0 | missing |
| `SOUNDBOARD_SOUNDS_CATALOG` | `/soundboard-sounds/catalog` | Messaging | P0 | missing |
| `SOUNDBOARD_SOUND_GUILD_DATA` | `/soundboard-sounds/{}/guild/{}` | Messaging | P0 | missing |
| `STICKER` | `/stickers/{}` | Messaging | P0 | missing |
| `STICKER_ASSET` | `/stickers/{}.{}` | Messaging | P0 | missing |
| `STICKER_GUILD_DATA` | `/stickers/{}/guild` | Messaging | P0 | missing |
| `STICKER_PACK` | `/sticker-packs/{}` | Messaging | P0 | missing |
| `THREADS_BULK` | `/threads/bulk` | Messaging | P0 | missing |
| `USER_NON_CHANNEL_ACK` | `/users/@me/{}/{}/ack` | Gateway session sync | P0 | missing |
| `USER_PROFILE_WIDGET_CLIP_UPLOAD` | `/users/@me/widgets/clips/upload` | Messaging | P0 | missing |
| `ACCOUNT_NOTIFICATION_DECLARATIVE_SETTINGS` | `/users/@me/notification-settings/declarative` | Notifications | P1 | missing |
| `ACCOUNT_NOTIFICATION_SETTINGS` | `/users/@me/notification-settings` | Notifications | P1 | missing |
| `ACTIVE_CHANNELS` | `/guilds/{}/active-channels` | Channels / DMs / invites | P1 | missing |
| `ACTIVITY_CHANNEL_LAUNCH` | `/activities/{}/{}` | Channels / DMs / invites | P1 | missing |
| `BULK_GUILD_BAN_V2` | `/guilds/{}/bulk-ban/v2` | Servers / members / moderation | P1 | missing |
| `BULK_GUILD_KICK` | `/guilds/{}/bulk/kick` | Servers / members / moderation | P1 | missing |
| `BULK_GUILD_ROLE` | `/guilds/{}/bulk/role` | Servers / members / moderation | P1 | missing |
| `BULK_GUILD_TIMEOUT` | `/guilds/{}/bulk/timeout` | Servers / members / moderation | P1 | missing |
| `CALL_STOP_RINGING` | `/channels/{}/call/stop-ringing` | Voice / calls / streams | P1 | missing |
| `CHANNEL_AFFINITIES` | `/users/@me/affinities/channels` | Channels / DMs / invites | P1 | missing |
| `CHANNEL_AFFINITIES_V2` | `/users/@me/affinities/v2/channels` | Channels / DMs / invites | P1 | missing |
| `CHANNEL_CONVERSATION` | `/channels/{}/conversations/{}` | Channels / DMs / invites | P1 | missing |
| `CHANNEL_CONVERSATIONS` | `/channels/{}/conversations` | Channels / DMs / invites | P1 | missing |
| `CHANNEL_CONVERT` | `/channels/{}/convert` | Channels / DMs / invites | P1 | missing |
| `CHANNEL_FOLLOWER_STATS` | `/channels/{}/follower-stats` | Channels / DMs / invites | P1 | missing |
| `CHANNEL_ICON` | `/channels/{}/icons/{}.jpg` | Channels / DMs / invites | P1 | missing |
| `CHANNEL_INTEGRATION` | `/channels/{}/integrations/{}` | Channels / DMs / invites | P1 | missing |
| `CHANNEL_RECIPIENTS` | `/channels/{}/recipients` | Channels / DMs / invites | P1 | missing |
| `CHANNEL_VOICE_HANGOUT` | `/channels/{}/voice-hangout` | Voice / calls / streams | P1 | missing |
| `CHANNEL_VOICE_HISTORY` | `/channels/{}/voice-history` | Voice / calls / streams | P1 | missing |
| `DISABLE_SERVER_HIGHLIGHT_NOTIFICATIONS` | `/users/disable-server-highlight-notifications` | Notifications | P1 | missing |
| `DM_CHANNEL` | `/users/@me/dms/{}` | Channels / DMs / invites | P1 | missing |
| `FORCE_SEND_PROMPT` | `/{}/force-send-prompt` | Messaging (GIF picker, embeds, search) | P1 | missing |
| `FRIEND_FINDER` | `/friend-finder/find-friends` | Users / friends / profiles / settings | P1 | missing |
| `FRIEND_INVITES` | `/users/@me/invites` | Users / friends / profiles / settings | P1 | missing |
| `FRIEND_SUGGESTION` | `/friend-suggestions/{}` | Users / friends / profiles / settings | P1 | missing |
| `FRIEND_SUGGESTIONS` | `/friend-suggestions` | Users / friends / profiles / settings | P1 | missing |
| `GIFS_SELECT` | `/gifs/select` | Messaging (GIF picker, embeds, search) | P1 | missing |
| `GIFS_TRENDING_SEARCH` | `/gifs/trending-search` | Messaging (GIF picker, embeds, search) | P1 | missing |
| `GIPHY_ASSET_PATH` | `/giphy` | Messaging (GIF picker, embeds, search) | P1 | missing |
| `GUILD_AUTOMOD_VALIDATE_RULE` | `/guilds/{}/auto-moderation/rules/validate` | Servers / members / moderation | P1 | missing |
| `GUILD_BANNER` | `/guilds/{}/banners/{}.{}` | Servers / members / moderation | P1 | missing |
| `GUILD_BASIC` | `/guilds/{}/basic` | Servers / members / moderation | P1 | missing |
| `GUILD_CONFIG_GATES` | `/guilds/{}/config-gates` | Servers / members / moderation | P1 | missing |
| `GUILD_DISCOVERY_CHECKLIST` | `/guilds/{}/discovery-checklist` | Servers / members / moderation | P1 | missing |
| `GUILD_DISCOVERY_SPLASH` | `/guilds/{}/discovery-splashes/{}.jpg` | Servers / members / moderation | P1 | missing |
| `GUILD_EVENT` | `/guilds/{}/scheduled-events/{}` | Servers / members / moderation | P1 | missing |
| `GUILD_EVENTS` | `/guild-events` | Servers / members / moderation | P1 | missing |
| `GUILD_EVENT_EXCEPTION` | `/guilds/{}/scheduled-events/{}/exceptions/{}` | Servers / members / moderation | P1 | missing |
| `GUILD_EVENT_EXCEPTIONS` | `/guilds/{}/scheduled-events/{}/exceptions` | Servers / members / moderation | P1 | missing |
| `GUILD_EVENT_IMAGE` | `/guild-events/{}/images/{}.{}` | Servers / members / moderation | P1 | missing |
| `GUILD_EVENT_USERS` | `/guilds/{}/scheduled-events/{}${null!=n` | Users / friends / profiles / settings | P1 | missing |
| `GUILD_EVENT_USER_COUNTS` | `/guilds/{}/scheduled-events/{}/users/counts` | Users / friends / profiles / settings | P1 | missing |
| `GUILD_FEED` | `/guilds/{}/guild-feed` | Servers / members / moderation | P1 | missing |
| `GUILD_HOME_HEADER` | `/guilds/{}/home-headers/{}.jpg` | Servers / members / moderation | P1 | missing |
| `GUILD_INTEGRATION_SYNC` | `/guilds/{}/integrations/{}/sync` | Servers / members / moderation | P1 | missing |
| `GUILD_MEMBERS` | `/guilds/{}/members` | Servers / members / moderation | P1 | missing |
| `GUILD_MEMBERS_UNUSUAL_DM_ACTIVITY` | `/guilds/{}/members/unusual-dm-activity` | Channels / DMs / invites | P1 | missing |
| `GUILD_MEMBER_ACTIONS` | `/guilds/{}/new-member-actions` | Servers / members / moderation | P1 | missing |
| `GUILD_MEMBER_ACTION_UPDATE` | `/guilds/{}/new-member-action/{}` | Servers / members / moderation | P1 | missing |
| `GUILD_MEMBER_AVATAR` | `/guilds/{}/users/{}/avatars/{}.{}` | Users / friends / profiles / settings | P1 | missing |
| `GUILD_MEMBER_NICK` | `/guilds/{}/members/{}/nick` | Servers / members / moderation | P1 | missing |
| `GUILD_MIGRATE_COMMAND_SCOPE` | `/guilds/{}/migrate-command-scope` | Servers / members / moderation | P1 | missing |
| `GUILD_MIGRATE_SLOWMODE_PERMISSION` | `/guilds/{}/migrate-bypass-slowmode-permission` | Servers / members / moderation | P1 | missing |
| `GUILD_ONBOARDING_PROMPT` | `/guilds/{}/onboarding-prompts/{}` | Servers / members / moderation | P1 | missing |
| `GUILD_PINCODE` | `/guilds/{}/pincode` | Servers / members / moderation | P1 | missing |
| `GUILD_PREVIEW` | `/guilds/{}/preview` | Servers / members / moderation | P1 | missing |
| `GUILD_PRODUCTS` | `/guilds/{}/products` | Servers / members / moderation | P1 | missing |
| `GUILD_PRODUCT_LISTINGS` | `/guilds/{}/products/listings${null!=t` | Servers / members / moderation | P1 | missing |
| `GUILD_PROFILE_VISIBILITY` | `/guilds/{}/profile/visibility` | Users / friends / profiles / settings | P1 | missing |
| `GUILD_PRUNE_V2` | `/guilds/{}/prune/v2` | Servers / members / moderation | P1 | missing |
| `GUILD_ROOM` | `/guilds/{}/rooms/{}` | Servers / members / moderation | P1 | missing |
| `GUILD_ROOM_CONNECT` | `/guilds/{}/rooms/{}/connect` | Servers / members / moderation | P1 | missing |
| `GUILD_ROOM_OBJECT_CREATE` | `/guilds/{}/rooms/{}/objects` | Servers / members / moderation | P1 | missing |
| `GUILD_ROOM_OBJECT_DELETE` | `/guilds/{}/rooms/{}/objects/{}` | Servers / members / moderation | P1 | missing |
| `GUILD_ROOM_OBJECT_UPDATE` | `/guilds/{}/rooms/{}/objects/{}/update` | Servers / members / moderation | P1 | missing |
| `GUILD_ROOM_UPDATE` | `/guilds/{}/rooms/{}/update` | Servers / members / moderation | P1 | missing |
| `GUILD_SPACE` | `/guilds/{}/space` | Servers / members / moderation | P1 | missing |
| `GUILD_SPACE_BANNER` | `/guild-space/{}/banner/{}.{}` | Servers / members / moderation | P1 | missing |
| `GUILD_SPACE_IMAGE_TEXT_WIDGET_IMAGE` | `/guild-space/{}/image-text-widget/{}/{}.{}` | Servers / members / moderation | P1 | missing |
| `GUILD_SPACE_SETTINGS` | `/guilds/{}/space/settings` | Servers / members / moderation | P1 | missing |
| `GUILD_SPACE_WIDGETS_CATALOG` | `/guilds/{}/space/widgets/catalog` | Servers / members / moderation | P1 | missing |
| `GUILD_SPACE_WIDGETS_HYDRATE` | `/guilds/{}/space/widgets/hydrate` | Servers / members / moderation | P1 | missing |
| `GUILD_SPLASH` | `/guilds/{}/splashes/{}.jpg` | Servers / members / moderation | P1 | missing |
| `GUILD_THEME` | `/guilds/{}/theme` | Servers / members / moderation | P1 | missing |
| `GUILD_VOICE_HANGOUT_RECENT_IMAGES` | `/guilds/{}/voice-hangout/recent-images` | Voice / calls / streams | P1 | missing |
| `GUILD_WEB_PAGE` | `/index/servers/{}` | Servers / members / moderation | P1 | missing |
| `INITIATE_CHANNEL_PROMPTS` | `/initiate-prompts` | Channels / DMs / invites | P1 | missing |
| `INTEGRATIONS` | `/integrations` | Servers / members / moderation | P1 | missing |
| `INTEGRATION_JOIN` | `/integrations/{}/join` | Servers / members / moderation | P1 | missing |
| `INVITE_FRIEND_MEMBERS` | `/invites/{}/friend-members` | Users / friends / profiles / settings | P1 | missing |
| `KLIPY_ASSET_PATH` | `/klipy` | Messaging (GIF picker, embeds, search) | P1 | missing |
| `NEW_MEMBER_ACTION` | `/guilds/{}/new-member-actions/{}` | Servers / members / moderation | P1 | missing |
| `NOTES` | `/users/@me/notes` | Users / friends / profiles / settings | P1 | missing |
| `NOTIF_CENTER_ITEMS` | `/users/@me/notification-center/items${null!=e` | Notifications | P1 | missing |
| `NOTIF_CENTER_ITEMS_ACK` | `/users/@me/notification-center/items/{}/ack` | Notifications | P1 | missing |
| `NOTIF_CENTER_ITEMS_BULK_ACK` | `/users/@me/notification-center/items/bulk-ack` | Notifications | P1 | missing |
| `ORB_USER_CHALLENGES_LIST` | `/users/@me/achievements/list` | Users / friends / profiles / settings | P1 | missing |
| `ORB_USER_CHALLENGES_UNREAD_STATE` | `/users/@me/achievements/unread-state` | Users / friends / profiles / settings | P1 | missing |
| `ORB_USER_CHALLENGE_CLAIM` | `/users/@me/achievements/{}/claim` | Users / friends / profiles / settings | P1 | missing |
| `RECENT_AVATARS` | `/users/@me/avatars` | Users / friends / profiles / settings | P1 | missing |
| `RECENT_AVATARS_DELETE` | `/users/@me/avatars/{}` | Users / friends / profiles / settings | P1 | missing |
| `RESOURCE_CHANNEL` | `/guilds/{}/resource-channels/{}` | Channels / DMs / invites | P1 | missing |
| `RESTORE_NOTIFICATION_SNAPSHOT` | `/users/@me/notification-settings/snapshots/{}/restore-guilds` | Notifications | P1 | missing |
| `ROLE_ICON` | `/roles/{}/icons/{}.png` | Servers / members / moderation | P1 | missing |
| `STAGE_INSTANCES_EXTRA` | `/stage-instances/extra` | Voice / calls / streams | P1 | missing |
| `STREAM` | `/streams/{}/stream` | Voice / calls / streams | P1 | missing |
| `STREAM_NOTIFY` | `/streams/{}/notify` | Voice / calls / streams | P1 | missing |
| `STREAM_PREVIEW` | `/streams/{}/preview` | Voice / calls / streams | P1 | missing |
| `SUGGESTED_SEARCHES` | `/guilds/{}/intelligence/search/suggestions` | Messaging (GIF picker, embeds, search) | P1 | missing |
| `TENOR_ASSET_PATH` | `/tenor` | Messaging (GIF picker, embeds, search) | P1 | missing |
| `UNFURL_EMBED_URLS` | `/unfurler/embed-urls` | Messaging (GIF picker, embeds, search) | P1 | missing |
| `USERS` | `/users` | Users / friends / profiles / settings | P1 | missing |
| `USERS_ME_CUSTOM_THEMES` | `/users/@me/custom-themes` | Users / friends / profiles / settings | P1 | missing |
| `USER_ACTIVITY_JOIN` | `/users/{}/sessions/{}/activities/{}/1` | Users / friends / profiles / settings | P1 | missing |
| `USER_ACTIVITY_METADATA` | `/users/{}/sessions/{}/activities/${n` | Users / friends / profiles / settings | P1 | missing |
| `USER_ACTIVITY_STATISTICS` | `/users/@me/activities/statistics/applications` | Users / friends / profiles / settings | P1 | missing |
| `USER_ACTIVITY_SUBSCRIBE` | `/users/@me/activities/subscribe` | Users / friends / profiles / settings | P1 | missing |
| `USER_AFFINITIES` | `/users/@me/affinities/users` | Users / friends / profiles / settings | P1 | missing |
| `USER_AGREEMENTS` | `/users/@me/agreements` | Users / friends / profiles / settings | P1 | missing |
| `USER_BANNER` | `/users/{}/banners/{}.{}` | Users / friends / profiles / settings | P1 | missing |
| `USER_BULK_RELATIONSHIPS` | `/users/@me/relationships/bulk` | Users / friends / profiles / settings | P1 | missing |
| `USER_GROUP_DM_SHELL` | `/users/@me/channels/group-dm-shell` | Users / friends / profiles / settings | P1 | missing |
| `USER_GUILD_EVENT` | `/guilds/{}/scheduled-events/{}${null!=n` | Users / friends / profiles / settings | P1 | missing |
| `USER_GUILD_PROFILE` | `/guilds/{}/profile/{}` | Users / friends / profiles / settings | P1 | missing |
| `USER_GUILD_SETTINGS_BULK` | `/users/@me/guilds/settings` | Users / friends / profiles / settings | P1 | done (guild setting writes and category collapse sync) |
| `USER_MEANINGFULLY_ONLINE` | `/users/@me/meaningfully-online` | Users / friends / profiles / settings | P1 | missing |
| `VOICE_CHANNEL_EFFECTS` | `/channels/{}/voice-channel-effects` | Voice / calls / streams | P1 | missing |
| `VOICE_HANGOUT_BANNER` | `/voice-hangouts/{}/{}` | Voice / calls / streams | P1 | missing |
| `VOICE_MATCH_PUBLIC_KEY` | `/voice/{}/match-public-key` | Voice / calls / streams | P1 | missing |
| `WIDGET_CONFIGS_FEATURED` | `/widget-configs/featured` | Servers / members / moderation | P1 | missing |
| `ACTIVITY_JOIN_INSTANCE` | `/activities/applications/{}/activity-instances/{}/join` | Other | P2 | missing |
| `ACTIVITY_LEAVE` | `/applications/{}/activities/{}/instances/{}/leave` | Other | P2 | missing |
| `ACTIVITY_SHELF` | `/activities/shelf` | Other | P2 | missing |
| `ACTIVITY_TEST_MODE` | `/activities/{}/test-mode` | Other | P2 | missing |
| `AUTH_LOCATION_METADATA` | `/auth/location-metadata` | Account / auth | P2 | done |
| `BACKGROUND_SYNC` | `/users/@me/background-sync` | Other | P2 | missing |
| `CAPTCHA` | `/users/@me/captcha/verify` | Account / auth | P2 | missing |
| `CAPTCHA_TEST` | `/captcha/decider` | Account / auth | P2 | missing |
| `CONNECT_REQUEST` | `/consoles/connect-request/{}` | Account / auth | P2 | missing |
| `CONNECT_REQUEST_CREATE` | `/consoles/connect-request` | Account / auth | P2 | missing |
| `CREATE_INCODE_SESSION` | `/age-verification/incode/session` | Account / auth | P2 | missing |
| `DISABLE_EMAIL_NOTIFICATIONS` | `/users/disable-email-notifications` | Account / auth | P2 | missing |
| `FINISH_MFA_CHECK` | `/mfa/finish` | Account / auth | P2 | missing |
| `FORGOT_PASSWORD` | `/auth/forgot` | Account / auth | P2 | missing |
| `GUILD_JOIN_REQUESTS` | `/guilds/{}/requests` | Account / auth | P2 | missing |
| `GUILD_JOIN_REQUESTS_FOR_USER` | `/guilds/{}/requests/users/{}` | Account / auth | P2 | missing |
| `GUILD_JOIN_REQUEST_ACK` | `/guilds/{}/requests/{}/ack` | Account / auth | P2 | missing |
| `HANDOFF` | `/auth/handoff` | Account / auth | P2 | missing |
| `HANDOFF_EXCHANGE` | `/auth/handoff/exchange` | Account / auth | P2 | missing |
| `JOIN_REQUEST` | `/join-requests/{}` | Account / auth | P2 | missing |
| `JOIN_REQUEST_INTERVIEW` | `/join-requests/{}/interview` | Account / auth | P2 | missing |
| `LOGIN_GENERATED_USER` | `/auth/login/generated-user/{}` | Account / auth | P2 | missing |
| `LOGOUT` | `/auth/logout` | Account / auth | P2 | missing |
| `MFA_CODES_VERIFICATION` | `/users/@me/mfa/codes-verification` | Account / auth | P2 | missing |
| `MFA_SMS_ENABLE` | `/users/@me/mfa/sms/enable` | Account / auth | P2 | missing |
| `MFA_TOTP_ENABLE` | `/users/@me/mfa/totp/enable` | Account / auth | P2 | missing |
| `MFA_TOTP_ENABLE_RESEND` | `/users/@me/mfa/totp/enable/resend` | Account / auth | P2 | missing |
| `MFA_TOTP_ENABLE_VERIFY` | `/users/@me/mfa/totp/enable/verify` | Account / auth | P2 | missing |
| `OAUTH2_DEVICE_FINISH` | `/oauth2/device/finish` | Other | P2 | missing |
| `OAUTH2_DEVICE_VERIFY` | `/oauth2/device/verify` | Account / auth | P2 | missing |
| `OAUTH2_WHITELIST_ACCEPT` | `/oauth2/allowlist/accept` | Other | P2 | missing |
| `ONE_TIME_LOGIN` | `/auth/one-time-login` | Account / auth | P2 | missing |
| `PHONE_REVERIFY` | `/users/@me/phone/reverify` | Account / auth | P2 | missing |
| `PHONE_VERIFY_NO_PASSWORD` | `/users/@me/phone/verify` | Account / auth | P2 | missing |
| `REGISTER` | `/auth/register` | Account / auth | P2 | done |
| `REGISTER_INCODE_INTERVIEW` | `/age-verification/incode/interview` | Account / auth | P2 | missing |
| `REGISTER_PHONE` | `/auth/register/phone` | Account / auth | P2 | missing |
| `REMOTE_AUTH_CANCEL` | `/users/@me/remote-auth/cancel` | Account / auth | P2 | missing |
| `REMOTE_AUTH_FINISH` | `/users/@me/remote-auth/finish` | Account / auth | P2 | missing |
| `REMOTE_AUTH_INITIALIZE` | `/users/@me/remote-auth` | Account / auth | P2 | missing |
| `RESEND_PHONE` | `/phone-verifications/resend` | Account / auth | P2 | missing |
| `RESET_PASSWORD` | `/auth/reset` | Account / auth | P2 | missing |
| `SCORE_PASSWORD` | `/auth/password/validate` | Account / auth | P2 | missing |
| `USER_JOIN_REQUEST_GUILDS` | `/users/@me/join-request-guilds` | Account / auth | P2 | missing |
| `VERIFY` | `/auth/verify` | Account / auth | P2 | missing |
| `VERIFY_AGE` | `/age-verification/verify` | Account / auth | P2 | missing |
| `VERIFY_AGE_V2` | `/age-verification/verify/v2` | Account / auth | P2 | missing |
| `VERIFY_PHONE` | `/phone-verifications/verify` | Account / auth | P2 | missing |
| `VERIFY_PHONE_FOR_TICKET` | `/phone-verifications/validate-support-ticket` | Account / auth | P2 | missing |
| `VERIFY_RESEND` | `/auth/verify/resend` | Account / auth | P2 | missing |
| `WEBAUTHN_CONDITIONAL_UI_CHALLENGE` | `/auth/conditional/start` | Account / auth | P2 | missing |
| `WEBAUTHN_CONDITIONAL_UI_LOGIN` | `/auth/conditional/finish` | Account / auth | P2 | missing |
| `WEBAUTHN_PASSWORDLESS_CHALLENGE` | `/auth/passwordless/start` | Account / auth | P2 | missing |
| `ALL_ARCHIVED_THREADS` | `/channels/{}/threads/archived/{}` | Messaging | P0 | done |
| `CHANNEL` | `/channels/{}` | Channels / DMs / invites | P0 | done |
| `CHANNEL_MESSAGE_THREADS` | `/channels/{}/messages/{}/threads` | Messaging | P0 | done |
| `CHANNEL_THREADS` | `/channels/{}/threads` | Messaging | P0 | done |
| `DELETE_SAVED_MESSAGE` | `/users/@me/saved-messages/{}/{}` | Messaging | P0 | done |
| `EMOJI_SOURCE_DATA` | `/emojis/{}/source` | Messaging | P0 | done |
| `GET_SAVED_MESSAGES` | `/users/@me/saved-messages` | Messaging | P0 | done |
| `GUILD_AUTOMOD_CLEAR_MENTION_RAID` | `/guilds/{}/auto-moderation/clear-mention-raid` | Messaging | P0 | done |
| `GUILD_DELETE` | `/guilds/{}/delete` | Servers / members / moderation | P0 | done |
| `GUILD_DISCOVERY_SEARCH` | `/discoverable-guilds/search` | Messaging | P0 | done |
| `GUILD_EMOJI` | `/guilds/{}/emojis/{}` | Messaging | P0 | done |
| `GUILD_EMOJIS` | `/guilds/{}/emojis` | Messaging | P0 | done |
| `GUILD_MEMBER` | `/guilds/{}/members/{}` | Servers / members / moderation | P0 | done |
| `GUILD_MEMBER_SEARCH` | `/guilds/{}/members-search` | Messaging | P0 | done |
| `GUILD_SOUNDBOARD_SOUND` | `/guilds/{}/soundboard-sounds/{}` | Messaging | P0 | done |
| `GUILD_SOUNDBOARD_SOUNDS` | `/guilds/{}/soundboard-sounds` | Messaging | P0 | done |
| `GUILD_STICKER` | `/guilds/{}/stickers/{}` | Messaging | P0 | done |
| `GUILD_STICKER_PACKS` | `/guilds/{}/stickers` | Messaging | P0 | done |
| `ME` | `/users/@me` | Users / friends / profiles / settings | P0 | done |
| `MENTIONS` | `/users/@me/mentions` | Messaging | P0 | done |
| `MENTIONS_MESSAGE_ID` | `/users/@me/mentions/{}` | Messaging | P0 | done |
| `MESSAGE` | `/channels/{}/messages/{}` | Messaging | P0 | done |
| `MESSAGES` | `/channels/{}/messages` | Messaging | P0 | done |
| `MESSAGES_GREET` | `/channels/{}/greet` | Messaging | P0 | done |
| `MESSAGE_ACK` | `/channels/{}/messages/{}/ack` | Messaging | P0 | done |
| `MESSAGE_CREATE_ATTACHMENT_UPLOAD` | `/channels/{}/attachments` | Messaging | P0 | done |
| `MESSAGE_CROSSPOST` | `/channels/{}/messages/{}/crosspost` | Messaging | P0 | done |
| `MESSAGE_DELETE_UPLOAD` | `/attachments/{}` | Messaging | P0 | done |
| `MY_ARCHIVED_THREADS` | `/channels/{}/users/@me/threads/archived/private` | Messaging | P0 | done |
| `PIN` | `/channels/{}/messages/pins/{}` | Messaging | P0 | done |
| `PINS` | `/channels/{}/messages/pins` | Messaging | P0 | done |
| `POLL_ANSWERS` | `/channels/{}/polls/{}/answers/@me` | Messaging | P0 | done |
| `POLL_ANSWER_VOTERS` | `/channels/{}/polls/{}/answers/{}` | Messaging | P0 | done |
| `POLL_EXPIRE` | `/channels/{}/polls/{}/expire` | Messaging | P0 | done |
| `PUT_SAVED_MESSAGE` | `/users/@me/saved-messages/{}/{}` | Messaging | P0 | done |
| `REACTION` | `/channels/{}/messages/{}/reactions/{}/{}` | Messaging | P0 | done |
| `REACTIONS` | `/channels/{}/messages/{}/reactions/{}` | Messaging | P0 | done |
| `REACTION_WITH_TYPE` | `/channels/{}/messages/{}/reactions/{}/{}/{}` | Messaging | P0 | done |
| `REMOVE_EMOJI_REACTIONS` | `/channels/{}/messages/{}/reactions/{}` | Messaging | P0 | done |
| `REMOVE_REACTIONS` | `/channels/{}/messages/{}/reactions` | Messaging | P0 | done |
| `SCHEDULED_MESSAGE` | `/users/@me/scheduled-messages/{}` | Messaging | P0 | done |
| `SCHEDULED_MESSAGES` | `/users/@me/scheduled-messages` | Messaging | P0 | done |
| `SCHEDULED_MESSAGE_SEND` | `/users/@me/scheduled-messages/{}/send` | Messaging | P0 | done |
| `SEARCH_CHANNEL` | `/channels/{}/messages/search` | Messaging | P0 | done |
| `SEARCH_GUILD` | `/guilds/{}/messages/search` | Messaging | P0 | done |
| `SEARCH_TABS_DMS` | `/users/@me/messages/search/tabs` | Messaging | P0 | done |
| `SEND_SOUNDBOARD_SOUND` | `/channels/{}/send-soundboard-sound` | Messaging | P0 | done |
| `STICKER_PACKS` | `/sticker-packs` | Messaging | P0 | done |
| `THREAD_MEMBER_SETTINGS` | `/channels/{}/thread-members/@me/settings` | Messaging | P0 | done |
| `THREAD_SEARCH` | `/channels/{}/threads/search` | Messaging | P0 | done |
| `TOP_EMOJIS_FOR_GUILD` | `/guilds/{}/top-emojis` | Messaging | P0 | done |
| `TOP_SOUNDBOARD_SOUNDS_FOR_GUILD` | `/guilds/{}/top-soundboard-sounds` | Messaging | P0 | done |
| `TYPING` | `/channels/{}/typing` | Messaging | P0 | done |
| `USER_CHANNELS` | `/users/@me/channels` | Users / friends / profiles / settings | P0 | done |
| `USER_GUILD_SETTINGS` | `/users/@me/guilds/{}/settings` | Users / friends / profiles / settings | P0 | done |
| `USER_PROFILE` | `/users/{}/profile` | Users / friends / profiles / settings | P0 | done |
| `USER_SETTINGS_PROTO` | `/users/@me/settings-proto/{}` | Users / friends / profiles / settings | P0 | done |
| `CALL` | `/channels/{}/call` | Voice / calls / streams | P1 | done |
| `CALL_RING` | `/channels/{}/call/ring` | Voice / calls / streams | P1 | done |
| `CHANNELS` | `/channels` | Channels / DMs / invites | P1 | done |
| `CHANNEL_FOLLOWERS` | `/channels/{}/followers` | Channels / DMs / invites | P1 | done |
| `CHANNEL_PERMISSIONS_OVERWRITE` | `/channels/{}/permissions/{}` | Channels / DMs / invites | P1 | done |
| `CHANNEL_RECIPIENT` | `/channels/{}/recipients/{}` | Channels / DMs / invites | P1 | done |
| `CHANNEL_RECIPIENT_ME` | `/channels/{}/recipients/@me` | Users / friends / profiles / settings | P1 | done |
| `CUSTOM_CALL_SOUNDS` | `/channels/{}/custom-call-sounds` | Voice / calls / streams | P1 | done |
| `GIFS_SEARCH` | `/gifs/search` | Messaging (GIF picker, embeds, search) | P1 | done |
| `GIFS_SUGGEST` | `/gifs/suggest` | Messaging (GIF picker, embeds, search) | P1 | done |
| `GIFS_TRENDING` | `/gifs/trending` | Messaging (GIF picker, embeds, search) | P1 | done |
| `GIFS_TRENDING_GIFS` | `/gifs/trending-gifs` | Messaging (GIF picker, embeds, search) | P1 | done |
| `GUILD` | `/guilds/{}` | Servers / members / moderation | P1 | done |
| `GUILDS` | `/guilds` | Servers / members / moderation | P1 | done |
| `GUILD_ADMIN_SERVER_ELIGIBILITY` | `/guilds/{}/admin-server-eligibility` | Servers / members / moderation | P1 | done |
| `GUILD_AFFINITIES` | `/users/@me/affinities/guilds` | Servers / members / moderation | P1 | done |
| `GUILD_AUTOMOD_ALERT_ACTION` | `/guilds/{}/auto-moderation/alert-action` | Servers / members / moderation | P1 | done |
| `GUILD_AUTOMOD_RULE` | `/guilds/{}/auto-moderation/rules/{}` | Servers / members / moderation | P1 | done |
| `GUILD_AUTOMOD_RULES` | `/guilds/{}/auto-moderation/rules` | Servers / members / moderation | P1 | done |
| `GUILD_BAN` | `/guilds/{}/bans/{}` | Servers / members / moderation | P1 | done |
| `GUILD_BANS` | `/guilds/{}/bans` | Servers / members / moderation | P1 | done |
| `GUILD_CHANNELS` | `/guilds/{}/channels` | Channels / DMs / invites | P1 | done |
| `GUILD_DISCOVERY` | `/discoverable-guilds` | Servers / members / moderation | P1 | done |
| `GUILD_DISCOVERY_CATEGORIES` | `/discovery/categories` | Servers / members / moderation | P1 | done |
| `GUILD_DISCOVERY_METADATA` | `/guilds/{}/discovery-metadata` | Servers / members / moderation | P1 | done |
| `GUILD_DISCOVERY_REQUIREMENTS` | `/guilds/{}/discovery-requirements` | Servers / members / moderation | P1 | done |
| `GUILD_DISCOVERY_UPDATE_CATEGORY` | `/guilds/{}/discovery-categories/{}` | Servers / members / moderation | P1 | done |
| `GUILD_EVENTS_FOR_GUILD` | `/guilds/{}/scheduled-events` | Servers / members / moderation | P1 | done |
| `GUILD_HOME_SETTINGS` | `/guilds/{}/new-member-welcome` | Servers / members / moderation | P1 | done |
| `GUILD_INCIDENT_ACTIONS` | `/guilds/{}/incident-actions` | Servers / members / moderation | P1 | done |
| `GUILD_INSTANT_INVITES` | `/guilds/{}/invites` | Channels / DMs / invites | P1 | done |
| `GUILD_INTEGRATION` | `/guilds/{}/integrations/{}` | Servers / members / moderation | P1 | done |
| `GUILD_INTEGRATIONS` | `/guilds/{}/integrations` | Servers / members / moderation | P1 | done |
| `GUILD_JOIN` | `/guilds/{}/members/@me` | Servers / members / moderation | P1 | done |
| `GUILD_LEAVE` | `/users/@me/guilds/{}` | Servers / members / moderation | P1 | done |
| `GUILD_MEMBER_REQUEST_TO_JOIN` | `/guilds/{}/requests/@me` | Servers / members / moderation | P1 | done |
| `GUILD_MEMBER_VERIFICATION` | `/guilds/{}/member-verification` | Servers / members / moderation | P1 | done |
| `GUILD_ONBOARDING` | `/guilds/{}/onboarding` | Servers / members / moderation | P1 | done |
| `GUILD_ONBOARDING_RESPONSES` | `/guilds/{}/onboarding-responses` | Servers / members / moderation | P1 | done |
| `GUILD_PROFILE` | `/guilds/{}/profile` | Users / friends / profiles / settings | P1 | done |
| `GUILD_PRUNE` | `/guilds/{}/prune` | Servers / members / moderation | P1 | done |
| `GUILD_ROLE` | `/guilds/{}/roles/{}` | Servers / members / moderation | P1 | done |
| `GUILD_ROLES` | `/guilds/{}/roles` | Servers / members / moderation | P1 | done |
| `GUILD_ROLE_MEMBERS` | `/guilds/{}/roles/{}/members` | Servers / members / moderation | P1 | done |
| `GUILD_ROLE_MEMBER_COUNTS` | `/guilds/{}/roles/member-counts` | Servers / members / moderation | P1 | done |
| `GUILD_ROLE_MEMBER_IDS` | `/guilds/{}/roles/{}/member-ids` | Servers / members / moderation | P1 | done |
| `GUILD_TEMPLATE` | `/guilds/{}/templates/{}` | Servers / members / moderation | P1 | done |
| `GUILD_TEMPLATES` | `/guilds/{}/templates` | Servers / members / moderation | P1 | done |
| `GUILD_VANITY_URL` | `/guilds/{}/vanity-url` | Servers / members / moderation | P1 | done |
| `GUILD_WELCOME_SCREEN` | `/guilds/{}/welcome-screen` | Servers / members / moderation | P1 | done |
| `GUILD_WIDGET` | `/guilds/{}/widget` | Servers / members / moderation | P1 | done |
| `IGNORE_USER` | `/users/@me/relationships/{}/ignore` | Users / friends / profiles / settings | P1 | done |
| `INSTANT_INVITES` | `/channels/{}/invites` | Channels / DMs / invites | P1 | done |
| `INVITE` | `/invites/{}` | Channels / DMs / invites | P1 | done |
| `NOTE` | `/users/@me/notes/{}` | Users / friends / profiles / settings | P1 | done |
| `SET_GUILD_MEMBER` | `/guilds/{}/members/@me` | Servers / members / moderation | P1 | done |
| `STAGE_INSTANCE` | `/stage-instances/{}` | Voice / calls / streams | P1 | done |
| `STAGE_INSTANCES` | `/stage-instances` | Voice / calls / streams | P1 | done |
| `UNRESOLVED_GUILD_TEMPLATE` | `/guilds/templates/{}` | Servers / members / moderation | P1 | done |
| `UPDATE_VOICE_CHANNEL_STATUS` | `/channels/{}/voice-status` | Voice / calls / streams | P1 | done |
| `USER` | `/users/{}` | Users / friends / profiles / settings | P1 | done |
| `USER_AFFINITIES_V2` | `/users/@me/affinities/v2/users` | Users / friends / profiles / settings | P1 | done |
| `USER_CHANNELS_BULK_LEAVE` | `/users/@me/channels/bulk-leave` | Users / friends / profiles / settings | P1 | done |
| `USER_GUILD_EVENTS` | `/users/@me/scheduled-events` | Users / friends / profiles / settings | P1 | done |
| `USER_PROFILE_WIDGETS` | `/users/@me/widgets` | Users / friends / profiles / settings | P1 | done |
| `USER_RELATIONSHIP` | `/users/@me/relationships/{}` | Users / friends / profiles / settings | P1 | done |
| `USER_SET_GUILD_IDENTITY` | `/users/@me/clan` | Users / friends / profiles / settings | P1 | done |
| `AUTHORIZE_IP` | `/auth/authorize-ip` | Account / auth | P2 | done |
| `AUTH_SESSIONS` | `/auth/sessions` | Account / auth | P2 | done |
| `AUTH_SESSIONS_LOGOUT` | `/auth/sessions/logout` | Account / auth | P2 | done |
| `DELETE_ACCOUNT` | `/users/@me/delete` | Account / auth | P2 | done |
| `DISABLE_ACCOUNT` | `/users/@me/disable` | Account / auth | P2 | done |
| `EMAIL_SETTINGS` | `/users/@me/email-settings` | Account / auth | P2 | done |
| `GUILD_JOIN_REQUEST` | `/guilds/{}/requests/{}` | Account / auth | P2 | done |
| `GUILD_MFA` | `/guilds/{}/mfa` | Account / auth | P2 | done |
| `INTERACTIONS` | `/interactions` | Other | P2 | done |
| `LOGIN` | `/auth/login` | Account / auth | P2 | done |
| `LOGIN_MFA` | `/auth/mfa/{}` | Account / auth | P2 | done |
| `LOGIN_SMS_SEND` | `/auth/mfa/sms/send` | Account / auth | P2 | done |
| `MFA_SEND_VERIFICATION_KEY` | `/auth/verify/view-backup-codes-challenge` | Account / auth | P2 | done |
| `MFA_SMS_DISABLE` | `/users/@me/mfa/sms/disable` | Account / auth | P2 | done |
| `MFA_TOTP_DISABLE` | `/users/@me/mfa/totp/disable` | Account / auth | P2 | done |
| `MFA_WEBAUTHN_CREDENTIAL` | `/users/@me/mfa/webauthn/credentials/{}` | Account / auth | P2 | done |
| `MFA_WEBAUTHN_CREDENTIALS` | `/users/@me/mfa/webauthn/credentials` | Account / auth | P2 | done |
| `OAUTH2_AUTHORIZE` | `/oauth2/authorize` | Other | P2 | done |
| `OAUTH2_CURRENT_AUTH` | `/oauth2/@me` | Account / auth | P2 | done |
| `OAUTH2_TOKEN` | `/oauth2/tokens/{}` | Other | P2 | done |
| `OAUTH2_TOKENS` | `/oauth2/tokens` | Other | P2 | done |
| `PHONE` | `/users/@me/phone` | Account / auth | P2 | done |
| `REMOTE_AUTH_LOGIN` | `/users/@me/remote-auth/login` | Account / auth | P2 | done |
| `SETTINGS` | `/users/@me/settings` | Other | P2 | done |
| `SETTINGS_CONSENT` | `/users/@me/consent` | Account / auth | P2 | done |
| `USER_EMAIL` | `/users/@me/email` | Account / auth | P2 | done |
| `USER_EMAIL_VERIFY_CODE` | `/users/@me/email/verify-code` | Account / auth | P2 | done |
| `APPLICATIONS_PUBLIC` | `/applications/public` | Apps / Activities / Connections / Hubs | P3 | done |
| `APPLICATION_ASSETS` | `/oauth2/applications/{}/assets` | Apps / Activities / Connections / Hubs | P3 | done |
| `APPLICATION_BOT_GUILD_COMMAND_PERMISSIONS` | `/applications/{}/guilds/{}/commands/{}/permissions` | Apps / Activities / Connections / Hubs | P3 | done |
| `APPLICATION_COMMAND_INDEX_CHANNEL` | `/channels/{}/application-command-index` | Apps / Activities / Connections / Hubs | P3 | done |
| `APPLICATION_COMMAND_INDEX_GUILD` | `/guilds/{}/application-command-index` | Apps / Activities / Connections / Hubs | P3 | done |
| `APPLICATION_COMMAND_INDEX_USER` | `/users/@me/application-command-index` | Apps / Activities / Connections / Hubs | P3 | done |
| `APPLICATION_PUBLIC` | `/applications/{}/public` | Apps / Activities / Connections / Hubs | P3 | done |
| `APPLICATION_WIDGET_CONFIGS` | `/applications/{}/widget-configs` | Apps / Activities / Connections / Hubs | P3 | done |
| `APPLIED_GUILD_BOOSTS_FOR_GUILD` | `/guilds/{}/premium/subscriptions` | Billing / Nitro / Shop / Quests | P3 | done |
| `BILLING_COUNTRY_CODE` | `/users/@me/billing/country-code` | Billing / Nitro / Shop / Quests | P3 | done |
| `BILLING_HISTORY` | `/users/@me/billing/history` | Billing / Nitro / Shop / Quests | P3 | done |
| `BILLING_PAYMENT_SOURCES` | `/users/@me/billing/payment-sources` | Billing / Nitro / Shop / Quests | P3 | done |
| `BILLING_SUBSCRIPTIONS` | `/users/@me/billing/subscriptions` | Billing / Nitro / Shop / Quests | P3 | done |
| `BILLING_SUBSCRIPTION_MEMBERS` | `/users/@me/billing/subscriptions/{}/members` | Billing / Nitro / Shop / Quests | P3 | done |
| `CHANNEL_WEBHOOKS` | `/channels/{}/webhooks` | Apps / Activities / Connections / Hubs | P3 | done |
| `COLLECTIBLES_PURCHASES` | `/users/@me/collectibles-purchases` | Billing / Nitro / Shop / Quests | P3 | done |
| `COLLECTIBLES_SEARCH` | `/shop/search` | Billing / Nitro / Shop / Quests | P3 | done |
| `COLLECTIBLES_SHOP` | `/collectibles-shop` | Billing / Nitro / Shop / Quests | P3 | done |
| `CONNECTIONS` | `/users/@me/connections` | Apps / Activities / Connections / Hubs | P3 | done |
| `CONNECTIONS_AUTHORIZE` | `/connections/{}/authorize` | Apps / Activities / Connections / Hubs | P3 | done |
| `ENTITLEMENTS_FOR_APPLICATION` | `/users/@me/applications/{}/entitlements` | Billing / Nitro / Shop / Quests | P3 | done |
| `EXPERIMENTS` | `/experiments` | Telemetry / reports | P3 | done |
| `GET_REPORT_MENU` | `/reporting/menu/{}` | Telemetry / reports | P3 | done |
| `GUILD_AUDIT_LOG` | `/guilds/{}/audit-logs` | Telemetry / reports | P3 | done |
| `GUILD_COMMANDS_FOR_APPLICATION` | `/guilds/{}/application-commands/{}` | Apps / Activities / Connections / Hubs | P3 | done |
| `GUILD_INCIDENT_REPORT_RAID` | `/guilds/{}/auto-moderation/report-raid` | Telemetry / reports | P3 | done |
| `GUILD_ROLE_CONNECTIONS_CONFIGURATION` | `/guilds/{}/roles/{}/connections/configuration` | Apps / Activities / Connections / Hubs | P3 | done |
| `GUILD_ROLE_CONNECTIONS_UNASSIGN` | `/guilds/{}/roles/{}/connections/unassign` | Apps / Activities / Connections / Hubs | P3 | done |
| `GUILD_TOP_GAMES` | `/guilds/{}/top-games` | Apps / Activities / Connections / Hubs | P3 | done |
| `GUILD_WEBHOOKS` | `/guilds/{}/webhooks` | Apps / Activities / Connections / Hubs | P3 | done |
| `JOIN_ADMIN_SERVER` | `/guilds/{}/join-admin-server` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | done |
| `MEMBER_SAFETY_SUPPLEMENTAL` | `/guilds/{}/members/supplemental` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | done |
| `POMELO_ATTEMPT` | `/users/@me/pomelo-attempt` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | done |
| `PREMIUM_GROUP_MEMBERSHIP` | `/users/@me/premium-group/membership` | Billing / Nitro / Shop / Quests | P3 | done |
| `QUEST` | `/quests/{}` | Billing / Nitro / Shop / Quests | P3 | done |
| `QUESTS_CLAIMED_QUESTS` | `/quests/@me/claimed` | Billing / Nitro / Shop / Quests | P3 | done |
| `QUESTS_CLAIM_REWARD` | `/quests/{}/claim-reward` | Billing / Nitro / Shop / Quests | P3 | done |
| `QUESTS_CURRENT_QUESTS` | `/quests/@me` | Billing / Nitro / Shop / Quests | P3 | done |
| `QUESTS_DISMISS_CONTENT` | `/quests/{}/dismissible-content/{}/dismiss` | Billing / Nitro / Shop / Quests | P3 | done |
| `QUESTS_ENROLL` | `/quests/{}/enroll` | Billing / Nitro / Shop / Quests | P3 | done |
| `QUESTS_GET_DECISIONS` | `/quests/get-decisions` | Billing / Nitro / Shop / Quests | P3 | done |
| `QUESTS_VIDEO_PROGRESS` | `/quests/{}/video-progress` | Billing / Nitro / Shop / Quests | P3 | done |
| `QUEST_FETCH_QUEST_TO_DELIVER` | `/quests/decision` | Billing / Nitro / Shop / Quests | P3 | done |
| `SAFETY_HUB` | `/safety-hub/@me` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | done |
| `SAFETY_HUB_REQUEST_SUSPENDED_USER_REVIEW` | `/safety-hub/suspended/request-review/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | done |
| `SAFETY_HUB_SUSPENDED` | `/safety-hub/suspended/@me` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | done |
| `STORE_SKU_PURCHASE` | `/store/skus/{}/purchase` | Billing / Nitro / Shop / Quests | P3 | done |
| `SUBMIT_REPORT_MENU` | `/reporting/{}` | Telemetry / reports | P3 | done |
| `TRACK` | `/science` | Telemetry / reports | P3 | done |
| `USER_APPLICATION_IDENTITIES` | `/users/{}/application-identities` | Apps / Activities / Connections / Hubs | P3 | done |
| `USER_BADGES` | `/users/{}/badges` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | done |
| `USER_GAME_RELATIONSHIP` | `/users/@me/game-relationships/{}/{}` | Apps / Activities / Connections / Hubs | P3 | done |
| `USER_WISHLIST_ITEM` | `/users/@me/wishlists/{}/items/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | done |
| `USER_WISHLIST_ITEMS` | `/users/@me/wishlist/items` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | done |
| `USER_WISHLIST_PATCH` | `/users/@me/wishlists/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | done |
| `VIRTUAL_CURRENCY_USER_BALANCE` | `/users/@me/virtual-currency/balance` | Billing / Nitro / Shop / Quests | P3 | done |
| `ACCOUNT_REVERT` | `/auth/revert` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ACTIVITIES` | `/activities` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `ACTIVITIES_TRUSTED_LINKS` | `/applications/{}/trusted-links/check` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `ADD_SAFETY_WARNING` | `/channels/{}/add-safety-warning` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ADS_CREATIVES_PREVIEW_DELIVERY_STATE` | `/ads/creatives/{}/preview/delivery-state` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ADS_CREATIVES_PREVIEW_DELIVERY_STATE_LOOKBACK` | `/ads/creatives/preview/delivery-state` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ADS_IOS_ATTRIBUTION_SIGN_PAYLOAD` | `/ads/ios-attributions/sign-payload` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AGE_SIGNAL` | `/users/@me/age-signal` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AGE_SIGNAL_ATTEST_KEY` | `/users/@me/age-signal/attest-key` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AGE_SIGNAL_CHALLENGE` | `/users/@me/age-signal/challenge` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AGE_VERIFICATION_MANUAL_REVIEW` | `/age-verification/manual-review` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AGE_VERIFICATION_METHODS` | `/age-verification/methods` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AGE_VERIFICATION_METHODS_V2` | `/age-verification/methods/v2` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AGE_VERIFICATION_REACTIVE_CHECK` | `/users/@me/age-verification/check` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AGE_VERIFICATION_RESET` | `/users/@me/age-verification/reset` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AGE_VERIFICATION_SUSPENDED_MANUAL_REVIEW` | `/age-verification/suspended/manual-review` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AGE_VERIFICATION_SUSPENDED_METHODS_V2` | `/age-verification/suspended/methods/v2` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AI_FIX_GRAMMAR` | `/ai/fix-grammar` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AI_SUMMARIZE_THREAD` | `/ai/summarize-thread/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AI_TEXT_TRANSFORM` | `/ai/text-transform` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AI_TITLE` | `/ai/title` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `AI_TRANSLATE` | `/ai/translate` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `APEX_EXPERIMENTS` | `/apex/experiments` | Telemetry / reports | P3 | not needed |
| `APEX_EXPERIMENTS_METADATA` | `/apex/experiments/metadata` | Telemetry / reports | P3 | not needed |
| `APPLICATIONS` | `/applications` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATIONS_TRENDING` | `/applications/trending/global` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATIONS_WITH_ASSETS` | `/applications-with-assets` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_ACTIVITY_STATISTICS` | `/activities/statistics/applications/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_ASSET` | `/applications/{}/app-assets/{}.{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_BRANCHES` | `/branches` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_BRANCH_LIST` | `/applications/{}/branches` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_BUILD_SIZE` | `/applications/{}/branches/{}/builds/{}/size` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_COMMANDS_SEARCH` | `/channels/{}/application-commands/search` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_COMMAND_INDEX_APPLICATION` | `/applications/{}/application-command-index` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_DIRECTORY_APPLICATION` | `/application-directory-static/applications/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_DIRECTORY_CATEGORIES` | `/application-directory-static/categories` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_DIRECTORY_COLLECTIONS` | `/application-directory-static/collections` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_DIRECTORY_COLLECTION_ITEM_IMAGE` | `/application-directory/collection-items/{}/{}.{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_DIRECTORY_EMBED_APPLICATION` | `/application-directory/applications/{}/embed` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_DIRECTORY_SEARCH` | `/application-directory-static/search` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_DIRECTORY_SIMILAR` | `/application-directory-static/applications/{}/similar` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_DISCLOSURES` | `/applications/{}/disclosures` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_EXTERNAL_ASSETS` | `/applications/{}/external-assets` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_ICON` | `/applications/{}/app-icons/{}.png` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_LIVE_BUILD` | `/applications/{}/branches/{}/builds/live` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_MANAGED_ACTIVITY_LINK` | `/applications/{}/managed-links/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_OWNER_TRANSFER` | `/applications/{}/transfer` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_PROXY_TICKET` | `/applications/{}/proxy-tickets` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_QUICK_ACTIVITY_LINK` | `/applications/{}/quick-links/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_RPC` | `/oauth2/applications/{}/rpc` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_SKUS` | `/applications/{}/skus` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `APPLICATION_STORAGE` | `/applications/{}/branches/{}/storage` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_SUBSCRIPTION_GROUP_LISTING` | `/applications/{}/subscription-group-listings/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `APPLICATION_TICKET` | `/users/@me/applications/{}/ticket` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_UPLOAD_ATTACHMENT` | `/applications/{}/attachment` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_USER_ROLE_CONNECTIONS` | `/users/@me/applications/role-connections` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLICATION_WIDGET_REFRESH` | `/applications/{}/widget/refresh` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `APPLIED_BOOST_MODIFY_END_DATE` | `/debug/applied-boosts/ends-at` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `APPLIED_GUILD_BOOST` | `/guilds/{}/premium/subscriptions/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `APPLIED_GUILD_BOOST_COOLDOWN` | `/users/@me/guilds/premium/subscriptions/cooldown` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `APP_STORE_CONSENT_REINSTATE` | `/users/@me/app-store-consent/reinstate` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `AUTHORIZE_PAYMENT` | `/billing/verify-purchase-request` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `AUTH_SESSION_NOTIFICATIONS_DEBUG` | `/auth/sessions/debug/notifications` | Telemetry / reports | P3 | not needed |
| `BADGE_ICON` | `/badge-icons/{}.png` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `BILLING_ACOM_SUBSCRIPTION_MIGRATION` | `/billing/apple/acom-subscriptions/migrate` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_ADYEN_PAYMENT_METHODS` | `/users/@me/billing/adyen/payment-methods` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_APPLE_SUBSCRIPTION` | `/billing/apple/subscriptions/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_APPLY_APPLE_RECEIPT` | `/billing/apple/apply-receipt` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_CREATE_APPLE_IAP_JWT_TOKEN` | `/billing/apple/jwt-token` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_GENERATE_APPLE_TRIAL_OFFER_SIGNATURE` | `/users/@me/billing/apple/trial-offer-signature` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_GIFT_CARD_REDEEM` | `/billing/gift-card/redeem` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_GIFT_CARD_VIEW` | `/billing/gift-card/view` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_INVOICE_BREAKDOWN` | `/users/@me/billing/invoice/breakdown` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_INVOICE_MANUAL_PAYMENT` | `/users/@me/billing/subscriptions/{}/invoices/{}/pay` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_INVOICE_PDF` | `/users/@me/billing/invoice` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_LOCALIZED_PROMO` | `/users/@me/billing/localized-pricing-promo` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_LOCATION` | `/users/@me/billing/location-info` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_NITRO_AFFINITY` | `/users/@me/billing/nitro-affinity` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAST_DUE_PAYMENT_INVOICE` | `/billing/past-due-payment/invoice` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAST_DUE_PAYMENT_PAY` | `/billing/past-due-payment/pay` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAST_DUE_PAYMENT_PAYMENT_INTENT` | `/billing/past-due-payment/payment-intent` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAST_DUE_PAYMENT_PAYMENT_SOURCE` | `/billing/past-due-payment/payment-source` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAST_DUE_PAYMENT_SETUP_INTENT` | `/billing/past-due-payment/setup-intent` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAST_DUE_PAYMENT_VALIDATE_BILLING_ADDRESS` | `/billing/past-due-payment/validate-billing-address` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAYMENT` | `/users/@me/billing/payments/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAYMENTS_VOID` | `/users/@me/billing/payments/{}/void` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAYMENT_SOURCE` | `/users/@me/billing/payment-sources/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAYMENT_SOURCES_VALIDATE_BILLING_ADDRESS` | `/users/@me/billing/payment-sources/validate-billing-address` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAYMENT_SOURCE_CREATION_CONTEXT` | `/users/@me/billing/payment-source-creation-context` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PAYPAL_BILLING_AGREEMENT_TOKENS` | `/users/@me/billing/paypal/billing-agreement-tokens` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_PERKS_RELEVANCE` | `/users/@me/billing/perks-relevance` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_POPUP_BRIDGE` | `/billing/popup-bridge/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_POPUP_BRIDGE_CALLBACK` | `/billing/popup-bridge/{}/callback` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_POPUP_BRIDGE_CALLBACK_REDIRECT_PREFIX` | `/billing/popup-bridge/{}/callback/{}/${n` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_STORE_COUNTRY` | `/billing/store-country` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_STRIPE_PAYMENT_INTENTS` | `/users/@me/billing/stripe/payment-intents/payments/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_STRIPE_PAYMENT_INTENTS_VIA_ID` | `/users/@me/billing/stripe/payment-intents/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_STRIPE_SETUP_INTENT_SECRET` | `/users/@me/billing/stripe/setup-intents` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_STRIPE_SETUP_INTENT_SECRET_FOR_PAYMENT_ELEMENTS` | `/users/@me/billing/stripe/payment-elements/setup-intents` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_SUBSCRIPTION` | `/users/@me/billing/subscriptions/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_SUBSCRIPTIONS_PREVIEW` | `/users/@me/billing/subscriptions/preview` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_SUBSCRIPTION_ELIGIBLE_USERS` | `/users/@me/billing/subscriptions/{}/eligible-users` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_SUBSCRIPTION_INVITE` | `/users/@me/billing/subscriptions/{}/members/{}/invite` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_SUBSCRIPTION_INVITES` | `/users/@me/billing/subscriptions/{}/invites` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_SUBSCRIPTION_INVOICE` | `/users/@me/billing/subscriptions/{}/invoices` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_SUBSCRIPTION_PREVIEW` | `/users/@me/billing/subscriptions/{}/preview` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_SUBSCRIPTION_PROMOTION_REWARD` | `/users/@me/billing/subscriptions/{}/promotion-reward` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_SUBSCRIPTION_REMOVE_USER` | `/users/@me/billing/subscriptions/{}/members/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_SUBSCRIPTION_REWARDS` | `/users/@me/billing/subscriptions/{}/rewards` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `BILLING_WALLET_INFORMATION` | `/users/@me/billing/wallet/{}/information` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `BUG_REPORTS` | `/private/bug-reports` | Telemetry / reports | P3 | not needed |
| `CAMPAIGN_CONTEXT` | `/users/@me/billing/campaign-context` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CHANNEL_ENTITLEMENT_GRANT` | `/channels/{}/store-listing/entitlement-grant` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CHANNEL_LINKED_LOBBY` | `/channels/{}/linked-lobby` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `CHANNEL_SAFETY_WARNINGS_ACK` | `/channels/{}/safety-warnings/ack` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CHANNEL_STORE_LISTING` | `/channels/{}/store-listing` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CHANNEL_STORE_LISTING_SKU` | `/channels/{}/store-listings/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CHECKOUT_RECOVERY` | `/users/@me/billing/checkout-recovery` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CHECKPOINT` | `/checkpoint` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CHECKPOINT_COMPLETE` | `/checkpoint/complete` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CHECKPOINT_RESET` | `/checkpoint/reset` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CHURN_USER_OFFER` | `/users/@me/billing/churn-user-offer` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CLAIMED_OUTBOUND_PROMOTION_CODES` | `/users/@me/outbound-promotions/codes` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CLAIM_OUTBOUND_PROMOTION_CODE` | `/outbound-promotions/{}/claim` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CLIPS_AUTOCLIPS_GAME_CAPABILITIES` | `/clips/autoclips/game-capabilities/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CLIPS_MODULE_ASSETS` | `/clips/module-assets` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CLIP_FEEDBACK` | `/private/clip-feedback` | Telemetry / reports | P3 | not needed |
| `COLLECTIBLES_CATEGORIES` | `/collectibles-categories` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `COLLECTIBLES_CATEGORIES_V2` | `/collectibles-categories/v2` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `COLLECTIBLES_CLAIM` | `/users/@me/claim-premium-collectibles-product` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `COLLECTIBLES_COLLECTION_SEQUENCED_OFFERS` | `/collectibles-collection-sequenced-offers` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `COLLECTIBLES_MARKETING` | `/users/@me/collectibles-marketing` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `COLLECTIBLES_PRODUCTS` | `/collectibles-products/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `COLLECTIBLES_VALID_GIFT_RECIPIENT` | `/users/@me/valid-collectibles-gift-recipient` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `COLLECTIBLES_VALID_GIFT_RECIPIENTS_BATCH` | `/users/@me/valid-collectibles-gift-recipients-batch` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CONFERENCE_MODE_CONFERENCES` | `/conference-mode/conference` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONFERENCE_MODE_EVENTS` | `/conference-mode/events` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONFERENCE_MODE_GUILDS` | `/conference-mode/guilds` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONFERENCE_MODE_VOICE_CHANNEL` | `/conference-mode/channels/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONFERENCE_MODE_VOICE_CHANNELS` | `/conference-mode/{}/channels` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONFERENCE_MODE_VOICE_CHANNEL_USERS` | `/conference-mode/channels/{}/users` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_APPLICATION_CHANNELS` | `/conjure/applications/{}/channels` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_PROJECT` | `/conjure/projects/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_PROJECTS` | `/conjure/projects` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_PROJECT_ACK` | `/conjuring/projects/{}/ack/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_PROJECT_LIMIT` | `/conjure/project-limit` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_PROJECT_PREVIEW_DM` | `/conjure/projects/{}/preview-dm` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_PROJECT_PUBLISH` | `/conjure/projects/{}/publish` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_PROJECT_PUBLISH_PREVIEW` | `/conjure/projects/{}/publish-preview` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_PROJECT_REMIX_TICKET` | `/conjure/projects/{}/remix-ticket` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_PROJECT_UNPUBLISH` | `/conjure/projects/{}/unpublish` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONJURE_PROJECT_WS_TICKET` | `/conjure/projects/{}/ws-ticket` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONNECTION` | `/users/@me/connections/{}/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `CONNECTIONS_CALLBACK` | `/connections/{}/callback` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `CONNECTIONS_LINK_DISPATCH_AUTH_CALLBACK` | `/connections/{}/link-dispatch-auth-callback` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `CONNECTIONS_SESSION_HANDOFF` | `/connections/{}/callback/session-handoff` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `CONNECTION_ACCESS_TOKEN` | `/users/@me/connections/{}/{}/access-token` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `CONNECTION_REFRESH` | `/users/@me/connections/{}/{}/refresh` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `CONNECTION_SYNC_CONTACTS` | `/users/@me/connections/contacts/@me/external-friend-list-entries` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `CONSOLES_DEVICES` | `/consoles/{}/devices` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONSOLES_DEVICES_COMMAND` | `/consoles/{}/devices/{}/commands/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONSOLES_DEVICES_COMMANDS` | `/consoles/{}/devices/{}/commands` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONTENT_INVENTORY_OUTBOX` | `/content-inventory/users/{}/outbox` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `CONTEXTUAL_REFERRAL_UPSELL_DISMISSALS` | `/users/@me/contextual-referral-upsell-dismissals` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATE_REFERRAL` | `/users/@me/referrals/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATE_REVERSE_TRIAL` | `/user-offers/reverse-trial` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATE_USER_OFFER` | `/user-offers/create/{}/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATOR_MONETIZATION_ACCEPT_NEW_TERMS` | `/guilds/{}/creator-monetization/accept-new-terms` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATOR_MONETIZATION_ACCEPT_NEW_TERMS_DEMONETIZED` | `/guilds/{}/creator-monetization/accept-new-terms-demonetized` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATOR_MONETIZATION_ACCEPT_TERMS` | `/guilds/{}/creator-monetization/enable-requests/{}/accept-terms` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATOR_MONETIZATION_ACCEPT_TERMS_V2` | `/guilds/{}/creator-monetization/accept-terms` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATOR_MONETIZATION_ELIGIBILITY` | `/guilds/{}/creator-monetization/requirements` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATOR_MONETIZATION_ENABLE_REQUESTS` | `/guilds/{}/creator-monetization/enable-requests` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATOR_MONETIZATION_MARKETING_ONBOARDING` | `/guilds/{}/creator-monetization/marketing/onboarding` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATOR_MONETIZATION_OWNERSHIP_TRANSFER_ONBOARD` | `/guilds/{}/creator-monetization/ownership-transfer/onboarding` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATOR_MONETIZATION_REMOVE_MONETIZATION` | `/guilds/{}/creator-monetization/remove-monetization` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `CREATOR_MONETIZATION_RESTRICTIONS` | `/guilds/{}/creator-monetization/restrictions` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `DEBUG_LOG` | `/debug-logs/{}/{}` | Telemetry / reports | P3 | not needed |
| `DEBUG_LOGS` | `/debug-logs/multi/{}` | Telemetry / reports | P3 | not needed |
| `DEBUG_TEMPORAL_INFRA_PROOF_OF_CONCEPT` | `/debug/temporal/infra-proof-of-concept` | Telemetry / reports | P3 | not needed |
| `DELETE_MY_CONTENT_INVENTORY_OUTBOX_ENTRY_HISTORY` | `/content-inventory/users/@me/outbox/entries/id/{}/history` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `DELETE_SAFETY_WARNINGS` | `/channels/{}/safety-warnings` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `DEVICES` | `/users/@me/devices` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `DEVICES_SYNC` | `/users/@me/devices/sync` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `DEVICES_SYNC_TOKEN` | `/users/@me/devices/sync-token` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `DIRECTORY_CHANNEL_CATEGORY_COUNTS` | `/channels/{}/directory-entries/counts` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `DIRECTORY_CHANNEL_ENTRIES` | `/channels/{}/directory-entries` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `DIRECTORY_CHANNEL_ENTRY` | `/channels/{}/directory-entry/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `DIRECTORY_CHANNEL_LIST_BY_ID` | `/channels/{}/directory-entries/list` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `DIRECTORY_ENTRIES_BROADCAST_INFO` | `/guilds/{}/directory-entries/broadcast` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `DIRECTORY_ENTRIES_SEARCH` | `/channels/{}/directory-entries/search` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `DISMISSIBLE_CONTENT_ARBITRATE` | `/dismissible-content/arbitrate` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `DOWNGRADE_SUBSCRIPTION` | `/google-play/downgrade-subscription` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `DSA_CAPABILITIES` | `/reporting/unauthenticated/capabilities` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `DSA_EXPERIMENT_UNAUTHENTICATED` | `/reporting/unauthenticated/experiment` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ELIGIBLE_APPLICATION_SUBSCRIPTION_GUILDS` | `/users/@me/billing/eligible-application-subscription-guilds` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `EMBEDDED_SURVEY` | `/users/@me/embedded-survey/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `EMBEDDED_SURVEY_ACTION` | `/users/@me/embedded-survey/action` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `EMBEDDED_SURVEY_RESPONSE` | `/users/@me/embedded-surveys/{}/responses` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `ENTITLEMENTS_FOR_USER` | `/users/@me/entitlements` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `ENTITLEMENTS_GIFTABLE` | `/users/@me/entitlements/gifts` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `ENTITLEMENT_TICKET` | `/users/@me/applications/{}/entitlement-ticket` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `EXPLICIT_MEDIA_REPORT_FALSE_POSITIVE` | `/attachments/report-false-positive` | Telemetry / reports | P3 | not needed |
| `EXPLICIT_MEDIA_SENDER_REPORT_FALSE_POSITIVE` | `/attachments/sender-report-false-positive` | Telemetry / reports | P3 | not needed |
| `FAMILY_CENTER_CONNECTION_PREREQUISITES` | `/family-center/connection-prerequisites` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_FETCH_TEEN_USER` | `/family-center/teen-user/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_LINKED_USERS` | `/users/@me/linked-users` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_LINK_CODE` | `/family-center/@me/link-code` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_RESTRICTED_SCHEDULE_RULE` | `/family-center/{}/restricted-schedule/rule` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_RESTRICTED_SCHEDULE_RULES` | `/family-center/{}/restricted-schedule/rules/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_SHARE_IAR_WITH_PARENTS` | `/family-center/share-iar-with-parents` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_TEEN_ACTIVITY` | `/family-center/{}/activity` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_TEEN_ACTIVITY_ME` | `/family-center/@me` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_TEEN_ACTIVITY_MORE` | `/family-center/more-activity/{}/{}/{}/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_TEEN_CONSENTS` | `/family-center/{}/consents` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_TEEN_SETTINGS` | `/family-center/{}/settings-proto` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FAMILY_CENTER_TEEN_SETTINGS_AND_CONSENTS` | `/family-center/{}/settings-and-consents` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `FORUM_TAG` | `/channels/{}/tags/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `FORUM_TAGS` | `/channels/{}/tags` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAMES` | `/games` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAMES_AUTOCOMPLETE` | `/games/autocomplete` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAMES_BLOCKLIST` | `/games/detectable/exclusions` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAMES_DETECTABLE` | `/games/detectable` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAMES_SEARCH` | `/games/search` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAMES_TRENDING` | `/games/trending` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_ANNOUNCEMENTS` | `/games/{}/announcements` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_ANNOUNCEMENTS_LATEST` | `/games/announcements/latest` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_INVITE` | `/game-invite/@me/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_INVITES` | `/game-invite/@me` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_NOTIFICATION_SETTINGS` | `/users/@me/notification-settings/muted-games` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_NOTIFICATION_SETTING_UPDATE` | `/users/@me/notification-settings/muted-games/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_ORGANIZATION` | `/guilds/{}/game-organizations` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_ORGANIZATIONS_INVITABLE` | `/game-organizations/invitable/@me` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_ORGANIZATION_INVITE` | `/game-organization-invites/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_ORGANIZATION_INVITES` | `/game-organizations/{}/{}/invites` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_ORGANIZATION_INVITE_CHARACTERS` | `/game-organization-invites/{}/characters` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_ORGANIZATION_INVITE_JOIN` | `/game-organization-invites/{}/join` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_SERVERS` | `/guilds/{}/game-servers` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_SERVERS_ME` | `/users/@me/game-servers` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_SERVER_ME` | `/users/@me/game-servers/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_SERVER_ME_WAKE` | `/users/@me/game-servers/{}/wake` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_SERVER_MY_REGIONS` | `/users/@me/game-server-regions` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_SERVER_REGIONS` | `/guilds/{}/game-server-regions` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GAME_SERVER_WAKE` | `/guilds/{}/game-servers/{}/wake` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GENERATED_POOLS_FOR_CURRENT_USER` | `/generated-pools/@me` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GENERATED_POOL_BY_ID` | `/generated-pools/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GET_REFERRALS_REMAINING` | `/users/@me/referrals/eligibility` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GET_REFERRAL_ELIGIBLE_USERS` | `/users/@me/referrals/eligible-users` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GET_UNAUTHENTICATED_REPORT_MENU` | `/reporting/unauthenticated/menu/{}` | Telemetry / reports | P3 | not needed |
| `GIFT_CODE_REDEEM` | `/entitlements/gift-codes/{}/redeem` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GIFT_CODE_RESOLVE` | `/entitlements/gift-codes/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GIFT_INTENTS_DISMISS` | `/users/@me/gift-intents/dismiss` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GIFT_INTENT_DISMISSALS` | `/users/@me/gift-intent-dismissals` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GOOGLE_PLAY_VALIDATE_PURCHASE` | `/google-play/validate-purchase` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GOOGLE_WALLET_REQUEST` | `/age-verification/google-wallet/request` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GOOGLE_WALLET_REQUEST_SUSPENDED_USER` | `/age-verification/google-wallet/suspended/request` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GOOGLE_WALLET_VERIFY` | `/age-verification/google-wallet/verify` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GOOGLE_WALLET_VERIFY_SUSPENDED_USER` | `/age-verification/google-wallet/suspended/verify` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GRAVITY_ATTACHMENTS` | `/users/@me/gravity-attachments` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GRAVITY_ATTACHMENTS_UPLOAD` | `/users/@me/gravity-attachments-upload` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GRAVITY_CUSTOM_GUILD_SCORES` | `/gravity-custom-guild-score` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GRAVITY_CUSTOM_SCORES` | `/gravity-custom-channel-scores` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GRAVITY_ITEMS_DEHYDRATED` | `/users/@me/gravity-icymi` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GRAVITY_ITEMS_DEHYDRATED_LEGACY` | `/users/@me/gravity-icymi-legacy` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GRAVITY_ITEMS_HYDRATE` | `/gravity-content` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GRAVITY_JOIN_GUILD` | `/guilds/gravity-join` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GRAVITY_RECOMMENDED_GUILDS` | `/gravity-recommended-guilds` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GRAVITY_TOPIC_GUILDS` | `/gravity-topic-guilds` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `GUILD_ANALYTICS_ENGAGEMENT_OVERVIEW` | `/guilds/{}/analytics/engagement/overview` | Telemetry / reports | P3 | not needed |
| `GUILD_ANALYTICS_GROWTH_ACTIVATION_OVERVIEW` | `/guilds/{}/analytics/growth-activation/overview` | Telemetry / reports | P3 | not needed |
| `GUILD_ANALYTICS_GROWTH_ACTIVATION_RETENTION` | `/guilds/{}/analytics/growth-activation/retention` | Telemetry / reports | P3 | not needed |
| `GUILD_ANALYTICS_OVERVIEW` | `/guilds/{}/analytics/overview` | Telemetry / reports | P3 | not needed |
| `GUILD_APPLICATIONS` | `/guilds/{}/applications` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_EMBEDDED_APPLICATIONS` | `/guilds/{}/embedded-applications` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_ENTITLEMENTS` | `/guilds/{}/entitlements` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_INCIDENT_REPORT_FALSE_ALARM` | `/guilds/{}/auto-moderation/false-alarm` | Telemetry / reports | P3 | not needed |
| `GUILD_ONBOARDING_ALLOWED_APPLICATIONS` | `/guilds/{}/onboarding/allowed-applications` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_POWERUPS` | `/guilds/{}/powerups` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_POWERUP_TOGGLE` | `/guilds/{}/skus/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_POWERUP_UPDATE` | `/guilds/{}/entitlements/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_ROLE_CONNECTIONS_ASSIGN` | `/guilds/{}/roles/{}/connections/assign` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_ROLE_CONNECTIONS_CONFIGURATIONS` | `/guilds/{}/roles/connections-configurations` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_ROLE_CONNECTIONS_ELIGIBILITY` | `/guilds/{}/roles/{}/connections/eligibility` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `GUILD_ROLE_SUBSCRIPTIONS_SETTINGS` | `/guilds/{}/role-subscriptions/settings` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_ROLE_SUBSCRIPTION_GROUP_LISTINGS` | `/guilds/{}/role-subscriptions/group-listings${null!=t` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_ROLE_SUBSCRIPTION_GROUP_LISTING_ARCHIVE` | `/guilds/{}/role-subscriptions/group-listings/{}/subscription-listings/{}/archive` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_ROLE_SUBSCRIPTION_LISTINGS` | `/guilds/{}/role-subscriptions/group-listings/{}/subscription-listings${null!=n` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_ROLE_SUBSCRIPTION_LISTING_TEMPLATES` | `/guilds/{}/role-subscriptions/templates` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_ROLE_SUBSCRIPTION_LISTING_TRIAL` | `/guilds/{}/role-subscriptions/subscription-listings/{}/trial` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_ROLE_SUBSCRIPTION_TRIALS` | `/guilds/{}/role-subscriptions/trials` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `GUILD_ROLE_SUBSCRIPTION_TRIAL_ELIGIBILITY` | `/guilds/{}/role-subscriptions/subscription-listings/{}/trial/{}/eligibility` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `HOLIDAY_REDEEM_PRIZE` | `/holidays/redeem-prize` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `HUB_EMAIL_VERIFY` | `/guilds/automations/email-domain-lookup/verify` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `HUB_EMAIL_VERIFY_CODE` | `/guilds/automations/email-domain-lookup/verify-code` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `HUB_EMAIL_VERIFY_SEND` | `/guilds/automations/email-domain-lookup` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `HUB_WAITLIST_SIGNUP` | `/hub-waitlist/signup` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `INTEGRATION_APPLICATION_IDS_FOR_MY_GUILDS` | `/users/@me/guilds/integration-application-ids` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `LAYOUT_SYSTEM` | `/layouts/{}/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `LAYOUT_SYSTEM_TEMPLATE` | `/templates/{}/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `LIBRARY` | `/users/@me/library` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `LIBRARY_APPLICATION_BRANCH` | `/users/@me/library/{}/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `LIBRARY_APPLICATION_DELETE` | `/users/@me/library/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `LIBRARY_APPLICATION_INSTALLED` | `/users/@me/library/{}/{}/installed` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `LINKABLE_GAME_ORGANIZATIONS` | `/game-organizations/linkable/@me/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `MEDIA_POST_RESHARE_GET_PREVIEW` | `/channels/{}/media-post-preview` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `MESSAGE_LOG_GUILD_CHANNELS` | `/messages-log/guild-channels/get` | Telemetry / reports | P3 | not needed |
| `MESSAGE_LOG_PRIVATE_CHANNELS` | `/messages-log/private-channels/get` | Telemetry / reports | P3 | not needed |
| `METRICS` | `/metrics` | Telemetry / reports | P3 | not needed |
| `METRICS_V2` | `/metrics/v2` | Telemetry / reports | P3 | not needed |
| `MOBILE_GAME_COMMUNITIES` | `/discoverable-guilds/mobile-game-communities` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `MODERATOR_REPORT_CLOSE` | `/mod-report/{}/close` | Telemetry / reports | P3 | not needed |
| `MY_CONTENT_INVENTORY` | `/content-inventory/users/@me${null!=e` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `MY_CONTENT_INVENTORY_APPLICATION` | `/content-inventory/users/@me/applications/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `MY_SPOTIFY_CONTENT_INVENTORY` | `/content-inventory/users/@me/spotify` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `NETWORKING_TOKEN` | `/networking/token` | Telemetry / reports | P3 | not needed |
| `NON_GAMES_DETECTABLE` | `/applications/non-games/detectable` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `OAUTH2_ACCOUNT_LINKING_ACHIEVEMENT` | `/oauth2/account-linking-achievement` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `OAUTH2_AUTHORIZE_SAMSUNG` | `/oauth2/samsung/authorize` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `OAUTH2_AUTHORIZE_SAMSUNG_CALLBACK` | `/oauth2/samsung/authorize/callback` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `OAUTH2_AUTHORIZE_WEBHOOK_CHANNELS` | `/oauth2/authorize/webhook-channels` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `ORBS_ARCADE_CLAIM_REWARDS` | `/orbs-arcade/games/{}/rewards/claim` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `ORBS_ARCADE_GAMES` | `/orbs-arcade/games/@me` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `ORBS_ARCADE_GAME_ENROLLMENT` | `/orbs-arcade/games/{}/enrollment` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `ORBS_ARCADE_RESET_GAME` | `/orbs-arcade/games/{}/reset` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `ORDER_CANCEL_SIGNING` | `/billing/orders/{}/cancel-signing` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ORDER_CREATE` | `/billing/orders` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ORDER_DISCARD` | `/billing/orders/{}/discard` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ORDER_ENTITLEMENTS` | `/billing/orders/{}/entitlements` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ORDER_GET` | `/billing/orders/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ORDER_LIST` | `/billing/orders` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ORDER_PATCH_LINE_ITEM` | `/billing/orders/{}/line-items/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ORDER_SIGN` | `/billing/orders/{}/sign` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `ORDER_UPDATE` | `/billing/orders/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `OWNED_APPLICATION_BRANCHES` | `/applications/{}/branches` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `PARTNERS_APPLY` | `/partners/apply` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `PARTNERS_CONNECTIONS` | `/partners/connections` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `PARTNER_PERK` | `/users/@me/partner-perks/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `PARTNER_PERK_ACTIVATION_STATUS` | `/users/@me/partner-perks/{}/activation-status` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `PARTNER_PROMOTIONS` | `/entitlements/partner-promotions/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `PARTNER_REQUIREMENTS` | `/partners/{}/requirements` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `PAYMENT_PAYOUT_GROUPS` | `/applications/{}/payment-payout-groups` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `PLATFORM_APPLICATION` | `/platform-application` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `POMELO_ATTEMPT_UNAUTHED` | `/unique-username/username-attempt-unauthed` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `POMELO_CREATE` | `/users/@me/pomelo` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `POMELO_SUGGESTIONS` | `/users/@me/pomelo-suggestions` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `POMELO_SUGGESTIONS_UNAUTHED` | `/unique-username/username-suggestions-unauthed` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `PREMIUM_GROUP_INVITE` | `/users/@me/premium-group/invites/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `PREMIUM_GROUP_INVITES` | `/users/@me/premium-group/invites` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `PREMIUM_USAGE` | `/users/@me/premium-usage` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `PRICE_TIERS` | `/store/price-tiers` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `PROGRAM_REWARDS` | `/users/@me/program-rewards` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `PROMOTIONS` | `/promotions` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_APP_STORE_METADATA` | `/quests/appstore-metadata` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_CREATIVES_CLAIM_REWARD` | `/quests/creatives/{}/claim-reward` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_CREATIVES_DISMISS` | `/quests/creatives/{}/dismiss` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_CREATIVE_PREVIEW` | `/quests/preview` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_HEARTBEAT` | `/quests/{}/heartbeat` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_PREVIEW_COMPLETE` | `/quests/{}/preview/complete` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_PREVIEW_DISMISSIBILITY` | `/quests/{}/preview/dismissibility` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_PREVIEW_STATUS` | `/quests/{}/preview/status` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_RESET_RECENT_QUEST_COMPLETIONS` | `/quests/reset-recent-quest-completions` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUESTS_REWARD_CODE` | `/quests/{}/reward-code` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUEST_EARNED_DECISION` | `/quests/earned-decision` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUEST_ON_CONSOLE_START` | `/quests/{}/console/start` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUEST_ON_CONSOLE_STOP` | `/quests/{}/console/stop` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `QUEST_PREVIEW` | `/quests/{}/preview` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `REACTIVATION_OFFER_REDEEM` | `/users/@me/billing/subscriptions/{}/reactivation-offers/{}/redeem` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `REFERRAL_OFFER_ID_RESOLVE` | `/referrals/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `REPORT_OPTIONS` | `/report/options` | Telemetry / reports | P3 | not needed |
| `REPORT_TO_MOD_REOPEN` | `/mod-report/{}/reopen` | Telemetry / reports | P3 | not needed |
| `REPORT_V2` | `/reports` | Telemetry / reports | P3 | not needed |
| `ROBLOX_APPLICATIONS_SUPPLEMENTAL_DATA` | `/roblox-applications-supplemental-data` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `SAFETY_FLOWS_RESEND_VERIFICATION_CODE` | `/safety-flows/resend/email/reverification/pincode` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SAFETY_FLOWS_TASK` | `/safety-flows/task` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SAFETY_HUB_CHECK_SUSPENDED_AGE_VERIFICATION` | `/safety-hub/suspended/check-verification` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SAFETY_HUB_CHECK_SUSPENDED_AGE_VERIFICATION_V2` | `/safety-hub/suspended/check-verification/v2` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SAFETY_HUB_GET_SUSPENDED_AGE_VERIFICATION_METHODS` | `/age-verification/suspended/methods` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SAFETY_HUB_REQUEST_REVIEW` | `/safety-hub/request-review/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SAFETY_HUB_REQUEST_SUSPENDED_AGE_VERIFICATION` | `/safety-hub/suspended/request-verification` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SAFETY_HUB_REQUEST_SUSPENDED_AGE_VERIFICATION_V2` | `/safety-hub/suspended/request-verification/v2` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SAFETY_WARNING_FALSE_POSITIVE` | `/channels/{}/safety-warning/report-false-positive` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SELF_APPLICATION_IDENTITY_CONFIG` | `/users/@me/application-identities/{}/{}/config` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `SEND_CLIPS_REMOTE_TRIGGER` | `/channels/{}/clips-remote-trigger` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SEND_POWERUPS_SYSTEM_MESSAGE` | `/guilds/{}/powerups-system-message` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `SEND_UNAUTHENTICATED_REPORT_PINCODE` | `/reporting/unauthenticated/{}/code` | Telemetry / reports | P3 | not needed |
| `SIMILAR_GAMES` | `/content-inventory/users/@me/similar-games/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `SOCIAL_LAYER_APPLICATION_STOREFRONT` | `/partner-sdk/guilds/{}/application-storefront` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SOCIAL_LAYER_APPLICATION_STOREFRONT_SKU` | `/partner-sdk/guilds/{}/application-storefront/skus/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SOCIAL_LAYER_APPLICATION_STOREFRONT_SKU_BY_APPLICATION_ID` | `/partner-sdk/applications/{}/storefront/skus/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SOCIAL_LAYER_APPLICATION_STOREFRONT_SKU_ELIGIBILITY` | `/partner-sdk/applications/{}/storefront/skus/{}/eligibility` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SOCIAL_LAYER_STOREFRONTS_ALL` | `/partner-sdk/applications/{}/storefronts/preview` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SOCIAL_LAYER_STOREFRONT_ANNOUNCEMENT` | `/partner-sdk/guilds/{}/application-storefront/announcement` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SOCIAL_LAYER_STOREFRONT_BY_APPLICATION_ID` | `/partner-sdk/applications/{}/application-storefront` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SOCIAL_LAYER_STOREFRONT_BY_ID` | `/partner-sdk/applications/{}/storefront/{}/preview` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SOCIAL_LAYER_STOREFRONT_CONFIG` | `/partner-sdk/storefront-config` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SOCIAL_LAYER_STOREFRONT_LAUNCH_ANNOUNCEMENT` | `/partner-sdk/storefront-launch-announcement` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SSO` | `/sso` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `SSO_TOKEN` | `/sso-token` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STAGE_REPORT` | `/reports/channels/{}/messages/{}` | Telemetry / reports | P3 | not needed |
| `STOREFRONT_COLLECTIONS_FOR_APPLICATION` | `/storefront/collections/applications` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STOREFRONT_COLLECTIONS_WITH_PRODUCTS` | `/storefront/collections` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STOREFRONT_COLLECTION_WITH_PRODUCTS` | `/storefront/collections/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STOREFRONT_PREMIUM_BUTTON` | `/applications/storefront/interactions/premium-button/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STOREFRONT_PRICES` | `/storefront/pricing` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STOREFRONT_PRODUCTS_BY_SKU_IDS` | `/storefront/products/skus` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STOREFRONT_PRODUCTS_WITH_SKUS` | `/storefront/products` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STOREFRONT_PRODUCT_BY_SKU_ID` | `/storefront/products/sku/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STOREFRONT_PROMOTIONS` | `/storefront/promotions` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STOREFRONT_PROMOTION_CLAIM` | `/storefront/promotions/{}/claim` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STORE_ASSET` | `/store/applications/{}/assets/{}.{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_DIRECTORY` | `/store/directory/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_DIRECTORY_LAYOUT` | `/store/directory-layouts/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STORE_DIRECTORY_LAYOUT_STICKER_PACKS` | `/sticker-packs/directory-v2/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STORE_EMAIL_RESEND_PAYMENT_VERIFICATION` | `/store/email/resend-payment-verification` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_EULA` | `/store/eulas/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_LAYOUT` | `/applications/{}/store-layout` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `STORE_LISTING` | `/store/listings/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_LISTINGS_SKU` | `/store/skus/{}/listings` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_PUBLISHED_LISTINGS_APPLICATION` | `/store/published-listings/applications/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_PUBLISHED_LISTINGS_APPLICATIONS` | `/store/published-listings/applications` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_PUBLISHED_LISTINGS_SKU` | `/store/published-listings/skus/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_PUBLISHED_LISTINGS_SKUS` | `/store/published-listings/skus` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_PUBLISHED_LISTINGS_SKU_JOIN_GUILD` | `/store/published-listings/skus/{}/guild/join` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_PUBLISHED_LISTINGS_SUBSCRIPTION_PLANS` | `/store/published-listings/skus/{}/subscription-plans` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_SKU` | `/store/skus/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `STORE_SKU_PUBLIC` | `/store/skus/{}/public` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `SUBMIT_MODERATOR_MESSAGE_REPORT` | `/channels/{}/{}/mod-report` | Telemetry / reports | P3 | not needed |
| `SUBMIT_REPORT_SECOND_LOOK` | `/reporting/review` | Telemetry / reports | P3 | not needed |
| `SUBMIT_UNAUTHENTICATED_REPORT_MENU` | `/reporting/unauthenticated/{}` | Telemetry / reports | P3 | not needed |
| `SUBSCRIPTION_PLAN_GROUP_LISTING` | `/subscription-plans/{}/subscription-group-listing` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `SUBSCRIPTION_PLAN_GUILD_ROLE_GROUP_LISTING` | `/subscription-plans/{}/guild-role-subscription-group-listing` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `SUBSCRIPTION_REWARD_ELIGIBILITY` | `/users/@me/billing/subscriptions/{}/reward-eligibility` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `SURVEY_SESSION` | `/surveys/{}/session` | Telemetry / reports | P3 | not needed |
| `SURVEY_SESSION_SUBMIT` | `/surveys/{}/session/submit` | Telemetry / reports | P3 | not needed |
| `TEAMS` | `/teams` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `TENURE_REWARD_SYNC` | `/users/@me/tenure-reward/sync` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `TUTORIAL_INDICATOR` | `/tutorial/indicators/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `TUTORIAL_INDICATORS` | `/tutorial/indicators` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `TUTORIAL_INDICATORS_SUPPRESS` | `/tutorial/indicators/suppress` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `UNCLAIMED_GAMES` | `/users/@me/unclaimed-games` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `UPDATE_USER_OFFER` | `/user-offers/{}/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_APPLIED_GUILD_BOOSTS` | `/users/@me/guilds/premium/subscriptions` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_BADGE` | `/users/{}/badges/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `USER_BADGE_ACK` | `/users/@me/badges/{}/acknowledge` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `USER_BADGE_SETTINGS` | `/users/@me/badges/settings` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `USER_GAMES_NOTIFICATIONS` | `/users/@me/settings/game-notifications` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `USER_GAMES_NOTIFICATIONS_OVERRIDES` | `/users/@me/settings/game-notifications/overrides` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `USER_GIFT_CODES` | `/users/@me/entitlements/gift-codes` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_GIFT_CODE_CREATE` | `/users/@me/entitlements/gift-codes` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_GIFT_CODE_DELIVERIES` | `/users/@me/gift-code-deliveries` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_GIFT_CODE_REVOKE` | `/users/@me/entitlements/gift-codes/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_GUILD_BOOST_SLOTS` | `/users/@me/guilds/premium/subscription-slots` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_GUILD_BOOST_SLOT_CANCEL` | `/users/@me/guilds/premium/subscription-slots/{}/cancel` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_GUILD_BOOST_SLOT_UNCANCEL` | `/users/@me/guilds/premium/subscription-slots/{}/uncancel` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_HARVEST` | `/users/@me/harvest` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_OFFER` | `/users/@me/billing/user-offer` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_OFFERS` | `/user-offers` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_OFFER_ACKNOWLEDGED` | `/users/@me/billing/user-offer/ack` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_OFFER_IDS` | `/user-offer-ids` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_OFFER_REDEEM` | `/users/@me/billing/user-offer/redeem` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_OFFER_TRIGGER` | `/users/@me/billing/user-offer/trigger` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_PERKS_DEMOS` | `/users/@me/perks-demos` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_PERKS_DEMOS_ACTIVATE` | `/users/@me/activate-perk-demo/{}` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_PROFILE_SUGGESTED_GAMES` | `/users/@me/widgets/suggested-games` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `USER_SURVEY` | `/users/@me/survey` | Telemetry / reports | P3 | not needed |
| `USER_SURVEY_SEEN` | `/users/@me/survey/{}/seen` | Telemetry / reports | P3 | not needed |
| `USER_TRIAL_OFFER` | `/users/@me/billing/user-trial-offer` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_TRIAL_OFFER_ACKNOWLEDGED` | `/users/@me/billing/user-trial-offer/{}/ack` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `USER_WISHLIST` | `/wishlists/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `USER_WISHLIST_RECOMMENDATIONS` | `/wishlist/gift-recommendations` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `VERIFY_PURCHASE` | `/google-play/verify-purchase-token` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `VERIFY_UNAUTHENTICATED_REPORT` | `/reporting/unauthenticated/{}/verify` | Telemetry / reports | P3 | not needed |
| `VIDEO_FILTER_ASSET` | `/users/@me/video-filters/assets/{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `VIDEO_FILTER_ASSETS` | `/users/@me/video-filters/assets` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `VIDEO_FILTER_ASSET_LAST_USED` | `/users/@me/video-filters/assets/{}/last-used` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `VIDEO_FILTER_ASSET_STORAGE` | `/users/{}/video-filter-assets/{}/{}.{}` | Not used by a chat client (ads, AI, age checks, family centre, clips, ...) | P3 | not needed |
| `VIRTUAL_CURRENCY_SKU_REDEEM` | `/virtual-currency/skus/{}/redeem` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `VIRTUAL_CURRENCY_USER_TOTAL_REDEEMED` | `/users/@me/virtual-currency/total-redeemed` | Billing / Nitro / Shop / Quests | P3 | not needed |
| `WEBHOOK` | `/webhooks/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `WEBHOOK_INTEGRATION` | `/webhooks/{}/{}` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `WIDGET_CONFIGS_DEVELOPER` | `/widget-configs/developer` | Apps / Activities / Connections / Hubs | P3 | not needed |
| `XBOX_HANDOFF` | `/consoles/xbox-handoff` | Apps / Activities / Connections / Hubs | P3 | not needed |
<!-- END GENERATED -->

## Gateway resync and live events (30/11)

Sources: `web.b63d846b329d6470.js` dispatcher `eH([...])` handlers, socket class `eJ` senders, `5b470f604031e8b3.js` (`ForumPostUnreadCountStore`, module 474399, request hook `yz`), `6651e9581db5d17c.js` (card count `ep`), CSS `newMessageCount_SOY5H6` (`margin-inline-start: 4px`), key `z3PEth` (`{count} New`).

| Item | Client behaviour | Phoenix |
|---|---|---|
| `PRESENCES_REPLACE` | PresenceStore clears every global presence (`U(ME)`) then sets the list | friends missing from the list go offline, then one global `PRESENCE_UPDATE` per entry (`discord_backend::resync_events`) |
| `VOICE_STATE_UPDATE_BATCH` | `eW(e.voice_states)` | expanded into `VOICE_STATE_UPDATE` events in `gateway::expand` |
| `MESSAGE_POLL_VOTE_ADD_MANY` | `MESSAGE_REACTION_ADD_MANY` with `emoji.id = answer_id`, type VOTE | `ParityEvent::PollVotes`, every user of every answer counted once |
| Soundboard live | `GUILD_SOUNDBOARD_SOUND_CREATE/UPDATE/DELETE`, `GUILD_SOUNDBOARD_SOUNDS_UPDATE` | upsert / delete / replace in the picker's guild list |
| Bans live | `GUILD_BAN_ADD/REMOVE` | the open server settings ban list gains or loses the user |
| Forum unreads | op 28 for unread posts missing a count (≤ 180, `ack_message_id` = last read), count `min(n, messages)`, `1+` when unknown or 0, `25+` from 25; `MESSAGE_CREATE` +1, `MESSAGE_ACK` resets, `CONNECTION_OPEN` clears | same (`discord_backend::forum_unreads`), label `(N New)` 14/18 semibold `--text-brand`, margin-start 4 after the message count |
| op 34 / 35 / 38 / 39 | senders as in `eJ` | senders only: Phoenix has no message preview list, no recent member search UI, the client never sends 38, and no cached chunk calls `requestCount` for 39 |
