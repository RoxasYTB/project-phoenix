# MCP server

Phoenix has a built-in automation server. An AI agent (Claude Code, Codex or any other MCP client) connects to it through the `phoenix-mcp` bridge and can then read the window's element tree, click, hover, type, scroll, open routes, take screenshots and read the app state. We use it for QA runs, visual checks against the official client and bug reproduction.

It is off by default, including for profiles created before the setting existed.

More internals (hosts, shared instance, QA scenarios): [AUTOMATION.md](AUTOMATION.md).

## How it works

- Inside Phoenix, `crates/phoenix-automation` listens on a Unix socket and runs each tool against the window (`tools.rs`, `transport.rs`). `crates/phoenix-app/src/automation.rs` implements its `AutomationHost` trait.
- `phoenix-mcp` (`crates/phoenix-shots/examples/phoenix-mcp.rs`) is a stdio MCP server. It speaks JSON-RPC 2.0 with the agent and forwards every tool call to the socket.

## Turning it on

**In the app:** User Settings › Developer › **Allow AI automation (MCP)**. The server starts when you turn it on. When you turn it off, it keeps its socket open until Phoenix exits but refuses every request with `automation is turned off`. The setting is stored in `settings.json` as `"mcp-automation": 1` under `ui`. While automation is allowed, an `AUTOMATION` badge is shown in the title bar.

**From the environment (demo and QA instances):** `PHX_AUTOMATION=1` turns automation on whatever the setting says. This is what `scripts/automation/phoenix-automation.service`, the offscreen `automation_host` example and `scripts/qa/run.sh` use. It makes the whole process an *agent session*, with the write guard described below, because these instances have nobody at the keyboard. The offscreen host refuses to start without it.

```sh
PHX_AUTOMATION=1 PHX_AUTOMATION_NAME=mine ~/discord-phoenix/int-bin/automation_host
```

Note that on the on-screen client, `screenshot` returns an error: the window surface cannot be read back. Use the offscreen `automation_host` for pictures.

## Connecting a client

The bridge picks the socket in this order: `PHX_MCP_TARGET` (a socket path, or a name in the automation directory), `PHX_AUTOMATION_SOCKET` (full path), `PHX_AUTOMATION_NAME` (`$XDG_RUNTIME_DIR/discord-phoenix-automation/<name>.sock`), the shared `demo` instance, then the newest socket. When the shared instance is installed it is the only candidate: the bridge waits up to 30 s while it restarts instead of falling back to another socket. `PHX_MCP_SESSION` gives the client a stable session name for the lease.

Claude Code:

```sh
claude mcp add phoenix -- ~/discord-phoenix/int-bin/phoenix-mcp
claude mcp add phoenix -e PHX_AUTOMATION_NAME=qa -e PHX_MCP_SESSION=qa-menus -- ~/discord-phoenix/int-bin/phoenix-mcp
```

Codex, in `~/.codex/config.toml`:

```toml
[mcp_servers.phoenix]
command = "/home/you/discord-phoenix/int-bin/phoenix-mcp"
args = []
env = { PHX_MCP_SESSION = "codex" }
```

Other clients (Claude Desktop, Cursor, Gemini CLI, Zed and so on) take the usual stdio server entry:

```json
{
  "mcpServers": {
    "phoenix": {
      "command": "/home/you/discord-phoenix/int-bin/phoenix-mcp",
      "args": [],
      "env": { "PHX_MCP_SESSION": "desktop" }
    }
  }
}
```

Without an MCP client, the same binary works from a shell:

```sh
phoenix-mcp tools
phoenix-mcp call state
phoenix-mcp call navigate '{"route":"settings"}'
```

Build it with `cargo build -p phoenix-shots --example phoenix-mcp`.

## Tools

Coordinates are logical window pixels after page zoom. Elements are addressed by the ids that `ui_tree` returns. A negative index counts from the end of a list (`chat#-1` is the last message on screen). Targeted tools accept either `id` (plus an optional `corner`: `c`, `tl`, `tr`, `bl`, `br`, `t`, `b`, `l`, `r`) or `x` and `y`, then `dx`, `dy` offsets and `modifiers` (`ctrl`, `alt`, `shift`, `super`).

