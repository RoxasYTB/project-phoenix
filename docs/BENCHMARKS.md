# Benchmarks

## Protocol (2026-12-02)

Official Discord (Electron) against Discord Phoenix, on the same machine, in the same session,
several passes, median reported. `scripts/bench/series.sh [passes]` runs the whole series and
writes `raw.txt` and `summary.md` to `docs/bench-results/<timestamp>/`.

Rules:
- Neither client is started, stopped, moved or focused. The official client is the one already
  running with CDP; Phoenix is the user's running release build plus an offscreen headless run.
  No window is ever opened on the desktop.
- Machine load is recorded before every pass (`scripts/bench/load.sh`: load average, CPU busy %
  over 5 s, swap, number of `rustc` processes). A series taken with `cpu_busy_pct` above ~30 %
  or with `rustc` running is marked **loaded** and must be redone on an idle machine.
- Medians over at least 3 passes; min and max are kept in `summary.md`.

| Metric | Official Discord | Discord Phoenix |
|---|---|---|
| RAM idle | RSS and PSS summed over every process of the tree, `/proc/<pid>/smaps_rollup` (`procstat.sh`) | same, on the running real-account process |
| RAM after loading a server / after 500 messages | CDP pass `official_scroll.mjs`: memory before and after scrolling up until 500 distinct messages were rendered | headless `examples/bench.rs 500` (mock backend): `rss_main_view_kib`, `rss_after_scroll_kib` |
| CPU idle | `utime+stime` delta over 30 s, % of one core, whole tree | same |
| CPU while scrolling | same sampler over the CDP scroll pass | not comparable headless (the run also captures frames); not reported |
| Startup to first useful frame | not measurable without restarting the user's client | `headless_first_frame_ms` and `headless_login_to_messages_ms` |
| Frame time while scrolling | `requestAnimationFrame` deltas while `scrollTop` drops by 400 px per frame | `scroll_frame_us_p50/p95` (includes a GPU readback of about 10 ms per frame) |
| Install size | `du` of the `app-<version>` directory | size of the release binary (single file) |
| Binary size | main `Discord` executable | `discord-phoenix` |

The CDP scroll pass is off by default (`PHX_OFFICIAL_SCROLL=1` turns it on). It aborts as soon as
the route changes or any non-GET request to `/channels`, `/settings` or `/users` is seen, and
restores the scroll position. Only run it when the user is away: in the first trial the user
changed channel during the pass and the client sent a read ack, so no scroll figure for the
official client is reported yet.

## First series, 2026-12-01T2354 (loaded machine, to redo)

Raw data: `docs/bench-results/2026-12-01T2354/`. The integrator was compiling during the whole series
(CPU 90 % busy median, 11 to 17 `rustc`, 9.9 GiB swap in use), and the headless run was capped
by `phoenix-nice`. Timings are therefore pessimistic, memory figures are usable. The headless
`bench` binary dates from 2026-11-25; Phoenix live is release `4306b5670`, official is desktop
1.0.172. 3 passes, medians:

| Metric | Official Discord | Discord Phoenix |
|---|---|---|
| Processes | 9 | 1 (38 threads) |
| Idle RSS, real account | 1290 MiB (926 to 1299) | 589 MiB (509 to 589) |
| Idle PSS, real account | 828 MiB (702 to 834) | 539 MiB (460 to 539) |
| Idle CPU, 30 s | 2.56 % of one core | 0.73 % |
| RSS main view / after 500 messages (mock, headless) | n/a | 330 MiB / 342 MiB |
| Startup to first frame / login to messages (headless) | not measured | 5.8 s / 0.46 s (loaded machine) |
| Scroll frame p50 / p95 | not measured yet | 28.6 ms / 53 ms (with readback, loaded machine) |
| Install size | 565 MiB | 85 MiB |
| Main binary | 208 MiB | 85 MiB |

## Earlier measurements (2026-11-23)

Measured on 2026-11-23 with `scripts/bench/run.sh`. Every number below can be reproduced
with that script.

## Read this first: what is being compared

- **Discord Phoenix** ran on the **mock backend** (`PHOENIX_MOCK=1`): offline fake data, a
  handful of servers, no network, no real images or avatars. A real account with many guilds,
  thousands of cached members and media will use more memory than this. These numbers are a
  floor, not a promise.
- **Official Discord** (desktop 1.0.170, Electron) was **already running on a real account**
  and was measured read-only from `/proc`: summed over all 10 of its processes (main, zygotes,
  GPU, network and audio utilities, renderer). It was not restarted or touched. Its idle CPU
  number is noisy: one sample read 84 % while another tool was attached to it through
  DevTools, and a later quiet sample read 2.2 %. The quiet figure is reported.

So the comparison is a lightly loaded native client against a loaded Electron client. It shows
the order of magnitude, not an exact like-for-like ratio.

## Hardware

| | |
|---|---|
| CPU | Intel Core i7-6700K @ 4.00 GHz (4 cores / 8 threads) |
| GPU | NVIDIA GeForce GTX 1050 Ti (GP107), driver 580 |
| RAM | 32 GB |
| OS | Debian, Linux 7.3.4, KDE Plasma on Wayland |

