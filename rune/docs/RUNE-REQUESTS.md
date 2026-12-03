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
