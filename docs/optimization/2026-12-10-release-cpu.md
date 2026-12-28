# Release CPU, start-up scans and binary size, 2026-12-10

Zone: CPU spent by gateway events between the adapter and the redraw, the
background start-up work that reads the local Discord cache, and cheap
binary or dependency wins. GPUI, the redraw itself and RAM unloading belong
to other zones and are not touched.

## Bench

`gateway_replay` (see `2026-12-10-gateway.md`) on a recorded session of 620
events (3.3 MB READY; 254 PRESENCE_UPDATE, 198 GUILD_MEMBER_LIST_UPDATE,
61 MESSAGE_CREATE, ...), 10 loops, built with `phoenix-check` in the `dev`
profile. Allocation counts are exact and do not depend on machine load; the
times were taken with a load average of 8 to 10 from the other agents and
only their ratios mean something.

Two fixes to the bench came first:

- it now bumps `live_revision` with the same rule as the gateway pump, so the
  app's "unchanged since the last redraw" shortcut behaves as in the live
  client;
- the UI column is split. In a test app GPUI draws the window when the
  update's effects are flushed, so `ui` is the handler plus a full redraw;
  `handler` is `handle_event` alone.

## Results (dev, 620 events)

Before: c700b62df plus the live revision fix of the bench. After: this
branch. The mock backend used to rebuild its notification settings from JSON
on every `notify_prefs` call; it now builds them once, so part of the
backend gain on rendering paths in this bench comes from the mock. The real
backend gain is the deep copy of every guild's settings that `notify_prefs`
no longer makes.

| | before | after |
|---|---|---|
| backend CPU per replay | 676 ms | 384 ms |
| backend allocations per event (all) | 815 | 295 |
| adapt per event (all) | 420 us | 118 us |
| UI allocations per event (all, handler + redraw) | 7,119 | 5,269 |
| allocations in the following frames | 730,089 | 585,156 |
| notifications | 399 | 394 |

| event | n | before | after |
|---|---|---|---|
| GUILD_MEMBER_LIST_UPDATE | 198 | adapt 1194 us, 2300 backend allocs, 13,149 UI allocs, 3,058 frame allocs | adapt 275 us, 690 backend allocs, 8,471 UI allocs, 2,686 frame allocs |
| GUILD_MEMBERS_CHUNK | 14 | 556 backend allocs, 10,673 UI allocs, 523 frame allocs | 304, 7,986, 155 |
| VOICE_STATE_UPDATE | 8 | 20,145 UI allocs | 8,017 |
| SESSIONS_REPLACE | 3 | 1.7 notifies, 19,577 frame allocs | 0.3 notifies, 2 frame allocs |
| MESSAGE_CREATE | 61 | 163 frame allocs | 91 |

With the split column, the handler is now 114 allocations per event on
average (343 for a member list update, 31 for a channel update, 19 for a
message). What is left of the UI cost is the redraw: about 8,000 allocations
for a full redraw of the window after any notified event, about 19,800 after
a CHANNEL_UPDATE of a guild that is not shown. That belongs to the frame
time zone.

## Changes

| commit | change |
|---|---|
| `Bump the live revision in the gateway replay ...` | bench: live revision rule, frame time column |
| `Remeasure only the member list rows whose entry changed ...` | `remeasure_items` per changed row instead of a full remeasure |
| `Convert each member list row once ...` | the adapter caches each member list slot's conversion (`OnceLock`) |
| `Remember which Discord cache file holds which asset ...` | `discord_cache` keeps a file -> asset index; a scan is a `read_dir` |
| `Skip the member list and sidebar rebuild when a member update repeats ...` | `GuildMembers` skips equal data; presence and member updates remeasure only the activity row |
| `Time the start-up steps up to the first frame of the open channel ...` | new `PHX_TIMINGS` marks before the first frame |
| `Keep the measured sidebar rows when an unread change ...` | `refresh_rows`: identical rows keep their measured heights |
| `Keep the measured sidebar rows on channel and voice state updates ...` | same path for voice state and the selected guild's channel refresh |
| `Drop the tokio, reqwest and tracing-subscriber dependencies ...` | unused dependencies of phoenix-app and phoenix-modals-ui |
| `Share the notification settings behind an Arc ...` | `Backend::notify_prefs` returns an `Arc` instead of a deep copy |
| `Split the replay's UI cost ...` | bench: handler column |

