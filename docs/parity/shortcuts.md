# Keyboard shortcuts parity

Source: the live 2026 client's shortcuts modal (Ctrl+/), read on 2026-11-24, plus the
`binds:[...]` keybind table in the local web bundles. Implementation:
`crates/phoenix-app/src/shortcuts.rs` (bindings, handlers, Ctrl+/ modal, tests).

## Navigation
| Shortcut | Action | Status |
|---|---|---|
| Ctrl+Alt+Up / Down (also Ctrl+Shift+[ / ], Ctrl+Shift+Tab / Ctrl+Tab) | Previous / next server (Home first, wraps) | ✅ |
| Alt+Up / Down | Previous / next channel (text channels, threads, the joined voice channel; DMs at Home; wraps) | ✅ |
| Alt+Left / Right | Back / forward in history | ✅ |
| Alt+Shift+Up / Down | Previous / next unread channel (skips muted) | ✅ |
| Ctrl+Shift+Alt+Up / Down | Previous / next channel with mentions | ✅ |
| Ctrl+Shift+Alt+V | Jump to the current call | ✅ |
| Ctrl+Alt+Right | Toggle between the last server and DMs | ✅ |
| Ctrl+K | Quick Switcher | ✅ |
| Ctrl+Shift+N | Create or join a server | ✅ |
| Ctrl+1..9 | Nth rail item: 1 = Home (bound in the client as `mod+${n}`, not listed in the modal) | ✅ |
| Ctrl+T | Quick Switcher too: the client binds `["mod+k","mod+t"]` (module 161388) when tabs are off; the modal only lists Ctrl+K | ✅ (2026-11-26) |
| Ctrl+Alt+Left | While connected to voice: open the voice channel's server (its last channel) and scroll the channel list to the voice channel (module 806964, `isConnected` → `transitionTo(guild, selectedChannel)` + `channelListScrollTo`) | ✅ (2026-11-26) |
| Ctrl+Shift+A | Collapse every category of the server, or expand them all when they are all collapsed (module 151199: `some(!isCollapsed)` → collapse all, else expand all); local nav prefs, like the category menu | ✅ (2026-11-26) |
| Ctrl+Ctrl+A (`mod+ctrl+a`, OPEN_APP_DIRECTORY) | Opens Discover > Apps. On Linux `mod` is Ctrl, so the combo is Ctrl+A, which the composer keeps for select-all | ➖ not bound: unclear on Linux, and checking it in the live client opens a view that writes settings |
| Ctrl+Alt+I | Browser devtools, only on discord.com in a browser | ➖ desktop client only |

## Voice and video
| Shortcut | Action | Status |
|---|---|---|
| Ctrl+Shift+M | Toggle mute | ✅ |
| Ctrl+Shift+D | Toggle deafen | ✅ |
| Ctrl+Enter | Answer an incoming call | ✅ `ui::incoming_call` (popup `root_dcNks8` while CALL_CREATE/UPDATE rings us; joins the call) |
| Esc | Decline an incoming call | ✅ POST `call/stop-ringing`, like the client keydown handler |
| Ctrl+' | Start a call in a DM or group DM | ✅ (1:1 DM: opens our call UI) |
| Ctrl+Shift+B | Toggle the soundboard | ✅ keybind `SEARCH_SOUNDBOARD` `binds:["mod+shift+b"]` dispatches `TOGGLE_SOUNDBOARD` (web bundle); outside a call the live client does nothing (synthetic keydown over CDP, 2026-11-24) and Phoenix ignores it too; in a call it toggles `pickers::soundboard` (30/11) |

