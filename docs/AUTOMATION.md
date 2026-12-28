# Automation (MCP)

Phoenix can be driven by a test agent the way the official client is driven over CDP: screenshots, element tree, clicks, keys, navigation and state. The automation server is off by default. It starts when the user turns on User Settings › Developer › Allow AI automation (MCP), or when the process is launched with `PHX_AUTOMATION=1` (demo, service and QA instances). User documentation: [MCP.md](MCP.md).

There are two pieces:

- the automation server inside Phoenix (`crates/phoenix-app/src/automation*`), which listens on a Unix socket;
- `phoenix-mcp`, a stdio MCP bridge (`crates/phoenix-shots/examples/phoenix-mcp.rs`) that speaks JSON-RPC 2.0 to the agent and relays each tool call to the socket.

## Hosts

| Host | What it is | Screenshots |
| --- | --- | --- |
| `automation_host` (example) | Offscreen Phoenix on the demo data (MockBackend). It never opens a window and never connects to Discord. | Yes, read from the rendered frame at the real device scale. |
| `discord-phoenix` with `PHX_AUTOMATION=1` | The real client and its window. | No: the on-screen surface cannot be read back without a GPUI patch. Use the offscreen host for pictures. |

### Shared instance (default for agents)

One offscreen instance runs as a user service and is restarted by the integrator after every merge, so it always runs the latest `int-bin/automation_host`. Agents use it instead of launching `real_shots`, `views` or `screenshot` renders, which each cost a full process and a lot of memory.

The host runs on GPUI's test dispatcher, whose clock only moves when told to. It advances that clock by the real elapsed time before every settle, so timers (submenu hover delays, toasts, deferred selections, typing indicators) fire as they do in the windowed client.

```sh
cp scripts/automation/phoenix-automation.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now phoenix-automation.service
```

It listens as `demo` (`$XDG_RUNTIME_DIR/discord-phoenix-automation/demo.sock`), with nice 15, CPUQuota 150 % and MemoryMax 1.8 GB.

The instance serves one agent at a time. The first tool call of a session takes a lease that every call renews for 180 s. While it is held, calls from other sessions get `instance busy` with the remaining time. Call `release` when done (the bridge also releases when its stdin closes). A session is `PHX_MCP_SESSION` when set, otherwise one per MCP process (`mcp-<pid>`) or one per calling shell for `phoenix-mcp call` (`cli-<parent pid>`).

Views of the real account still come from `real_shots`, one at a time: the shared instance never opens a second gateway connection on the real account.

### Real-account QA instance

For QA as a real user (sending, reacting, editing, uploading, joining voice), the same host logs in on the user's account from the keyring:

```sh
PHX_AUTOMATION=1 PHX_QA_REAL=1 phoenix-nice ~/discord-phoenix/int-bin/automation_host &
PHX_AUTOMATION_NAME=qa phoenix-mcp call state
```

- Started on demand only, never as a service. It listens as `qa` and refuses to start while another `qa` host answers, so there is one real-account instance at most (one extra gateway connection while it runs).
- Closed after: `phoenix-mcp call restart` exits it, and it exits by itself after `PHX_QA_IDLE` seconds without a call (default 600). `scripts/qa/run.sh` starts and closes it around a run.
- Same tools as the demo host. It is an automation session, so the REST guard refuses and logs (`agent session: write refused`) every write outside the test text channel `1576039645127385188` (and threads created in it) and the test voice channel `1574900893613039696`; `#général` posting is withdrawn, acks are not sent, the protected-writes switch stays off. The gateway refuses a voice state update for any other channel (`automation session: voice join refused`). `type_text` and `key` refuse Enter outside those two channels, except a lone Enter while the search box has focus (it only runs the search), and trap channels never open.
- No capture device is ever opened: before logging in the host calls `phoenix_voice::capture_guard::forbid_devices()`, so the mic stream is never built (the call sends silence), the camera refuses to start and screen picking fails.
- The token never leaves the keyring: the host only loads it, never writes or prints it.
- Rules for QA runs: messages start with `[Test Phoenix]`, at least 30 s between two sends, only your own messages are edited or deleted, no settings change, no other channel, never `#honeypot`. Mute before joining the test voice channel.

Scenarios live in `scripts/qa/` (see `scripts/qa/README.md`). Each step asserts on `ui_tree` or `state`, saves a screenshot, and the run writes `report.md` with pass or fail per step under `/mnt/windata/project-phoenix/qa/<date>/` (private: never commit or post it).

## Setup in Claude Code

```sh
claude mcp add phoenix -- ~/discord-phoenix/int-bin/phoenix-mcp
```