## Results

| Metric | Discord Phoenix (mock) | Official Discord (real account) |
|---|---|---|
| Binary size | 41.9 MiB (single stripped binary) | Electron app, ~10 processes |
| Cold start to first frame | 1.19 s cold page cache, 0.46–0.52 s warm | not measured (not restarted) |
| Idle RSS after ~30 s | 193–217 MiB | 1129 MiB (sum of all processes) |
| Idle PSS after ~30 s | 141–196 MiB | 805 MiB |
| Idle CPU (mean over 20–30 s) | 0.2–0.45 % of one core | 2.2 % (quiet sample) |
| Process count | 1 | 10 |

Headless numbers (`examples/bench.rs`, offscreen renderer, 1280×800):

| Metric | Value |
|---|---|
| Markdown parse + rich-text layout | 2.4–2.6 µs, 18 allocations per message |
| Mock login → first messages | 0.25 s |
| RSS, main view | 206 MiB |
| Load a 5000-message channel (100 pages of 50, 120 ms mock latency each) | 16 s |
| RSS after loading and scrolling all 5000 messages | 219 MiB (+14 MiB) |
| Full-window frame (refresh + layout + paint, no readback) | 5.0 ms, ~6100 allocations |
| Frame while scrolling, with GPU readback | p50 17.9 ms, p95 22.3 ms |

The headless frame times include copying each frame back from the GPU for capture (about
10 ms). On screen there is no readback, and GPUI only draws when something changes, which is
why idle CPU stays near zero.

## Method

- **Build**: `cargo rustc --release` with the workspace release profile (`lto = "fat"`,
  `codegen-units = 1`, `panic = "abort"`, `strip = true`, `opt-level = 3`).
- **Cold start**: `scripts/bench/run.sh` notes the wall-clock time before `exec`. The app,
  run with `PHOENIX_BENCH=1`, prints the wall-clock time when GPUI reports the first painted
  frame (`Window::on_next_frame`). `PHOENIX_MOCK_AUTOLOGIN=1` skips the login screen, and
  `PHOENIX_BENCH_EXIT_MS` makes the app quit by itself, so nobody has to touch the window.
- **Memory**: `Rss` and `Pss` from `/proc/<pid>/smaps_rollup`, summed over processes.
- **CPU**: the delta of `utime + stime` from `/proc/<pid>/stat` over the sample window,
  divided by wall time, as a percentage of one core.
- **Official Discord**: `scripts/bench/discord_official.sh` finds its processes with
  `pgrep -f 'discord/app-'` and only reads `/proc`.
- **Headless**: `examples/bench.rs` uses a counting global allocator and GPUI's headless
  renderer. `PHOENIX_MOCK_HISTORY=5000` sets the channel length. The example loads older
  pages until it holds 5000 messages, then scrolls through 600 frames of 400 px each.

## Optimisations measured or tried

- **Bounded chat image cache** (`media/lru.rs`). GPUI's default `img()` keeps every decoded
  image and its texture for the life of the window. Chat attachments and embeds now go
  through an LRU with a 32 MiB budget of decoded pixels, plus a 16 MiB allowance while
  recent channels are on screen. Images drawn in the last frames of a recent context are
  never evicted, and the idle sweep compresses the rest to ~16 MiB of hot decoded frames.
  Images are requested from Discord's media proxy at 2× their display size, and GPUI decodes
  them on its background executor, never on the UI thread.
- **Embed markdown is parsed once.** Embed descriptions and field values used to be parsed and
  laid out on every frame while visible. They are now cached by text and theme generation
  (512 entries).
- **Message lookups by id use binary search.** Lookups in reply previews (every frame, for
  each visible reply), gateway `MESSAGE_UPDATE`/`DELETE` and duplicate checks on
  `MESSAGE_CREATE` used to scan the whole channel. They now use a binary search over the
  snowflake-ordered history, falling back to a scan only for out-of-order entries. Updates no
  longer clone the previous message.
- **mimalloc**: an early mimalloc 2 build measured higher/noisy RSS than glibc here. Phoenix keeps
  a mimalloc 3 wrapper in `phoenix-base/src/alloc.rs` (immediate purge, on-demand commit) as an
  opt-in (`--features mimalloc`). In the settled `frames 2000` A/B it ends at 703 MB against
  664 MB for glibc with one arena, and the frame times are within run-to-run noise, so glibc
  remains the default on Linux; the wrapper is kept for A/B and musl targets.
- **Not done yet**: per-frame allocations, about 6000 for a full window. Most come from
  building GPUI element trees, which is inherent to an immediate-mode UI. No sampling
  profiler is available on this machine (`perf_event_paranoid = 3`, no perf or heaptrack), so
  finer attribution is left for later.

## Reproducing

```sh
scripts/bench/run.sh               # build, headless bench, short real window, official Discord
scripts/bench/run.sh --no-window   # headless only
scripts/bench/discord_official.sh 30
```

