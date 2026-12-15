# Spike: can rune-kit replace our hand-built widgets?

Branch `spike/rune-kit-widgets`, cut from `proto/new-shell` at 540c2ad6. Rune pinned at 7cf13214 (as in
`Cargo.toml`). Everything was rendered with `--demo`; no real server was contacted.

## Recommendation

| Widget | Verdict | One line |
| --- | --- | --- |
| switch | **Adopt after the merge** | Pixel-identical to ours in Settings (0 differing px in the switch). Nothing to lose. |
| button (bordered) | **Adopt after the merge** | Pixel-equal when enabled (≤ 92 px, ≤ 3/255, all antialiasing). A disabled button now *looks* disabled, which ours never did; that needs a design nod. |
| segmented | **Adopt after the merge, with two upstream asks** | Right size, radius and colours; three visible deltas (below) and a key-naming change that tests feel. Gains a sliding pill and keyboard behaviour. |
| field | **Keep ours for now** | Kit field adds label, validation and error semantics we don't draw yet; text input stays Rust either way. Revisit when a screen needs validation. |
| select / menu | **Keep ours; adopt after overlay plumbing** | We already use the kit's `Menu` for the Linux pop-up fallback. Select needs overlays in TSX first. |
| dialog / sheet | **Keep ours; adopt after overlay plumbing** | Kit gives a real focus trap, focus return, footer band. Blocked on how a layer reaches the window root from a script. |
| toast | **Adopt when we first need one** | We have nothing equivalent (`s.notice` is a status line). Rust-only use is cheap. |

"After the merge" means after `proto/new-shell` lands on `main`: the prototype touches `host.rs`,
`widgets.rs`, `widgets.tsx` and the psycho tests, which the other agent is also changing.
It is about 120 lines of new code (`src/ui/kit_skin.rs`) and shrinks `widgets.rs` by 65 lines.

## Q1. Equivalents, and can each match the Act 4 look?

Kit tokens (`Kit.c`, `.radius`, `.ty`, `.elevation`) and `Kit.metrics` (sizes, focus ring, switch look)
are plain data, so "skinning" is filling a `Kit` from our `Palette` (`kit_skin::kit`). Nothing needed
forking.