The bridge picks the socket from `PHX_AUTOMATION_SOCKET` (full path), else `PHX_AUTOMATION_NAME`, else the shared `demo` instance. When the shared instance exists, the bridge only ever talks to it and waits up to 30 s while it restarts (the integrator restarts it after every merge), so a restart never sends an agent's clicks to another Phoenix, such as the user's own window. Only when there is no shared instance does it fall back to the newest socket that accepts a connection. To give a session a stable name across calls:

```sh
claude mcp add phoenix -e PHX_MCP_SESSION=qa-menus -- ~/discord-phoenix/int-bin/phoenix-mcp
```

For Codex, in `~/.codex/config.toml`:

```toml
[mcp_servers.phoenix]
command = "/home/yohan/discord-phoenix/int-bin/phoenix-mcp"
args = []
```

The integrator builds the example `phoenix-mcp` (`crates/phoenix-shots/examples/phoenix-mcp.rs`) and links it into `int-bin/` on every publish.

From a shell or a script, the same binary has a one-shot mode:

```sh
phoenix-mcp call state
phoenix-mcp call navigate '{"route":"/channels/100/1006"}'
phoenix-mcp call screenshot '{"path":"/tmp/general.png"}'
phoenix-mcp tools
```

A private instance (for example to test a branch binary) starts with:

```sh
PHX_AUTOMATION=1 PHX_AUTOMATION_NAME=mine ~/discord-phoenix/int-bin/automation_host
PHX_AUTOMATION_NAME=mine phoenix-mcp call state
```

`PHX_W`, `PHX_H` and `PHX_SCALE` set the offscreen window size and scale factor (default 1280×800 at 1).

## Tools

Coordinates are window pixels (logical, after page zoom). Elements are addressed by the ids `ui_tree` returns. A negative index counts from the end of a list: `chat#-1` is the last laid out message.

| Tool | Arguments | Result |
| --- | --- | --- |
| `screenshot` | `id` or `region` `[x, y, w, h]`, optional `path` | PNG of the window or the part asked, at device resolution. The MCP reply carries it as an image; `path` also saves it. |
| `ui_tree` | `filter`, `accessibility` | Elements with `id`, `role`, `text` and `bounds`: the window, the guild, channel, message and member lists and every laid out row in them (channel names, categories, threads, voice users, member headers, message author and text), and the settings page. While settings, a modal or the full profile covers the main screen, the main lists and the guild, channel and DM rows under it are left out, so a click can no longer land on whatever the overlay shows at that spot. With `accessibility: true`, the GPUI AccessKit tree is added when an assistive technology is connected (it has roles and labels, no bounds). |
| `click`, `right_click`, `double_click`, `hover` | `id` (+ `corner`: `c`, `tl`, `tr`, `bl`, `br`, `t`, `b`, `l`, `r`) or `x`, `y`; `dx`, `dy`; `modifiers` | The point used. Events go through the window's normal dispatch, with a frame between each. |
| `scroll` | same target, `delta_x`, `delta_y` | Ten wheel events over the target. |
| `drag` | `from_id`/`from_x`/`from_y`, `to_id`/`to_x`/`to_y` | Press, twelve moves, release. |
| `key` | `keys`: `"escape"`, `"ctrl-k"` or a list | GPUI keystroke syntax. Unknown key names such as `page_up` are refused instead of being typed as text; use `pageup`, `pagedown`, `f5`. |
| `type_text` | `text` | Typed into the focused field, character by character. |
| `navigate` | `route`: `home`, `settings`, `/channels/<guild>/<channel>`, `/channels/@me/<dm>`, or a `discord://` / `https://discord.com` channel link | Invites and templates are refused. |
| `state` | | Route, screen, guild and channel, message count, open modal and menus (`message`, `nav`, `user`, `popout`, `profile`), focus (composer, app root), composer text, version, fps and frame time over the last 2 s, RSS. |
| `wait_for` | `id`, `text` and/or `state` (dotted keys, e.g. `{"menus.message": true}`), `timeout_ms` | Polls every 150 ms in the bridge. |
| `attach_file` | `path` | Adds the file to the composer of the open channel, like a drop. Only files under `/mnt/windata/project-phoenix/qa/assets/` and only in the test channels (any channel on the offline demo). |
| `logs` | `lines` | Last lines of `phoenix.log`, passed through the log redaction again. The offscreen host does not write a log. |
| `release` | | Gives the shared instance back. |
| `restart` | | The offscreen host exits; the service starts it again on the current binary. |

In the demo, guild `100` is the first server and `1006` its `#general`. The demo account owns guild `101` (GPUI Devs), so its server menu has Server Settings. `navigate` also opens Channels & Roles with `/channels/<guild>/customize-community` (or `/channel-browser` for the Browse tab). The last message of GPUI Devs `#off-topic` is a demo invite link that resolves to an invite card; the Events page shows two demo events.

## Safety