| Tool | Parameters | Example |
| --- | --- | --- |
| `ui_tree` | `filter`, `accessibility` (bool) | `{"filter":"settings-nav"}` |
| `click` | target, `button` (`left`, `right`, `middle`) | `{"id":"sidebar#3"}` |
| `double_click` | target | `{"id":"chat#-1","corner":"tl"}` |
| `right_click` | target | `{"id":"guildsnav___100"}` |
| `hover` | target | `{"id":"chat#-1"}` |
| `scroll` | target, `delta_x`, `delta_y` (positive goes up, towards older messages) | `{"id":"chat","delta_y":600}` |
| `drag` | `from_id` or `from_x`/`from_y`, `to_id` or `to_x`/`to_y`, with `from_`/`to_` corners and offsets | `{"from_id":"guildsnav___101","to_id":"guildsnav___103"}` |
| `key` | `keys`: a string or a list, GPUI syntax, unknown key names are refused | `{"keys":["ctrl-k","escape"]}` |
| `type_text` | `text` | `{"text":"[Test Phoenix] hello"}` |
| `navigate` | `route`: `home`, `settings`, `/channels/<guild>/<channel>`, `/channels/@me/<dm>`, a channel link, `/channels/<guild>/customize-community`, `/channels/<guild>/channel-browser`, `/store` (Nitro home), `/shop` | `{"route":"/channels/100/1006"}` |
| `wait_for` | `id`, `text`, `state` (dotted keys), `timeout_ms` (default 5000, max 120000) | `{"state":{"menus.message":true},"timeout_ms":2000}` |
| `state` | none | `{}` |
| `screenshot` | `id` or `region` `[x, y, w, h]`, `path` (offscreen host only) | `{"id":"settings","path":"/tmp/dev.png"}` |
| `logs` | `lines` (default 100, max 2000) | `{"lines":50}` |
| `attach_file` | `path`, under `/mnt/windata/project-phoenix/qa/assets/` | `{"path":"/mnt/windata/project-phoenix/qa/assets/cat.png"}` |
| `switch_account` | `account`: only `demo` | `{"account":"demo"}` |
| `release` | none | `{}` |
| `restart` | none (offscreen host only, its service starts it again) | `{}` |

What they return:

- `ui_tree`: `zoom` and `elements`, each with `id`, `role`, `text` and `bounds` `[x, y, w, h]`. Everything painted under the root layers (rail, channel list, chat, members, user panel) is left out while settings, a modal, the switcher, the boost page or the full profile covers it. With `accessibility: true`, the AccessKit tree too, when an assistive technology made it available.
  - Tagged nodes (everything except `window`, the four lists and their `name#ix` rows, and `settings`) also carry `style`: `background`, `color` (`rgb(r, g, b)` or `rgba(r, g, b, a)`, the same format as a computed style in the reference dumps), `font_size` and `radius` (`"16px"`), `font_weight` (number), `font_family` and `opacity`. `color`, `font_*` are the text style the node's children inherit; `background`, `radius` and `opacity` are the base style set on the node itself, so hover and active states are not reflected. `radius` is the top-left corner, like the first value of a computed `border-radius` (a node with only `rounded_bl` reports `0px`, as the client's `0px 0px 0px 8px` does). A field is `null` when the node does not set it.
- Pointer tools return the point they used. `drag` returns `from` and `to`.
- `state`: route, screen, account, guild and channel, open menus and modal, `covered` (settings, a modal or the full profile hides the main screen), `settings_page` (label of the open settings page), focus, composer text, version, fps and frame time over the last 2 s, RSS in MB.
- `screenshot`: an image block plus `width`, `height` and `scale`.
- `logs`: the last lines of `phoenix.log`, redacted again before they leave the app.

## Guards

- **Writes.** `key` refuses a plain `Enter`, `type_text` refuses a newline and `attach_file` refuses to run unless the open channel is the test text channel `1576039645127385188` or the test voice channel `1574900893613039696`. The one exception is the search box: while it has focus, a lone `Enter` key or a `type_text` ending with a newline runs the search, which only reads. The offline demo host allows them everywhere, since it has no network. When an action comes from the server, the REST client also refuses every write outside those channels (and threads created in them), acks are not sent, protected actions are refused and voice joins elsewhere are refused. There is no setting to loosen this. With `PHX_AUTOMATION=1` the guard covers the whole process. With the setting, it only covers what the server injects: while a tool runs (clicks, keys, typed text, navigation) and for 2 seconds after its last step, so that requests started by those inputs are caught too. Your own clicks and keys outside that window behave as usual: messages go anywhere, reads are acked, and "Allow protected actions" keeps whatever you set. If you click while an agent is driving, your click falls inside the window and gets the same guard. Turning the setting off ends the window at once.
- **Shared instance and lease.** One client at a time. The first call takes the lease. It frees itself after 120 s without real use: `state`, `logs` and `ping` do not count as use, so a keepalive that only polls them cannot hold the instance. Other sessions get `instance busy` with the time left until the holder calls `release` (the bridge also releases when its stdin closes) or goes idle. Agents should not queue on the shared instance at all: see the next section.
- **Demo or real account.** `switch_account` accepts only `demo`. It never signs out or changes the account of a Phoenix that a person is using: on the on-screen client it is refused unless the demo is already active. The real-account QA host (`PHX_QA_REAL=1`) is started by hand, one at a time, and never opens the mic, camera or screen capture.
- `navigate` refuses invites and templates.

