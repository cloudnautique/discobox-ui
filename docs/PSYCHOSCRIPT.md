# Views in PsychoScript (TSX)

Views are moving from Rust (`src/ui/`) to TSX scripts in `psycho/`, run by Rune's
rune-psychoscript engine. The decision and its measurements are in the PsychoScript spike report
(`PSYCHOSCRIPT-SPIKE.md`, 2026-12-03). This page covers how the foundation works, how to port a
view, and what has moved so far.

## How it fits together

```
Rust model types (src/ui/psycho/<view>.rs)
  ├─ serde Serialize ──► Data::from_json ──► the JS object passed to <view>(view, model)
  ├─ ts-rs (tests) ────► psycho/model/*.ts ─► tsc -p psycho checks the .tsx files
  └─ serde Deserialize ◄─ RootAction::decode ◄ send.<area>({ op: "…", … }) from psycho/send.ts
```

- **Rust keeps state and logic.** A scripted view gets a typed snapshot of what it shows and
  lays it out. It never holds a reference into `State`.
- **Requests are an allowlist.** `dispatch` decodes into the window's root action (`Action`, or
  `SettingsAction` for the Settings and harness windows; `src/ui/psycho/action.rs`) or throws a
  `TypeError`. The area's `apply` runs it in the same transaction and checks again
  whatever the view disables: a script's `disabled` is presentation, not permission. Anything
  security-relevant is derived in Rust, not taken from the script: `openPort` names a port, and
  the URL scheme comes from that port's forward.
- **One script, many views.** `psycho/init.tsx` exports each view. `VIEWS` in
  `src/ui/psycho/mod.rs` lists them, and they are pinned whenever the script starts or reloads.
  `PsychoUi::render(name, &model, palette)` draws one, memoized on the model's hash, the script
  version and the appearance.
- **Host nodes** are Rust widgets that scripts place as JSX tags: `icon`, `spinner`,
  `wrapAnywhere`, `segmented`, `usageResize`, `statusLight`, `semantics` and `contextMenu` today.
  `semantics` sets what `@rune/ui` can't on its one child (the `option` role, `checked`,
  `expanded`), and `contextMenu` opens a Rust menu (the box menu) on a right click. `segmented` is the Rust radio group
  (`widgets::segmented_with`), because `@rune/ui` has no `radiogroup` role or `checked` prop.
  The terminal, file tables, editors and text input, drag and drop, popups
  and key routing stay in Rust. A scripted view that needs one of them gets it as a host node.
  Popups open from `apply` (for example `PortMenu`).

## Release builds and hot reload

- `build.rs` embeds every `.ts`/`.tsx` file under `psycho/` (not `.d.ts`). Release binaries run
  only these copies: no disk path, environment variable or watcher.
- `cargo run --features psycho-dev -- --demo` reads `psycho/` from disk and reloads on save. A
  broken save keeps the running view and logs the error. The folder is `--psycho-dir`, then
  `DISCOBOX_PSYCHO_DIR`, then (debug builds only) the source tree's `psycho/`.
- An optimised build refuses `psycho-dev` (`compile_error!`) unless it is the separate Discobox
  Dev app (`--features dev-app`, below). CI checks every PR's app binary and every release
  binary for the reloader, and lints the `dev-app` build so it keeps compiling.

## Discobox Dev: edit the views with only Node

Discobox Dev is a separate macOS app: an optimised build of Discobox that loads the TSX views
from your checkout and reloads them when you save. It has its own name and bundle id
(`ai.discobox.Rune.dev`), so it never replaces Discobox, and it doesn't claim `discobox://`
links. Nothing builds it automatically.

**Build it.** In GitHub, go to Actions › **Discobox Dev** › **Run workflow** and enter a branch,
tag or commit (`main` by default). Or, from a terminal:

```sh
gh workflow run dev-build.yml -f ref=main
```

A maintainer can also push a `dev-v*` tag on a commit on main (`git tag dev-v1 && git push
origin dev-v1`); tags elsewhere fail. Expect up to about 25 minutes for a cold build; later runs
reuse the cache and are faster.

**Download it.** Open the run and download `discobox-dev-macos-arm64-<commit>.zip` under
Artifacts (kept 30 days), or:

```sh
gh run download --repo cloudnautique/discobox-ui -n discobox-dev-macos-arm64-<commit>
```

**Open it.** The app is signed ad hoc only: no Developer ID or notarization credentials are
set up for this workflow. A copy downloaded through a browser is quarantined, so macOS refuses
the first launch. Clear it once:

```sh
xattr -dr com.apple.quarantine "Discobox Dev.app"
```

or Control-click the app and choose Open (on recent macOS: try once, then System Settings ›
Privacy & Security › Open Anyway). The zip's `README.txt` says the same.

