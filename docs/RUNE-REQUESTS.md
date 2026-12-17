# Rune API requests

Checked at Rune `5125b7bc`. Items marked **available** need only work on our side.

## File promises for native drag-out

**Files: available** (already at `7cf13214`; we still prefetch). `DragItem::promise`,
`promise_bytes` and `promised_file` each add a `PromisedFile` with a name, MIME type, size hint and
`on_error`. One drag can carry several, the writer gets the destination path, runs at most once off
the UI thread, and never runs if the drag is cancelled. macOS uses `NSFilePromiseProvider`, Windows a
virtual-file `IDataObject`, X11 XDS for a single file; other X11 and Wayland drops write to a staging
folder when the target reads the URI list. `src/features/files/drag.rs` can drop its prefetch for
files.

**Still missing:** a promised *folder* (names and types are for files only), and a cancellation
signal once the writer is running. The original request follows.

Discobox's Swift Files table gives Finder a promise for each file or folder.
Finder chooses the destination on drop and the promise writer downloads the
content there. Rune's `DragItem::file` needs an existing local path when the
pointer crosses the drag threshold. The Rune Files table prefetches remote
entries into a bounded temp cache to make direct row dragging possible. If
the paths are still downloading at the threshold, the user has to drag again
once the rows are ready.

We need a `DragItem` representation that describes a promised file or
directory by display name, type and optional size. The item should support
multiple promises in one drag and call an async provider on demand for each
entry. The provider needs a destination or writable stream, completion and
error reporting, and a cancellation signal. Rune should keep the provider
alive until the native target finishes or cancels, even if the source row or
window disappears. Starting or cancelling a drag without an accepted drop
should avoid downloading content.

| Platform | Native integration |
| --- | --- |
| macOS | Offer one `NSFilePromiseProvider` per entry with a retained delegate. Pass the destination URL from `NSFilePromiseProviderDelegate` to the provider and invoke AppKit's completion handler once the write finishes or fails. |
| Windows | Offer a delayed-rendering `IDataObject` with a `CFSTR_FILEDESCRIPTORW` group and indexed `CFSTR_FILECONTENTS` entries. Supply each requested file through an `IStream` on demand and describe directory entries and their descendants in the group. Honor the shell's async data-object lifetime for transfers that outlive the drag loop. |
| Linux | On X11, add XDS (Xdnd Direct Save) so a compatible target can supply the destination and receive a write result. Wayland needs a destination or on-demand transfer protocol supported by the target. Keep the existing local URI offer for targets that only accept paths. |

A smaller API would let an app defer `drag_out` at the threshold and fulfill
it once the payload is ready. Rune would have to retain the originating
pointer gesture, permit a late native start while the same button remains
held, and cancel that request on button release or gesture cancellation.

## rune-psychoscript

The TSX views (`docs/PSYCHOSCRIPT.md`) work around these. Most were first raised in the
PsychoScript spike report (§8). All are still open at Rune `5125b7bc` unless marked.

1. **Ship `.d.ts` for `@rune/ui` and its JSX intrinsics**, generated from `ui/props.rs`, with a
   way for host nodes to declare their props. We hand-write `psycho/rune.d.ts` and check it
   against `prop_names()` in a test.
2. **A `wrapAnywhere` text prop** (`El::wrap_anywhere`). We register a `wrapAnywhere` host node.
3. **A `style` prop that keeps a frozen object.** JSX spread (`<text {...CAPTION}>`) copies
   props into a fresh object and misses the frozen-style fast path.
4. **Named text styles** (`font: "callout"`), so scripts don't repeat sizes and weights.
5. **`onSecondaryPress` and script-side popup menus.** Popups open from Rust for now; the
   `contextMenu` host node attaches the Rust box menu to a script-drawn row.
6. **A11y: `checked` and `expanded` props.** The `radiogroup`, `radio` and `option` roles are
   **available** (already at `7cf13214`), but without `checked` a script still can't draw the
   segmented control as the radio group it is, so it is a Rust host node (`segmented`) that
   calls `widgets::segmented_with`. Sidebar rows, checkboxes and disclosures need `checked` and
   `expanded` as well, which the `semantics` host node sets on its child.
7. **Looser dependency pins.** `oxc_allocator` requires `allocator-api2 = "=0.2.21"`, which holds
   back a crate the app used at a newer version. psychoscript also enables serde_json's
   `float_roundtrip`, which changes behaviour across the app through feature unification.
   **Available** (already at `7cf13214`): it accepts any `idna_adapter` from 1.0 (our lockfile
   still has 1.1; 1.2 switches `url` to the ICU4X backend), and no longer enables `preserve_order`,
   which we ask for ourselves.
8. **`menuTrigger` should be opt-in per platform, or documented as press-on-down.** The Rust
   `menu_button` opens on release, so the scripts don't use `menuTrigger`.
9. **Per-side borders in `@rune/ui`.** Rust has `El::border_sides`; a script has no per-side
   border prop. The box header draws only a bottom border, so it ends with a 1 pt box filled
   `border` instead (`psycho/workspace/header.tsx`).
10. **Host nodes that can read the window's state, or text inputs in `@rune/ui`.** A text field
    needs the live `TextEdit` to draw, and a host node is built from props alone. Settings
    builds its fields in Rust and hands them over for one render (`psycho::with_slots`, the
    `slot` node), hashing each field's text, caret and focus into the model so the memo misses
    on a keystroke. An IME composition isn't in that hash.

## rune-kit

From the widget spike (§Q6 of `docs/spikes/rune-kit-widgets.md`, on the branch
`spike/rune-kit-widgets` only). We don't use these kit widgets on `main` yet.

| Ask | At `5125b7bc` |
| --- | --- |
| Segment keys that don't collide between two controls | **Available:** `SegmentedControl::segment_key(i, key)`, and `key` for the control. The default is still `segment<i>`. |
| A `SegmentedLook`, so groove and pill rings aren't shared tokens | **Available:** `Metrics::segmented_look` or `SegmentedControl::look`: fills, ring widths and colours, inks, `flat`. No drop shadow on the pill. |
| `SegmentedMetrics.font` and a heavier selected label | Open: labels are always `ty.ui`, one weight. |
| `Metrics` built with struct update | Open: `text_scale`, `increased_contrast`, `hour_cycle`, `fill_fields` and now `touch_controls` are private to the crate. |
| Switch disabled opacity | Open: fixed at 0.5, not in `SwitchLook`. |
| Kit widgets as script nodes, and layers a script node can add to | Open. |
| A cheap shared `Kit` for themes built at runtime | Partly **available:** `KitTheme` caches an `Rc<Kit>` per environment (already at `7cf13214`). |
