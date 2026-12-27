# Emoji and animated media parity

Measured on the live client through CDP (2026-11-24, read only) and on the public
CDNs. ✅ = matches the measurement, ⚠ = implemented but not compared live, ❌ = missing.

## Unicode emoji

| feature | client (measured) | Phoenix | status |
|---|---|---|---|
| Image set | The client bundles the Twemoji library pointed at `jdecked/twemoji@16.0.1`; message emoji are `img.emoji` SVGs from its own assets | `media::emoji::TWEMOJI_BASE` = jsDelivr `jdecked/twemoji@16.0.1` 72×72 PNG (was 15.1.0: the 8 Emoji 16.0 emoji 🫩 🫆 🪾 🫜 🪉 🪏 🫟 🇨🇶 were missing) | ✅ |
| Which sequences become emoji | The client's emoji table has 4027 surrogate keys: the Emoji 16.0 set fully qualified, the same sequences without U+FE0F when they have no ZWJ (`☺` and `☺️`, `#⃣`), the 26 lone regional indicators, the 5 skin tones and `👁‍🗨` | `media::emoji_seqs` (generated from Unicode `emoji-test.txt` 16.0 by `tools/gen_emoji.py`) + the same FE0F-less / lone-indicator / tone rules. Checked offline against the client's 4027 keys: all 4027 found and all map to an existing Twemoji 16.0.1 file; Phoenix adds only `©️ ®️ ™️ ⚧️ 👁️‍🗨️` (the fully qualified forms of keys the client lists without FE0F) | ✅ |
| Text symbols stay text | `→ ★ ∞ ✓ ■ ♡` are not in the table: plain text | Before: every code point in U+2190–2BFF / U+2600–27BF was taken for an emoji (2843 false positives: arrows, maths, box drawing, stars…), drew a 404 image with its text fallback at 0.9× and a lone `→` went jumbo. Now longest match against the table only | ✅ |
| Segmentation | Longest match (ZWJ families, skin tones, tag flags 🏴󠁧󠁢󠁳󠁣󠁴󠁿, keycaps); an unknown ZWJ pair splits into its parts | `media::emoji::unicode_emoji_at`, a trailing FE0F stays with the emoji; `richtext::emoji_ranges` | ✅ (unit tests) |
| Twemoji file names | FE0F dropped unless the sequence has a ZWJ; the eye in a speech bubble is `1f441-200d-1f5e8` | `twemoji_code` on the fully qualified form, same exception | ✅ |
| Names, channel names, role group headers | Text in `"gg sans","Noto Sans",…`; Chromium draws the emoji with the system colour font (`fc-match emoji`) | `ui::emoji_text::label` (Noto Color Emoji fallback) | ✅ (unchanged) |
| Custom status and activity line (member list, user panel) | `customStatusContent_` and the activity text hold `img.emoji` 14px Twemoji, not font glyphs | `emoji_text::status_label`: Unicode and custom emoji as images at 14px | ✅ member list (live DOM); ➖ user panel: the account's own status has no emoji and setting one is a write to the account (same `status_label` code as the member list) |
| Profile status bubble | CSS (`rmCN9_`): `.statusEmoji_rmCN9_:not(:has(~.statusText_rmCN9_))` 32×32px (emoji-only); `.statusEmoji_rmCN9_:has(~.statusText_rmCN9_)` 16×16px, `margin-inline-end: 4px` (emoji + text) | `emoji_text::status_wrapped`: 32px for emoji-only, 16px + 4px right margin when paired with text (was 19.25px = 1.375em) | ✅ (CSS verified) |
| Picker data | Emoji 16.0, client database `vnd-emoji.*.js` module 13474 (`emojis`, `emojisByCategory` ranges, `names`, `hasDiversity`): 1932 picker entries | `ui/pickers/emoji_data.rs` generated from that module by `scripts/emoji/gen_emoji_data.mjs <vnd-emoji.js> <out>`: same order and categories, `names[0]` is the shortcode (`:grinning:`, `:thumbsup:`), the other names are aliases, tone support = `hasDiversity` | ✅ |

## Animation

