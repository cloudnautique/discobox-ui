# Research: in-app sign-in, several computers, per-box stats

Written from the code on `feat/new-shell` (no code changed for this). Where a statement comes from
the server's behaviour rather than something this repo calls today, it says **(not in the repo)**.
Nothing here was run against a real box.

## 8. In-app harness "Sign in", following the CLI model

The CLI model is: sign in inside a discobox with the harness's own login, then save what that
login wrote so every box on the harness has it. The server watches the box and offers the saved
change as a *harness-config change*. The app already speaks the read and the two writes; it has
no flow that strings them together.

### The flow

1. **Start a sign-in box on the harness.** `POST /projects/{p}/sandboxes` with
   `config{name: "signin-<harness>" (handle box-…), harnessConfigId: <harness>}` and no source,
   no prompt, no secrets. This is the same call and body shape as the onboarding box
   (`create_box_call` in `src/client/api.rs`; the body is pinned by a test). Tag it
   `signin-for=<harness id>` through `PATCH …/meta` `{"setTags": {...}}` so the app can find it
   again after a restart, and so Boxes can hide it (see Cleanup).
2. **Open its terminal.** The harness's own login runs in the primary terminal (the harness
   prints its sign-in URL or code; the person finishes it in their browser). This is the existing
   embedded terminal, interactive and focused (`set_selection` already focuses it). Attaching
   starts the box, which is right here because we just created it.
3. **Detect the pending change.** Poll
   `GET /projects/{p}/sandboxes/{id}/harness-config-changes` (canonical route; `/api/…` is the
   legacy fallback, handled by `get_with_legacy`). The preview has `candidateId`,
   `harnessConfigId`, `state`, `files[]`, `credentials[]`. Reading rules, already in
   `src/harness_management.rs`:
   - `state` is `unsupported`, `initializing` or `unavailable` with no candidate: keep waiting
     (the box isn't ready or the server can't watch this harness). A 404 on both routes is
     `{"state":"unsupported"}`: this server can't do the flow, so say so and offer nothing.
   - `state == "pending"` with a `candidateId` and a non-empty `files` or `credentials`:
     **a sign-in is waiting.** `saveable()` is exactly this test (it also accepts
     `saved-handoff-pending`).
   - Poll about every 3 s while the sign-in terminal is open; stop at save, discard, or close.
4. **Offer "Save this sign-in for every box".** Show what changed from `credentials[]` (names
   and kinds only: never a value; the preview carries none) and `files[]` (paths). Nothing is
   saved until the person presses the button.
5. **Save.** `POST …/harness-config-changes/save` with body `{"candidateId": "<id>"}`.
   `candidate_action` refuses unless the app has shown the same preview: it compares the
   `candidateId` and a SHA-256 `fingerprint` of the preview the person reviewed. Keep that: read
   again, show, then save with the fingerprint of what was shown. A stale candidate surfaces as
   *The harness candidate changed. Review its current preview before continuing.*
6. **Discard** is `POST …/discard` with the same body (only while `state == "pending"`).
   *Reconsider* is in the brief but **not in the repo**: nothing calls
   `…/harness-config-changes/reconsider`. I'd assume it takes the same `{"candidateId"}` body and
   turns a discarded candidate back into a pending one, but that needs a look at the server before
   anyone builds on it. Without it, "Discard" is final and the person signs in again.
7. **Confirm it took.** Re-read the harness: `GET /projects/{p}/harness-configs/{id}` and
   `GET /projects/{p}/bound-secrets?targetKind=harnessConfig&target={id}`. A saved login is a
   bound secret of `type: "oauth"` (`login_of` in `src/app/shell.rs` already classifies it as
   `Login::Saved`; any other bound type is `Login::Credential`). The Harnesses card and Home's
   note then flip to *Signed in* without any new code. `GET /projects/{p}/secrets` lists the
   secrets themselves (the oauth one has `oauth.refreshable`, which `harness.rs` shows as
   "Refreshable OAuth").
8. **Clean up.** Stop and archive the sign-in box, then purge it (archive is `DELETE`, purge is
   `POST …/purge`; both exist as box actions and go through the same confirmation sheets).
   Ask first: *Remove the sign-in box?* The harness check already does this for its own box
   (`check_boxes` in `src/app/shell.rs`, "removed" at the end of `harness_check.rs`); reuse its
   bookkeeping so a box left behind by a crash is found by its tag and offered for removal on the
   next launch.

### Calls, in order

| Step | Call | Exists in repo |
|---|---|---|
| create | `POST /projects/{p}/sandboxes` | yes (`create_box_call`, onboarding) |
| tag | `PATCH /projects/{p}/sandboxes/{id}/meta` `{"setTags":…}` | yes (`meta`) |
| attach | existing terminal attach | yes |
| detect | `GET /projects/{p}/sandboxes/{id}/harness-config-changes` | yes (`Operation::HarnessChanges`) |
| save | `POST …/harness-config-changes/save` `{"candidateId"}` | yes (`SaveHarnessChanges`) |
| discard | `POST …/discard` `{"candidateId"}` | yes (`DiscardHarnessChanges`) |
| reconsider | `POST …/reconsider` | **no** |
| verify | `GET harness-configs/{id}`, `bound-secrets?…`, `secrets` | yes (`HarnessDetails`) |
| clean up | `DELETE …/sandboxes/{id}` then `POST …/purge` | yes |