| Our widget | rune-kit widget | Matches the look? | What we gain | Effort |
| --- | --- | --- | --- | --- |
| `switch` | `Switch` | **Yes.** Track 30×18, knob 14, inset 2 via `SwitchMetrics`; `SwitchLook::flat`; knob shadow via `elevation.elements`; colours from `bg_accent`, `layer_04`, `knob`. Disabled dim is fixed at 50%, ours was 45% (not skinnable). | Headless a11y (`switch` role, `checked`, disabled), hover wash on the track, knob stretch states, tests upstream. | Done in the prototype. |
| `button` | `Button` + `ButtonSkin` | **Yes** for bordered (`Neutral` skin: fill `surface`, 1 pt ring `border`, ink `text`). Prominent: not prototyped; `ButtonSkin` has fill, ink, hover, pressed, sheen, ring, disabled opacity, so it should fit; the accent fill and `on-accent` ink are a skin. Sizes from `ButtonMetrics` (24 tall, 10 px pad, radius 6). | Disabled dimming, pressed state, `help`/tooltip text, shortcut hints, icon and trailing slots, loading variant. | Bordered done. Prominent + ghost variants: ~½ day. |
| `icon_button` | `IconButton` | Expected yes (`IconButtonMetrics`, ghost variants). Not prototyped. | Toggle (`pressed`) state, tooltips. | ~½ day |
| `segmented` | `SegmentedControl` | **Partial.** Height 22, inset 2, gap 2, radius 6 and groove/pill colours match. Misses: selected label is not semibold (the kit keeps one weight); label baseline sits ~1 px lower; the pill has a 0.5 pt ring (`border_strong`) where ours is a soft drop shadow. The label font comes from `ty.ui`, shared with other widgets. | Sliding indicator, arrow-key stepping, icons and trailing badges per segment (DESIGN.md's icon tabs), `as_tabs`, overflow scroll, role-based test queries. | Done; deltas need upstream asks. |
| `field` | `TextInput` / `Field` + `FieldMetrics` | **Likely yes**: height, padding, radius, focus width and offset are metrics; fill and ring are tokens. Not prototyped. | Label, prefix/suffix, invalid state with error text, text-area. | 1–2 days; stays a `slot` host node because `TextEdit` is Rust state. |
| `menu_button` + menus | `Select`, `Menu`, `PopupMenu` | **Likely yes**, via `SelectMetrics`, `MenuMetrics`, `PopupRowMetrics`. Not prototyped. | Floating placement (flip and shift), type-ahead, focus return without a ring after a pointer open, grouped options. | 2–3 days. The trigger is easy; the list needs the layer plumbing below. |
| `sheet`, `confirmation` | `Dialog` (modal) and `Sheet` | **Likely yes.** `DialogMetrics` plus header and footer bands map onto `confirmation`'s three bands. `Sheet` is detent-based and meant for touch; on desktop it presents as a dialog. Not prototyped. | Modal stack: focus trap, Escape, focus return; movable and resizable; the footer band. | 2–4 days, mostly layer plumbing. |
| (none) | `Toast` | n/a | Timed stack, live region, progress, actions. | ~1 day Rust-only. |
| `chip` | `Badge` | Likely yes (`BadgeMetrics`). Not checked. | Variants. | Low value; skip. |
| `status_light`, `spinner`, `with_popup` | none / already kit | `spinner` is `Loader` and `with_popup` is `Menu::from_popup_menu` today. | | None. |

Not measured: **focus ring** and **hover**. A headless snapshot has no pointer or focus, so neither is
in the pixel diff. The kit's ring is data (`FocusRingMetrics { width: 2, offset: 2 }`, colour
`border_focus` = accent), which is what DESIGN.md asks for (2 px accent ring, outside the control). I did not compare it
against the runtime's default ring on our hand-built controls.

## Q2. What we gain and lose

**Gain**
- Roles, states and keyboard behaviour that someone else tests (the kit's controls and overlays are about
  30k lines, most of it tests). Segmented gets `radiogroup` semantics from `headless::Segmented`; I did
  not exercise its keyboard handling.
- Role-based test queries: `click_by_role_in("inspector-section", "radio", "Box")` replaces key
  lookups and is scoped. Both tests that touched segments moved to it.
- Behaviour we lack: disabled dimming, pressed states, a sliding segment indicator, and (paper) select
  placement, modal focus management and toasts.
- One place for sizes and radii. DESIGN.md's segmented spec (radius 9, inset 3, icons) is a metrics edit
  plus `.icons(..)`, where today it's a rewrite.

**Lose, or pay for**
- Pixel control. Three segmented deltas and the disabled-state change are the kit's. They are small and
  documented below.
- Keys. Segments are `segment<i>` with no control prefix, so two segmented controls in one window both
  have `segment1`. Ours were `<name>-<i>`. `rt.find("segment1")` hit the sidebar's control instead of the
  inspector's until the tests used role queries.
- Per-widget tokens are shared: the groove ring is `border_base`, which other widgets read too, and the
  label type is `ty.ui`. Skinning one widget can move another, so a skin per widget family would be
  safer than one global `Kit`.
