# Voice message player ticker (2026-12-10)

Track from `2026-12-10-idle.md` ("Voice message player: same 16 ms `refresh_windows` ticker as video had, only during playback").

| | before | after |
|---|---|---|
| redraw per tick while a voice message or audio attachment plays, records or animates | `cx.refresh_windows()`: every window redrawn, every cached view re-rendered, 60 times per second | `cx.notify(view)` for the views that painted a player, the composer draft bar or the draft modal since the last tick; cached views elsewhere (sidebar, member list, other regions) are reused |
| player not painted anywhere since the last tick | full refresh | full refresh (unchanged, so a player that appears is never left stale) |

How: `voice_message::view_tracker()` is a zero-size absolute canvas at the end of `player` and `attachment_controls` that records `window.current_view()` when it paints; `voice_msg_view::bar` and `draft_modal` record their own view. `tick` drains the set each time, so a view that stops drawing a player stops being notified.

Pixels: unchanged by construction, the notified views are the ones that draw the voice state, and every other view keeps its last frame, which did not depend on that state.
