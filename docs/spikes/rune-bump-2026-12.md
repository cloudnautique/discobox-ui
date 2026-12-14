# Spike: bumping Rune to upstream `dev` (2026-12-14)

**Recommendation: bump soon, and don't wait on it for anything else.** The bump is cheap: no source changes, all gates green, pixels the same, memory a little lower. It is also not urgent, because everything on our "renderer gaps" list that PsychoScript can do, it could already do at our current pin. The one gate not run is macOS (see *Still unchecked*). Do the TSX adoption below on the current pin, whatever happens with the bump.

- Branch `spike/rune-bump`, from `proto/new-shell` at `84bc1a1`.
- Rune: `b9a17fb5` (2026-12-10) to `7cf13214`, the newest `dev` when the spike started (the brief named `ab936c73`; `dev` had moved on). 1,523 commits, 8,034 files.
- Everything here was tested on Linux, in `--demo`; no real server was touched.

## What the bump took

`Cargo.toml` and `Cargo.lock` only. No Rust or TSX file changed.

| Change | Fix |
| --- | --- |
| Upstream renamed its AccessKit adapters to path packages (`rune-accesskit-macos` and the other three) and dropped them from its own `[patch.crates-io]`. Cargo fails with "patch location … does not contain packages matching `accesskit_atspi_common`" if an app still patches them. | Delete the four `accesskit_*` lines from our `[patch.crates-io]`. |
| Upstream added a `wgpu` patch (an Apple-only change; "apps that build Rune patch it too"). | Add `wgpu = { git = rune, rev = … }`. Cargo warns "patch `wgpu` was not used in the crate graph" on Linux; that is expected, and it only matters on macOS. |
| The old lock pinned `accesskit_consumer` 0.39.2; the new Rune needs 0.39.3 through `accesskit_android`. | `cargo update -p accesskit_consumer`. The same update drops `usvg`, `tiny-skia-path` and friends and moves `wasmparser` back to 0.239. |
| Our `[profile.ci.package.{resvg,usvg,image}]` overrides name packages that are no longer in the graph (cargo warns). | Delete them. |
| `Runtime` tier-1 fields (`env`, `viewport`, `scene`, …) became `pub(crate)` (#4055). | Nothing: we don't touch them. |

Other upstream changelog entries looked at (`changelog/unreleased/`, 727 new files) were additive or about performance. The PsychoScript notes (0.5/0.6, token UI handles, compiler feature, bridge perf) changed nothing we use.

## Results

| Gate | Result |
| --- | --- |
| Build, `--features psycho-dev` | clean, **2m27s cold** (dev profile; "before" not measured: a second full target dir doesn't fit on the disk) |
| `cargo fmt --check` | ok |
| `cargo clippy --all-targets -D warnings` | clean |
| `cargo test` | **768 passed**, 3 ignored, same as `proto/new-shell`. The `parity_*` tests render on the GPU adapter and fail without one, so they ran. |
| `tsc -p psycho` | ok |
| Debug binary | 161.3 MB to 171.3 MB (+6%) |
| Idle, demo window up, 30 s | CPU 21% to 20% of a core; resident memory **497 MB to 458 MB (-8%)**. Debug build, fresh processes. |
| Release size, release CPU | not measured (a release build costs more disk than the spike has) |

## Snapshots, before and after

Ten renders (Home, worker with the panel, manager with the panel floating and docked, the Act 4 kit; light and dark), compared pixel by pixel:

- the kit (`shell-lights-and-icons`): identical in light and dark;
- the other eight: 22 to 170 pixels of 4.5 million differ. They sit in two places: the demo's wall-clock text ("Fri 22:11" and "Fri 22:15" are the same reading taken four minutes apart) and a 8 px band of the sidebar's harness-card progress bar (sub-pixel anti-aliasing).

No visual difference a person would see. Examples in `docs/spikes/rune-bump-2026-12/`: `home-before.png` and `home-after.png` (light), `worker-panel-before-dark.png` and `worker-panel-after-dark.png`. The full set (before, after, both appearances) is in `/Users/wmaxwell/live-run/spike/`.

## Our known gaps, against upstream

"In TSX" means a prop or function in PsychoScript (`crates/rune-psychoscript`, its README and `ui/props.rs`). "Rust only" means an `El` method we would reach through a host node.

| Gap (DESIGN.md "Renderer gaps" and this brief) | At our current pin (`b9a17fb5`) | At `7cf13214` | Exposed to TSX? |
| --- | --- | --- | --- |
| Gradient fill (the disco gradient) | `gradient` prop already there | same | **Yes**: `gradient={[colour, …]}` (2 to 16 stops, spaced evenly, so 0/50/100, not our 0/48/100), with `angle`, `radial`, `cx`, `cy`. It paints **over the fill**; there is **no gradient border** in TSX. Rendered in the probe below: the Needs-you count badge in pink to violet to gold at 135°. Rust: conic angle and dash phase can be driven by `Live` bindings (#6265). |
| Shadows | `shadow` takes elevation names from `ScriptOptions::shadows`, as now | unchanged | Names only, unchanged: our `card`, `control`, `badge-glow`, `disco-glow` keep working. `El::drop_shadow` (#6103, plus opacity and colour filters) is new and **Rust only**. |
| Letter-spacing | `tracking` text prop already there | same | **Yes**. Probe: `tracking={-0.9}` on the 30 pt greeting. |
| Mixed-weight runs in one paragraph (the briefing) | `ui.rich(items, props)` already there | same | **Yes**: `rich([{text, weight|bold, color, italic, mono, size, underline, strike, href}, …], {size, wrap, color})`. Probe: the briefing as one wrapping paragraph, "terraform-manager" and "6 things" in semibold. This replaces our row of per-word `text` nodes. |
| Backdrop blur (sidebar) | `El::backdrop_blur` in Rust | same, with memory and idle-reclaim work (#6901, 12-13 changelog) | **Rust only**; not in PsychoScript. Needs a host node and a window backdrop; the sidebar is solid today and still can be. |
| Pointer drag | `onDrag` and `dragAxis` already there | same | **Yes**: `onDrag(e)` gets `{phase: "down"/"move"/"up", x, y, fx, fy, dx, dy, cancelled}`. The panel grip and the usage-shelf resize handle could be plain TSX dispatching actions, instead of the two Rust host nodes (`panelGrip`, `usageResize`). |
| Window drag (header) | `El::window_drag` | adds `El::window_drag_only` (#7047): drags the window without double-click zoom | **Rust only**. We use `.window_drag()` on the titlebar and the Settings tabs; `window_drag_only` is a one-word swap if the double-click zoom is unwanted there. |
| Tooltips | `help`, `helpSide`, `helpOpen` props | tooltip text and keycaps in `frame_snapshot` (#7407), outline-faded tooltips (#6818) | **Yes** (already used). |
| Menus, performance | | many perf commits (text layout reuse, spans, backdrop passes, hot reload); `rune dev` CLI changes | not relevant to our scripts |

Two corrections follow for our own docs: `docs/design/act4/DESIGN.md` "Renderer gaps" says the gradient and mixed-weight text are missing and the letter-spacing has no prop, and `psycho/rune.d.ts` declares none of `gradient`, `tracking`, `onDrag`, `dragAxis`, `helpOpen`, `helpSide` or `rich`. All of those exist now. (This branch does not change either file; `proto/new-shell` should.)

### Probe

`rune-bump-2026-12/probe-gradient-tracking-rich.patch` is a throwaway edit of `kit.tsx` and `home.tsx` that uses a gradient on the badge, tracking on the greeting and `rich` on the briefing; `probe-gradient-tracking-rich.png` is Home rendered with it (on `7cf13214`). It is not applied on this branch, and the three props were only rendered on the new rev, but they are in the old pin's `Props` and README too.

## Still broken, or unchecked

- **macOS.** Nothing here was built for Apple. The `wgpu` patch exists for Apple targets only, and the AccessKit macOS adapter changed. Build `aarch64-apple-darwin` (there is a `target/aarch64-apple-darwin`) before merging.
- **Windows** (many upstream Win32 fixes): not built.
- **Release builds and LTO**: upstream tuned its release profile (`opt-level = s`, thin LTO, parallel codegen); not tried.
- **A real window for a long session**: only 30 s idle runs and snapshots were done. The hot-reload path (`--psycho-dir`) was not exercised on the new rev.
- The demo desktop of `proto/new-shell` was left running.

## How to take it

Merge the two `Cargo.toml` changes (patch list, stale `profile.ci` entries) and the lockfile on a branch of its own, one topic per push, after a macOS build. Then, as separate slices on `proto/new-shell`: declare the missing props in `rune.d.ts` and fix the "Renderer gaps" table; the disco gradient on the badge; `rich` for the briefing; and, if wanted, `onDrag` in TSX for the grip.