### What to reuse

- `src/harness_management.rs`: `Panel`/`Manager` (the review state for one harness), `Reply`,
  `saveable`, `fingerprint`, `candidate_action`, `commit_harness`, `review_harness`. The
  "Harness window" already does read → review → save/discard for a *chosen source box*. The new
  flow is the same state machine with the source box being the one we just made, and with the
  review step replaced by the card's single button.
- `src/client/api/harness.rs`: the read of the owner box (it insists the box is running and on
  this harness: *Choose a running box using this harness.*), the transient-state rule and the
  `get_with_legacy` fallback for both the read and the writes. No new client code is needed for
  steps 3–7.
- `src/app/shell.rs`: `Login`, `login_of`, `tick_logins`, `apply_harness_login`. These decide
  what the card says; they will update by themselves after a save.
- `src/app/harness_check.rs` and `onboarding.rs`: creating a throwaway box, the terminal for it,
  the `Step` list, and the cleanup/"leftovers" logic.
- Gaps: a way to *start* the flow from the Harnesses card (today *Sign in* only appears as a
  status), the poller for step 3 (a `tick_signin` beside `tick_logins`), and the card's
  "Save this sign-in" strip. All three are Rust state plus one TSX component; no new routes.

### Risks

- **A server that can't watch the harness** answers `unsupported` forever. Say so after a short
  wait (about 10 s) and offer the harness window's manual path, rather than spinning.
- **Real-server testing.** Every step changes a box, so it is tested only with `--demo`. The demo
  server needs a pending change to appear after the terminal opens; `demo.rs` has none today, so
  that fixture is part of the work.
- **This box's own identity is refused (403)** on harness-configs, so the flow can't be tried
  from here at all; the Mac checklist needs a step for it.

### Detecting Discobox API access on an existing box

A manager is "a box with the `manager` tag **and** Discobox API access". For a box that already
exists:

- `GET /projects/{p}/sandboxes` (the listing the app already polls) and `GET …/sandboxes/{id}`
  return `discoboxApi: true|false` on the box. `Sandbox.discobox_api: Option<bool>` in
  `src/model.rs` already deserializes it. `Some(true)` is granted; `Some(false)` or `None` is
  not granted (older servers omit it, so `None` should read as *unknown*, not *no*).
- A box that asked for access and wasn't given it has a pending `apiAccess` approval
  (`kind: "apiAccess"`, `sandboxId`, `reason`), which is what *Turn on Discobox API* in the
  sidebar is. So the states are: `discoboxApi == true` → can start workers; pending `apiAccess`
  request for the box → *waiting for you* (offer Review); otherwise → *can't start workers*.
- A manager whose box says `discoboxApi != true` should show as **can't start workers** on
  its card and in the panel's Workers tab, with the same *Turn on Discobox API* approval, instead
  of looking healthy and failing when it tries `discobox` calls. A box can't turn this on for
  itself: from inside, every call is refused until a person approves (see the discobox skill).
- Enabling on an existing box goes through the approval, not through a client call; at creation
  it's `discoboxApi: true` in the create body (`create_box_call`; pinned by a test).

## 9. Multiple computers

### What the new shell does today

The new shell reads `s.scoped_hosts()`: every computer, or the one in `prefs.scope`. There is
**no switcher in the new shell**. `SetScope` is only dispatched from Classic's box list
(`psycho/boxes/list.tsx`, *Show all computers*) and from Classic's Computers section
(`src/ui/sidebar.rs`: *All computers* plus a row per computer). The scope pref is shared, so a
scope chosen in Classic is what the new shell shows.

