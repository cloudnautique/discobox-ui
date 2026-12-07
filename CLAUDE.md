# Working on Discobox with Rune

[The SwiftUI app](https://github.com/cloudnautique/discobox-ui/tree/swift) is the basis of the
[behavior reference](docs/UX-SPEC.md). Follow the reference and keep its UI copy
verbatim. Pick work from [the parity table](docs/PARITY.md) and update the
corresponding row when a slice moves.

## Never touch real boxes while testing

Reads against a real server are fine: inventory, execs, `/screen`. Anything that
changes a box is tested only with `--demo` or a headless scene. That includes
start, stop, archive, purge, rename, new or close shell, approvals, and
**terminal attach**, because an attach starts a stopped box and keeps a running
one awake.

## Conventions

- State and logic live in `src/app.rs`, and views in `src/ui/` stay pure.
  - Views are moving to TSX in `psycho/` ([how](docs/PSYCHOSCRIPT.md)). A scripted view gets a
    typed model from `src/ui/psycho/<view>.rs` and asks for changes only through `Action`.
    Port views one PR at a time: pixel parity (`parity_*` tests) gates the move, and the same
    PR deletes the Rust view, keeping accessibility (`scene_*`) and behaviour tests. Terminal,
    file tables, editors and text input, drag and drop, popups and key routing stay in Rust,
    as host nodes when a script needs them.
  - Unit-test new behaviour in `app.rs`, with a demo `State` and inline jobs (see its tests).
  - Add a `--snap` scene in `src/main.rs` for each new screen and inspect the PNG under `target/snapshots/`.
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
npx -p typescript@5.9.3 tsc -p psycho   # after cargo test, which regenerates psycho/model.ts
```

Use one commit per coherent slice, and say in its message what a user can now do.