- Off unless the Developer setting is on or `PHX_AUTOMATION=1` is in the environment of the process. With the setting off, a running server refuses every request.
- Local only: a Unix socket in `$XDG_RUNTIME_DIR/discord-phoenix-automation/` (directory 0700, socket 0600). No TCP port. If `XDG_RUNTIME_DIR` is not set, the server does not start.
- Every request carries a random 256-bit token read from `<name>.token` (0600, created next to the socket, removed on exit). A wrong token is refused before anything runs.
- An automation process is an agent session: `agent_session()` is true, so the REST client refuses every write outside the test channel `1576039645127385188` (and its threads) and the test voice channel `1574900893613039696`, the protected-writes switch stays off, acks are not sent, and the agent posting rights on the other test channel are withdrawn too. The tools add their own check: `Enter` and newlines in `type_text` are refused unless the open channel is one of those two (the offscreen demo host has no network, so it allows them).
- No tool reads the token store, the login token or request headers. `logs` re-applies the log redaction.
- While the mode is on, an `AUTOMATION` badge sits left of the inbox button in the title bar. The official client has nothing there; the badge only exists in this mode.

## Cost when off

With the variable absent and the setting off, the code is inert: `main` never starts the server or its thread, and the only remaining work is two atomic boolean reads per render (frame counter) and per title bar render (badge). No socket, file, thread or allocation exists. Turning the setting off after it started leaves the socket open but refuses every request, and the request loop slows down to one check every 250 ms.

## Visual proof with the shared instance

1. Before: the integrator keeps the previous host as `int-bin/automation_host.prev`. Stop the service, run the previous host under the shared name, take the shots, then start the service again (one instance at a time):

   ```sh
   systemctl --user stop phoenix-automation.service
   PHX_AUTOMATION=1 PHX_AUTOMATION_NAME=demo ~/discord-phoenix/int-bin/automation_host.prev &
   phoenix-mcp call navigate '{"route":"/channels/100/1006"}'
   phoenix-mcp call screenshot '{"path":"before.png"}'
   phoenix-mcp call restart
   systemctl --user start phoenix-automation.service
   ```

   For a branch that is not merged yet, the shared instance is the before, and the after comes from a private host built from the branch.
2. After: the service runs the new binary once the branch is merged. Repeat the same calls with `"path":"after.png"`.
3. Compare:

   ```sh
   scripts/automation/pixel_diff.py before.png after.png --out diff.png
   ```

   It prints the number of changed pixels and their bounding box, and writes the changed pixels in red over a dimmed after.

## Automated example

`scripts/automation/demo_test.sh [out dir]` starts a private offscreen host on the demo, opens `#general`, hovers the last message, opens its context menu, checks `menus.message` in `state`, and saves three screenshots (`1-channel.png`, `2-hover.png`, `3-context-menu.png`).

## Phoenix Demo account

Dev only: the account exists only in a dev build (debug profile or the `dev-tools` cargo feature, which the release build never enables) started with `PHX_DEV=1`. Without both, the account switcher is exactly the client's one: no Phoenix Demo entry, no badge, no notice bar, and `switch_account` is refused. The shared instance unit and `demo_test.sh` set `PHX_DEV=1`.

The shared instance starts on the Phoenix Demo account: `automation_host` (and `PHOENIX_MOCK=1`) turn on offline mode before the first frame. In offline mode every REST call, upload, gateway connection and asset download is refused, and protected writes stay off whatever the settings say. The title bar shows a Demo badge.

`phoenix-mcp call switch_account '{"account":"demo"}'` only accepts `demo`. On the shared instance it is a no-op that confirms the account (`state` also reports `"account": "demo"`). On a Phoenix started on the real account it is always refused: only the user switches their own Phoenix, from the account menu (Switch Accounts, then Phoenix Demo).

When the user switches by hand, voice is left, the gateway is suspended with close code 4000 (the session stays resumable), the media client is swapped for the local demo one and the mock data is loaded. A notice bar with "Back to my account" stays visible the whole time. Going back resumes from the on-disk snapshot when the session is still valid, and identifies otherwise. Events from the previous backend are dropped by a generation check on the event sink, and navigation prefs are not written while the demo is active.

## Comparing with the official client

`scripts/compare/mcp_cdp.py` puts one view of the official client next to the same view of Phoenix, measured at the same window size and the same device scale. Agents use it instead of `real_shots` or `views` renders for layout checks.

```sh
~/discord-phoenix-ref/.venv/bin/python scripts/compare/mcp_cdp.py channel
~/discord-phoenix-ref/.venv/bin/python scripts/compare/mcp_cdp.py dm
~/discord-phoenix-ref/.venv/bin/python scripts/compare/mcp_cdp.py current --phoenix-route /channels/100/1006
```

What it does:

1. Official client, read-only, under `flock /tmp/discord-cdp-driver.lock`: it notes the route, reads the viewport, `devicePixelRatio`, theme classes, and for the window, the guild rail, channel list, message list and member list (and every visible row in them) the rect, background colour and font from the computed styles, then takes `Page.captureScreenshot`. It never resizes the window and never touches zoom or settings.
   - By default it stays on the route the client already shows: run `dm` while the client is on Home (Friends), `channel` while it is on a server channel.
   - `--discord-route /channels/@me` opens Home then Friends and refuses when the guild rail shows unread DMs (Home could open one and ack it). `--discord-route /channels/<g>/<c>` opens a channel from the current sidebar and refuses when its row is unread or mentioned. Afterwards it goes back with `history.back()` to the noted route, and does nothing if the route is not the one it opened (the user is using Discord). Leave this off when the user is active.
2. Phoenix: a private `automation_host` on the demo data (`PHX_AUTOMATION=1`, `PHX_DEV=1`, demo account), sized to the client's viewport and scale, under `flock /tmp/phoenix-render.lock` and `phoenix-nice`. The demo runs at a 125 % page zoom, so the script measures it from `ui_tree` and relaunches once with the window scaled by the zoom and the scale divided by it: both screenshots then have the same device pixels and the same CSS layout. It navigates (default `home` for `dm`, `/channels/100/1006` for `channel`), takes `screenshot` and `ui_tree`, then calls `restart` so the host exits. `--shared` uses the shared instance instead (1280×800 at scale 1, so sizes only match approximately).
3. Output in `/mnt/windata/project-phoenix/compare/mcp-cdp/<date>-<view>/` (private data, never commit or post it):
   - `discord.png`, `phoenix.png`;
   - `side_by_side.png` with the official boxes in green and the Phoenix boxes in pink;
   - `overlay.png`, the two shots blended at 50 % with both sets of boxes;
   - `diff.png`, pixels over 24/255 different in red;
   - `deltas.md` and `deltas.json`: per element (`window`, `guilds`, `sidebar`, `chat`, `members`, then `list[k]` for the k-th visible row from the top, messages matched from the bottom), the rect on both sides, `dx dy dw dh` in CSS px, the dominant colour sampled in each screenshot and their largest channel difference, and the official font (size, weight, line height, colour).

Tagged elements: when automation is on (`PHX_AUTOMATION=1`), elements marked with `crate::automation::Tag::tag` get an empty absolute canvas that records their bounds each frame, and `ui_tree` returns them with ids that follow the client's DOM: `chat-messages-<channel>-<message>`, `message-avatar-<id>`, `message-username-<id>`, `message-timestamp-<id>`, `message-content-<id>`, `message-accessories-<id>` (attachments and embeds), `message-reactions-<id>`, `guildsnav___<guild>` / `guildsnav___folder-<id>` / `guildsnav___home`, `channels___<id>`, `private-channels___<id>`, `channel-header`, `hdr-<button>`, `hdr-search`, `composer`, `members`, `user-panel`, `menu`, `menu-item-<menu>-<n>`, `user-popout`, `pins-popout`, `inbox-popout`, `threads-popout`, `modal-card`, `settings-sidebar`, `settings-nav-<page>`, `settings-content`, `autocomplete` (mention, emoji, channel and slash command popups) and `autocomplete-item-<n>` (with the row label as text); menu items carry their label as text too. Messages of the thread side panel are also listed as `thread-msg-<n>` (role `message`, text `author: content`, n = 1-based position in the thread), like `chat#<n>` for the channel. Without automation, `tag` returns the element untouched, so it costs nothing. `ui_tree` also returns `zoom`; every bound is in window pixels. `mcp_cdp.py` reads the same ids from the DOM and pairs them: messages from the bottom (`msg[-1]`, `msg[-1].username`…), rail items, channels, DMs, header buttons, menu items and settings tabs by position (`guild[k]`, `channel[k]`, `dm[k]`, `hdr[k]`, `menuitem[k]`, `tab[k]`), the rest by name.

The Phoenix host gets the client's channel list width (`sidebarList_`, which the user can drag) through `PHX_SIDEBAR_W`, and the demo's Discovery notice is closed when the client shows no notice, so the chat area starts at the same height on both sides.

`--real` renders Phoenix on the real account instead, with `real_shots` on the client's route (`PHX_AGENT=1`, no acks, no writes, output only under `/mnt/windata`), and reads its `ui_tree` from `PHX_UI_TREE`, so rows hold the same content and row deltas mean something.

Limits (without `--real`): Phoenix shows the demo data while the client shows the real account, so rows match by position, not by content; compare geometry, spacing and colours, not text. `ui_tree` has no styles, so fonts come from the client side only, and colours on the Phoenix side are sampled from pixels. The demo host has no theme switch: compare against a client in the same theme (`deltas.md` prints the client's theme classes).