GPUI only advances the frames of an `img` that has an element id: the frame index and
its timer live in the element state, and an id-less `img` of a GIF or animated WebP
stays on frame 0 forever (`vendor/gpui-pre/src/elements/img.rs`, `global_id.is_some()`
gates both the state and `request_animation_frame`). Offscreen proof with
`anim_emoji_shot` (control row, same 4-frame 100 ms GIF, 3 s sampled every 20 ms on the
headless clock): bare `img` without id 0 frame changes, with an id 62–64. Every image that can animate now carries an id (`media::anim_id`).

| media | client rule | Phoenix | status |
|---|---|---|---|
| Custom emoji (messages, reactions, statuses) | Animated URL `…webp?size=N&animated=true` when the window is focused and Play animated emoji is on, or hovered | `CustomEmojiImage`: inner `img` gets an id (was missing: animated emoji never moved) | ✅ |
| Emoji picker | Plays only the hovered emoji | same component with `auto = false` | ✅ |
| GIF uploads | Animated in place; with "Play GIFs when Discord is focused" off: first frame, played on hover | `media_image` (already had an id) + `gif_hover`; off = proxy `format=webp` still until hovered | ✅ on / ➖ off: comparing it would mean turning "Play GIFs when Discord is focused" off on the account (a settings write); covered by `gif_plays` / `gif_hover` |
| GIF uploads in a mosaic | same | the mosaic `img` had no id: now `frames` | ✅ |
| Tenor gifv | mp4 `<video>` | Tenor gif rendition (unchanged) | ✅ |
| Klipy gifv (the 2026 provider) | mp4 `<video>`, poster = Klipy `.webp` | The Klipy thumbnail is an animated WebP (measured: 72 frames, 33/66 ms, 2.4 s loop ≈ 30 fps, 160 KB, 286×300): played directly from `static.klipy.com`. Before: no rendition known, still frame only | ✅ |
| GIF autoplay off | Still, plays on hover | `media::gif_plays` / `gif_hover` (thread-local hovered key, re-render on change) | ➖ not compared live: the setting would have to be changed on the account (settings write) |
| Window not focused | GIFs and emoji pause | GPUI only advances frames while `is_window_active()`; emoji switch to the still URL (`sync_motion`) | ✅ |
| Animated avatars | Static until hover | `avatar_image`: the hover `img` had no id, so it showed frame 0: now plays on hover | ✅ hover on the avatar itself; message rows and member rows play it while the row is hovered, member rows also while selected (`9fb052bb9a0957b3.js` member item: `animateOnHover: !(selected || isHovering)`; `ui::avatar_hover`, keyed like the avatar decorations: `avatar_deco::hover_key(2, message)` / `(1, user)`) |
| Animated server icons (rail) | Static until hover | Was the `.gif` frame 0 forever: now still PNG + playing GIF on hover | ✅ |
| Animated server banner (channel list) | Plays on hover | the hover `img` now has an id | ✅ |
| Avatar decorations | Static, animated on row hover; always in popouts | `avatar_deco::layer` and the message decorations get ids (animated WebP already requested) | ✅ |
| APNG stickers | APNG | GPUI decodes APNG as one frame: messages now ask the CDN for `stickers/<id>.webp?size=320&animated=true` (measured: 25 frames, 78 ms ≈ 12.8 fps, 349 KB at 320px; still = same URL without `animated=true`) | ✅ |
| GIF stickers | GIF | id added | ✅ |
| Lottie stickers | Lottie | `media::lottie` (unchanged) | ✅ |
| Sticker animations setting | Always / on hover / never | Always (0): plays; On interaction (1): first frame until hovered (`media::sticker_plays` / `sticker_hover`, APNG/GIF + Lottie); Never (2): first frame | ✅ |
| GIF picker tiles | autoplay | the tile `img`s get ids (picker search itself belongs to another branch) | ✅ |

## Account settings read (not changed)

From the cached READY `user_settings_proto` (text_and_images): `gif_auto_play` = true,
`animate_emoji` absent (default true), `animate_stickers` = 0 (Always). Phoenix's
`effects::sync` reads the same fields.

## Animation numbers

`int-bin/anim_emoji_shot <prefix> <dir> 111` at `58273ab`, test art = 4-frame 96×96 GIF,
100 ms per frame (no real emoji), headless renderer, 2026-11-24:

| measure | value |
|---|---|
| Inline animated emoji, before the fix | 0 frame changes (still on frame 0) |
| Inline animated emoji, after | 42 frame changes in 3.0 s sampled every 20 ms on the headless clock (14 per second; the GIF asks for 10, the virtual clock of the sampling loop runs a little ahead) |
| Control `img` without id / with id | 0 / 62 frame changes in 3 s |
| CPU, 5 s of 60 Hz redraws | 2.2 % of one core playing, 1.8 % with Play animated emoji off (≈ 0.4 % for decoding/painting one animated emoji) |

Decoded frames are kept in memory as RGBA for the whole loop (GPUI decodes every frame
when the image loads):

| asset (measured on the CDN) | frames | timing | decoded RGBA |
|---|---|---|---|
| Klipy gifv thumbnail, 286×300 WebP | 72 | 33/66 ms, 2.4 s loop ≈ 30 fps | 24.7 MB |
| APNG sticker as `.webp?size=320&animated=true` | 25 | 78 ms ≈ 12.8 fps | 10.2 MB |

Frames only advance while the image is painted (virtualised list: off-screen rows stop)
and the window is active, so an unfocused or idle window costs nothing.

## Not done / open

- Animated avatars play on hover of the avatar itself; the client also plays them on
  message and member row hover.
- The DM profile panel of the real account showed no custom status bubble in the offscreen
  render (client: "🔨 …" bubble); profile loading is outside this branch.
- Picker shortcodes are CLDR names, not the client's.

## Jumbo mosaic and message emoji tooltip (29/11)

| Item | Reference | Status |
|---|---|---|
| Jumbo emoji tile with no gap | CDP on a live message: `img.emoji.jumboable` 48×48, `margin: 0`, `display: inline`, `vertical-align: bottom`, x step 48 px; line-height 22px so each line box is exactly 48 px. Phoenix dropped the 1 px side margin and the 4 px vertical padding on jumbo emoji (custom and Unicode, across `\n`) | ✅ |
| Hover tooltip on message emoji | `web.b63d846b329d6470.js` module 767143/`H`: rich tooltip `o.u` (683063) with `asset` = emoji at jumbo size, `title` = `:name:` (line clamp 1), `body` = `515vjG` "Click to learn more"; defaults `Uk = {delay: 300, position: "top"}`. CSS `.richTooltipContent_xlDuA-` flex, gap 8, padding 8/12, max-width 272; asset width 48; title body-sm/medium, body body-sm/normal `text-subtle` | ✅ |
| Click opens the emoji details popout | see section below | ✅ |

## Emoji details popout (29/11)

Module `767143` of `web.b63d846b329d6470.js` (`MV` Unicode, `iP`/`ee` custom, `Z` guild row, `et` more emoji), CTA and text logic `450707` (`O`), source fetch `695282`/`624793` (`GET /emojis/{id}/source`, timeout 5 s, only when the emoji is not in a joined guild or that guild is discoverable). CSS `281342.199743bfbcaa0188.css` (`*_Gl3WZ2`) and container `popoutContainer_j9Vvzj` (surface-highest at 90 %, radius 8, shadow border + low, width 288 = 256 + 2×16). Placement `Popout position=right align=center`, 8 px gap. CDP on the live client (Unicode 🔥): popout 288×106, emoji 48 at (16, 20), text column at x 74, name body-md/semibold, description body-sm/normal, both `text-default`.

| Item | Phoenix | Status |
|---|---|---|
| Unicode: jumbo emoji, `:name:`, "A default emoji…" (`sXdH8c`) | `emoji_popout::body` | ✅ |
| Custom: loading skeleton (78 px, four bars of the mask) | `skeleton` | ✅ |
| Description and CTA by Nitro / joined / current guild / discoverable (`hU4kIe`, `GM0xaX`, `xE9WGt`, `0LMpW+`, `ICPhqa`, `jQy3aM`, `FJ6Z01`, `U6vLcA`, app `uERlTd`) | `description`, `cta` (unit test) | ✅ |
| CTA: Get Nitro (opens Nitro settings) or Join Server (`joinGuild` then route, guarded write) | `cta_button` | ✅ (join never run in tests) |
| Guild section: "This emoji is from" / "Get this emoji from", icon 32, name heading-sm, "N Online" • "Join Server" link or "Discoverable Server", else "Invite-only server" | `guild_row` | ✅ |
| Show More Emoji (discoverable, not joined, >1 emoji): chevron rotated −90° when collapsed, up to 12 other emoji 32 px | `body` | ✅ |
| Pack emoji (Nitro packs) | no CTA, no pack card. Client (web module 450707): no CTA and the description `/jdd/7` with a help link (`NITRO_EMOJI_PACKS`, article 43925773089175); the pack card only replaces it under experiment `2026-09-default-emojis` (490035, off by default) | `emoji_popout::pack_note`, `pack_article_url` (test) | ✅ |
| "Learn more" link inside `U6vLcA` | inline `InteractiveText` run, opens Nitro settings | ✅ |
| Close on scroll (`scrollBehavior: close`) and Escape | `chat_on_scroll`, `close_popouts` | ✅ |
| Get Nitro button | module 465794: Mana button `variant: expressive`, `NitroWheelIcon`, size sm, icon size map `{sm: "xs"}` = 16 px | ✅ |