## Security

- Local only. The server is a Unix socket in `$XDG_RUNTIME_DIR/discord-phoenix-automation/` (directory 0700, socket 0600). There is no TCP port. Without `XDG_RUNTIME_DIR`, it does not start.
- Each request carries a random 256-bit token from `<name>.token` (0600, next to the socket, removed on exit). Requests with a wrong token are refused before anything runs. Any program running as your user can read that file, so only turn the setting on when you trust what runs in your session.
- What an agent can see: everything shown in the window (messages, names, avatars, servers, DMs, settings pages), the text of on-screen elements, the composer text, the current route and the redacted log. With the setting on, what it does goes through the guards above: it can open menus, pages and settings, but anything that writes to Discord outside the test channels is refused, and so are protected actions.
- What it cannot see: the login token, the keyring, request headers and files outside the QA assets folder. No tool reads them.
- Turning the setting off makes the server refuse every request right away; nothing it did leaves a guard behind.

## Private demo instances for agents

Every agent that tests through MCP starts its own throwaway demo instance instead of waiting for the shared `demo` one:

```sh
eval "$(scripts/qa/private-demo.sh | grep ^PHX_MCP_TARGET=)"; export PHX_MCP_TARGET
```

The script prints `PHX_MCP_TARGET=<socket>` and a `stop:` line. What it does:

- starts its own Xvfb on a free display and waits for `xdpyinfo` to answer before Phoenix starts;
- runs `int-bin/automation_host` with `PHOENIX_MOCK=1`, `PHOENIX_MULTI_INSTANCE=1`, `PHX_AGENT=1`, `PHX_AUTOMATION=1`, its own `PHOENIX_CONFIG_DIR` and its own socket in `PHX_AUTOMATION_ADDR` (`$XDG_RUNTIME_DIR/discord-phoenix-automation/private/<id>/demo.sock`);
- refuses to start with `PHX_QA_REAL=1` or `PHOENIX_MOCK` other than `1`. `automation_host` refuses the same thing on its side whenever `PHX_AUTOMATION_ADDR` is set, so a private instance never reaches the real account.

Point the bridge at it with `PHX_MCP_TARGET=<socket>` (in the MCP client config, or in the environment of `phoenix-mcp call ...`). An optional first argument gives the instance id, `$$` by default. When you are done, run `"$(dirname "$PHX_MCP_TARGET")/stop.sh"`: it kills the host and its Xvfb and removes the directory.

## ui_tree nodes

Nodes are recorded during paint through `phoenix_ui_kit::tag::Tag` (`tag`, `node`, `node_opt`). When automation is off, a node costs one flag check and its id closure never runs (`id_for` and `seq` return `None`). Ids are stable across frames: they come from the element id or from a slug of the visible label (`tag::slug`: lowercase, runs of non-alphanumerics become `-`). Elements without a natural key use a per-frame sequence in paint order (`seq`, for example `guild-separator-2`).