## Chat
| Shortcut | Action | Status |
|---|---|---|
| Shift+Esc | Mark server read | ✅ like `MARK_SERVER_READ` (web bundle module 795737): nothing is acked unless the server has an unread, unmuted channel or a mention, then the chat jumps to the present |
| Esc (also Shift+Page Down) | Mark channel read (and jump to present) | ✅ the full `MARK_CHANNEL_READ` stack, see “Escape” below |
| Ctrl+Shift+T | Create a group DM | ✅ |
| Ctrl+Shift+Alt+N | Create a thread | ✅ Focused message: opens the thread form. Otherwise: opens the “Nouveau fil” sidebar (rebuilt from ref-cache create-thread-sidebar-*.json), which sends `POST /channels/{id}/threads` and then the starter message |
| Ctrl+P | Toggle pins popout | ✅ |
| Ctrl+I | Toggle inbox popout | ✅ |
| Ctrl+Shift+E | Mark the inbox's listed channels read (only while the inbox is open) | ✅ |
| Ctrl+U | Toggle member list | ✅ |
| Ctrl+E / Ctrl+G / Ctrl+S | Emoji / GIF / sticker picker | ✅ |
| Page Up / Page Down | Scroll the chat | ✅ |
| Shift+Page Up | Jump to the oldest unread message | ✅ |
| Any key | Focus the composer and type the character at the caret | ✅ |
| Alt+R | Record a voice message | ✅ opens the recorder bar like the client's `RECORD_VOICE_MESSAGE` handler (see `voice-messages.md`). The measured account lacks the desktop recording experiment, so its live client does nothing on Alt+R; Phoenix follows the enabled code path. The microphone is only opened when the user presses it |
| Ctrl+Shift+U | Upload a file | ✅ |
| Ctrl+Shift+L | Copy channel link | ✅ |

## Keyboard drag and drop
The bundle's modal list has a DND group (Ctrl+D start, Up/Down move, Space/Enter drop, Esc cancel: strings `Lns0Fc`, `dmMqay`, `cs/HVH`, `1ioMJQ`), but the live modal (`shortcuts-modal-default.json`) does not show it on this account. ➖ not built: mouse drag and drop is (navigation.md).

## Escape
Source: `MARK_CHANNEL_READ` in the 2026 web bundle (`web.b63d846b329d6470.js`, module 92960, `binds:["esc","shift+pagedown"]`, `comboKeysBindGlobal:!0`, so it also fires from the textarea), plus the layer `POP_LAYER` bind for full-screen layers such as User Settings. Each press does only the first step that applies. Implementation: `shortcuts/escape.rs::escape_stack`.
| Step | Client | Phoenix | Status |
|---|---|---|---|
| 1 | `CALL_DECLINE` | incoming call popup declines (`ui::incoming_call`) | ✅ |
| 2 | context menu `close()` | any `context_menu` menu (message, channel, user, server, voice, stream menus). Its keys now go through the app keystroke interceptor, because its `on_key_event` listener sat off the focus path and never fired | ✅ |
| 3 | `MEDIA_MODAL_CLOSE` | image / video viewer | ✅ |
| 4 | `POPOUT_CLOSE`, `CLOSE_GIF_PICKER` | profile and tag popouts, status picker, message menu, attach menu, emoji/GIF/sticker picker, voice panel popout, inbox / pins / threads / bell popouts, app launcher | ✅ |
| 5 | `MODAL_CLOSE` | voice-message modal, delete confirm, every `ui::modals` modal, server-page modals and menus, components modal, moderation and group DM dialogs, events modal, forum guidelines, invite / topic overlay, Ctrl+/ modal, boost layer, quick switcher, mod view | ✅ |
| 6 | layer `POP_LAYER` | User Settings: its own dialogs first, then it closes (modals and the viewer above it close first) | ✅ |
| 7 | `SEARCH_RESULTS_CLOSE` | search bar and results | ✅ |
| 8 | `endEditMessage` | cancel the edit | ✅ |
| 9 | pending reply | cancel the reply | ✅ |
| 10 | sidebar `CREATE_THREAD` | close the “Nouveau fil” sidebar | ✅ |
| 11 | `b(channel)`, `b(sidebar)` | leave a detached history page, and ack the channel (and the open thread panel) only when it is unread. The ack is a write, so tests check it through the backend probe | ✅ |
| 12 | `closeChannelSidebar` | nothing to ack and a thread panel open: close it | ✅ |
| 13 | `SCROLLTO_PRESENT` | scroll to the bottom | ✅ |
Bundle binds left out on purpose: the tab bar (`mod+t`/`mod+w`/`mod+shift+p` while the tabs experiment is on), `mod+ctrl+a` (app directory, macOS), `mod+alt+i` (blocks devtools on the web).

