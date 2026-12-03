# Parity with discobox-ui

The status table for the port; `TODO.md` is the ordered work list. Each row is a slice from `UX-SPEC.md` §8, in build
order, with what exists today and what is left. Tick a box only when the
slice's "done when" in §8 holds on macOS, Windows and Linux.

Legend: ✅ done · 🟡 partly there · ⬜ not started

| # | Slice | Status | Where | Left to do |
|---|---|---|---|---|
| 1 | Server client | ✅ | `src/client/`, `src/net/` | Talks to the REST API directly (local socket, named pipe, HTTPS, iroh) instead of through the Go companion. Remaining routes are added with the screens that use them. |
| 2 | Window shell and theme | ✅ | `src/ui/mod.rs`, `src/theme.rs` | Live switching of `appAppearance` needs the Settings window (20). |
| 3 | Inventory sidebar and work inbox | ✅ | `src/ui/sidebar.rs`, `src/ui/task_rail.rs`, `src/ui/widgets.rs`, `src/ui/maintenance.rs` | Opening a lead restores and focuses its agent. The responsive task rail has work links, services and task previews. Status lights use activity and power, with a working orbit that respects focus and reduced motion. Box rows and the chooser show maintenance badges. Interactive attach, file transfers and port forwarding remain in their own rows. |
| 4 | Connection recovery | 🟡 | `src/app.rs` (`Connection`, `fail`, `retry_*`) | Wake, restored connectivity and online route changes probe connected hosts and replace interrupted iroh paths. Repeated automatic retries and Retry now can also replace a stale path. Verify OS wake and network transitions on macOS and Windows. |
| 5 | Agent terminal | 🟡 | `src/terminal/`, `src/client/attach/`, `src/ui/terminal_status.rs` | Embedded VT with selection, scrollback and clipboard, automatic resumable websocket attach for selected running boxes and inbox tasks, and connection status with previous output and reconnect. Saved screens are labelled read-only. Still needed: link handling and native verification on macOS and Windows. |
| 6 | Search, filters, grouping | ✅ | `src/app.rs`, `src/ui/sidebar.rs` | The tag-filter sheet is a menu for now. |
| 7 | Box chooser and leader keys | 🟡 | `src/keys.rs`, `src/main.rs` | Leader routing, hint, timeout, app shortcuts and the ⌘K / leader-d chooser (ranked groups, scope, ↑↓↵, esc) and the Commands sheet (F1 / ⌘H, leader ?) are done. The chooser asks before starting a stopped box. Ctrl-A Ctrl-A sends 0x01 to the focused live terminal. Numeric leader tab selection still needs wiring. |
| 8 | Shells and tabs | 🟡 | `src/app/shells.rs`, `src/ui/shells.rs` | New, rename, and close shell, saved screens, split/merge, side by side, and persisted pane fractions. Interactive terminal attach is tracked in 5. Visual verification on macOS and Windows remains. |
| 9 | Box actions and stopped flow | 🟡 | `src/app/actions.rs`, `src/ui/actions.rs`, `src/ui/start.rs` | Single and bulk confirmation, rename, archive-only purge, transition blocking and the stopped flow. Visual verification on macOS and Windows remains. |
| 10 | New box | 🟡 | `src/app/new_box.rs`, `src/ui/new_box.rs` | New Box creates in Demo. Destination, pool health, harness, repository, prompt, manager access and secrets are wired. Live creation and Git source delivery, Saved settings… and report age remain. Manage Resources… opens the pool sheet. |
| 11 | Approvals | 🟡 | `src/approvals.rs`, `src/ui/approvals.rs`, `src/notifications.rs` | Inbox, status-bar count, scoped, legacy and consent reviews, durations, receipts and native banners. Worker approvals move the lead to Needs you and can be reviewed from the task pane. Activation from notifications remains. Verify native banners on macOS and Windows. |
| 12 | Multi-host | 🟡 | `src/main.rs` (`configured_hosts`), `src/net/` | Hosts come from the CLI config and saved connections, with All-computers scope and per-host cadence. An existing desktop secure-store key takes precedence, including the Swift app’s Keychain entry. An empty store imports the CLI key when present, or creates a desktop-only key. An unavailable store can use an existing CLI key read-only, which Diagnostics reports. Verify desktop unlock and enrollment on macOS and Windows. |
| 13 | Event stream | 🟡 | `src/client/events.rs`, `src/event_inventory.rs` | Project SSE, atomic checkpoints, cursor resume, polling fallback and slow reconciliation are implemented. Verify on a real server and on macOS and Windows. |
| 14 | Inspector, services, forwards | 🟡 | `src/ui/services.rs`, `src/services.rs`, `src/port_forward.rs` | The inspector shows services, box facts and tags. The ServiceRail, TCP/UDP forwards and localhost link rewriting are wired. The Desktop viewer uses an isolated platform webview over the box forward (`src/desktop/`). Verify on a real server and on macOS and Windows. |
| 15 | Files | 🟡 | `src/files/`, `src/ui/files.rs` | Browser, upload/download with progress, conflicts, drag-in, and staged native drag-out. Direct drag-out and X11 drag sources remain. |
| 16 | Audit and tools | 🟡 | `src/app/audit_tools.rs`, `src/ui/audit_tools.rs` | Audit list, detail, follow, older events and recording export. Tools, explicit review refs and another agent open companion previews. Live attach, streaming exports larger than 8 MiB, and macOS and Windows visual verification remain. |
| 17 | Pool resources and network | 🟡 | Pool reports, health, box resource sorting, storage and effective network settings. Demo-only stop, cache cleanup and proxy/CA edits. | The resource health check also drives New Box. Real inventory verification remains. |
| 18 | Harnesses, credentials, usage | 🟡 | `src/harness_management.rs`, `src/credentials/`, `src/usage.rs`, `src/ui/usage.rs` | Harness management, shared candidate review, credential details, routes, lifetime review, deletion and token rotation. Both sidebars show recorded quota usage per computer and harness. New Box uses the scoped launch preference and includes demo launch secrets. Automatic review offers remain. |
| 19 | Editor launch and box links | 🟡 | `src/editor.rs`, `src/app/editor.rs`, `src/ui/editor.rs`, `packaging/Info.plist` | Editor discovery, SSH confirmation, stopped-box confirmation, and OS link registration. Editor launch preserves CLI connection profiles, discovers macOS editors by bundle ID, and displays CLI stderr, the selected CLI and its client version, and update guidance for incompatible responses. Native launch and registration still need live verification on all platforms. |
| 20 | Settings window | 🟡 | `src/settings.rs`, `src/ui/settings.rs` | Its own window (⌘, / Ctrl+,, or the gear) with Appearance, Notifications, Connections (editor, Test Connection, peer ID, enrollment), Diagnostics and Keybindings, all live and saved. Harnesses and Credentials show the selected computer’s catalog, with a project default and credential search. Diagnostics shows scheduled read counts. Rune intentionally differs from Swift by closing Settings and bringing the scoped main window forward after Show Boxes or a successful Connect from Settings. Harness login and credential editing remain in slice 18. Verify the Settings window on macOS and Windows. |
| — | Menu bar | ✅ | `src/main.rs` (`menu_bar`, `app_menu`), `src/ui/widgets.rs` (`with_popup`) | §3.5: native on macOS (Settings, File, Workspace, Help). On Linux and Windows the toolbar's menu button opens the same menus. On Linux every pop-up and context menu is drawn in the window (`rune-kit` `Menu`), because there are no native ones. |
| — | App icon | ✅ | `assets/brand/`, `src/app_icon.rs`, `packaging/` | The Swift app’s Discobox mark for native desktop windows and packaged macOS and Windows apps. Linux box-link registration installs the icon for the desktop entry. |

## Testing without touching real boxes

Anything that changes a box is exercised against the demo client
(`--demo`) or a headless scene (`--snap … --scene …`), never against a
real server. That covers start, stop, archive, purge, rename, shells,
approvals and terminal attach. Terminal attach counts because attaching
starts a stopped box and keeps a running one awake. Reads against a real
server (inventory, execs, `/screen`) are fine.
