# The new shell: design

Status: **approved for building**, from the onboarding prototype (`discobox --demo`) and its
wireframes ([onboarding README](../onboarding/README.md)). This document says what the new
shell is and how it fits the real app. [SPEC.md](SPEC.md) says screen by screen what to build,
and in which slices.

The prototype and its README are the reference for every screen, word and behaviour. Where
this document and the prototype disagree, the prototype wins; where the README's
[Decisions so far](../onboarding/README.md#decisions-so-far) (1 to 20) settle something, this
document does not restate it except to place it in the architecture.

- [Goals and non-goals](#goals-and-non-goals)
- [The user-facing model](#the-user-facing-model)
- [How it maps onto the app](#how-it-maps-onto-the-app)
- [What the server backs, and what is assumed](#what-the-server-backs-and-what-is-assumed)
- [Risks and open questions](#risks-and-open-questions)

## Goals and non-goals

**Goals**

1. **Managers are the first-class object.** A manager is a box that runs a repo's standing
   jobs and starts worker boxes for them. The window is organised around managers and what
   they need from you, not around a flat list of boxes.
2. **Harness first.** Nothing runs without a harness, so its state leads: first run opens on
   setting one up, Home leads with it, the sidebar marks it, and anything that needs one goes
   to setting one up instead of failing (decision 10).
3. **One place for what needs you.** Approvals are a *Needs you* list at the top of the
   sidebar's tree, on the workspace's pill bar and in its panel, and on Home (decision 8).
4. **The terminal is the workspace.** Every box, manager or worker opens on its terminal under
   a one-row header (header B, decision 17), with everything else in a panel that floats over
   the terminal or docks beside it and tucks into the header's pill bar (decision 18).
5. **Usage you can compare.** Each harness's limits and resets side by side, with numbers on
   every workspace's pill bar (decision 19). Only what the server can report.
6. **Onboarding is a conversation with your harness**, not a form. It looks at a repository
   with you, proposes a manager, and the app creates it as you when you confirm (decisions 1,
   13, 16).
7. **Ship in slices.** Each slice is usable on its own and verifiable in `--demo`. The slices
   that need no new server work ship first.

**Non-goals**

- **No forms for managers.** No factory/questions/access walkthrough and no empty manager
  without a repo (decision 1). Today's New box sheet stays, for plain boxes.
- **No scheduler, no server-side jobs or reports.** A job is the manager's own wake loop in its
  box, and a report is a file there (decision 15). The app shows them; it never runs them.
- **No billing.** Usage is each harness's own plan or key, shown as percentages with resets.
  No dollars, no tokens (decisions 6 and 19).
- **The computer is not first-class** in the main window (decision 9). Multi-computer support
  stays, in a box's properties and Settings → Connections.
- **No visual-design pass.** The wireframes are greyscale with one accent. The real views use
  `theme::Palette` roles; status colours return in a later pass.
- **The classic window is gone.** It was removed once the new shell was the default; what it did
  and the new shell does not is listed in PARITY.md (*Removed with the classic window*), and
  [Risks](#risks-and-open-questions) says what replaces search, grouping and multi-selection.

## The user-facing model

### Harness first

A **harness** is the coding agent a box runs: Claude Code, Codex, OpenCode or GitHub Copilot,
the server's harnesses offered here (decision 2). It is set up once per project: sign in with
the agent's own account, or attach an API key that is saved as an ordinary credential routed
only to its provider (decision 7). Either sets it up for every box that runs it (decision 11).
The app then checks that it runs, by starting a short-lived `harness-check` box, asking the
agent to say hello and removing the box (decision 12). One harness is the **default** for new
managers; a manager keeps the harness it started with, and the default can't be signed out
until another is the default (decisions 4 and 5).

Where harnesses stand is one of four things, and every surface reads the same one
(`harnessHealth` in the prototype's `copy.ts`):

| State | Means | Sidebar Harnesses icon | Home |
| --- | --- | --- | --- |
| none | No harness set up | accent dot, *Set up* | *First, a harness* (first run) |
| pending | Set up but not signed in or not checked | accent dot, *Finish* | first-run step 1, *Finish setting up …* |
| refused | A provider answered 401 to its sign-in or key | accent dot, *Sign in* | *…’s sign-in was refused* card |
| ready | Signed in and checked | ink dot, *Harnesses* | one *Ready* line |

### Managers, workers and boxes

- A **manager** is a box of its own that follows a factory repo's instructions and works on
  one repository. It has Discobox API access (a switch only a person turns on, decision 14),
  so it can start, stop and read the worker boxes it creates. Its **jobs** are wakes it sets
  in its box; its **reports** are files in its box (decision 15).
- A **worker** is a box a manager started for one piece of work, under it (`parentSandboxId`).
  It begins with no credentials and asks, like any box.
- A **box** is anything else: boxes you start yourself, in a tree by parent.

In the sidebar, a manager's box and everything under it belong to the manager; the rest are
yours, under Boxes.

### The Needs you inbox

Every pending approval (credential use or sharing, Discobox API access, adoption) is a row at
the top of the sidebar's tree with *Review*, and *All* opens the Inbox page. The same request
shows on the workspace's pill bar (*N needs you*), in its panel's Needs you section with
*Review*, on its manager's Overview as a banner, and on Home. Reviewing opens the approval
sheet, which is the only place to answer except the onboarding agent's cards.

### Nav B and header B

```
┌ sidebar 232 ─────────────┐┌ header B, 52 high ────────────────────────────────────────────┐
│ ● Discobox          DEMO ││ tm  terraform-manager  [Terminal|Files|Overview|Reports|Jobs]  │
│ H Home                   ││     Watching · Working…    ( 1 needs you  3 workers  1 port    │
│ NEEDS YOU · 1        All ││                              CC 78% · 5h / 64% wk  Ctrl+Shift+I)│
│ ▌Approve GitHub… Review  │├────────────────────────────────────────────────────────────────┤
│ MANAGERS              +  ││ terminal                                  ┌ panel, floating ┐  │
│ ● terraform-manager      ││                                           │ Overview …      │  │
│   └ ● Triage 4 new issues││                                           └─────────────────┘  │
│ BOXES · 3                ││                                                                │
│ ● Native macOS workspace ││                                                                │
│ ─────────────────────────││                                                                │
│ [Hs•]  [K]  [S]          ││                                                                │
└──────────────────────────┘└────────────────────────────────────────────────────────────────┘
```

- **Nav B** (decision 8): *Home* alone on top; a scrolling tree of *Needs you*, *Managers*
  (with "+") and *Boxes*; then Setup as three icons at the bottom: *Harnesses* (with its dot),
  *Credentials*, *Settings* (which opens Settings at Connections).
- **Header B** (decision 17): one row for every workspace. The name with its status under it in
  a fixed 150-wide column, the tabs inline with Terminal first, a spacer, then the pill bar. A
  box adds *Desktop*, *Details* and its primary action (*Start*, *Stop* or *Restore*).

### The panel: tucked, floating, docked

The panel is everything about the workspace that isn't its terminal (decision 18). It has
three states:

- **Tucked** (the default): the pill bar in the header. *N needs you* (accent), *N workers*
  (managers only), *N ports*, the harness's usage with numbers (*CC 78% · 5h / 64% wk*, accent
  at 75% of the 5-hour window or more), and the shortcut.
- **Floating**: a pill or the shortcut opens it at that pill's section, over the terminal, in
  the corner you picked (top right by default). Typing in the terminal tucks it.
- **Docked**: a column beside the terminal, which gets narrower instead of covered. Docking is
  one choice for the window: it stays docked as you move between managers, workers and boxes,
  and while docked a manager opens on its Terminal tab. *Float* undocks it.

A manager's panel has four sections (Overview, Services, Workers, Activity); a worker's and a
plain box's have Overview and Services. The panel replaces the old task
rail, which would squeeze the terminal beside it. The services rail is 52 wide and stands where
a docked panel would while it isn't docked (SPEC §3). *Details* is the panel at
its Details section, closed by default.

### Harnesses page and Usage in one view

*Harnesses* (Setup) has two tabs (decision 19):

- **Harnesses**: a card per harness, with its sign-in, check, default and which managers run
  it; and the way back to the onboarding conversation.
- **Usage**: a limit card per harness that reports usage (5-hour and weekly windows with their
  resets), side by side; a *No usage reported* card for the rest; the weekly window *By day* or
  *By week*; *By manager*; and *Where this comes from*. Only Claude and ChatGPT sign-ins report
  usage today.

### Onboarding: a conversation, no forms

Step 1 of 2 is the harness. Step 2 is a conversation with it, in an onboarding box of its own
(Chat, rebuilt from the harness's hook events, or Terminal, its real session). It asks which
repository to start with, asks for read-only access (a card), reports on issues, pull requests
and CI, asks what you'd like to do, digs in, and proposes a manager. What you decide is a card:
read access, the manager (*Create it*) and the manager's access (GitHub push and review;
Discobox API access, *Turn on* / *Leave off*).

### The app creates the manager, as you

The agent can't create boxes or grant access. When you press *Create it*, the app creates the
manager box with your identity, from the factory repo, as a box of its own (not a child of the
onboarding box), tagged `manager`, `factory=…` and `repo=…`, and says so in the conversation:
*You created … from …. It’s a box of its own, not part of this one.* (decision 13).

## How it maps onto the app

The new shell follows CLAUDE.md and [PSYCHOSCRIPT.md](../../PSYCHOSCRIPT.md): state and logic in
Rust, views in TSX that read a typed model and ask for changes only through `Action`, and
Rust host nodes for what scripts can't do.

### State (`src/app.rs` and modules)

| Module | Holds | From the prototype |
| --- | --- | --- |
| `src/app/shell.rs` (new) | Which screen the new shell shows (Home, a manager, Boxes, Inbox, Harnesses, Usage, Credentials, Onboarding), the manager tab per manager, and the panel: open, tab, corner, docked | `Prototype::{screen, current, panel_*}` and `Manager::tab` |
| `src/app/managers.rs` (new) | Managers and workers derived from the inventory: boxes tagged `manager`, their children by `parentSandboxId`, their jobs and reports as read from the box | `Prototype::managers` (fake) |
| `src/app/harness_check.rs` (new) | A running check per harness: its `harness-check` box, the step reached, the result or the failing step and why | `Harness::checked` (clock-driven) |
| `src/app/onboarding.rs` (new) | The onboarding box, its conversation as parsed events, the cards it raised, the pending manager proposal | `AgentSetup` (scripted) |
| `src/usage.rs` | Already: readings per computer and harness, polling. Adds history (kept readings) and per-box request counts | `USAGE` in copy.ts (sample) |
| `src/approvals.rs` | Already: pending approvals of every kind, the answer flow and its context fingerprint | `Prototype::approvals` |
| `src/prefs.rs` | New keys for the shell layout and the panel (see SPEC, Preferences) | none |

`State::tick` derives managers from the inventory each time it changes, as it does today for
the work inbox. Nothing in the new shell holds a reference into `State`; views get models.

### Views (TSX under `psycho/`)

| Script | View | Model (`src/ui/psycho/…`) |
| --- | --- | --- |
| `psycho/shell/sidebar.tsx` | Nav B | `shell.rs`: the `boxes` and `approvals` areas, managers, harness health |
| `psycho/shell/home.tsx` | Home and first run | `shell.rs` |
| `psycho/workspace/header.tsx` | Header B (replaces today's workspace header in the new shell) | `workspace.rs` plus the panel's pill counts |
| `psycho/panel/panel.tsx` | The panel and the pill bar | `panel.rs` (new): the workspace's approvals, services, workers, jobs, usage, activity |
| `psycho/manager/*.tsx` | A manager's Overview, Reports and Jobs tabs | `managers.rs` (new) |
| `psycho/harnesses/*.tsx` | Harnesses and Usage | `harnesses.rs` (new) on the `usage` area |
| `psycho/onboarding/*.tsx` | Steps 1 and 2 | `onboarding.rs` (new) |
| `psycho/credentials/*.tsx` | Credentials page, explainer, Inbox | the `approvals` area plus secrets |

Each is exported from `psycho/init.tsx` and listed in `VIEWS`. They follow the area rules in
PSYCHOSCRIPT.md: Rust formats what needs the clock (ages, resets), keys are stable ids
(`{ host, box }`), and nothing irreversible runs straight from a script.

### Host nodes and what stays in Rust

- **Terminal, files and shells** stay Rust and are placed by Rust under the scripted header,
  as the prototype does (`ui::prototype_live`, `with_panel`). They redraw every frame, so they
  sit beside the memoized scripts, not inside them. The wrapper around the terminal keeps one
  shape whether the panel is tucked, floating or docked, so the terminal is never remounted and
  keeps focus.
- **The panel** is a scripted view that Rust composes beside or over the terminal: floating
  with `pin` at the chosen corner, docked as a fixed-width column after a hairline.
- **Text input** (the chat composer, an API key field) is a Rust host node, as the prototype's
  `protoField` is.
- **The approval sheet** stays the Rust sheet (`src/ui/approvals.rs`) until it moves on its
  own, per PSYCHOSCRIPT.md. The prototype's sheet copy is the target for that move.
- **Popups and key routing** stay Rust: the box context menu (`contextMenu`), the chooser, and
  the panel chord in `route_app_key`.

### Server calls (`Jobs` and `Msg`)

Everything new talks to the server from worker threads through `Jobs`, and results come back as
`Msg` applied in `State::apply`, carrying the host's generation so a stale one is dropped. New
routes go in `src/client/api.rs`, named after the companion operations, with `/agent/` first
and `/api/` as the legacy fallback. The new shell needs no new operations for its first
slices: the inventory, approvals, services, files, usage and harness configs are all read
today. The harness check composes existing ones (`CreateBox`, `Execs`, `Screen`, `BoxAction`
purge). Onboarding needs server work (below).

### One window

There is no switch. `shellLayout`, View › Classic View and the prototype flag are gone;
`--classic` and `--new-shell` are accepted and ignored.

## What the server backs, and what is assumed

Checked against discobox-ai/discobox f8e2beb (2026-12-08) in the onboarding
[TODO.md](../onboarding/TODO.md). "Backed" means the app already has the operation.

| Element | Backed by | Status |
| --- | --- | --- |
| Boxes, parents, tags, lifecycle | `Sandboxes` (`GET …/sandboxes`), the project event stream | Backed |
| Managers and workers | Tag `manager` on the box, children by `parentSandboxId` | Backed (a convention the app sets when it creates one) |
| Needs you | `Approvals` (`GET …/approval-requests?status=pending`), answered with `Answer` (credential, trust, adoption, API access) | Backed |
| Services and ports | `Services` (`…/agent/services`), the app's own forwards | Backed |
| Limits and resets | `Usage` (the pool audit, `…/audit/http`): the 5-hour and weekly windows a Claude or ChatGPT sign-in reports | Backed, for those two only |
| Harness catalog, default | `Harnesses` (`…/harness-configs`), `SetDefaultHarness` (`PUT …/harness-configs/{id}/default`) | Backed |
| Signing a harness in | Harness management's candidate review (`HarnessDetails`, `HarnessChanges`, `SaveHarnessChanges`): sign in inside a box, then save the capture as the project's harness config | Backed |
| API key as a credential | `CreateSecret` with a route to the provider only | Backed |
| The harness check | Composed: `CreateBox` on the harness, read its agent's `Screen`, purge it | Backed primitives; the per-harness "say hello" invocation is the app's |
| Discobox API access | `discoboxApi` on `CreateBox`; later, answering an `apiAccess` request | Backed |
| Jobs | Wakes the manager sets in its box (`~/.discobox/wake/`, one file per wake, its time the file's modification time, its note the contents), read with `Files` | Backed by the box's own tools; the app reads files |
| Reports | Files under `~/reports/` in the manager's box, read with `Files` | A factory convention |
| Creating a manager from a factory | `CreateBox` with a repository | **Not backed**: the app's create refuses a repository (`REPOSITORY_CREATE_UNAVAILABLE`), and a second source for the target repo is undecided (TODO 7) |

The assumptions, and how each degrades when it doesn't hold:

| Assumption | What the design shows | How it degrades |
| --- | --- | --- |
| **The chat can be rebuilt from hook events.** The server has per-harness hook payloads and screen and input without attaching (ADR 0137), but no message stream. | Step 2's *Chat* tab: what you said, what it said, the tools it called, and cards in place. | *Terminal* only: the agent's real session, with the cards waiting on you pinned under it (the prototype already does this on its Terminal tab). The *Chat* tab is hidden for a harness whose hooks aren't parsed. Nothing is lost: cards come from approvals, not from the chat. |
| **The app can tell when the agent proposes a manager** (from a hook event, a tool call or a marked message). | The *New manager* card with *Create it*. | The onboarding prompt asks the agent to write its proposal as a file in its box (`~/.discobox/proposals/<name>.json`: name, repo, standing job, factory), which the app reads with `Files` and shows as the same card. No proposal file, no card: the agent says what it would propose and the user asks again. |
| **A refused sign-in can be detected.** The server lists a credential a host answered 401 to as refused (as `discobox-access list` shows it); the app would watch for that on a harness's key or sign-in. | Home's *…’s sign-in was refused* card, the sidebar's *Sign in* badge, the chat's banner with its composer off. | No proactive banner: Harnesses shows the harness as ready until its next check fails, and the check says which step failed and why. An expired OAuth sign-in may surface differently per harness. |
| **Usage history.** The audit log holds every reading; the app keeps only the latest. | Usage's *By day* (with today's pace projected) and *By week* chart. | The chart is hidden until the app has kept a week of readings; *Where this comes from* says so. Limit cards and resets are unaffected. Never sample data outside `--demo`. |
| **Per-manager attribution.** Audit records carry the box and the provider, so the app can count each box's requests; the provider's percentages are account-wide. | Usage's *By manager*: each manager's share of requests, its workers under it. | Hidden until counting lands. It is always a share of requests, never of quota, and says so. |
| **Output-reach tucking.** The panel would tuck when terminal output reaches it. | Not shown; only typing tucks it (decision 18). | Typing tucks it; docking keeps output uncovered. |
| **Activity.** There is no server activity feed. | The manager's Activity: created, cloned, report ready, workers started and finished, approvals answered. | What the inventory and the app saw: workers created and stopped (by box events), approvals answered from this app, reports appearing. Nothing about events before the app was running. |
| **The factory's files.** `FACTORY.md`, `~/reports/`, the wake notes are conventions, not server objects. | Report and Jobs tabs, *Open in Files*. | Reports shows the folder's files (or *No reports yet*); Jobs shows wakes by time with their note as the title, or the file name. |

## Risks and open questions

1. **Search, filters, grouping and multi-selection.** Nav B has none of the classic sidebar's,
   and the classic window that had them is removed. Search and switching go through the chooser
   (⌘K / Ctrl+Shift+K), which ranks boxes; grouping is the tree. Multi-select is back: picked rows get
   the bulk bar (SPEC §1) and the Archived section keeps its ticks and *Purge*; bulk *Restore* is
   not back, since archived boxes aren't rows. Open: whether filters return.
2. **Boxes needing attention vs approvals.** The classic inbox's *Needs you* includes boxes
   whose agent is waiting or failed; nav B's is approvals only, and a box needing attention
   shows its accent light in the tree. Confirm that's enough.
3. **What makes a box a manager.** The `manager` tag the app sets is the rule here. A box an
   agent or the CLI made with Discobox API access and children could also count; decide
   whether to show those as managers.
4. **Where the panel's open state lives.** The prototype keeps open or tucked as one setting
   and docking as one window-wide choice. Persisting docked and the corner as preferences is
   proposed (SPEC); open stays per run.
5. **The onboarding box.** Kept after onboarding (the Harnesses page's *Open the conversation*
   assumes so) or archived; whether it counts against quota (TODO 17).
6. **Creating a manager from a factory** needs the server to accept a repository on create and
   a decision on the second source (TODO 6 and 7). Onboarding's last slices wait on it.
7. **Factory name.** `discobox-ai/factory-demo` is a placeholder (TODO 1).