Not reproduced in the Escape stack: `CONVERSATIONS_FOCUS_MODE_CLOSE`, guild room notes and video overlay, scheduled-message and sticker previews (Phoenix has no such states).

Focus: when the focused element is dropped or no longer drawn (a closed modal, picker or settings field), GPUI sends keys to the window root, outside the `PhoenixApp` key context, so every shortcut went dead until a click. The interceptor now puts the focus back on the app root and replays the shortcut.

## Application menu
Source: desktop core `core.asar` (app-1.0.171, `discord_desktop_core-1`), menus `./linux` (module 54520), `./win32` (54537) and `./darwin` (41595).
| Shortcut | Action | Status |
|---|---|---|
| Ctrl+Q (Linux), Alt+F4 (Windows), Cmd+Q (macOS) | File > Exit / Quit: `app.quit()` | ✅ bound globally, so it works from any text field and with no focus. Phoenix leaves the voice channel (waits up to 1.5 s for it), then quits; the tray icon goes with the process. Settings and the gateway snapshot are already written on every change. The tray's “Quit” uses the same path |
| Ctrl+, | File > Options | ✅ opens User Settings |

## Focused-message shortcuts
Shift+Tab from an empty composer focuses the newest message. Up and Down then move the focus (clamped, no wrap), and the focused row gets the hover/selected background. The focus clears when another element takes focus.
We have not checked how the client itself enters message focus (CDP can't send real Shift+Tab).
| Shortcut | Action | Status |
|---|---|---|
| E | Edit (own message) | ✅ |
| Backspace | Delete (own message, with confirm; Shift skips it) | ✅ |
| P | Pin | ✅ |
| + | Add reaction | ✅ |
| R | Reply | ✅ |
| F | Forward | ✅ |
| S | Speak the message (text to speech) | ✅ via `spd-say` (speech-dispatcher), falling back to `espeak-ng`; shows a toast when neither is installed |
| Ctrl+C | Copy text | ✅ |
| Alt+Enter | Mark unread | ✅ |
| Esc | Focus the composer | ✅ |

## Misc
| Shortcut | Action | Status |
|---|---|---|
| Ctrl+Shift+H, F1 | Get help (opens support site) | ✅ |
| Ctrl+F, Ctrl+Shift+F | Search | ✅ |
| F11 | Toggle full screen | ✅ |
| F6 / Shift+F6 | Jump to the next / previous section | ✅ order of the client's `data-jump-section` walk: back button, server rail (selected server, else Home), channel list (selected channel), account button, messages (last message), member list (first member), wrapping both ways and starting at the back button when focus is outside them; `shortcuts::jump_section` with `focus_ring::focus_key`/`focused_key`, rings on the back and account buttons |
| Ctrl+ / Ctrl- / Ctrl+0 | Zoom in / out / reset (50–200 %) | ✅ |
| Shift+F10 | Open context menu (focused message) | ✅ |
| Ctrl+/ (also Ctrl+Shift+/) | Keyboard combos modal (Esc closes it) | ✅ measured 2026-12-02: reference dump shortcuts-modal-default.json (ref-cache, 2026-11-24) vs Phoenix demo 1280×700: Ctrl+/ opens the modal, card 950 wide, keybind cards 180×81 with a 24 px gap, Esc closes it. Rebuilt from the live modal (ref-cache `shortcuts-modal-default.json`). Card measures 950x672 in both at 1536x840, keybind cards are 180x81 with a 24px gap, and caps are 23px high. Missing: the Discord Revolution arrows decoration (Discord's SVG assets, not copied), real SVG arrow caps (we use ↑↓←→ glyphs), Grid columns follow `repeat(auto-fill, minmax(180px, max-content))`, with free space shared out when a row is too wide |
| H H Right N K | Easter egg | ✅ (wt/sounds, `ui/easter.rs`) "Puissance démoniaque": in the Ctrl+/ modal the last five keydowns H H Right N K (bundle module 453244, not with reduced motion) replace the list with the client's Raging Demon: 1 s 50 % backdrop, layer + app shake (`Shakeable` 2400 ms, intensity 5) at 1.8 s, eight explosions every 240 ms with the client's nine images (`/assets/3e4d5e…png` … `a53fe6…svg`, loaded at runtime from the local cache or discord.com/assets) and the CSS keyframes (`explCircle*`, `explLines*`, duration .15 s), the symbol 750 ms after the last one for 3 s, then the modal closes 500 ms after the backdrop fades. Same modal: the DDR arrows (`ddrArrows_jCEr5v`, sprites + `ddr-*` sounds, 100 ms throttle). The symbol background is the client's ray fan (`703942.f0dddb56b335a1ca.css` `.symbolBackground_CA3Z_c:before/:after`: fourteen hard-stop `linear-gradient(θ, transparent 50%, #fff/#ddd 0)` layers, 90° to −90°, on each half, the `:before` half turned 180°): `easter::rays` paints the same thirteen wedges per half and their point reflection, with the same opacity curve. ➖ side-by-side compare: triggering it in the client plays the explosion audio on the user's machine while they use it |
| Ctrl+Alt+Shift+W | Lo-fi Wumpus | ✅ modal « vibing wumpus » (`L4ifkZ`, `GkCsLr`, back `8eKkaf`, pause/play; closing stops the music; reduced motion opens it paused): `vibing_wumpus` looped, faded to .5 in 100 ms steps of .2 × (target − start), pause fades out and resumes where it stopped. The dancing Wumpus is the official bundle's `vibing_wumpus.lottiejson` (chunk `0cf9adc2d574106d.js`, read as text, never executed) drawn by the Lottie renderer; the current client shows a Rive version (`VibingWumpusRive`, with a background artboard) that GPUI cannot draw, and a paused Phoenix Wumpus shows its first frame. Without the file the modal has no picture and the music still plays. Proof: tests `pause_resume_and_close_act_on_the_music` and `extracts_the_lottie_literal_without_running_it`; offline demo driven by keyboard and clicks, captures `lofi-1`, `lofi-2` (two animation frames) and `lofi-pause`; audio output not listened to |

Every text field (composer, search, picker search, thread and settings inputs) lets the app-wide combos through, as the client's `comboKeysBindGlobal` binds do: Page Up/Down, Alt+arrows, Ctrl+Alt+…, Ctrl+Shift+… (except the editing ones), and Ctrl+I/P/U/K/S//. Text-editing keys stay with the input. See `shortcuts/message.rs::passes_through_composer`.

## Needs live CDP

✅ rows of this page that are coded but were not measured on 2026-12-02. Rows marked "dump, not measurable" have an official dump but the demo host cannot show or measure that element (no client-side window buttons, no styles in `ui_tree`, view absent from the demo data, hover or animation only); the others have no official measured reference yet.

- line 10: Ctrl+Alt+Up / Down (also Ctrl+Shift+[ / ], Ctrl+Shift+Tab / Ctrl+Tab) (Previous / next server (Home first, wraps))
- line 11: Alt+Up / Down (Previous / next channel (text channels, threads, the joined )
- line 12: Alt+Left / Right (Back / forward in history)
- line 13: Alt+Shift+Up / Down (Previous / next unread channel (skips muted))
- line 14: Ctrl+Shift+Alt+Up / Down (Previous / next channel with mentions)
- line 15: Ctrl+Shift+Alt+V (Jump to the current call)
- line 16: Ctrl+Alt+Right (Toggle between the last server and DMs)
- line 17: Ctrl+K (Quick Switcher)
- line 18: Ctrl+Shift+N (Create or join a server)
- line 19: Ctrl+1..9 (Nth rail item: 1 = Home (bound in the client as `mod+${n}`, )
- line 20: Ctrl+T (Quick Switcher too: the client binds `["mod+k","mod+t"]` (mo)
- line 21: Ctrl+Alt+Left (While connected to voice: open the voice channel's server (i)
- line 22: Ctrl+Shift+A (Collapse every category of the server, or expand them all wh)
- line 29: Ctrl+Shift+M (Toggle mute)
- line 30: Ctrl+Shift+D (Toggle deafen)
- line 31: Ctrl+Enter (Answer an incoming call)
- line 32: Esc (Decline an incoming call)
- line 33: Ctrl+' (Start a call in a DM or group DM)
- line 34: Ctrl+Shift+B (Toggle the soundboard)
- line 39: Shift+Esc (Mark server read)
- line 40: Esc (also Shift+Page Down) (Mark channel read (and jump to present))
- line 41: Ctrl+Shift+T (Create a group DM)
- line 42: Ctrl+Shift+Alt+N (Create a thread) (dump, not measurable)
- line 43: Ctrl+P (Toggle pins popout)
- line 44: Ctrl+I (Toggle inbox popout)
- line 45: Ctrl+Shift+E (Mark the inbox's listed channels read (only while the inbox )
- line 46: Ctrl+U (Toggle member list)
- line 47: Ctrl+E / Ctrl+G / Ctrl+S (Emoji / GIF / sticker picker)
- line 48: Page Up / Page Down (Scroll the chat)
- line 49: Shift+Page Up (Jump to the oldest unread message)
- line 50: Any key (Focus the composer and type the character at the caret)
- line 51: Alt+R (Record a voice message)
- line 52: Ctrl+Shift+U (Upload a file)
- line 53: Ctrl+Shift+L (Copy channel link)
- line 62: 1 (`CALL_DECLINE`)
- line 63: 2 (context menu `close()`)
- line 64: 3 (`MEDIA_MODAL_CLOSE`)
- line 65: 4 (`POPOUT_CLOSE`, `CLOSE_GIF_PICKER`)
- line 66: 5 (`MODAL_CLOSE`)
- line 67: 6 (layer `POP_LAYER`)
- line 68: 7 (`SEARCH_RESULTS_CLOSE`)
- line 69: 8 (`endEditMessage`)
- line 70: 9 (pending reply)
- line 71: 10 (sidebar `CREATE_THREAD`)
- line 72: 11 (`b(channel)`, `b(sidebar)`)
- line 73: 12 (`closeChannelSidebar`)
- line 74: 13 (`SCROLLTO_PRESENT`)
- line 85: Ctrl+Q (Linux), Alt+F4 (Windows), Cmd+Q (macOS) (File > Exit / Quit: `app.quit()`)
- line 86: Ctrl+, (File > Options)
- line 93: E (Edit (own message))
- line 94: Backspace (Delete (own message, with confirm; Shift skips it))
- line 95: P (Pin)
- line 96: + (Add reaction)
- line 97: R (Reply)
- line 98: F (Forward)
- line 99: S (Speak the message (text to speech))
- line 100: Ctrl+C (Copy text)
- line 101: Alt+Enter (Mark unread)
- line 102: Esc (Focus the composer)
- line 107: Ctrl+Shift+H, F1 (Get help (opens support site))
- line 108: Ctrl+F, Ctrl+Shift+F (Search)
- line 109: F11 (Toggle full screen)
- line 110: Ctrl+ / Ctrl- / Ctrl+0 (Zoom in / out / reset (50–200 %))
- line 111: Shift+F10 (Open context menu (focused message))
- line 113: H H Right N K (Easter egg)
