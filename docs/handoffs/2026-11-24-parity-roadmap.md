# Project Phoenix — remaining work for high-fidelity parity

Date: 2026-11-24. This is a working roadmap, not a completion claim. Read with `docs/PARITY_WORKFLOW.md` and `CONTRIBUTING.md`.

## What “perfect” can mean

There is no single timeless Discord interface: routes, account entitlements, experiments, permissions, locale, theme, viewport, density, and server data change the visible result. The actionable target is exact behavior and appearance for an explicitly supported set of routes/states, with documented exceptions. The route-stub inventory in `docs/PARITY.md` is not itself a promise to implement every private/internal endpoint; map each needed endpoint to a user-visible flow and its side effects first.

## Current verified checkpoint

- Soundboard static message mentions are committed in `0ca521b0` on `wt/codex`. `cargo test -p phoenix-api --lib`: 82 passed, 1 ignored. `cargo test -p phoenix-app --lib`: 213 passed, 2 ignored. This verifies compilation and unit behavior on that branch, not current `origin/main` and not visual parity.
- The live comparison fixes for masked links/grouping/polls/spoiler and the nameplate edge are in `origin/main` through `0c123215`; this specific worktree branch predates them.
- Branch state is a material integration risk: `wt/codex` is 18 commits ahead and 212 behind `origin/main`, with merge base `e6f3b7a`. `wt/codex` is based on local `main` `35214e74`. The clean integration worktree is `/home/yohan/discord-phoenix-wt/_int` at `0c123215`. Do not merge the whole stale branch; port only reviewed, needed topic commits and rerun tests there.
- README already has the exact bold/underlined provisional screenshot warning and one development screenshot. Existing screenshots and any untracked `real.png` are preserved; do not inspect/publish a real-account capture unless its contents have been reviewed and sanitized.

## Highest-impact confirmed gaps from current parity tables

1. **User-facing pages and journeys**: Nitro (`/store`) and Shop (`/shop`) remain stub overlays in `docs/parity/home.md`.
2. **Voice and Soundboard**: picker/popout and playback are not implemented/verified; `Ctrl+Shift+B` still opens a placeholder. A voice-message recording shortcut is also a placeholder. Keep all voice mutations out of account tests; use fixtures or explicit test accounts.
3. **Forum behavior**: post follow/reactions, opening arbitrary post URLs, thread sidebar toolbar, and parts of the follow modal remain missing or unmeasured (`docs/parity/forum.md`).
4. **Picker defect**: trending GIF artwork is blank on real data; cause remains unknown (`docs/parity/pickers.md`). Reproduce with sanitized fixture data and trace image URL/format before changing code.
5. **Settings that merely save**: `docs/parity/settings-wiring.md` marks many prefs as stored with no effect, including streamer mode, high contrast, reduced/system motion sync, startup, hardware acceleration, sticker animation, alt text, legacy input, unread badge, favorite servers, TTS and cross-DM search. Consent and email settings are separate account mutations and need explicit effects/scope.
6. **Visual coverage**: remaining ⚠/❌ rows in `docs/parity/` include unmeasured interaction states, themes, menus, empty/error/loading states and real-data comparisons. A CSS match is not enough to close a row: compare the actual rendered flow at equal dimensions, locale, theme, zoom and density, including hover/focus/pressed/selected and narrow/wide thresholds.
7. **Functional validation**: tests cover only selected pure logic and mock flows. Continue checking live read-only API data, reconnect/error cases, permissions, pagination, and user-visible behavior; distinguish test-fixture proof from real client proof.

## Work order

1. Reconcile the validated Soundboard topic onto current `origin/main`, preserving its existing Soundboard model/API types and resolving only local overlap. Build once, then run the affected tests.
2. Reproduce the trending GIF failure with safe fixture data and close that concrete visible bug.
3. Implement the missing, non-sensitive UI flows by priority: forum read/open/follow UI, then Nitro/Shop browse-only views. Keep purchases and account settings out of scope.
4. Turn stored no-op preferences into observable local behavior; separate those from server-synced/account-consent writes and cover mutations with a mock backend.
5. Decide whether real voice playback/recording is in the supported product scope. If yes, isolate voice transport, permission states, device selection, reconnection, and explicit user activation into its own auditable milestone.
6. Run a route-by-route visual sweep across the agreed viewport/theme/locale/state matrix. Use safe screenshots; publish only synthetic/sanitized images and retain the provisional warning.
7. For every parity-table row, store implementation reference, evidence kind, tested commit, and remaining state. Treat unknown data and unobserved states as ⚠, never as ✅.

## Resource and safety guardrails

- One integration/build process at a time; shared target on `/mnt/windata/project-phoenix/target`, one job where practical, low priority. Recent test run used that target, leaving `/home` at 7.2 GB free and `/mnt/windata` at 489 GB free.
- Keep official-account comparisons read-only. CDP screenshot only; no DOM/ARIA dumps, no sent messages/reactions/follows/votes, no calls, playback, settings writes, or purchases.
- Back up the active refs and working patch to `/mnt/windata/project-phoenix/backups/` before substantial edits. Do not push or publish without request.
