# To do

The ordered work list complements the per-slice status in [PARITY.md](PARITY.md).
Swift references use [`D/`](https://github.com/cloudnautique/discobox-ui/tree/swift/Sources/DiscoboxDesktop)
for the desktop app and [`C/`](https://github.com/cloudnautique/discobox-ui/tree/swift/Sources/DiscoboxCore)
for core code. References to Swift tests also use the [`swift` branch](https://github.com/cloudnautique/discobox-ui/tree/swift).
Check an item off when it works in the demo and can be verified with read-only
checks against a real server.

## 1. Work inbox as the primary view

The SwiftUI work inbox changes from `explore/orchestrator-work-inbox` added an
issue-driven inbox beside the box list. Rune uses the inbox as its default
sidebar and carries over detail from the Boxes view.

- [x] **Agent activity.** Port `C/AgentActivity.swift`: working, idle,
      finished, approval, question, sign-in, blocked, failed, unavailable,
      inactive, with label, message and approval count. The inbox's states,
      the status lights and the Needs you / Working filters all come from it.
- [x] **Activity and maintenance indicators.** Port `BoxIndicator.swift`,
      `BoxStatusLight.swift`, and `BoxMaintenanceIndicators.swift`. Sidebar,
      inbox, task cards, workspace, and chooser share the indicator. Only a
      visible working light animates. Boxes and chooser show maintenance badges.
- [x] **Work grouping.** Port `C/OrchestratorWork.swift`
      (`OrchestratorWork.groups`, `OrchestratorFamily.families`, `state(of:)`,
      `statusLabel(for:)`) into `src/app.rs`, with
      `Tests/DiscoboxCoreTests/OrchestratorWorkTests.swift` as unit tests.
      Work is grouped by root box, then by `repo` + `issue` / `pr` tags
      inherited down the parent outline. The order is Needs you, Changing
      state, Working, Ready, Running, Stopped, Status unknown.
- [x] **Sidebar: "Work inbox" | "Boxes", with the inbox first.**
  - Keep from the Boxes view:
    - the computer scope selector, which also opens a computer's pool
      resources;
    - the state filter (All / Needs you / Working / Running / Stopped);
    - search;
    - refresh across all computers;
    - the count.
  - Inbox rows keep the box view's fidelity:
    - a status light from the row's status source;
    - title;
    - the status label plus the computer, or the child box that put the
      lead in this section;
    - repository and branch;
    - the task count;
    - the same context menu as box rows (start/stop/archive/copy ID).
  - Sections are collapsible, with Stopped collapsed by default. The empty
    state reads "No work yet".
- [x] **Task rail** (`D/OrchestratorTaskRail.swift`), to the right of the
      lead's terminal:
  - "Tasks · N" with Issue #/PR # links (open in the browser) per work item;
  - child task cards (title, `job` tag · status, activity message);
  - a Services toggle.
  - Opening a task shows Terminal, Files, Changes and Services. Files uses the
    box browser, Changes uses the `ai.discobox.diff` preview, and Services uses
    the inspector's service and port controls. Stopped tasks offer Start Box
    and show saved output or reported service data when available.
  - The rail stacks under the terminal when the window is narrow, and hides
    in focus mode, when the agent is maximized, or when the inspector is
    open.
- [x] **Opening a lead** restores the agent layout, closes the inspector, and
      focuses the agent (`OrchestratorInboxView.open`).
- [x] **Harness usage section** stays docked at the bottom of both sidebar
      modes (see 3).

## 2. Live terminal (`PARITY` 5)

Directly selecting a running box attaches its terminal when a running TTY is
available. Restored selections and inbox task previews read the terminal screen.
Stopped boxes show saved output and offer an explicit Start control.

- [x] Embedded VT (alacritty_terminal) rendering in Rune, with selection,
      10,000 lines of primary scrollback, alternate-screen wheel input,
      copy/paste and the key mappings (§7).
- [x] The attach websocket with resumable framing (`WIRE.md`), plus the
      attach status strip (`D/TerminalAttachStatus.swift`).
- [x] The read-only strip for saved screens, and Ctrl-A Ctrl-A sending 0x01.
- [x] Tested with `--demo`, headless scenes and local protocol fixtures. An attach can
      keep a running box awake.

## 3. Missing feature areas

Each is its own slice. They're listed roughly in the order they build on
each other.

- [x] **Services and port forwarding** (`PARITY` 14). Covers
      `D/ServicesView.swift`, `D/ServiceForwards.swift`, the ServiceRail, and
      localhost link rewriting. A forward listens on the user’s machine.
      Opening its tunnel can start a box, so exercise the tunnel with demo
      or local fixtures.
- [x] **Desktop viewer.** Covers `D/DesktopWindow.swift` and
      `D/WorkspaceDesktopButton.swift`: the box's desktop in its own window,
      over a forward.
- [ ] **Files** (`PARITY` 15). Covers `D/FilesView.swift` and
      `D/FilesTable.swift`: the browser, download with progress, upload, drag
      in and out, and conflicts. Browsing and downloading are reads; upload is
      demo-only. Rune has the browser, progress and cancellation, uploads,
      downloads, conflicts, read-only file previews, drag-in and direct native
      row drag-out with a bounded cache. File promises and X11 drag sources remain.
- [ ] **Approvals** (`PARITY` 11). Covers `D/ApprovalViews.swift`,
      `D/ScopedCredentialApprovalView.swift`, `D/ConsentApprovalView.swift`,
      `D/ApprovalCredentialPicker.swift` and `D/ApprovalNotifications.swift`:
      the inbox, the status-bar count, durations, receipts, OS notifications,
      and "Review approvals (N)" in the task pane. Demo-only testing.
      Worker approvals roll up to their lead in the inbox. Cross-platform
      notification activation remains.
- [x] **Secrets and credentials** (`PARITY` 18). Covers
      `D/CredentialDetailsView.swift`, `D/CredentialRouteEditor.swift`,
      `D/NewBoxCredentials.swift` and `D/TokenRotationView.swift` (the token
      rotation from Settings is new upstream). Rune’s Credentials tab supports
      details, route and limit edits, deletion and rotation. Launch-time
      secrets still need the New Box sheet integration.
- [x] **Harness usage.** `D/HarnessUsageView.swift` (`HarnessUsageSection`)
      is the usage shelf in the sidebar, fed from `C/HarnessUsage.swift`.
      It's read-only.
- [x] **Computer usage: pool resources and network** (`PARITY` 17). Covers
      `D/PoolResourcesView.swift` and `D/PoolNetworkView.swift`: CPU, memory
      and disk per computer, health levels, clear caches, and the proxy/CA
      editor. It opens from the inbox's computer menu. The view is
      read-only; clearing caches and saving network settings are demo-only.
- [x] **Harness management** (`PARITY` 18). Covers
      `D/HarnessManagementView.swift`, `D/HarnessConfigurationView.swift`
      and `D/HarnessLaunchSettings.swift`: the harness window, the
      review/save-back flow, and the default harness.
      New Box reads the scoped launch defaults. Automatic review offers remain.

## 4. Box lifecycle and workspace

- [x] **New box** (`PARITY` 10). Covers `NewBoxSheet`: pool health,
      harness, repository, prompt, manager access and secrets. Empty boxes
      and public repositories (`OWNER/REPO`, a URL, `@REF`, `//PATH`) work
      on connected servers, and the box says while it waits for its source.
- [ ] **New box: private repositories** (`PARITY` 10). The pool pulls a
      public repository itself. One that needs credentials stops with a
      message naming it. Still to do, as the CLI does: lend Git credentials
      after the person agrees (`sources/{slug}/pull`), and fetch on this
      computer then push through the server's `git-origins/` route, which
      needs a loopback bridge over iroh.
- [x] **Shells and splits** (`PARITY` 8): new, close and rename shell,
      splits, side by side, saved screens, and pane fractions
      (`D/SplitPersistence.swift`).
- [x] **Bulk actions, purge and rename** (`PARITY` 9). Covers
      `D/BulkBoxActionView.swift` and `D/BoxActionViews.swift`, plus
      blocking transitioning states.
- [x] **Audit and tools** (`PARITY` 16). Covers `D/ToolsView.swift` and
      the audit list/detail/follow/export.
- [x] **Editor launch and box links** (`PARITY` 19). Covers
      `D/EditorLauncher.swift`, `D/EditorPicker.swift`,
      `D/EditorCommand.swift` and `D/BoxLinkNavigation.swift`: the
      `discobox://` registration per OS.

## 5. Plumbing

- [x] **Project event stream** (`PARITY` 13): SSE `/projects/{p}/events`,
      checkpoints, cursor, and fallback to polling. It replaces most polling
      and makes the inbox update live.
- [x] **Recover sleeping hosts** (new upstream in `C/ConnectionSession.swift`
      and `C/IrohConnection.swift`), plus the network-change trigger
      (`PARITY` 4).
- [x] **Settings:** add the Harnesses and Credentials tabs and the read
      counters in Diagnostics (`PARITY` 20).
- [x] **Store the iroh identity in the OS secure store** (`PARITY` 12).
- [x] **Notifications** for approvals and boxes that need you, per OS.

## 6. Release

- [x] Discobox icon for native windows, the macOS app bundle, the Windows
      executable and the Linux box-link desktop entry.

- [ ] Sign and notarize the macOS `Discobox.app` bundle produced by CI.
- [ ] A signed Windows build, and Linux packaging (AppImage or .deb).
- [x] Publish all three packages as a prerelease on `rune-v*` tags.