## Frame times, 2026-11-30 (bench binary 0f4c46e0a)

`frames 2000` in the bench profile (MockBackend, headless 1280×800, 2000 messages), one pass
under `phoenix-nice`. The machine was loaded during the run: an integrator `rustc` was
compiling and the load average went from 7.2 to 10.9 on 8 threads, so treat these as upper
bounds. Times are per frame in ms. `measure` scenes draw back to back. `live` scenes pace
at 16 ms like a window does.

| Scene | p50 | p95 | max | frames over 16 ms |
|---|---|---|---|---|
| Rail hover (`hover_rail_guild`, live) | 0.01 | 17.1 | 92.6 | 12/240 |
| Member list wheel (`scroll_members`) | 15.3 | 35.9 | 69.9 | 67/150 |
| Member list notches (live) | 0.34 | 9.6 | 15.9 | 0/160 |
| Emoji picker open (`open_expression_picker`, live) | 0.01 | 1.4 | 1939 | 5/240 |
| Emoji picker scroll, cold | 27.2 | 234.9 | 339.3 | 136/150 |
| Emoji picker scroll, back | 19.6 | 28.4 | 42.1 | 110/150 |
| Emoji picker hover | 11.7 | 17.9 | 22.8 | 18/150 |
| Server switch (`switch_guild`) | 48.0 | 170.6 | 292.5 | 40/40 |
| Home ↔ server switch | 41.3 | 130.6 | 130.6 | 20/20 |
| Chat wheel (`scroll_chat_wheel`) | 29.7 | 48.4 | 1144.6 | 291/300 |
| Chat notches (live) | 13.8 | 38.6 | 152.9 | 104/240 |
| Chat page up/down (live) | 12.2 | 23.8 | 40.6 | 28/120 |
| Chat fast scroll | 11.9 | 35.4 | 56.3 | 44/200 |
| Message hover | 17.6 | 57.9 | 117.6 | 109/200 |
| Idle | 12.0 | 24.8 | 61.9 | 13/60 |

RSS went from 700 MiB after loading to 778 MiB at the end. Compared with the 2026-11-29
baseline in `docs/OPTIMIZATION.md` (dev profile), the chat wheel goes from p50 78 / p95 243 ms
to 29.7 / 48.4 ms, notches from 25 / 90 ms to 13.8 / 38.6 ms, page from 17 / 24 ms to
12.2 / 23.8 ms, and rail hover from p95 18.8 ms to 17.1 ms (max 57 → 93 ms, under load).

None of the scenes holds a 120 Hz budget (8.3 ms) at p50 except the paced hover and notch scenes,
where most frames draw nothing. Server switch and cold emoji picker scroll are the worst.

Not measured yet: p99 and the count of frames over 8.3 ms, because `frames` only prints
p50, p95, max and frames over 16 ms. The roles editor (open roles, drag reorder, switch role,
permissions search) has no scene in `frames`, so the benchmark that the "Roles and permissions
editor" item in `docs/TODO_1TO1.md` asks for still needs new scenes and a fresh bench binary.

## Cached views versus no cached views (2026-11-30)

Bench profile, same base: `8ff595b8b` (origin/main, cached views) against `3da542872` (the same
commit with the ten view-caching commits reverted). Offscreen renders, one at a time, at
idle priority, `PHX_FIXED_NOW=1796025600`.

Pixel proof (`views` demo scenes, 1280×800 at 1.5×). Rendering the reverted binary twice shows
how much a scene changes between two runs of the same binary. A scene counts as changed only
when that second run matches and the cached build does not:

| Scene | revert vs revert | revert vs cached |
|---|---|---|
| emoji-pop | 0 px | 48 211 px |
| mention-top | 0 px | 3 194 px |
| login-qr | 0 px | 0 px |
| the other 13 scenes | 634 to 888 510 px | not conclusive |

In emoji-pop the member list and the composer buttons sit about one device pixel lower in the
cached build. This is a visual change, so the cached views do not meet the zero-diff rule yet.
Most demo scenes and real-account shots also change between two runs of the same binary, so
they cannot prove anything until rendering is deterministic.

`frames` example (mock data, same machine and load, one run each, numbers are noisy):

| Metric | Reverted | Cached |
|---|---|---|
| RSS after login | 696 MiB | 693 MiB |
| RSS at the end | 772 MiB | 765 MiB |
| CPU time for the whole run (user) | 66.5 s | 52.8 s |
| Lottie idle CPU | 1.0 % | 0.5 % |
| scroll_members_notches p95 | 21.2 ms | 7.6 ms |
| hover_emoji_picker p95 | 495 ms | 40 ms |
| scroll_emoji_picker_cold p95 | 2.46 s | 0.86 s |
| scroll_chat_notches p95 | 188 ms | 103 ms |
| switch_guild p95 | 472 ms | 548 ms |

The blur filters are not exercised separately by `frames`. These runs give no separate blur
cost. The run with cached views uses less CPU overall, and memory is the same within noise.
