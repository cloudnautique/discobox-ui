# Working on the Rune port (rune/)

This is a port of the SwiftUI app in this repo (`../Sources`) to Rune. Behaviour comes
from `docs/UX-SPEC.md`, whose `D/` and `C/` paths are `../Sources/DiscoboxDesktop/` and
`../Sources/DiscoboxCore/`. Reproduce what they say rather than inventing it, and keep the UI copy verbatim. Pick
work from `docs/PARITY.md` and update its row when a slice moves.

## Never touch real boxes while testing

Reads against a real server are fine: inventory, execs, `/screen`. Anything that
changes a box is tested only with `--demo` or a headless scene. That includes
start, stop, archive, purge, rename, new or close shell, approvals, and
**terminal attach**, because an attach starts a stopped box and keeps a running
one awake.

## Conventions

- State and logic live in `src/app.rs`, and views in `src/ui/` stay pure.
  - Unit-test new behaviour in `app.rs`, with a demo `State` and inline jobs (see its tests).
  - Add a `--snap` scene in `main.rs` for each new screen, and look at the PNG.
- Talk to the server only from worker threads, through `Jobs`. Results come back
  as `Msg` and are applied in `State::apply`. Each result carries the host's
  generation, and a stale one is dropped.
- Routes go in `src/client/api.rs`, named after discobox-ui's companion operations.
  Prefer the canonical `/agent/` routes and keep the `/api/` alias as the legacy fallback.
- Keys and chords are platform-aware. ⌘ on macOS is Ctrl elsewhere, and an app
  shortcut that would clash with a terminal becomes Ctrl+Shift (§7).
- Preferences keep discobox-ui's key names (`src/prefs.rs`).

## Before committing

```sh
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
```

Use one commit per coherent slice, and say in its message what a user can now do.