## Pixels

`views` built at 69b341216 (main just before this series) and 5ae747462
(main with it), dark theme, `PHX_FIXED_NOW=1764590400`, under Xvfb with
lavapipe: scenes `general`, `voice-elsewhere`, `status`, `appearance`,
`account`, `switcher`, `post` and `gs-role-members` are identical to the
pixel (2560x1600 each).

## Release numbers: not taken

The `bench` builds of the base and of this series were queued behind other
`phoenix-bench-build` jobs from 18:24. With a load average of 22 to 29 on 8
cores the job ahead of them was still linking at 00:16 (3 min 42 s of CPU in
4 h 46 for its main `rustc`), so both were cancelled. The release run of
`gateway_replay` and the start-up A/B (`PHX_TIMINGS`, process CPU, number of
`Cache_Data` opens, five alternated runs) are still to do with
`PHX_BENCH_EXAMPLES=gateway_replay phoenix-bench-build <rev>`.

Start-up of the integration binary with this series (dev, demo account,
offscreen, three runs under that load): first frame at 1.9 to 3.5 s. The two
window creations dominate: `backend_created` to `splash_opened` 0.7 to 0.9 s
and `main_window_start` to `app_view_built` 0.25 to 0.65 s, of which
`PhoenixApp::new` is 16 to 125 ms. Both are GPUI / wgpu work under lavapipe.

## Start-up: Discord cache scans

Every asset lookup in the local Discord cache (icons, art, lottie icons,
emoji sprite, clan badges, sounds, i18n, burst, voice effects: about
fourteen scans from the start-up threads) opened every file of `Cache_Data`
and read its header. Here that directory holds 31,547 files:

| | time |
|---|---|
| one full header pass, warm page cache | 0.7 - 0.8 s |
| one full header pass, cold | 8.9 s |
| `read_dir` alone | 36 ms |

In a 9 s offscreen start of the integration binary the icon thread was still
in its first pass when the process exited (3,643 header reads traced). The
Simple Cache file name is a hash of the key, so the name -> key mapping is
stable: the index lives in `<cache dir>/discord-cache-keys/` and only new
files are read.

## Binary size and build time

- Stripped release binary (9 Dec): 109.6 MB; `.text` 83.8 MB, `.rodata`
  8.9 MB, `.eh_frame` 7.0 MB, `.rela.dyn` 4.8 MB.
- Largest contributors by symbol size (bench binary): phoenix_app 11.3 MB,
  core 7.8 MB, zvariant 4.6 MB + zbus 2.7 MB, gpui 4.6 MB, serde_json
  2.25 MB, exr 0.6 MB, tiff 0.29 MB.
- `bench` profile builds on the shared queue: 14 to 38 min incremental;
  a cold release build took 105 min.

Not done, with reasons:

- Three zbus versions: 4 (keyring -> secret-service), 5 (gpui, ashpd 0.13,
  oo7, Phoenix crates), 6 (notify-rust, ashpd 0.14 via phoenix-voice and
  xcap). Moving keyring off zbus 4 needs keyring 4 and a token storage test.
- resvg/usvg 0.45 next to 0.46: 0.45 comes from gpui-component 0.10.
- exr, tiff and qoi image decoders are enabled on the GPUI side.

## Seen, outside this zone

- At start-up the main thread opens the ~626 system font files 4 to 5 times
  (2,844 opens): one pass is cosmic-text's `FontSystem::new`, one is GPUI's
  `SvgRenderer` font database, the rest happens while text is first shaped.
  All of it is in GPUI / cosmic-text.
- Under Wayland with the NVIDIA driver the main thread opened `/` about 350
  times per second while drawing (about 6 per frame). It does not happen
  under Xvfb with lavapipe, so it comes from the driver path, not from
  Phoenix code.