- A `Kit` is heavy (shadow `Vec`s). The prototype caches one per theme in a `thread_local`; the
  kit's own theme crate returns `&'static Kit`.
- Parity gate: the `parity_*` tests compare the Rust view with the script, byte for byte. They need a
  GPU. Four failed here for lack of EGL or Vulkan (see Gate); I'd expect them to fail without a GPU on `proto/new-shell` too, but did not run them there.

## Q3. How do kit widgets reach TSX?

At 7cf13214 `rune-psychoscript` has **no kit dependency and no kit-node mechanism**. Its `Cargo.toml` lists
only `rune`, `psychoscript` and parsing crates, and `src/ui/host.rs` has only the generic `HostNode`. The
types in `psycho/rune.d.ts` are hand-written. The only route is what we do now: a `HostNode` in
`src/ui/psycho/host.rs` per widget, plus a typings entry.

The prototype shows that route works well for controls:
- `args.press_later("onPick")` returns a `Press` whose `run::<S>(state, tx, fields)` is exactly what the
  kit's typed callbacks need (`SegmentedControl::on_pick`, `Button::on_press`).
- It needs the window's state type, so `options` became `options::<S>`; the main window and Settings each
  start their script with their own `S`. A first attempt that hard-coded `State` crashed four Settings
  tests ("handler registered for a different state type").
- One new node, `kitButton`, took ~25 lines of Rust and ~10 of typings.

For overlays (dialog, sheet, select list, toast) host nodes are not enough. Kit overlays push into a
`layer: &mut Vec<El>` that `rune_kit::root(base, layer)` mounts at the window root (that is how
`with_popup` works). A script can't hold that vector. Options: (a) a thread-local layer, as `SLOTS`
does today, that host nodes push to during a render and Rust drains in `root`; (b) upstream support.

**Newer `dev`:** `git ls-remote` shows `dev` at 94b4a294, but a `git fetch` was refused ("correct
access rights"), so I could not read it. I could not check whether newer `dev` has kit nodes. 7cf13214 is
dated today, so I'd expect no big change. Worth one look from someone with access.

## Q4. Prototype: switch, segmented, one button variant

Changes: `src/ui/kit_skin.rs` (new), `widgets::{switch, segmented}` now delegate to it,
`segmented_with` is gone, host nodes `switch` and `segmented` build kit widgets, a new `kitButton` node,
and `psycho/widgets.tsx` `Button` (bordered variant only) renders it. Also
`settings::init` honours `DISCOBOX_SNAP_APPEARANCE`, so Settings scenes can be rendered light (they
ignored it before; the Credentials and Harnesses scenes reset prefs and stay dark).

Scripts to reproduce are in `docs/spikes/rune-kit-tools/` (`dev.sh` wraps the nix packages this box
needs; see Gate). Before = this branch with the prototype stashed; after = this branch.

| Scene (window) | Theme | Differing px | % of frame | Max channel Δ | Cause |
| --- | --- | --- | --- | --- | --- |
| `notifications` (settings) | light | 76 | 0.004% | 2 | "Test Notification" button ring antialiasing. **Switch: 0 px.** |
| `notifications` (settings) | dark | 92 | 0.005% | 3 | same |
| `credentials` (settings) | dark only | 1,016 | 0.058% | 3 | buttons, antialiasing |
| `harnesses` (settings) | dark only | 9,708 | 0.558% | 108 | one disabled "Make Default" now dimmed |
| `inspector-box` (main) | light | 8,766 | 0.195% | 230 | 3 segmented controls (4.1k + 2.1k + ~2.2k px), buttons ≤ 52 px each |
| `inspector-box` (main) | dark | 8,224 | 0.183% | 215 | same |
| `pool-network` (main) | light | 14,294 | 0.318% | 172 | segmented as above + disabled "Desktop" dimmed (6.4k px) |
| `pool-network` (main) | dark | 13,682 | 0.305% | 118 | same |
| `shell-box` (main) | both | 0 | 0 | 0 | none of the three widgets are on it |

The three widgets in detail (left: before, right: after; light on top, dark below):

- Switch (`img/switch.png`): identical.
- Buttons (`img/buttons.png`): identical when enabled. The disabled ones are dimmed.
- Segmented (`img/segmented.png`): the selected label loses its semibold, labels sit ~1 px lower, and
  the pill gets a thin ring in place of a drop shadow. The bar's size and segment positions look unchanged in the crops (I did not diff the accessibility rectangles).

![switch](img/switch.png)
![buttons](img/buttons.png)
![segmented](img/segmented.png)

Hover, focus and pressed states are not in these numbers (no pointer in headless snaps).

## Q5. Paper estimate for the rest

| | Plan | Risk |
| --- | --- | --- |
| field | `TextInput` with `FieldMetrics` and `elevation.input` from the palette; keep `slot` for the `TextEdit`. Add `Field` for label and error where a form validates. | Placeholder and caret colours (we set them by hand today); the kit's `invalid_text` option. |
| select / menu | `menu_button` → `Select` trigger; list through the layer plumbing; menus through `Menu` (already used on Linux). | Layer plumbing; type-ahead vs our key routing (CLAUDE.md keeps popups and key routing in Rust). |
| dialog / sheet | `Dialog` with `DialogMetrics`; `confirmation()` becomes header + footer band. A `sheet` host node pushes to the layer. | Focus trap versus the terminal's key handling; scrim colours (kit `scrim` token vs our 0.25/0.45 black). |
| toast | Rust-only first (`Toast` stack in `State`, drained in the root layer). | Timers go through `State::tick`. |

## Q6. To file upstream

1. **`Metrics` can't be built with struct update** (private fields `text_scale`, `increased_contrast`,
   `hour_cycle`, `fill_fields`): `Metrics { switch: .., ..Default::default() }` fails to compile. Ask for
   setters or a public `Default`-friendly shape. (We set fields one by one.)
2. **Segmented keys:** segments are `segment<i>`, not prefixed by the control's key, so they collide in a
   window with two controls. Ask for `<key>-<i>` or a prefix setter.
3. **Segmented selected weight and label font:** the kit keeps one weight, and the font is `ty.ui`, shared
   with everything. Ask for `SegmentedMetrics.font` and a selected-weight option.
4. **Per-widget ring tokens:** the groove ring uses `border_base` and the pill `border_strong`, shared
   tokens. Ask for a `SegmentedLook`, as `SwitchLook` exists.
5. **Switch disabled opacity** is fixed at 0.5. `ButtonSkin.disabled_opacity` exists; ask for the same
   on the switch (or in `SwitchLook`).
6. **psychoscript ↔ kit:** a supported way to register kit widgets as script nodes (a
   `rune-kit-psychoscript` crate generating `HostNode`s and the `.d.ts`), and a layer-collection API for
   overlays so a node can contribute to the window root. Today every app hand-writes both.
7. **Kit cost:** a cheap shared `Kit` (an `Rc` or `&'static`) for themes built at runtime.