| Computers | What the new shell shows |
|---|---|
| **0** (no server chosen and none saved; `hosts::configured` returns a problem) | Nothing helpful. `loaded` stays false, so the sidebar draws its section titles with no empty-state copy and no computer name; I found no "connect a computer" state on Home (not checked at runtime). The problem text from `configured` goes to the notice at launch only. **Gap.** |
| **1** | The brand row says its name (*Demo* in demo, else the computer's name, truncated). Everything is that computer's. Connection trouble shows on the box rows (dimmed) and in the harness pages; there is no sidebar-level "can't reach" line. |
| **2+, all scope** | No computer name on the brand row (`computer()` returns none unless exactly one is in scope). Managers, workers and boxes of every connected computer are merged into one tree; a box's sub line doesn't say which computer (Classic does in this scope, via `show_computer`). Needs you merges approvals from all. |
| **2+, one in scope** | As 1, with the chosen computer's name. |

Unreachable computers: a computer that isn't connected keeps its **last-known boxes**, drawn at
60% opacity (`BoxItem.reachable == false`), (whether its approvals keep being read I did not check). A computer that has
*never* connected contributes nothing and is not named anywhere in the new shell, so with two
computers where one is down the person sees only the other's boxes and no hint. Classic shows each
computer's state (a dot, the badge, *Connecting…*, *Connection issue*, *Not connected*) and a
context menu with *Retry now*, *Disconnect*/*Connect*, *Manage Resources…*; the model for all of
that already exists in `src/ui/psycho/connections.rs` (`ConnectionsModel`, with `scope_error`),
unused by the new shell.

### What Classic does (UX-SPEC §2.2)

A collapsible **Computers** section above the box list: *All computers* (only when there are 2+),
then one row per computer with an icon, its name (*(This computer)* for the local one), an
approval count, a connection dot with the badge as its label, and a resources button. Selecting
a row scopes the list and re-reads any inventory older than 5 s. The context menu has *Show All
Computers*, *Show Workspace*, *Manage Resources…*, *Retry now*, *Disconnect/Connect*. The empty
state offers *Show all computers* and *Connect* / *Retry now*.

### Proposal (small)

- The brand row becomes the switcher when 2+ computers exist: it already opens the app menu;
  give it a second popup (or make the computer name its own button) listing *All computers* and
  each computer with its state, backed by `ConnectionsModel` and `SetScope`. With one computer it
  stays a label, as now.
- In all-computers scope, say the computer on a row's sub line (reuse `show_computer`).
- A computer that is down gets a row in the same popup with its badge and *Retry now*, and the
  brand row shows a small warning dot while any computer in scope isn't connected. This is the
  smallest thing that tells the person why a box is missing.
- 0 computers: Home's first-run state says *Connect a computer* and opens Settings ›
  Connections (the editor already exists there).

## 10. Per-box stats for the pill bar

### What the API gives, and what's free

The box listing (`GET /projects/{p}/sandboxes`), which the app already polls for every
computer, carries a `runtime` object per box. Nothing new has to be fetched for the following:

| Fact | Field | Notes |
|---|---|---|
| State | `runtime.state`, `runtimeState`, `displayState` | already the lifecycle |
| CPU | `runtime.resources.cpu.vcpus` | cores in use now; only meaningful while running |
| Memory | `runtime.resources.memory.currentBytes` (and `residentBytes`) | while running |
| Disk | `runtime.resources.storage.totalBytes` (with `sourcesBytes`, `dataBytes`) | counts even when stopped |
| Processes | `runtime.resources.processCount` | |
| Last activity | `runtime.lastActiveAt` | `ago()` in `src/ui/psycho/managers.rs` formats it |
| When the state changed | `runtime.stateChangedAt` | added for the Archived section; for a running box it is probably when it last started, so **uptime ≈ now − stateChangedAt** while `running`; this is a guess from the field's name, so check it against a real box before labelling it "Running for" |
| Branch | `runtime.agentStatus.sources[primary].branch`, else tag `branch` | `Sandbox::branch()` |
| Repository | `config.source` | `Sandbox::repository()` |

The pool's resource reader (`src/resources.rs`, `Sort::reading`/`shown`, the Pool resources
sheet) reads exactly these `runtime.resources` fields from the same listing, plus
`GET /projects/{p}/pools` for capacity (`cpuVcpus`, `memoryBytes`, `storage.filesystem`, health
by `reportedAt`). The sheet's formatting helpers (`bytes`, `cpu`, `report_age`) are public and
reusable as they are. Readings are stale-checked against `reportedAt`; the pill must not show a
number older than about 90 s as if it were live (the pool health rule uses `-30..=90`).

### Git status and changes: not in the listing

I found nothing in the box record or the repo that reports *dirty*, *ahead/behind* or *changed
files* for a box, only the branch name. Options, cheapest first:

1. **Nothing**: show the branch only (free, and already in the header's second line).
2. **Run `git status --porcelain=v2 --branch` in the box** through the existing exec route (the
   Files view and the services reader already exec in a box). That gives branch, ahead/behind and a
   count of changed files in one call. But it's an **agent-routed read, and those can wake a
   stopped box** (the same caveat as the screen reads under fix 3), so it must run only for a
   running box, on demand (panel open) and not on a timer. **(not in the repo)** as a stats call.
3. Ask the server for a git summary: no such route is known to me; ask the server team before
   assuming one.

### What's cheap to show

- **Free, no new reads**: CPU (`1.2 cores`), memory (`3.4 GiB`), disk (`12 GiB`), "Running for
  2 hr", "Active 5 min ago". Drop each when its field is absent; show nothing for a stopped
  box except disk and last activity.
- **Pill bar**: it is already crowded (needs-you, ports, usage, shortcut hint) and drops pieces
  as the window narrows (`a_narrow_header_drops_the_pill_bar_a_piece_at_a_time`). Add stats as
  **one** pill, e.g. `1.2 cores · 3.4 GiB`, ranked below ports and above the shortcut hint, so it
  disappears first. Disk and uptime go in the panel's Details tab (the facts list), not the bar.
- **Git** belongs in the panel's Details tab behind option 2, fetched when the panel opens on a
  running box and refreshed by the Refresh button; never on a timer.
