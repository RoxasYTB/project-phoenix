# Keep in memory only what is on screen (2026-12-10)

User decision of 2026-12-10 10:45: the lowest possible RAM, with only what is
displayed kept loaded. Anything that leaves the screen (channel left, server
left, popout or modal closed, image out of the viewport) is unloaded. Loading
starts on mouse down, never on hover (rate limits). No blank flash and no
scroll jump on the way back, and not one more REST request per navigation
than before.

Scope of this file: the application side (`crates/`). GPUI itself (`vendor/`)
belongs to the GPUI work, see `2026-12-10-gpui.md`.

## Inventory of what stayed loaded off screen

Baseline: dev `real_shots` at `ddfc50b7e` (`int-bin`), jemalloc heap profile
of the live heap one minute after the 30th channel switch (309 MiB sampled,
`prof:true,lg_prof_sample:17`, corrected for sampling). RSS 633 MB, live heap
262 MB at that point (mimalloc counter of `real_shots`: 635 MB / 263 MB at
step 30, 529 MB / 154 MB at step 0).

| item | where | kept before | live heap |
|---|---|---|---|
| decoded images (chat media, avatars, emojis, viewer) | `phoenix-media::lru` + GPUI asset cache | 80 + 120 MiB budget, the 32 most recently seen MiB of idle images decoded, the rest packed when under 8 MiB | 131.2 MiB decoded, 5.9 MiB packed |
| nameplate masks | `phoenix-ui-kit::nameplate` | 128 masks | 15.4 MiB |
| raw API messages | `phoenix-api::Cache::messages` | 96 channels x 200 messages, every MESSAGE_CREATE of every channel | 3.9 MiB from pages + about 1 MiB from gateway creates |
| first page of recent channels, raw API messages | `phoenix-discord::msg_cache` | 64 channels x 50 messages | 3.9 MiB |
| message history and layouts of channels left | `PhoenixApp::messages` (`ChannelMessages`) | up to 32 channels (566 messages here) | about 1 MiB (0.2 messages, 0.6 layouts) |
| eight recent channels laid out at startup | app `history::warm_recent` | 8 histories with layouts, never shown | part of the line above |
| member lists | backend adapter + `PhoenixApp::members` | every guild visited | 3.4 MiB |
| guild, channel, role tables | `phoenix-api::Cache` | everything from READY | about 5 MiB |

Not Phoenix-side or not about what is on screen: NVIDIA driver 30.8 MiB,
taffy 24.2 MiB and GPUI arena 15.3 MiB (GPUI work), fonts 16.2 MiB,
`backtrace` 12 MiB (`real_shots` only), serde_json values 17.8 MiB (raw
fields kept in API models).

Message data is small: the histories, pages and API copies together come to
about 10 MiB after 30 channels. Images are the item that matters.

Popouts and modals: their state is a handful of ids (profile popout user,
viewer url); what they leave behind is the decoded image, which is the image
line above (the viewer image is larger than 8 MiB at 2048 px and was never
packed before). Profiles already fetched stay, because reopening one would
otherwise cost a REST request.

Snapshots: the startup snapshot is read once and dropped after replay (0.2 MiB
live). Emoji and sticker images go through the same image cache.

## Changes