## Sticker tooltip and details popout (29/11)

Module `r$` of `2420b0c09d1ff9a5.js` (message sticker): `Popout align=center animation=TRANSLATE`, child wrapped in tooltip `tB.m` with `rC.Uk` (delay 300, top) whose text is `span.stickerName_y33UtT` (inline-flex, gap 4) = `StickerSmallIcon` xs (16, margin-inline-end 2) + sticker name; the tooltip is hidden while the popout is open. Popout chooser `rZ`: the sticker is fetched with `GET /stickers/{id}` (`rj.Zq`), then pack sticker → `rK`, guild sticker → `rW`, unknown → `rJ`. CSS: same `*_Gl3WZ2` module as the emoji popout (`844749`) plus `665055` (`popoutContent_pWj3yQ` padding 16, `stickersList_pWj3yQ` flex space-between, margin 8/0, `packActions_pWj3yQ` column gap 8, `nonInteractingSticker_pWj3yQ` opacity .5).

| Item | Phoenix | Status |
|---|---|---|
| Hover tooltip: sticker icon 16 + name, 300 ms, top | `sticker_popout::wrap`, `tooltip::Body::Icon` | ✅ |
| Click toggles the popout (right of the sticker, 8 px, centred) | `sticker_popout::toggle`, `emoji_popout::anchor_right` | ✅ |
| Guild sticker: sticker 48, name, description by Nitro / joined / current guild / guild data found (`fZ0DiG`, `1f6D9m`, `yHmoR9`, `vZaScH`, `jNphpt`, `lyD5ZW`, `IuXYch`, soft upsell `hGWuxU` with Learn more) | `guild_description` (unit test) | ✅ |
| Guild data `GET /stickers/{id}/guild` only when the guild is not joined or is discoverable | `fetch_guild` | ✅ |
| CTA Get Nitro / Join Server (`riu2R5`, `R = !S && !joined && found && premium`) | `emoji_popout::cta_button` | ✅ (join never run in tests) |
| Guild section "This sticker is from" / "Get this sticker from", guild row shared with emoji | `guild_row` | ✅ |
| Guild icon without image (CDP 30/11, dpr 1.5): `icon_qqAqr1 noIcon iconSizeSmall` 30.3 px circle in a 32 px mask, `background-base-lower` (same as the guild section, so no visible tile), acronym 10 px / 30 px normal `text-default` centred; image icons are the same circle. Card measured 288 wide, sticker 48, name 16/20 semibold, description 14/18, centred on the sticker 8 px to its right | `emoji_popout::acronym_icon` | ✅ |
| Show More Stickers (not joined): up to 12 other stickers 32 px, the others dim to .5 on hover | `more_stickers` | ✅ (no 2× enlarge on hover) |
| Pack sticker: name heading-sm, "This is a **pack** sticker." (`auckXz`), 3 other stickers 80 px, View More Stickers (`GPy3Ar`) opens the sticker picker | `pack_body` | ✅ (picker opens on its first category) |
| Pack not in the loaded Nitro packs (`OzB6e3`) | module of `dfc3525b81a84e72.js` with hook 256449 `Sr`: once the packs are loaded, `GET /sticker-packs/{id}`, then the pack card with `OzB6e3` and no View More button | `sticker_popout::{find_pack, unlisted_pack}`, `Backend::sticker_pack_json` (test `a_pack_outside_the_nitro_list_is_fetched_and_shown_without_the_button`) | ✅ |
