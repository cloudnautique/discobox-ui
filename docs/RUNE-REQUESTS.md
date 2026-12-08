# Rune API requests

## File promises for native drag-out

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
PsychoScript spike report (§8) and are still open at Rune `e644685`.

1. **Ship `.d.ts` for `@rune/ui` and its JSX intrinsics**, generated from `ui/props.rs`, with a
   way for host nodes to declare their props. We hand-write `psycho/rune.d.ts` and check it
   against `prop_names()` in a test.
2. **A `wrapAnywhere` text prop** (`El::wrap_anywhere`). We register a `wrapAnywhere` host node.
3. **A `style` prop that keeps a frozen object.** JSX spread (`<text {...CAPTION}>`) copies
   props into a fresh object and misses the frozen-style fast path.
4. **Named text styles** (`font: "callout"`), so scripts don't repeat sizes and weights.
5. **`onSecondaryPress` and script-side popup menus.** Popups open from Rust for now; the
   `contextMenu` host node attaches the Rust box menu to a script-drawn row.
6. **A11y: a `radiogroup` role and a `checked` prop.** Without them a script can't draw the
   segmented control as the radio group it is, so it is a Rust host node (`segmented`) that
   calls `widgets::segmented_with`. The box list needs the `option` role, `checked` and
   `expanded` as well, which the `semantics` host node sets on its child, and badges need an
   accessibility `description`, which it also sets.
7. **Looser dependency pins.** `oxc_allocator` requires `allocator-api2 = "=0.2.21"` and
   psychoscript requires `idna_adapter <1.2`. Both hold back crates the app already used at
   newer versions (`idna_adapter` 1.2 switches `url` to the ICU4X backend). psychoscript also
   enables serde_json's `preserve_order` and `float_roundtrip`, which change behaviour across
   the app through feature unification.
8. **`menuTrigger` should be opt-in per platform, or documented as press-on-down.** The Rust
   `menu_button` opens on release, so the scripts don't use `menuTrigger`.
9. **Per-side borders (`El::border_sides`).** The header and stopped bar draw only a bottom
   border; a script pins a 1 pt box to the bottom edge instead (`BottomBorder` in
   `psycho/workspace/header.tsx`).
9. **Host nodes that can read the window's state, or text inputs in `@rune/ui`.** A text field
   needs the live `TextEdit` to draw, and a host node is built from props alone. Settings
   builds its fields in Rust and hands them over for one render (`psycho::with_slots`, the
   `slot` node), hashing each field's text, caret and focus into the model so the memo misses
   on a keystroke. An IME composition isn't in that hash.
