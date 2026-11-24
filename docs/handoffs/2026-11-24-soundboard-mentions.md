# Handoff — Soundboard mentions in chat

## Scope

Implement only the static rendering of Discord's inline Soundboard token in message content. Do not trigger playback, join voice, send messages, or change account/server settings. Work against synthetic fixtures until a safe, visible live example is available.

## Evidence and implementation

- The official local client bundle parser recognizes `<sound:guildId:soundId>` as a Soundboard AST node.
- Its message renderer prefers the message's `soundboard_sounds` metadata; the renderer can fall back to the global Soundboard store. A known sound displays optional emoji and its name. The click path needs channel/voice context and starts playback. An unresolved mention has a separate “Unknown” presentation in one renderer.
- API message model now decodes message-local sound metadata (`sound_id`, `guild_id`, `name`, `emoji_id`, `emoji_name`), and backend conversion carries it into the app model; extra sound fields are ignored by Serde's default behavior.
- Markdown resolves known mentions to their name and optional textual emoji. Unknown tokens remain literal. Both regular message rendering and background history-page rendering are wired. Custom emoji image resolution is not implemented in this slice.
- `mock_showcase.rs` has one synthetic “Synth chime” fixture.
- Styling currently reuses the mention foreground/background and medium weight as a provisional chip. No exact padding, radius, hover, focus, or click styling has been observed. No playback action is connected.

## Next steps

1. Port this one topic onto the current `origin/main` before further integration. This commit is on `wt/codex`, based on local `main` at `35214e74`; `wt/codex` has 18 commits absent from and is 212 commits behind `origin/main` at `0c123215`, with merge base `e6f3b7a`. Do not merge the whole stale branch; inspect overlaps and transplant only the Soundboard slice.
2. Add backend-conversion coverage and a guild-mismatch case. Current tests cover API metadata/default/null and markdown resolution only.
3. Render the synthetic showcase and compare only if the official reference can show a synthetic/safe mention without exposing private account content. Use screenshot-only CDP; do not dump DOM/ARIA/text or persist account screenshots.
4. Measure width changes and hover/focus styling on a safe fixture. Keep this row ⚠ until measured. Custom emoji asset rendering and click playback remain unimplemented; playback needs a separate voice-context task and must not be inferred from this static-render test.
5. Update README/changelog only with inspected synthetic screenshots. Add the required warning: **<u>CES CAPTURES NE SONT PAS LES VERSIONS DÉFINITIVES.</u>** The existing README already contains the warning and one historical development screenshot.
6. Keep dated backups before substantial edits. Commits are local; do not push without a request.

## Current validation status

Validated on `wt/codex` at `0ca521b0` using the shared target on `/mnt/windata` and one Cargo job: `cargo test -p phoenix-api --lib` passed (82 passed, 1 ignored); `cargo test -p phoenix-app --lib` passed (213 passed, 2 ignored), including both Soundboard markdown tests. `git diff --check` was clean before the checkpoint commit. This does not prove visual parity or validate the branch on current `origin/main`. `/home` had 7.2 GB free and `/mnt/windata` 489 GB free after testing. The untracked `real.png` is deliberately untouched; treat it as potentially private. The pre-existing three untracked PNGs under `docs/screenshots/` are already in commit `0ca521b0` and must be preserved.