## Gate

| Check | Result |
| --- | --- |
| `cargo fmt` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo test` | **910 passed, 3 ignored, 0 failed** (913 total, as before) with `RUNE_ALLOW_NO_GPU=1` |
| `npx -p typescript@5.9.3 tsc -p psycho` | clean |

Caveats, in full:
- Four `parity_*`-based tests (`parity_harness_is_deterministic_and_sensitive`,
  `running_boxes_are_green_in_the_sidebar`, `typed_text_shows_in_light_connections`,
  `typed_text_shows_in_the_light_theme`) need EGL or Vulkan. This box has none, so they were skipped by
  `RUNE_ALLOW_NO_GPU=1`, not run. They are the gate that matters most for this change, and I did not run
  them. The snapshot diffs above stand in for them. Run them on a machine with a GPU before merging.
- This sandbox has no `pkg-config` or GTK/WebKit dev packages and no root, so the build ran inside
  `nix-shell` (`docs/spikes/rune-kit-tools/dev.sh`). That is not part of the repo.
- Existing tests changed: the inspector and Settings tests now use role queries (the key rename), the
  `rune.d.ts` ↔ engine test learned `KitButtonProps`.
- Build: `CARGO_INCREMENTAL=0`, one `target/` dir, at least 15 GB free throughout.
