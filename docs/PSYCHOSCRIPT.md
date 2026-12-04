# Views in PsychoScript (TSX)

Views are moving from Rust (`src/ui/`) to TSX scripts in `psycho/`, run by Rune's
rune-psychoscript engine. The decision and its measurements are in the PsychoScript spike report
(`PSYCHOSCRIPT-SPIKE.md`, 2026-12-03). This page covers how the foundation works, how to port a
view, and what has moved so far.

## How it fits together

```
Rust model types (src/ui/psycho/<view>.rs)
  ├─ serde Serialize ──► Data::from_json ──► the JS object passed to <view>(view, model)
  ├─ ts-rs (tests) ────► psycho/model.ts ───► tsc -p psycho checks the .tsx files
  └─ serde Deserialize ◄─ Action::decode ◄─── dispatch({ type: "…", … }) from "@app"
```

- **Rust keeps state and logic.** A scripted view gets a typed snapshot of what it shows and
  lays it out. It never holds a reference into `State`.
- **Requests are an allowlist.** `dispatch` decodes into `Action` (`src/ui/psycho/model.rs`) or
  throws a `TypeError`. The view's `apply` runs it in the same transaction and checks again
  whatever the view disables: a script's `disabled` is presentation, not permission. Anything
  security-relevant is derived in Rust, not taken from the script: `openPort` names a port, and
  the URL scheme comes from that port's forward.
- **One script, many views.** `psycho/init.tsx` exports each view. `VIEWS` in
  `src/ui/psycho/mod.rs` lists them, and they are pinned whenever the script starts or reloads.
  `PsychoUi::render(name, &model, palette)` draws one, memoized on the model's hash, the script
  version and the appearance.
- **Host nodes** are Rust widgets that scripts place as JSX tags: `icon`, `spinner`,
  `wrapAnywhere`, `segmented` and `usageResize` today. `segmented` is the Rust radio group
  (`widgets::segmented_with`), because `@rune/ui` has no `radiogroup` role or `checked` prop.
  The terminal, file tables, editors and text input, drag and drop, popups
  and key routing stay in Rust. A scripted view that needs one of them gets it as a host node.
  Popups open from `apply` (for example `PortMenu`).

## Release builds and hot reload

- `build.rs` embeds every `.ts`/`.tsx` file under `psycho/` (not `.d.ts`). Release binaries run
  only these copies: no disk path, environment variable or watcher.
- `cargo run --features psycho-dev -- --demo` reads `psycho/` from disk (or
  `DISCOBOX_PSYCHO_DIR`) and reloads on save. A broken save keeps the running view and logs the
  error. The feature is a `compile_error!` in release builds.

## Checks

| Check | Where |
| --- | --- |
| `psycho/model.ts` matches the Rust types | `cargo test` regenerates it (ts-rs); CI fails on `git diff` |
| Scripts type-check against it | `npx -p typescript@5.9.3 tsc -p psycho` (CI `scripts` job) |
| `psycho/rune.d.ts` (hand-written) matches the engine | `rune_types_match_the_engine`: every declared prop is one rune-psychoscript reads, and host nodes accept exactly their declared props |
| Unknown props fail | strict props in debug and CI builds |
| Parity with the Rust view | `parity_*` tests: the whole window rendered offscreen twice (Rust view, then script) on a headless GPU must match byte for byte, and so must the accessibility trees (`a11y_json`: roles, labels, keys, states, actions, rects), except each node's internal path (`A11Y_IGNORED` in `src/ui/parity.rs`). On failure, `target/snapshots/parity/<scene>-{rust,script,diff}.png` or `<scene>-{rust,script}.a11y.json` |
| The embedded copy is the tree | `embedded_scripts_are_the_tree` |

Parity needs a GPU adapter: lavapipe on Linux CI (`mesa-vulkan-drivers`), Metal on macOS.
CI installs lavapipe with `.github/scripts/install-mesa.sh` from a package cache keyed by the
Mesa version, retrying a stalled mirror with backoff.
Without one the tests fail unless `RUNE_ALLOW_NO_GPU=1` is set (the Windows runner does that).

## Porting a view

1. Add the model types and a `model(s, …)` builder in `src/ui/psycho/<view>.rs`, deriving
   `Serialize` + `Hash` and `ts_rs::TS` under `cfg_attr(test, …)` with
   `export_to = "../psycho/model.ts"`. Add its requests to `Action` and an `apply` that
   re-checks them.
2. Write `psycho/<view>/view.tsx`, export it from `psycho/init.tsx` and add it to `VIEWS`. Keep
   UI copy verbatim from the Rust view.
3. Route the call site through `s.psycho.render(…)`. Keep the Rust view behind
   `#[cfg(test)]` as the parity oracle, drawn when `ui::parity::rust_oracle()` is set.
4. Add `parity_<view>_*` tests for each state the view has (light and dark, empty, error,
   busy) and make them pass. Add `--snap` scenes for the states that lack one.
5. Run `cargo test` (regenerates `model.ts`), then `tsc -p psycho`. Commit `model.ts`.
6. After the port is on main with parity green, a follow-up removes the Rust view and its
   parity tests.

## Status

Order from the spike report: read-mostly views first.

| View | Script | Status |
| --- | --- | --- |
| Inspector (Services, Box, Tags) | `psycho/inspector/` | 🟡 Scripted, at pixel and accessibility parity in 14 scenes (light and dark; Services read, finding with errors, Open enabled, desktop opening, no ports, empty, a service problem; Box and Tags for running, stopped and failed boxes). The Rust view remains as the test oracle; removing it is next. |
| Usage shelf | `psycho/usage/` | 🟡 Scripted, at pixel and accessibility parity in 7 scenes. The resize handle stays a Rust host node (`usageResize`), and the Details sheet stays Rust. The Rust shelf remains as the test oracle. |
| Task rail cards | — | ⬜ |
| Settings pages | — | ⬜ |
| Sidebar rows (`virtualList`) | — | ⬜ |

## Rune gaps we work around

From the spike report, §8, still open at Rune `e644685`:

- No `wrapAnywhere` text prop: the `wrapAnywhere` host node.
- No `.d.ts` for `@rune/ui`: `psycho/rune.d.ts`, checked by `rune_types_match_the_engine`.
- JSX spread (`<text {...CAPTION}>`) misses the frozen-style fast path. This is acceptable at
  the inspector's size, and memoization keeps rebuilds rare.
- serde_json `preserve_order` is enabled by rune-psychoscript, so `serde_json::Map` keeps
  insertion order throughout the app. Now that the engine is always built, there is one
  behaviour rather than two.