| id | role | where |
|---|---|---|
| `button-<element id>` | `button` | every `controls::button`, `button_sm`, `button_icon` |
| `switch-<element id>` | `switch` / `switch-on` | `controls::switch` |
| `checkbox-<element id>`, `radio-<element id>` | `checkbox(-on)`, `radio(-on)` | `controls::checkbox_option`, `radio_option` |
| `field-<element id>` | `field` | `controls::select_field` |
| `setting-row-<slug>`, `setting-row-<slug>-title` | `setting-row`, `title` | `controls::control_item`, settings `session_row` |
| `heading-<slug>` | `heading` | `controls::section_title` |
| `settings-header-<slug>`, `settings-header-<slug>-title` | `header`, `heading` | settings `cat_header` |
| `settings-group-<slug>`, `settings-group-<slug>-title` | `group`, `heading` | settings `group` |
| `settings-separator-N`, `channel-settings-separator-N` | `separator` | user settings and server or channel settings dividers |
| `menu-item-<menu>-<ix>` | `menuitem` | context menu rows (text = label) |
| `menu-separator-<menu>-<ix>` | `separator` | context menu separators |
| `avatar-<user id>`, `avatar-<user id>-status` | `avatar`, `badge` | `avatar::avatar_with_status*` (member list, DMs, user panel, profiles, voice rows) |
| `profile-tab-<n>` | `tab` / `tab-selected` | profile modal tabs |
| `modal-<slug of title>` (`modal-bare` without one), `modal-title-<slug>`, `modal-close` | `card`, `heading`, `button` | modal cards (`phoenix-modals-ui::card`) |
| `guild-card-N`, `guild-separator-N` | `card`, `separator` | server pages (`phoenix-server-pages-ui`) |
| `inbox-header`, `inbox-title`, `inbox-tabs`, `inbox-tab-<tab>` (`inbox-tab-mentions`…), `inbox-read-all`, `inbox-filter`, `inbox-friend-requests`, `inbox-list`, `inbox-caught-up`, `inbox-channel-head-<channel>`, `inbox-card-<channel>`, `inbox-item-<message>`, `inbox-scheduled-<message>` | `header`, `heading`, `tablist`, `tab(-selected)`, `button`, `list`, `region`, `header`, `listitem` | inbox popout |
| `call-bar`, `call-<button>` (`call-mic`, `call-camera`, `call-screen`, `call-activity`, `call-more`), `call-<button>-caret`, `call-disconnect`, `call-participants`, `call-tray-<id>` (`call-tray-invite`, `call-tray-popout`, `call-tray-fullscreen`), `call-section-N`, `call-tile-<user>-<stream>` | `toolbar`, `button(-on)`, `button`, `card` | call view controls and tiles |
| `rtc-panel`, `voice-status`, `voice-ping`, `voice-status-title`, `voice-channel-link`, `voice-noise`, `voice-disconnect`, `voice-actions`, `voice-camera`, `voice-screen`, `voice-activity` | `region`, `button`, `img`, `text`, `link`, `toolbar`, `button(-on)` | voice connection panel above the user panel |
| `friends-header`, `friends-title`, `friends-tab-<tab>` (`friends-tab-online`, `-all`, `-pending`, `-add`), `friends-new-group-dm`, `friends-column`, `friends-active-now`, `friends-search`, `friends-list`, `friends-section-title-N` | `header`, `heading`, `tab(-selected)`, `button`, `tabpanel`, `complementary`, `searchbox`, `list`, `heading` | Friends page |
| `friend-row-<user>`, `friend-avatar-<user>`, `friend-name-<user>`, `friend-status-<user>`, `friend-msg-<user>`, `friend-more-<user>`, `friend-accept-<user>`, `friend-ignore-<user>`, `friend-cancel-<user>`, `friend-unblock-<user>` | `listitem`, `avatar`, `text`, `status`, `button` | Friends rows |
| `add-friend-header`, `add-friend-title`, `add-friend-form`, `add-friend-input`, `add-friend-send`, `add-friend-note`, `add-friend-discovery` | `header`, `heading`, `form`, `textbox`, `button` | Friends > Add friend |
| `search-bar`, `search-bar-close`, `search-group-N`, `search-row-<ix>`, `search-answer-<ix>` | `searchbox`, `button`, `heading`, `option` | search bar and options popout (rows counted from 0 in paint order) |
| `search-results`, `search-results-header`, `search-results-title`, `search-results-filters`, `search-results-sort`, `search-results-dm-settings`, `search-results-list`, `search-result-channel-<channel>`, `search-result-<ix>` | tag, `header`, `heading`, `button`, `list`, `heading`, `listitem` | search results panel |
| `report-row-<slug of element id>`, `report-check-<ix>` | `menuitem`, `checkbox(-on)` | report modal |
| `nitro-nav`, `nitro-wishlist`, `nitro-hero`, `nitro-cards`, `nitro-card-N` (wrapper `card_KD8RnX`), `nitro-card-inner-N` (inner `card_ualTdV`) | `header`, `button`, `region`, `list`, `card` | Nitro home (`/store`) |
| `shop-header`, `shop-wishlist`, `shop-card-N`, `shop-hero-<block>`, `shop-marketing-<block>`, `shop-shelf-<block>`, `shop-picks-<block>` | `header`, `button`, `card`, `region` | Shop (`/shop`); with `PHX_MOCK_PARITY`, the demo serves the `shop.storefront` and `shop.home` JSON files named in that file |

Older tags (`chat-messages-*`, `message-*`, `channels___*`, `guildsnav___*`, `hdr-*`, popouts) keep their ids and now carry `style` too.

