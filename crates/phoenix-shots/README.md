# phoenix-shots

Offscreen render, probe, benchmark and automation tools built on top of `phoenix-app`. Nothing here ships in the client.

## Contents

`examples/`, plus `src/lib.rs` with `isolate_prefs()` (examples start from an isolated config dir, see docs/examples.md). Main tools: `real_shots` (real account renders for parity compares), `views` and the other `*_shots` (demo renders), `call_view`, `frames`, `screenshot`, `bench`, `automation_host` and `phoenix-mcp` (MCP automation server, see [docs/MCP.md](../../docs/MCP.md)), plus `*_probe` checks. Shared helpers live in `examples/common/` and are pulled in with `#[path]`. `tests/main/app_events.rs` runs whole-app event tests (resync, voice state and voice gateway roster) against `PhoenixApp` with the mock backend, in a sandboxed config dir.

## Dependencies

- Uses: `phoenix-app`, `phoenix-api`, `phoenix-voice` (dev-dependencies, examples only).
- Used by: nothing. The integrator, `scripts/compare`, `scripts/bench` and the render agents run its binaries.

## Testing

Build an example with `cargo build -p phoenix-shots --example real_shots`. Binaries land in `target/debug/examples/`, as before the move out of `phoenix-app`.


Run the app event tests with `cargo test -p phoenix-shots --test main app_events`.
## Owner zone

Tooling. Architecture overview: [docs/ARCHITECTURE.md](../../docs/ARCHITECTURE.md).