**Run it against your checkout.**

```sh
"Discobox Dev.app/Contents/MacOS/discobox" --psycho-dir ~/src/discobox-ui/psycho
# add --demo to work against built-in sample data instead of a server
```

Edit `psycho/**/*.tsx` and save: the window redraws in a few milliseconds and keeps its state.
A save that doesn't compile keeps the last working view and logs the error to the terminal.
Started without `--psycho-dir`, it runs its built-in scripts and says so under the sidebar.

**Type-check with only Node.** `psycho/model/` (the Rust types, one file per area, re-exported by `psycho/model.ts`) and `psycho/rune.d.ts` are
committed, so your editor gets types and completion from them, and:

```sh
npx -p typescript@5.9.3 tsc -p psycho
```

**Keep the build and your checkout together.** The build compares your folder's
`psycho/model.ts` and `psycho/model/` with the ones it was built from, at start and after every reload. When they
differ it says "This build doesn’t match your scripts…" under the sidebar, with both hashes.
Your scripts may then use fields this build doesn't send. Build Discobox Dev for your commit.

**What still needs Rust.** A script sees only the model Rust sends and can only ask for the
`Action`s Rust accepts. New data, a new action or a new host node is a Rust change: someone with
the toolchain makes it, regenerates `psycho/model/` with `cargo test`, and then a new Discobox Dev
build has it. Push a branch with your TSX changes and CI runs the Rust side (parity, bindings,
build). Once a view is in TSX its Rust version is gone, so a visual change needs no Rust change;
the `scene_*` tests check what the view says and offers, not how it looks.

**Trust.** Discobox Dev runs whatever scripts are in the folder you point it at. A script can
only ask for the allowlisted `Action`s, which Rust checks again, but treat it as a developer tool
and don't hand it to users.

## Checks

| Check | Where |
| --- | --- |
| `psycho/model/*.ts` match the Rust types | `cargo test` regenerates them (ts-rs) and `generated_types_are_current` fails if they had to change, so a run after changing a type fails once; CI also fails on `git diff` |
| Scripts type-check against it | `npx -p typescript@5.9.3 tsc -p psycho` (CI `scripts` job) |
| `psycho/rune.d.ts` (hand-written) matches the engine | `rune_types_match_the_engine`: every declared prop is one rune-psychoscript reads, and host nodes accept exactly their declared props |
| Unknown props fail | strict props in debug and CI builds |
| What a scripted view says and offers | `scene_*` tests in `src/ui/psycho/tests.rs`: the window's accessibility tree for each state (no GPU), plus behaviour tests that press its controls |
| Parity with the Rust view, in the PR that moves a view | `parity_*` tests: the whole window rendered offscreen twice (Rust view, then script) on a headless GPU must match byte for byte, and so must the accessibility trees (`a11y_json`: roles, labels, keys, states, actions, rects), except each node's internal path (`A11Y_IGNORED` in `src/ui/parity.rs`). On failure, `target/snapshots/parity/<scene>-{rust,script,diff}.png` or `<scene>-{rust,script}.a11y.json` |
| The embedded copy is the tree | `embedded_scripts_are_the_tree` |
| No reloader in the app | CI `build` (Linux, every PR) and `package` (release binaries) grep the binary for the reloader; `lint` also runs clippy with `--features dev-app` |

Parity tests live only in the PR that moves a view. They need a GPU adapter: lavapipe on Linux CI (`mesa-vulkan-drivers`), Metal on macOS.
CI installs lavapipe with `.github/scripts/install-mesa.sh` from a package cache keyed by the
Mesa version, retrying a stalled mirror with backoff.
Without one the tests fail unless `RUNE_ALLOW_NO_GPU=1` is set (the Windows runner does that).

## Area models and actions (design)

Per-view models made every UI change a Rust change too: a view that wanted one more field, or
one more button, needed a new model field or `Action`. From here on the boundary is cut by
**area**, not by view, and each area sends everything a UI could reasonably show and accepts
everything the app can do there. A view picks what it uses, so most UI changes are TSX only.

**Areas.** One Rust module per area in `src/ui/psycho/` (`boxes.rs`, `connections.rs`, …), each with a
model type and its actions:

| Area | Model (what any view may show) | Actions (what any view may ask) |
| --- | --- | --- |
| `boxes` | Every visible box: key, title, description, lifecycle and its title, indicator (state, working, attention), repository, branch, harness, tags, parent and depth, computer, pending action, error, maintenance flags, which actions are available; the sidebar's rows (sections, groups, boxes) after search, filter, grouping and scope; selection; counts; the inbox's families by work state; search text and filters | select (with modifiers), open the box menu (the Rust popup), box action by id (`start`, `stop`, …), toggle a group or an inbox section, set filter, grouping, scope, tag filters, select all |
| `services` | The selected box's services, forwards (port, protocol, address, desktop, can open), declared but missing ports, finding and read errors, desktop opening | refresh, reconnect, open desktop, open port, port menu, copy address (today's inspector actions) |
| `approvals` | Pending approvals with their box, kind, summary and age; per-box counts | open the Needs you page, review one approval; *Allow once* and *Deny* on a card |
| `usage` | Computers with readings, windows, ages, delays (today's shelf model) | toggle, open details |
| `connections` | Computers: name, connection state and its colour role, error, hint, scope, whether boxes are loaded | connect, retry, disconnect, scope to one computer or all, open the computer menu |
| `settings` | The Settings window's pages and values (it has its own state, `settings::Settings`, and its own copy of the scripts) | set a preference (`SetPref` with a typed `Pref`, `SetTheme`), re-checked against what the page disables; test notification, restore normal refresh, open a page's Rust menu |

**Rules.**

- **Rust formats what needs the clock or the data's rules**: ages ("5 d ago"), counts, sizes,
  lifecycle titles, error text. Raw values come along (timestamps, numbers, enums) so a script
  can show them differently without a Rust change. Static UI copy lives in TSX.
- **Keys are stable ids**, `{ host, box }` for a box. Every action names its target by key, and
  `apply` looks it up again and checks it the same way the Rust UI did (`can_box_action`,
  `is_demo`, …). A key that no longer resolves is ignored.
- **Nothing irreversible runs straight from a script.** Purge and archive go through the
  existing Rust confirmation sheet (`box_action` already routes purge there); renames, text
  input and menus are Rust host nodes or popups. Approving and denying run in Rust: a script's
  press carries the key suffix its button was drawn with, and is refused once that has changed.
- **Each slot gets the areas it lists.** Rust renders a view with a small struct of the areas
  it may use (the sidebar: `boxes`, `connections`, `usage`). Adding an area to a slot is a
  one-line Rust change; anything inside an area is free. Area models are built once per state
  revision and shared by every slot that frame, so a broad model costs one build, and each
  view still rebuilds only when its areas' hashes change.
- **Each area owns its actions.** `<Area>Action` sits beside the area's model and the `apply`
  that matches every variant (no `_ =>` arm), tagged `op` with `deny_unknown_fields`. The root
  enum only names the areas, one root per window, so a Settings action can't decode in the main
  window. A script sends one with `send.<area>({ op: "…" })` (`sendSettings` in the Settings and
  harness windows), and tsc catches a misspelt request.
- **Tests per area**: each action's refusals (a key that doesn't resolve, an unavailable box
  action, the demo), and `scene_*` tests per view.

**Order.** One PR for the `boxes` and `connections` areas with the sidebar rows on them (a
`virtualList`), then `services` and `usage` folded into the area layout, then `settings` with its pages, then the New box sheet (its text inputs as host
nodes).

## Adding an action

1. Add the variant to its area's enum (`PoolAction` in `pool.rs`, or the feature's own, such as
   `GithubAction`). Without data it is an empty struct, `Close {}`: serde lets a unit variant
   ignore extra fields.
2. Handle it in that area's `apply`, which must compile without a catch-all arm. Name the target by
   key and check again what the view disables.