| commit | what stops staying in memory or being fetched |
|---|---|
| Count REST requests and report them in the channel switch bench | measurement only: REST counter, per switch requests, RSS, screenshots, image cache footprint in the soak |
| Start loading a channel on mouse down, never on hover | no first page fetched for a server or channel that is only hovered; the fetch starts on mouse down |
| Keep cached message pages fresh through reactions and edits | backend first pages stay usable after edits and reactions, so a channel can be rebuilt without REST |
| Unload the messages of channels left behind | history and layouts of every channel except the current one, its open thread and the channel left last |
| Stop laying out eight recent channels at startup | eight histories laid out after READY and never shown |
| Keep idle images decoded only for the channel left last | decoded images of older channels when idle; images up to 64 MiB are packed instead of staying decoded |
| Unload images that left the screen in the open channel too | images of the open channel scrolled out of view, of a closed popout or picker, of a member list scrolled away: each region knows which images its last layout drew, and an image it no longer draws is packed (or reduced to its first frame) five seconds later |
| Drop nameplate masks that left the screen | baked nameplate masks no longer drawn by any region; the downloaded PNG stays and the mask is baked again, synchronously, when the row comes back |
| Keep lottie icons as JSON when they are not animating | the parsed JSON trees of the twelve animated icons (5.5 MiB of `serde_json::Value`); the compact JSON stays and is parsed again for the next frame that has to be drawn, ten seconds after the last one |
| Share cached message pages with the API cache | the second copy of every message held by the backend first pages (3.6 MiB); a page now points at the same message as the API cache whenever both hold the same content |
| Decode the emoji button sprite only while it is used | the two decoded 960x192 face sprites (1.5 MiB); the PNG files stay and are decoded again for a face not cached yet |
| Forget member lists of guilds unsubscribed when idle | raw member list rows (API members with their presence JSON, 6.5 MiB after 30 switches) of the guilds the idle cleanup unsubscribes; the app keeps its compact rows and Discord sends a full sync on the next subscription |

Rules kept: a channel is unloaded only when it can come back with no
request and no blank frame (fresh backend page, scroll position inside
that page, nothing pending or local only). The channel left last stays
whole, so going back and forth between two channels costs nothing.

| Route list images through the image cache | avatars, icons and emojis laid out inside lists (member list, channel list, DMs, messages) skipped the chat image cache, because lists lay out their rows during prepaint and only layout and paint set the cache: they went to GPUI's global asset cache instead. Regions now set the cache during prepaint too, so these images are unloaded when off screen like the rest |

## Measurements

Dev `real_shots` soak, real account, read only: 30 channel switches then
one minute idle, jemalloc heap profile of the live heap at the end.
Before: main at 16:31 on 10/12. After: main with the first two batches
(`7fc577ff4`).

| | before | after |
|---|---|---|
| RSS, 30 switches | 591 MB | 571 MB |
| RSS, one minute idle | 584 MB | 560 MB |
| live heap, 30 switches | 194 MB | 186 MB |
| channels kept by the app | 32, 610 messages | 2, 2 messages |
| decoded chat images, open channel / others / packed | not measured | 8.7 / 5.1 / 20.3 MiB |

Heap by category, live heap after the idle minute:

| category | before | after |
|---|---|---|
| decoded images | 66.8 MiB | 61.4 MiB |
| nameplate masks | 14.9 MiB | 2.1 MiB |
| serde_json trees | 15.6 MiB | 8.6 MiB |
| backend page copies | 5.8 MiB | 0 |
| member list rows (gateway copies) | 1.6 MiB | 0 |
| taffy | 10.4 MiB | 25.6 MiB |
| GPUI element arena | 6.1 MiB | 18.3 MiB |

Taffy and the arena are GPUI's and grew with changes merged between the
two builds; they are not touched here. Most decoded images were not in
the chat image cache at all (14 MiB there out of 61): that is what the
list images change above goes after.

## Not done here

- Member lists of guilds left while active: they stay subscribed until the
  idle cleanup, and Discord only sends a full sync for a new subscription,
  so dropping them earlier would freeze the list on return.
- Raw API messages of channels never opened (`phoenix-api::Cache`, fed by
  every MESSAGE_CREATE): needed for unread counts, mentions and replies.
- Decoded pixels freed after the atlas upload: GPUI work (`b1d73becd`),
  which has to stay compatible with `Cold::pack` in `phoenix-media::lru`.
- Taffy, GPUI arena, NVIDIA driver: GPUI work.

## Method

- Release (bench profile) binaries built with `phoenix-bench-build` into
  `/mnt/windata/phoenix-bench-bin/<rev>/`.
- Counts that do not depend on load (REST requests, frames until the
  messages show) also come from dev builds through `phoenix-check`.
- Real account, read-only: `real_shots` with `PHX_AGENT=1`, isolated `HOME`
  with a copy of the client caches, only channels already read, never a
  hover on an unread item.
