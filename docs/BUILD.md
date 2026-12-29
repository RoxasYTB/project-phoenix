# Building without freezing the PC

Dev machine: i7-6700K (4 cores / 8 threads), 31 GB of RAM, `/home` on an SSD (bfq), almost full.

## Rule

Every heavy build goes through `phoenix-nice`, directly or through the `cargo` shim.
It can then use all 8 threads without causing micro-freezes in other apps.

- `~/.local/bin/phoenix-nice CMD…` runs the command in a systemd user scope:
  - `CPUWeight=idle` (cgroup `cpu.idle=1`) and `chrt -i 0` (SCHED_IDLE): the kernel only gives the build the CPU nobody else wants. A normal app that wakes up always goes first;
  - `ionice -c3`: the build's disk accesses come after everything else (bfq on `/home`);
  - `MemoryHigh=12G`, `MemoryMax=18G`, `MemorySwapMax=2G`: above 12 GB the build is slowed down, instead of pushing the browser or Discord into swap;
  - `CARGO_BUILD_JOBS=8` by default.
- `~/.local/bin/cargo` is a shim placed before `~/.cargo/bin` in the PATH. It routes `build`, `check`, `clippy`, `test`, `bench`, `rustc` and `doc` through `phoenix-nice`. `cargo run` and the other subcommands keep normal priority, so the launched app stays smooth.
- `phoenix-integrate`, the only shared build worker, uses `phoenix-nice` with 8 jobs (it used 4 with `nice 19`).

## Measurement (2026-11-24)

We measured the wake-up delay of a normal thread sleeping 5 ms in a loop (what a UI thread feels).

| Situation | p99 | p99.9 | max | wake-ups > 16 ms |
|---|---|---|---|---|
| No build | 1.16 ms | 4.80 ms | 14.0 ms | 0 |
| During `cargo test -p phoenix-app --no-run` (8 jobs, idle) | 0.75 ms | 2.90 ms | 4.99 ms | 0 |

That rebuild of `phoenix-app` after a `touch` took 30 s.

## Running agents in parallel

- Agents work in parallel, each in its own worktree (editing, CDP, docs, screenshots).
- Builds go through a single queue: `phoenix-submit`, then `phoenix-integrate`, which builds the batch once. A single shared `target/` is required because `/home` only has ~3 GB free.
- Two builds at once on the same `target/` block each other (Cargo lock) and double the RAM. There is nothing to gain from running several: one 8-job idle build is faster.
- If an agent really has to build outside the queue, it uses `flock /tmp/phoenix-build.lock` and the shim (`cargo …`), never `~/.cargo/bin/cargo` directly.

Set `PHX_NO_UPDATE_CHECK=1` to skip the GitHub update check entirely (local builds and QA scripts).

## Tests isolated from the machine

All user paths go through a single entry point: `phoenix_api::paths` (re-exported in the app as `phoenix_app::paths`). No module reads `HOME`, `XDG_*`, `APPDATA` or `LOCALAPPDATA` by itself anymore.

- `config_dir()`: `settings.json`, `voice.json`, `voice-hidden-names.txt`, `navigation.txt`, `menu-pins.txt`, `expressions.json`, `sidebar_width`.
- `cache_dir()`: `icons/`, `fonts/`, `sounds/`, `session/`, `messages/`, `media/`, `web-client/` (public files of the web client, downloaded when no installed Discord provides them), `build_info.json`.
- `home()` and `env_dir()`: discovery of the Discord client (`Cache_Data` cache, `build_info`, tray icons), autostart and the Downloads folder.

Sandbox mode: it is on by default in `cargo test` (`cfg(test)` in both crates, armed before `main` in the `phoenix-app` test binary). It also turns on when `PHOENIX_DATA_DIR` is set, or through a call to `paths::sandbox()`. In this mode:
- each test thread gets its own `phoenix-sandbox-<pid>-<n>` folder, under `PHOENIX_DATA_DIR` or the temp folder. That folder acts as `HOME` and is deleted when the thread ends;
- `HOME`, `XDG_*`, `APPDATA`, `PHOENIX_AUTOSTART_DIR` and `PHOENIX_TTS_SINK` are ignored;
- the keyring is never opened: `load` returns `None`, `save` fails, `clear` does nothing;
- no `fc-match` (it would read `~/.config/fontconfig`), no `spd-say`, no speech synthesis. Discord icons, fonts and sounds fall back to their built-in defaults, since the Discord cache cannot be found and nothing is downloaded (only the app allows the web client download, never the demo, the tests or offline mode);
- in tests, `PHOENIX_LOCALE` is ignored: the interface stays in English.

Outside this mode the app behaves the same. One difference: a relative or empty `XDG_CONFIG_HOME`/`XDG_CACHE_HOME` is now ignored, as the XDG spec requires (it used to create files relative to the current folder).

## Shared compiler cache across worktrees (2026-12-02)

Every agent has its own worktree, so the same crate used to be compiled again for each path.
The local check (`phoenix-check`, outside the repo) and the integrator now compile through
[sccache](https://github.com/mozilla/sccache) 0.20.1 (official musl binary, sha256 checked).

- Cache: `/opt/phx-slots/sccache` (ext4 on `/`), capped at 3 GiB. A full `phoenix-chat-ui`
  dependency graph takes about 180 MiB, because check and clippy only store `.rmeta` files.
- `SCCACHE_BASEDIRS` lists every worktree, so paths are hashed relative to the worktree root.
  Without it, the hit rate between two worktrees is 0 %. With it, the same crate hits.
  The server reads this variable at startup. `phoenix-sccache` restarts it when a check runs
  from a worktree it does not know yet.
- Two servers share the cache: agent checks use port 4226, run as the `phx-sccache-agents`
  unit in `phoenix-agents.slice` (idle CPU and IO, so its rustc processes stay under the
  agents' quota), and the integrator uses port 4227, inside its own service cgroup.
- Agent checks use the integrator's settings (`CARGO_PROFILE_DEV_DEBUG=0`,
  `CARGO_PROFILE_TEST_DEBUG=0`, mold linker), so their artifacts hash the same way.
- `CARGO_INCREMENTAL=0` is required (sccache does not cache incremental builds).
  mold only links, so it does not affect the cache. Build scripts and binaries are linked and
  are not cached.
- The blanket `touch` of every `lib.rs` is gone. The slot records the git tree id of each
  crate (`.crate-trees`, uncommitted changes included). Only the crates whose content changed
  since the slot's last build are touched. Unchanged crates stay fresh, so cargo does not
  even call rustc for them.

Measurement, `phoenix-check cargo clippy -p phoenix-chat-ui -- -D warnings`, alternating
between two worktrees at the same commit:

| Run | Before | After |
| --- | --- | --- |
| Other worktree, warm slot | 50 to 73 s (23 crates re-checked) | 11 s (0 rustc calls) |
| Cold slot, warm cache | full rebuild (17 min cold) | 674 of 674 hits (100 %) |

The first run after the switch is cold (1043 s, 674 misses) because the profile settings changed.

`clippy --all-targets -p phoenix-chat-ui` alone fails with missing `gpui::TestAppContext`: the
`test-support` feature only comes from feature unification with other crates. Add it to
that crate's gpui dev-dependency, or pass the dependent crates as well.

Not adopted: line-tables-only debug info (debug is already 0 for checks), split-debuginfo, and
codegen-units (no codegen in check or clippy). Reading the integrator's target and
cargo-hakari were not needed: the shared cache already covers third-party crates.