3. Run `cargo test` (regenerates the area's `psycho/model/<area>.ts`) and call `send.<area>({ op: "close" })` from the TSX.

Only a **new area** touches shared files: one line in `Action` or `SettingsAction` and one in its
`apply` (`src/ui/psycho/action.rs`), one sender in `psycho/send.ts`, and one
re-export in `psycho/model.ts`.

## Porting a view

1. Add the model types and a `model(s, …)` builder in `src/ui/psycho/<view>.rs`, deriving
   `Serialize` + `Hash` and `ts_rs::TS` under `cfg_attr(test, …)` with
   `export_to = "../psycho/model/<area>.ts"`. Add its requests as the
   area's action enum, with an `apply` that re-checks them (above).
2. Write `psycho/<view>/view.tsx`, export it from `psycho/init.tsx` and add it to `VIEWS`. Keep
   UI copy verbatim from the Rust view.
3. Route the call site through `s.psycho.render(…)`, with the Rust view drawn instead while
   `ui::parity::rust_oracle()` is set (tests only).
4. Add `parity_<view>_*` tests for each state the view has (light and dark, empty, error,
   busy) and make them pass. Add `--snap` scenes for the states that lack one.
5. In the same PR, once parity is green: delete the Rust view, the oracle branch and the
   `parity_*` tests, and keep `scene_*` tests (names and roles per state) and behaviour tests
   that press the view's controls. Pixel parity gates only the move; afterwards the script is
   free to change how the view looks.
6. Run `cargo test` (regenerates `psycho/model/`), then `tsc -p psycho`. Commit `psycho/model/`.

## Status

Order from the spike report: read-mostly views first.

| View | Script | Status |
| --- | --- | --- |
| Details and Services (the panel's sections) | `psycho/inspector/`, `psycho/panel/` | ✅ Scripted. The classic inspector view is removed; its models feed the panel. The services rail is `psycho/inspector/rail.tsx`. |
| Commands sheet | `psycho/commands/sheet.tsx` | ✅ Scripted (`commands.rs`). Moved at pixel and accessibility parity in 3 scenes; the Rust lists are removed. The sheet frame and its Done button (the default button) stay Rust. |
| Pool resources sheet | `psycho/pool/sheet.tsx` | ✅ Scripted. Moved at pixel and accessibility parity in 15 scenes (running and stopped boxes, a selected box, sorted, Stop and Clear Caches confirmations, busy, reading, no pools, error and notice, reconnected, outside the demo with an unplaced box; light and dark); the Rust view is removed. The modal sheet, the pool and sort menus, and the Network & Trust page (it edits text) stay Rust. |
| Settings window (all tabs, the tab bar, the connection editor, remove dialog and credential sheet) and harness window | `psycho/settings/` | ✅ Scripted on the `settings` area, in the Settings window's own script (`PsychoUi::start_settings`). Moved at pixel and accessibility parity in 15 scenes, dark and light; the Rust pages are removed. Switches are a Rust host node (`switch`). Text fields (Keybindings, the computer name) are Rust elements handed to the script for each render (`slot`, `psycho::with_slots`), with their text, caret and focus in the model hash. A connection's menu is a Rust popup (`contextMenu menu="connection"`). The tab bar is scripted too (`psycho/settings/tabs.tsx`, 3 more scenes); its window drag stays Rust. The connection editor and the remove dialog are scripted (`psycho/settings/sheets.tsx`, 6 more scenes) inside Rust sheet frames, whose footers keep the default buttons (Save, Remove). Harnesses and Credentials are scripted too (`psycho/settings/catalog.tsx`, 5 more scenes): every tab is a TSX page. The credential sheet's body (details, route editor, save review, rotation, deletion) is scripted too (`psycho/settings/credential.tsx`, 13 more scenes, and the Rust body is removed); its title, every footer button and the token's secure field stay Rust, and the token is never in the model or its hash. The harness window's body (saved login, configuration, new box defaults, saving from a box, the review with its file comparison, and the discard confirmation) is scripted too (`psycho/settings/harness.tsx` on `harness.rs`, 15 more scenes, and the Rust body is removed); its title, subtitle and footer (Save changes, Discard changes, Check again, Refresh saved state, Done) stay Rust, and the source box menu is a Rust popup. |
| Approval sheet, now the review on the Needs you page (Act 6 §5) | `psycho/asks/review.tsx` | ✅ Scripted (`review.rs`), redrawn to boards 26 and 31 rather than moved at pixel parity: the gate is one test for each line of §5's checklist (`tests/new_shell/review_checklist.rs`), and the sheet's tests now press the review. The Rust sheet and its inbox are removed. The text fields (credential name, token, custom seconds) and the consent text, whose end must scroll into view, stay Rust (`ui/review.rs`, as `slot`s, with the fields' text, caret and focus in the model hash; a token only by length). The six pickers are Rust popups opened by `send.asks({ op: "menu" })`. Enter approves only from the review's own fields; Esc is *Later*. |
| New box sheet | `psycho/newbox/view.tsx` | ✅ Scripted (`new_box.rs`). Moved at pixel and accessibility parity in 48 scenes plus three window sizes (light and dark, every pool health level, harness choices, repository, a long prompt, manager access, secrets, validation errors, loading and creating); the Rust view is removed. The modal frame, the text fields (repository, prompt, each secret's three, as `slot`s with their text, caret and focus in the model hash) and the Create button (the default button) stay Rust. The five menus are Rust popups opened by `send.newBox({ op: "menu" })`. A secret's token is never in the model or its hash. Creating a box is demo-only. |

## Rune gaps we work around

From the spike report, §8, still open at Rune `5125b7bc`:

- No `wrapAnywhere` text prop: the `wrapAnywhere` host node.
- No `.d.ts` for `@rune/ui`: `psycho/rune.d.ts`, checked by `rune_types_match_the_engine`.
- JSX spread (`<text {...CAPTION}>`) misses the frozen-style fast path. This is acceptable at
  the inspector's size, and memoization keeps rebuilds rare.
- serde_json `preserve_order` is enabled in our own `Cargo.toml` (rune-psychoscript no longer does),
  so `serde_json::Map` keeps insertion order throughout the app.
