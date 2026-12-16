# The new shell: implementation spec

What to build, screen by screen, and the order to build it in. [DESIGN.md](DESIGN.md) says why
and how it fits the app. The decisions behind it are the onboarding README's
[Decisions so far](../onboarding/README.md#decisions-so-far) (1 to 20), which this spec does not
restate. The open server questions are in the onboarding [TODO.md](../onboarding/TODO.md).

**Copy.** Every string below is verbatim from the prototype (`psycho/prototype/*.tsx` and
`copy.ts`, as of commit 2639dff). Where this spec quotes only some of a screen's copy, the
prototype file named in its heading holds the rest, and it is the reference: port its copy as
it is. Placeholders are in angle brackets: `<Agent>` is a harness's name (*Claude Code*),
`<short>` its short name (*CC*), `<n>` a count. Curly quotes and apostrophes are as written.

**Conventions for every screen**

- *Demo* means `--demo`: the demo computer and its sample boxes, approvals, usage and harness
  configs. Nothing in this spec runs against a real server while testing (CLAUDE.md).
- *Loading* is the first fetch of an area for the active computer; later refreshes keep what's
  shown. *Error* is the area's last fetch failing; the classic window's wording for it
  (`ui::text::error_line`) is reused, as are its *Refresh delayed* and offline states.
- Keys are written for macOS. Elsewhere ⌘ is Ctrl, and a chord that would reach a terminal
  becomes Ctrl+Shift (§7 of the UX spec).
- Each acceptance check is a test: a behaviour test in `src/app.rs` (or the module), a
  `scene_*` accessibility test, a `parity_*` pixel test when a Rust view is replaced, or a
  `--snap` scene to look at.

**Contents**

1. [Sidebar (nav B)](#1-sidebar-nav-b)
2. [Header B](#2-header-b), with [the task rail (2a)](#2a-the-task-rail)
3. [The panel](#3-the-panel)
4. [Manager tabs](#4-manager-tabs)
5. [Home](#5-home), and [Work (5a)](#5a-work)
6. [Harnesses](#6-harnesses)
7. [Usage](#7-usage)
8. [Inbox and the approval sheet](#8-inbox-and-the-approval-sheet)
9. [Credentials](#9-credentials)
10. [Harness setup (step 1 of 2)](#10-harness-setup-step-1-of-2)
11. [Onboarding conversation (step 2 of 2)](#11-onboarding-conversation-step-2-of-2)
12. [Preferences](#12-preferences)
13. [Slices](#13-slices)

## 1. Sidebar (nav B)

Prototype: `shell.tsx`. Width 232. The window's only sidebar (the classic one is gone).

**Layout, top to bottom**

1. Brand row: a dot, *Discobox*, and the computer's label (*Demo* in demo).
2. *Home*, then *Work* (the work inbox, §5a), and under them the search field *Find a box* with the filter menu's button
   (*Filter and group boxes*), then a chip for each filter that is on (*Finding a box*, below).
3. A scrolling tree:
   - **Needs you.** Section title *Needs you · <n>* (or *Needs you* at zero), with *All* that
     opens the Inbox. One row per pending approval: accent bar, `approvalShort` (*Approve GitHub
     access*, *Approve GitHub sharing*, *Turn on Discobox API*), the box it's for, and *Review*.
     Empty: *Nothing needs you.*
   - **Managers.** Section title *Managers* with "+" (accessible label *New manager*). One row
     per manager with its status light, then its workers indented under it with their own
     lights. Empty: *A manager follows a factory repo and runs its jobs. Ask your harness for
     one with +.* when a harness is ready, otherwise *A manager runs on a harness. Set one up
     first, then ask it for a manager with +.*
   - **Boxes.** Section title *Boxes · <n>*: every box that isn't a manager or under one, as a
     tree by parent. Empty: *Boxes you start yourself show up here.*
   - **Archived.** Only when a box is archived: *Archived · <n>*, collapsed by default, last in
     the list. Open, each row has a tick, the title, *Purged automatically in 5 hr.* (the
     server keeps an archived box 24 hours, counted from when it was archived; without that
     time, *Purged automatically 24 hours after it was archived.*), and *Restore* and *Purge*,
     which open the same confirmation sheets as the box menu. *Select all* and *Purge <n>*
     (the ticked ones, together) sit in the header. Archiving a box, from the ⋯ menu or the
     sidebar row's menu, opens the section, with nothing ticked: a purge is permanent, so it starts only from a deliberate tick or a row's Purge.
   - **Bulk bar.** When two or more rows are picked (⌘/Ctrl-click adds or removes one, ⇧-click
     a range of the rows drawn; a folded section or manager is never reached), a card sits
     between the list and Setup, one line tall: *N selected*, *Select All* (every row drawn on
     the picks' computer; neither it nor a range takes the pinned *Current box*) and *Actions…* (a menu of what every picked box allows: *Start*,
     *Stop*, *Archive*, *Upgrade*, *Repair Selected…*); its tooltip is *⌘-click or ⇧-click to
     select boxes. Bulk actions apply to one computer at a time.* Each item opens the same confirmation sheet as the box menu.
     A picked row's own menu reads *<Action> N Selected Boxes…*; every other box menu (the
     header's ⋯) acts on its own box. Delete asks to purge the open box. Bulk *Restore* is not
     back: archived boxes aren't sidebar rows, so they are restored one at a time from Archived,
     where purging them together also stays (*Select all*, *Purge <n>*).
4. Setup, three icons in a row: *Harnesses* (glyph *Hs*), *Credentials* (*K*), *Settings*
   (*S*). The Harnesses icon carries the harness state: an accent dot and the badge *Set up*,
   *Sign in* or *Finish* (none, refused, pending), or an ink dot when ready (DESIGN, Harness
   first).

The prototype's footer (*Prototype on sample data…*, *Classic view*, *Start over*, *Simulate a
refused sign-in*) is not ported; there is no *Classic view*: the classic window was removed (§12).

**Behaviour**

- Selecting a row opens it: a manager its page (§4), a worker or box its workspace (§2).
  The selected row is highlighted and is the window's selected box, as in the classic sidebar,
  so the chooser, ⌘R and the menus act on it.
- "+" with a harness ready opens the onboarding conversation (§11), and with none opens harness
  setup (§10). Never a form (decision 1).
- *Review* opens the approval sheet for that request (§8).
- `approvalShort` generalises the prototype's GitHub copy to the real request: *Turn on Discobox API*
  for API access, *Approve <name> sharing* for a credential that delegates, *Approve <name> access*
  for any other credential (*GitHub* in the prototype), and the request's own title for the rest.
- Lights: accent when the box needs attention (`boxAttention`: waiting for you, failed),
  ink when running, a ring when stopped.
- A box's context menu is the classic one (`contextMenu` host node).

**Finding a box**

- *Find a box* narrows Managers, Boxes and Archived in place as you type: every word, in any
  order and case, must be in the box's name, id, repository, branch, description, harness, model,
  tag values or its computer's name. × or Esc empties it. *Needs you* is never narrowed.
- The menu has a state (*All boxes*, *Running*, *Needs attention*, *Archived*), *Group by*, and
  *Filter by tag…* (*Match all* or *Match any*; `key` is any value, `key=value` that one) with
  *Clear tag filters*. The state and each tag show as chips with ×, the tags after *All:* or
  *Any:*. *Needs attention* is a failure, a waiting request, or a light that says so.
- While the list is narrowed every section, manager and group is open and can't be folded, and a
  manager stays for a worker that matches. Empty ones aren't drawn, except the section with "+"
  (*Managers · 0*), so a new manager can always be started.
  The selected box is pinned under *Current box* when it is hidden. Selecting another box from
  there keeps *Current box* in place, with that box, until the search or a filter changes, so
  the rows don't move under the pointer. Nothing found: *No matching boxes*, *Clear filters*, and
  *Show all computers* when one of several is in scope.
- *Group by* is *Parent box* by default: the tree of this section. *Repository*, *Harness*,
  *State* and *Tag…* put every box, managers and workers too, in groups under *Boxes*, each with
  its count and folded from its header; *None* is one flat list. There is no Managers section
  then, and its "+" is on Boxes. The grouping and folded groups are kept in the
  preferences; the search and filters are not.
- The arrow keys, ranges and Archived's *Select all* and *Purge <n>* act only on what is drawn.
  The arrow keys reach the pinned *Current box*; an action on every listed box never includes it
  (`Listing::matching`). A tick that a filter hides is kept, and is not counted or purged until it
  shows again.

**Keys**: ⌘K (Ctrl+Shift+K elsewhere) opens the chooser, which jumps to a box anywhere.
Ctrl+⌘S (Ctrl+Shift+B) hides and shows the sidebar. ⌘R (Ctrl+Shift+R) refreshes.

**Data**

| Element | Source |
| --- | --- |
| Needs you rows | `approvals` area ← `Approvals`, `GET /projects/{p}/approval-requests?status=pending` |
| Managers, workers, Boxes | `boxes` area ← `Sandboxes`, `GET /projects/{p}/sandboxes`, plus the event stream; managers by tag `manager`, workers by `parentSandboxId` (`src/app/managers.rs`) |
| Harness dot and badge | `Harnesses`, `GET /projects/{p}/harness-configs`, and the last harness check (§6) |

**States**: loading shows the sections with no rows and no empty text; offline shows the
classic offline line under the brand row; demo shows *Demo*.

**Acceptance**

- `scene_shell_sidebar`: the sections are headings, each row a button with its name; *Review*
  and *All* are buttons; the Harnesses icon's label includes its badge.
- A box tagged `manager` lists under Managers with its children under it, and not under Boxes;
  an untagged box with children lists under Boxes as a tree.
- With no harness configured, "+" goes to harness setup; with one ready, to onboarding.
- Answering an approval elsewhere removes its row without a refresh.

## 2. Header B

Prototype: `manager.tsx` (manager header) and `boxes.tsx` (box header). One row, 52 high, then
a hairline. The terminal (or files) fills the rest, placed by Rust.

**Manager header**: a 28 tile with its initials; a 150-wide column of its name and, under
it, a light and `managerStatus` (*Idle*, *Waiting for you*, *Running first job*, *Watching*);
the tabs *Terminal*, *Files*, *Overview*, *Reports*, *Jobs* as a segmented control, Terminal
first; a spacer; the pill bar (§3). Its subtitle, where shown (Home, Overview), is
`managerSubtitle`: *Working on <repo> · main · from <factory>*, or *No repository yet*.

**Box header** (a worker or a plain box): the tile; the name (a worker shows its task title),
and under it the light and *<lifecycle> · <sub>*, where sub is *<box> · <age or state> · a
worker of <manager>* for a worker, *Manager · <repo>* for a manager's own box, and *<repo> ·
<branch>* otherwise; *Terminal* and *Files*; a spacer; the pill bar; *Open in editor* and
*Workspace tools* (below); *Desktop* (*Opening…*
while it opens; off while stopped or pending); *Details* (opens the panel at its Details section, or tucks it);
and the primary action *Start*, *Stop* or *Restore* (primary style, *Stop* secondary), or
*Repair* for a failed box, which can't be started. The *Ports* pill is hidden when there are
none, and the whole pill bar with it when it is empty. While
an action runs: a row *Working on it…* under the header (a start has its own, the state row below).

**Open in editor and Workspace tools** (every box, managers too), between the pill bar and
*Desktop*: the preferred editor by name (ghost; the last one used if it is still installed, else
the only one), the editor menu (the `code` icon, *Editor*, or *Looking for editors…* until the
first discovery), and the workspace tools menu (the `layers` icon: *Audit*, *Tools*). The editor
menu lists the preferred editor first, as *<Editor>* or *Start & Open in <Editor>…*, then
*Locate Editor…* (UX-SPEC §2.19). As the header narrows the name goes first, then the tools
button, then the editor button. They are actions, so they come before parts of the pill bar: the
name shortens the usage pill to its numbers, the tools button can take the whole usage pill (its
warning colour with it), and the editor button alone can take *Workers* and *Ports* too. The
panel still has all of them, and *Needs you* always stays. The box menu (⋯ and a box's context menu) always has *Open in Editor*, and for the
open box *Audit* and *Tools*. The editor button is off while the box can't open (offline, the
demo, archived, changing state). *Audit*, and a session opened from *Tools*, draw beside the
terminals, so opening one leaves a page (Activity, Overview, Reports, Jobs) for Terminal and
restores maximized Files to the split; neither is read again while it isn't drawn. The confirmation that starts a box is keyed by its launch.

**Empty** (Boxes with nothing selected): *Boxes* and *Pick a box in the sidebar to open its
terminal.*

**Behaviour**

- A manager's header has no Desktop or Details (its panel carries services, §3); under its name
  it shows its light and `managerStatus` (*Stopped*, *Waiting for you*, *Watching* until jobs
  land), its pill bar adds *<n> workers* (opens the panel's Workers tab),
  and *Start* (or *Repair*, *Restore*) shows while its box isn't running. Its *Needs* pill counts
  the manager's box and its workers. A manager opens on Terminal, and leaving it forgets the page.
- Terminal and Files switch the same box's pane, as the classic workspace's modes do; the
  terminal is never remounted by the header, the pill bar or the panel (it keeps focus and
  scrollback).
- A manager's Terminal and Files tabs show its box's terminal and files; Overview, Reports and
  Jobs are scripted pages (§4).
- The services rail stands beside the workspace while the panel isn't docked (§3). There is no
  separate Details view or inspector: **the panel is the one place that shows a box's facts** (§3).
  The task rail (§2a) shows other boxes, the open one's tasks, beside its terminal.
- After the tabs, *Show tasks* / *Hide tasks* (an icon) toggles the task rail. It is there only
  while the open box's family has tasks. While the agent is maximized (§2a), *Restore agent layout*
  (an icon) follows it.
- Below the pill bar's last compact step, the name column goes from 120 to 80 wide, so the header
  still fits a 1000-wide window.

- Header B is the only header row: the window has no toolbar. The sidebar's brand row opens the app
  menu where there is no menu bar (Linux, Windows). On macOS a 28-high strip under the traffic
  lights drags the window.
- **The status bar.** One 30-high row at the window's foot, on every page
  (`psycho/shell/statusbar.tsx`), does what the classic toolbar and status bar did. Left: the
  sidebar button (*Toggle sidebar*), *Approvals (<n>)* (opens the Inbox; *Approval inbox
  unavailable* when it can't be read and nothing is listed) and, while a chord waits for its second
  key, its hint. Right: the active computer with *Reconnect*, only while it isn't connected
  (decision 9); *Manual refresh*, *Details paused* or *Usage paused* when reads are; *New shell* or
  *Shells · <n>* (a spinner beside it while a shell is opened or closed) and *Reload terminals*, only while an open box's
  workspace has its terminals on screen (the terminals of sign-in and Getting started don't get them); and *Refresh
  workspace*. It is always there, so nothing it says resizes the terminal, and the sidebar's button
  is in reach while the sidebar is hidden. The chords are unchanged (§1).
- **The state row.** While the box isn't running, header B has a row under it, as the classic
  stopped bar did: *Starting box…* with what it waits for (the server's preparation status,
  *waiting for source delivery*, or *Waiting for Discobox to finish preparing this box.*);
  *Source delivery failed* with the error and its *do not create again*; *Box · Needs attention* when
  the box waits for a source this window isn't delivering (the app was restarted since); or, with the terminal
  showing, *Box stopped* (*Box · Archived*, …) and *Saved terminal output is read-only. Start the
  box to continue working.* / *Restore the box to continue working. Saved terminal output is
  read-only.* The button is the header's own. A delivery that fails while its box isn't on screen
  is also said in the notice. Other actions keep *Working on it…*.
- The agent's terminal has no row of its own (no *Agent* tab, or maximize; *Reload terminals* is in the status bar): the
  *Terminal* tab is the agent's terminal. Extra shells keep the classic shell tab bar, which
  shows once one is open (the new-shell chord or the status bar's *New shell* opens the first).
  Header B has no room for a shells control at the narrowest window, so it is in the status bar.

**Keys**: ⌘⌥I (Ctrl+Alt+I elsewhere) is *Toggle Inspector*: it expands or collapses the side panel (§3). The panel's chord
(⌘I, Ctrl+Shift+I) is a different key and belongs to the panel's toggle pill (§3). The classic
workspace's pane and shell chords are unchanged.

**Data**: the box from the `boxes` area; Desktop, primary action and pending state from the
workspace model (`src/ui/psycho/workspace.rs`), whose actions already exist (`BoxAction`,
`OpenDesktop`).

**Acceptance**

- `parity_header_b_box` and `parity_header_b_manager` against the prototype's scenes
  (`proto-box-panel`, `proto-manager-terminal`), within the parity tolerance.
- `scene_header_b`: the tabs are tabs with one selected; Desktop, Details and the primary action
  are buttons with their state (disabled when they are).
- Starting a stopped box from *Start* shows *Starting box…* and then *Stop* (demo).
- Switching Terminal → Files → Terminal keeps the terminal's scrollback and focus.

**Files as a split, not a takeover (new shell).** *Files* splits the workspace: the terminal on one
side, the files on the other, with a draggable divider and the terminal still live. The split is
side by side when the content is at least 1100 wide, and stacked (terminal above, files below) in
a narrower window, so the terminal never gets squeezed. The divider's ratio is remembered in the
prefs per orientation (`paneFractions["files-split-h"]` and `["files-split-v"]`, default 0.55 for
the terminal). The Files header has *Maximize* (the old full view, which hides the terminal; it
reads *Restore split* while maximized) and *Close*. *Close*, or Esc outside the terminal, returns to
the terminal alone with the keyboard in it. Opening Files always starts as a split. The classic
window's Files pane is unchanged (it replaces the terminal).

### 2a. The task rail

A lead's tasks beside its terminal: a worker's terminal, files, changes and services without
leaving the lead. It is closed until asked for: opening a lead from Work (§5a) opens it, and so
does *Show tasks* in the header.

**Placement**: a split like Files, with a draggable divider whose ratio is remembered
(`paneFractions["tasks-split-h"]` and `["tasks-split-v"]`, default 0.64 and 0.55 for the terminal). It is
beside the terminal from 760 wide (less the services rail, §3), and under it below that. It shows only where the terminal does:
Files, the managers' pages and a worker's Activity hide it, and it is back with the terminal. The
floating panel (§3) floats over the terminal's side only, so the rail and an open task's header stay
in reach (classic hid the rail while the inspector was open).

**The list** (`taskList`): *Tasks · <n>* over the lead's name, then for each lead its issue and pull
request links (only a listed link opens, in the browser) and a card per task: light, title,
status, and the latest activity. The open box's own card is checked and does nothing. *No child boxes
reported.* when there are none. *Maximize agent* and *Hide tasks* sit at the end of the header.

**A task** (`taskHeader`): *Tasks* goes back to the list; the title; *Start Box* for a stopped one;
*Reload task*; *Review approvals (<n>)*, which opens the approval sheet for that box; and four tabs:

| Tab | Shows |
| --- | --- |
| Terminal | The task's agent, attached while live terminals are on, else its screen (*Preview · read-only*, or *Saved terminal state · Read only* for a stopped box) |
| Files | The task's files. If the box stops while this tab shows, the listing stays, *Saved file listing · Read only*: no row opens, uploads or drags. It goes with the tab: leaving it, or opening an already stopped task, leaves *Start this box to open its files.* |
| Changes | Its review session, or *Start this box to open its changes.* |
| Services | Its services, drawn as the panel's are (§3) |

*Start Box* and *Review approvals* carry and are keyed by the box and what they show
(docs/REVIEW.md, P3), so a press drawn for one task never reaches another.

**Maximize agent** is focus mode (leader `z`, *Maximize Agent* in the commands): the sidebar, the
task and services rails, Files and extra shells hide until *Restore agent layout*, which brings back the terminal
that was in front, and Files with its folder. A transfer goes on meanwhile. From a page over the
terminal (a worker's Activity, a manager's Overview, Reports or Jobs) it shows the agent first, and
*Restore* goes back to the page. Where no box is open it does nothing. A page without a box header
reached meanwhile (Harnesses, from the panel's *Usage*) has *Restore agent layout* at its top.

**Keys**: Esc outside the terminal goes from a task to the list, with the keyboard on its card, then
closes the rail with the keyboard in the terminal. Opening a task puts the keyboard on *Tasks*, not in a terminal.

**Data**: families from the inventory (`src/work.rs`); the task's execs, screen, files, review
and services by the same routes as the open box's.

**Acceptance**: `src/app/tests/task_rail*.rs` and `new_shell/task_rail.rs`; snaps
`task-rail-closed`, `task-rail`, `task-rail-links`, `task-rail-manager`, `task-maximized`,
`task-approval`, `task-panel`, `task-terminal`, `task-live-terminal`, `task-files`, `task-files-saved`,
`task-changes`, `task-services`.

## 3. The panel


**One place for a box's facts (merge of Details).** The panel's sections are Overview, Details,
Services, and (a manager's) Workers and Activity. *Details* lists the box's facts (box id, status,
pool, platform, model, harness, and what the server reports of its git, disk, created and source)
with its description, then its *Tags*. *Services* is the full services-and-ports list (desktop with
*Open Desktop*, each service with its forwards, other ports, *Reconnect ports*); the Overview shows
the same model in short, with a link to the section. Each is built from the models the Details view
used, so the pill bar and the panel can't disagree. The header's *Details* button opens the panel at Details; a manager's
panel has the section too.

Prototype: `panel.tsx`; placement in `src/ui/psycho/prototype.rs` (`with_panel`,
`PANEL_WIDTH`). One panel per window, about the open workspace.

**Pill bar** (tucked, in the header). In order, each a button:

| Pill | Text | Shown | Opens |
| --- | --- | --- | --- |
| Needs | *<n> needs you* (accent) | n > 0 | Overview |
| Workers | *<n> worker* / *<n> workers* | a manager with workers | Workers |
| Ports | *<n> port* / *<n> ports* | always | Services |
| Usage | *<short> <s>% · 5h / <w>% wk*, accent at s ≥ 75; *<short> · no usage reported*; *No harness* | always | Overview |
| Toggle | the shortcut, e.g. *⌘I* or *Ctrl+Shift+I*; label *Open the panel* / *Tuck the panel* | always | toggles |

The bar's outline is accent while the panel is open or docked.

The bar shrinks before the header overflows, so the *⋯* menu never leaves the window: first the
usage pill shows only its numbers (*38% / 62%*), then the toggle drops its shortcut and reads
*Panel*, then the usage pill goes, then Workers and Ports. Needs you and the toggle always stay.

**Panel**: the workspace's name with its link (*Its box* on a manager's page, *Its manager*
on a worker, *Manager page* on a manager's box), the tabs, the section, then the footer.

- Tabs: *Overview*, *Services*, *Workers*, *Activity* for a manager; *Overview* and *Services*
  for a worker or a box.
- Overview: *Needs you* (rows with *Review*; empty *Nothing needs you.*), *Workers <n>*
  (managers; empty *Workers it starts show up here.*; each with *Open*), *Services and ports*,
  *Jobs* (managers; empty *No jobs yet.*), *<Agent> usage* with the *Usage* link (rows for the
  5-hour window and *Week* with *resets <when>*; *<Agent> reports no usage Discobox can read.*;
  *No harness.*), *Activity* (managers).
- Services: each service with its ports (*not forwarded yet* until forwarded) and *Forwarded
  while this window is open.* Empty: *No services yet. Ones its box declares, or that its agent
  starts, show here with their ports.*
- Footer, floating: four corner buttons (*Top left*, *Top right*, *Bottom left*, *Bottom
  right*), *Dock*, the tuck button, and *Typing in the terminal tucks it back into the pill bar.
  Pick a corner, or Dock it beside the terminal.* Docked: *Float* and *Docked here: the terminal
  is narrower, and nothing covers it. Float puts it back over the terminal.*

Slice 4's choices where this section was silent: the *Ports* pill hides at zero (a pill that says
*0 ports* is noise), and the pill bar's usage and toggle show always. A manager's *Activity*
section and tab say *No activity yet.* until slice 8. The *Usage* link opens Settings →
Harnesses until the Usage tab exists (§7). A manager's *Manager page* / *Its box* link switches
between its Overview page and its Terminal. The panel sits on any open box's workspace,
including a manager's pages. Docked and the corner are preferences (§12); open and tab are
not. The ports are read (the services session) whenever a box is open in the new shell, so the
pill counts them while the panel is tucked.

**Behaviour**

- Tucked by default. A pill opens it floating at the pill's tab; the toggle or the chord
  opens it at the last tab, or tucks it.
- Floating: pinned over the terminal at the chosen corner (default top right), `PANEL_WIDTH`
  wide. A key typed into the terminal tucks it, and the key still reaches the terminal. Focus
  stays in (or returns to) the terminal when the panel opens from a pill or the chord.
- Docked: a column after a hairline beside the terminal, which is resized narrower (the PTY
  gets the new size). Typing doesn't tuck it. Docking is window-wide: moving between managers,
  workers and boxes keeps it docked, and a docked manager opens on its Terminal tab, focused.
  *Float* returns it to floating.
- The link navigates; the panel keeps its state across the move.
- *Review* opens the approval sheet (§8); *Open* opens the worker's box; *Usage* opens the
  Usage tab (§7).

**Keys**: ⌘I on macOS, Ctrl+Shift+I elsewhere (`PANEL_CHORD`), handled in `route_app_key`
before the terminal sees it.

**The side panel and the services rail.** The classic window's inspector is the docked panel: a
column beside the terminal with the box's services and facts. *Toggle Inspector* (⌘⌥I,
Ctrl+Alt+I elsewhere) expands it at Services or Details, whichever showed last
(`inspectorSection`), and collapses it. While it is collapsed, a 52-wide **services rail** takes
its place at the right edge of any running box's workspace, pages included:

- *Open inspector* (the panel icon) at the top expands the side panel.
- Under it, an icon per forwarded port, Desktop first (a monitor, then a globe
  for a web port and the network icon for any other), with the local port as its caption. A
  press opens Desktop (one served over HTTPS opens in the browser) or a web port, asks *Open as HTTP* or *Open as HTTPS* for another TCP port,
  and copies a UDP port's address. A secondary press opens the port's menu (with *Copy Address*).
- A spinner while ports are being found; an alert with the reason when forwarding failed, which
  opens Services.

The rail is there as soon as the box runs, ports or not, so the terminal isn't resized when they
arrive. A floating panel leaves it in place; a docked one replaces it. It hides in focus mode, and
always with Settings › Appearance › *When inspector is collapsed* on *Hide completely*
(`inspectorCompactRail`). The *Services* command opens the panel at Services.

**Data**

| Section | Source |
| --- | --- |
| Needs you | `approvals` area, filtered to the workspace's box (a manager: its box and its workers) |
| Workers | `managers.rs`: the manager box's children, from `Sandboxes` |
| Services and ports | `Services` (`…/agent/services`, `/api/` fallback) and the app's forwards |
| Jobs | `Files` on `~/.discobox/wake/` in the manager's box: a wake's time is the file's modification time, its title the file's first line (§4) |
| Usage | `usage` area: the reading for the box's computer and harness (`src/usage.rs`) |
| Activity | `managers.rs`: what the app saw (DESIGN, assumptions) |

**States**: loading sections show nothing until their first read; a box with no harness
shows *No harness*; a stopped box's services section shows its empty text. Demo: the seeded
manager's panel with one request, three workers and a port.

**Acceptance**

- `parity_panel_floating`, `parity_panel_docked` against `proto-panel-open`, `proto-panel-docked`,
  `proto-box-panel` and `proto-worker-panel`.
- `scene_panel`: pills are buttons with their text; tabs are tabs; corners and Dock/Float are
  buttons with their labels.
- Behaviour: a typed key tucks a floating panel and is delivered; while docked, typing doesn't
  tuck it; dock → open a worker → open its manager keeps it docked, lands on Terminal and the
  terminal has focus (port the prototype's `any_open_box_gets_the_panel_and_the_dock_follows`).
- The terminal keeps the same node (not remounted) through tucked → floating → docked.
- The chord is Ctrl+Shift+I on Linux and Windows and never reaches the PTY.

## 4. Manager tabs

Prototype: `manager.tsx`. Overview, Reports and Jobs are scripted; Terminal and Files are the
manager box's own panes.

**Overview**

- A banner per pending request for this manager or its workers, with *Review*.
- *Latest report* with *Open report*: its title, *Finished <ago>*, and its first paragraph.
  Before one exists: *No reports yet*.
- Workers: each with its light, title, `taskSub`, *Open box →*, and *Review approvals (1)* when
  one waits. Empty: *Workers the manager starts show up here.*
- *Activity*: the manager's activity lines (`activityText`).
- *Access*: *Discobox API access: on* or *Discobox API access: off. It can’t start workers*;
  what it holds (*Holds nothing yet*); *Its workers may ask for it. None has yet.* / *Not shared
  with its workers.*

Slice 3 draws the Overview from the inventory and approvals alone: `managerSubtitle` under
the title, the banners, the workers (*Open box →*, *Review approvals (n)*) and *Latest report*
as *No reports yet*. *Activity* and *Access* wait for data the app doesn't read yet (the
manager's activity lines; its Discobox API access and credentials), so they aren't drawn rather
than guessed. A stopped manager says *<name> is stopped. Start it to wake its jobs.*

**Reports**: the files in `~/reports/`, newest first, the selected one rendered as Markdown
with *Open in Files*. Empty: *No reports yet* and *The first assessment is still running.*
while its first job runs. The prototype's metrics and lists are sample content of a report,
not UI: the real tab renders the file.

**Jobs**: *Jobs* with the help *Jobs are the manager’s own. It wakes itself in its box, does
the job, writes a report there, and sets its next wake.* (`JOBS_HELP`). One row per wake file:
its title (first line of the note, or the file name), when (`jobWhen` style, from the file's
modification time), and its status. Empty: *No jobs yet.* *Make it a job* (from a report's
suggestions) asks the manager in its terminal; it's slice 8's stretch, not required.

**Built so far (slice 8)**: `src/app/manager_files.rs` lists `~/reports` and `~/.discobox/wake` with
`Files` while a running manager's Overview, Reports or Jobs page, or the panel, shows (every 15 s),
and reads the newest or chosen report and each wake's first lines. Reports: a list, newest first,
with the chosen one rendered as Markdown (the file preview's renderer) and *Open in Files*. Jobs:
a row per wake file with its title, path and *Wakes <when>* (or *Due <ago>* once it has passed);
dot files and `.done/` are not wakes. Overview shows the jobs, and *Latest report* with its title,
*Finished <ago>* and first paragraph. The panel's Jobs lists the wakes and Activity lists the reports
the manager wrote: no other activity is readable yet, and *Make it a job*, the manager's Activity
and Access on Overview aren't drawn.

**Confirmed against the server's OpenAPI** (`api/openapi/sandbox.yaml`, `files/list` →
`SandboxFileList.entries[]` of `SandboxFileStat`): the `path` parameter is absolute or relative to
the default user's home, and a leading `~` is that home; an entry's modification time is
`modifiedAt`, an RFC 3339 date-time with nanosecond precision and an offset. Only `modifiedAt` is
read; the demo's Files API sends the same field and expands `~` to `/home/demo`. An entry without it
shows no time: reports then sort by name, and a wake has no *Wakes* label.

**Data**: `Files` (`…/agent/files/list?path=`) for `~/reports/` and `~/.discobox/wake/`, and a
file read for the selected report (the same read the classic file viewer uses). Polled while
the tab is visible, at the inventory's cadence.

**States**: stopped manager: *Start* in the header, and the tabs show the last list read (or
the empty text) with a caption that it's stopped. Error: the file read's error line.

**Acceptance**: `scene_manager_tabs`; a demo manager with `~/reports/first-assessment.md` shows
it under Reports and as Overview's latest report; a wake file whose modification time is
tomorrow 09:00 shows as a job *tomorrow · 09:00*.

## 5. Home

Prototype: `setup.tsx`.

**Ready** (managers exist; redesigned after slice 7): what happened while you were away and
what is in flight, top to bottom, in a centred column up to 1500 wide.

- **Needs you**: a row per pending request (`approvalShort`, the box under it, *Review* → the
  approval sheet on it), per box with a problem (*<box> has a problem*, its error, *Open*), and per
  agent waiting on input without a request (*<box> is waiting for you*, the activity label,
  *Open*). With more than one computer, the detail names it. With no harness set up, a compact
  *No harness is ready* row (*Every box runs a harness. Sign one in and run its check before you ask
  for another manager.*) with *Harnesses*; when harnesses can't be read, *Harnesses can’t be read
  with this sign-in, so their state isn’t shown.*; when requests can't be read, *Couldn’t read
  requests.* With nothing waiting it is one line: ✓ *Nothing needs you.*
- **Managers**, with *New manager* beside the heading when a harness is ready: a card
  per manager with its light and name; *Next: <wake_when> · <title>* from its soonest wake still to
  come (*Due <ago> · <title>* when only past ones remain); its newest report's title, its first
  paragraph in quotes, and *Report · <ago>* (*No reports yet*, or *Reading reports…* before the first
  read); and its workers as compact rows: light, name, agent state (*working*, *done*, *idle*,
  *waiting*, *stopped*, or the box's own state), its diff (*ready* when tagged so, else *—*), and
  disk, each light drawn as the sidebar draws it. The card opens the
  manager and a worker row opens the worker; neither starts or wakes a box.
- **Since you were here**: what the app saw change between inventory reads: *<box> went to
  <state>* (box or agent state), *<box> created*, *<box> archived*, *<box> deleted*, and *Report:
  <title>* when a manager's newest report changes. A computer's first listing, and a manager's
  first read, are only remembered, so the feed starts empty (*Nothing since you were here.*) and
  fills as the app runs; nothing is asked of the server for it. The last 50 are kept, newest
  first, with the age (*2 min*). Entries newer than the last visit are marked new: the time Home was
  last looked at is kept in `homeLastViewedAt`, read when a visit begins and written when it ends.
- **Your computers**: a block per connected computer in scope: its name, *<n> running · <n>
  stopped*, *<X> GiB across <n> boxes* (the listing's `runtime.resources.storage.totalBytes`), and
  *<n> stopped boxes hold <X> GiB* for stopped boxes of 4 GiB or more, with *Review*, which selects
  them (the biggest open). Nothing destructive is offered here.

The harness bar, *Welcome back* and *Each manager runs in a box of its own…* are gone. The feed and
the computers sit side by side when Home is at least 860 wide (a 1100 px window with the sidebar)
and stack below that.

**Refused**: a card *<Agent>’s sign-in was refused*, the boxes that run it (*Boxes that run
it*), and *Sign in again* → Harnesses.

**First run** (no managers): *First, a harness*, *Every box runs a harness: the coding agent
that works in it, Claude Code, Codex, OpenCode or GitHub Copilot. Nothing runs without one, so
set it up first. Then it sets up your first manager…* (verbatim from `setup.tsx`), and two
steps: *Set up a harness* (*Pick one, sign it in, and let Discobox check that it runs.*, or
when done *Signed in and checked. Signing in set it up for every box that runs it.*) and *Set
up your first manager with it* (*A conversation with the harness, in a box of its own. It looks
at a repository with you and proposes a manager; Discobox creates it, as you, when you
confirm.*). The button reads *Set up a harness*, *Finish setting up <Agent>*, *Sign <Agent> in
again*, *Start with <Agent>* or *Back to <Agent>*.

**Built so far**: loading, first run and ready (with none ready as a Needs you row), from
`src/ui/psycho/home.rs`, `src/app/home.rs` and `psycho/shell/home.tsx`. The window opens on Home
(nothing is picked for the person), and Home is also what shows when no box is open. **Refused** is
not drawn: nothing reads the server's refused listing until slice 11. *New manager*
and *Start with <Agent>* do what the sidebar's "+" does. The listing carries no git state
(RESEARCH-8-10.md, *Git status and changes*), so a worker's diff column reads *ready* when the box
is tagged so and *—* otherwise (*+N −M*, *dirty*, *clean* wait for a source), and *hold* counts big
disk only.

**Data**: `Harnesses` and the last check (harness state), `Sandboxes` (managers, workers, disk and
the feed), `Approvals` (Needs you), and every running manager's `~/reports` and
`~/.discobox/wake` while Home shows (§4's reads, every 15 s; a stopped manager isn't read).

**Acceptance**: `scene_home_*` for ready, nothing waiting, the feed, none ready and first run;
snaps `shell-home`, `shell-home-quiet`, `shell-home-narrow` (render it with `--size 1000x1000`),
`shell-home-first-run`, `shell-home-none-ready`.

## 5a. Work

Opened by *Work* in the sidebar. It lists every box that leads work, managers or not, by what its
work needs; Needs you (§1) lists requests, and Home's table lists boxes.

**Layout**: *Work* and *Every box that leads work, by what its work needs. Open one to see its
agent with its tasks beside it.*; the filter *All*, *Needs you*, *Working*, *Running*, *Stopped*;
then a foldable section per state with its count. *Stopped* starts folded, and is unfolded when it
is what the filter asks for. A row has the light, the title, the status and its source (or its
computer, with several), the latest activity, the place, and the number of tasks.

**Behaviour**: a row opens the box at its terminal, with the task rail (§2a) open if it has tasks.
A right-click opens the box's menu and stays on the page. Boxes are searched in the chooser (§1).

**States**: *Loading work…*, *No work yet*, and *No matching work* with *Show all work*.

**Data**: the inventory, read by no new request (`src/work.rs`, `src/app/work_glue.rs`).

**Acceptance**: `new_shell/work_inbox.rs`; snaps `work-inbox`, `work-inbox-filtered`,
`work-inbox-empty`.

## 6. Harnesses

Prototype: `usage.tsx` (`HarnessesPage`) and `harness.tsx` (the shared harness card).

**Page**: title *Harnesses*, tabs *Harnesses* and *Usage*, intro *Every box runs a harness:
the coding agent that works in it. Here is each one Discobox has, how it signs in, and which one
new managers run. Signing one in sets it up for every box that runs it…* (verbatim).

**HARNESSES** with *New managers run the default. A manager keeps the harness it started with.*
A card per harness the server offers:

- Name, by-line, status: *Not set up*, *Not signed in*, *Signed in · not checked yet*,
  *Running its check…*, *Own sign-in · checked*, *Sign-in refused · sign in again*.
- Tags *Default for new managers* and *Ran onboarding*; which managers run it.
- How it signs in: its own account (*Signed in*), or an API key (*Paste your <key>*, then
  *Saved as “<name>” in Credentials* and *Saved as a credential. Boxes get a stand-in that only
  works against <api>.*), and `signInReach`: *Signing in sets up <Agent> for every box that runs
  it: onboarding, your managers and their workers.*
- The check: its four steps (`checks`), each with its result, and `CHECK_HELP`: *The check is
  Discobox starting a short-lived harness-check box on this harness, not a server test. If a
  step fails, it says which one and why.*
- Actions: *Make default*, *Run the check*, *Sign out*. The default's *Sign out* is off, with
  *The default can’t be signed out. Make another harness the default first.* While editing:
  *Done* / *Finish later*.

**ONBOARDING**: *Its conversation stays in the onboarding box. Ask it for another manager, or
about one you have.* with *Open the conversation*; before onboarding, *Not set up with an
agent*, *An agent can walk you through a repository, a manager and its access.* and *Set up
with an agent*.

**Behaviour**

- Sign in uses harness management as today (`src/harness_management.rs`): open a box on the
  harness, sign in in its terminal, review the candidate changes and save them to the project's
  harness config. The card is a new face on that flow, not a new flow.
- An API key is saved with `CreateSecret` (route to the provider's API only) and attached to the
  harness config.
- The check: `CreateBox` named `harness-check` on the harness (no source, no prompt), wait for
  it to run, read its agent's `Screen` for the harness's ready line, send the hello, read the
  answer, then purge the box. Each step's result shows as it lands; a failure stops at that
  step with its reason, and the box is purged either way. One check per harness at a time.
- *Make default* → `SetDefaultHarness`.

**Data**: `Harnesses` (`GET …/harness-configs`), `SetDefaultHarness`, harness management's
operations, `CreateSecret`, and for the check `CreateBox`, `Screen`, `BoxAction` (purge).

**Built so far (slice 5)**: the card shows the status, *Default for new managers*, *Make default*,
*Run the check* with its steps (box started, harness started, hello shown, answer read) and
*Sign out* off for the default. The hello is the check box's first prompt (nothing types into the
terminal), and the box is archived and then purged, the only way the desktop removes one. *Set up*
and *Sign out* open harness management; the API-key field comes later.

**States**: loading (cards without status); error (the read's error line); a harness the
server doesn't offer isn't shown (no Gemini).

**Acceptance**: `scene_harnesses`; making another harness the default enables the old one's
*Sign out*; in demo, *Run the check* walks the four steps and leaves no `harness-check` box; a
check whose box fails to start shows step 1 failed and why. The check creates and purges boxes,
so it is tested only in demo or a headless scene.

## 7. Usage

Prototype: `usage.tsx` (`UsageTab`).

- Intro: *Each harness’s limits and when they reset. Each harness runs on its own plan; Discobox
  doesn’t bill for it.* The prototype's intro also says *how the week built up, and which managers
  sent the requests*: that part comes back with the chart and By manager (slice 13), so the copy
  never promises what isn't on screen.
- A limit card per harness that reports usage, side by side: *5-hour window* and *Weekly*, each
  a percentage, a bar and *resets <when>*, and a verdict: *Close to its 5-hour limit*, *Close
  to its weekly limit* or *Fine*.
- A *No usage reported* card for the others, with *Discobox only sees usage a provider reports
  in its answers: Claude and ChatGPT sign-ins today.*
- The weekly chart, *By day* / *By week*: *Weekly window, by day* (*Share of each harness’s
  weekly limit used each day · resets <when>*) and *Weekly window, past weeks* (*How much of
  each harness’s weekly limit each week used*), with the pace line. **Slice 13.**
- *BY MANAGER · THIS WEEK*, or *No manager runs a harness that reports usage yet.* **Slice 13.**
- *Where this comes from* (verbatim, edited to match what the build backs at the time).

**Built so far (slice 6)**: limit cards, *No usage reported* and *Where this comes from* (its text
says the history isn't kept yet); no chart or By manager. The new shell reads usage whenever it shows
(the pill bar needs it on every box), not only when a usage shelf is open.

**Data**: the `usage` area (`src/usage.rs`): readings per computer × harness, from the pool
audit (`GET …/audit/http`, the record read for the quota windows). Polled at 20 s while the
window is focused and 60 s otherwise; a backing-off read shows *Refresh delayed*.

**States**: no harness reports usage: only the *No usage reported* cards; history not yet
kept: the chart is hidden and *Where this comes from* says why; never sample data outside demo.

**Acceptance**: `scene_usage`; a reading at 80 % of the 5-hour window shows *Close to its
5-hour limit* and turns the pill bar's usage pill accent; a codex reading and a claude reading
show two limit cards side by side.

## 8. Inbox and the approval sheet

Prototype: `credentials.tsx` (`InboxPage`, `ApprovalSheet`) and `copy.ts`.

**Inbox**: *What your boxes are waiting on you for.*; a row per request (`approvalTitle`: *<box>
wants to use GitHub*, *<box> wants GitHub access from <manager>*, *<box> needs Discobox API
access*) with *Review*. Empty: *Nothing needs you* and *When a box asks for access, the request
shows up here, in the sidebar, and on its manager’s page.*

**Approval sheet**: the title, *It asked <ago>, <for what>.*, *Waiting for you*, *Its reason*,
*Credential* (or *Discobox API access · a switch on its box, not a credential*), *Where it
works*, *For how long* (`DURATIONS`: *1 hour*, *8 hours*, *24 hours*, *30 days*), *Sharing*
(*Let boxes it starts use this too*), *The box gets*, the means lines, and the buttons *Later*,
*Deny*, *Approve for <duration>*, or for API access *Leave off* / *Turn on* (`API_ACCESS`: *On
until you turn it off · only you can turn it on*).

**Behaviour**: answers go through the existing answer flow (`Answer`, with the context
fingerprint for credentials); the sheet stays the Rust sheet (`src/ui/approvals.rs`) with this
copy until it's ported on its own.

**Data**: `Approvals`, `Answer` (`POST …/{kind}-requests/{id}/{approve|deny}`).

**Acceptance**: the existing approval tests, plus `scene_inbox`; answering from the sheet
removes the row from the Inbox, the sidebar and the panel together.

## 9. Credentials

Prototype: `credentials.tsx` (`CredentialsPage`, `Explainer`).

*Credentials*, *Tokens Discobox holds for you, and which boxes may use them. Boxes only ever see
stand-ins.*, *How credentials work*; the table *CREDENTIAL*, *USED BY · WHERE*, *EXPIRES*; empty
*Credentials arrive when you approve one: a card the onboarding agent raises, or a box asking.*;
and the explainer (*Your boxes never hold your real tokens*, the egress diagram, the five
rules, *Where tokens come from*, *Harness sign-in (Claude Code, Codex) is separate: Setup →
Harnesses in the sidebar.*).

**Data**: `Secrets` (`GET …/secrets`) and the grants the approvals area knows. This page is
the existing Settings → Credentials content given a sidebar entry; it ports when the area model
covers grants.

## 10. Harness setup (step 1 of 2)

Prototype: `harness.tsx` (`HarnessStep`).

*Step 1 of 2*, *Set up a harness*, *Every box runs a harness: the coding agent that works in it.
Nothing runs without one, so it comes first. Pick one, sign it in, and check that it runs. It
then sets you up in a conversation…* (verbatim). Then three numbered parts: *Harness* (a choice
per harness the server offers: name, by-line, *Own sign-in* or its key), *Sign <Agent> in* (the
harness card's sign-in, §6), and *Check it runs* (*Run the check* and its steps). The buttons:
*Cancel*, and *Continue with <Agent>* (*Continue in Getting started* when a Getting started box exists),
enabled once the check passes.

**Built so far (slice 9)**: `src/app/onboarding.rs`, `src/ui/psycho/onboarding.rs` and
`psycho/onboarding/harness.tsx`. The picked harness is the one chosen, else the default, else the
first that is set up. Choosing is locked while its check runs. Sign-in is harness management (the
key option isn't drawn). *Cancel* shows only when a manager exists. Everything that wanted a
manager (sidebar "+", Home's button, first run's steps) opens this step; it is never a form.

**Behaviour, data, acceptance**: as §6, on one harness. Reached from first run, the sidebar's
"+" with no harness ready, and anything else that needs a harness (decision 10).

### Several computers, and per-box stats

With one computer the brand row names it. With two or more it is a switcher: *<scope> ▾* opens
*All computers*, each computer with where its connection stands, *Retry <name> now* or *Connect
<name>* for any that isn't connected, and *Manage Computers…*; a dot on the switcher says one
isn't connected. While several computers are connected and none is picked, sidebar rows and the box
header name their computer.

The header's pill bar has one stats pill, *1.20 cores · 2.0 GiB · 3.0 GiB disk*, from the box
listing the app already polls (CPU and memory only while it runs; disk always; nothing when none is
reported). It is the first piece to go as the window narrows. The panel's Details lists the same
readings as CPU, Memory and Disk, and *Last active*.

### Signing a harness in (from the Harnesses card and step 1)

*Sign <Agent> in* (the card's *Sign in*, or *Set up* for one that isn't set up, and step 1's
button) starts a box of its own on the harness, tagged `signin` and named *Sign in to <Agent>*, and
opens its terminal live in the app with the keyboard in it: the person runs the harness's own
login there. The page shows the terminal under a header with *Cancel*, and a status card.

The app reads the box's `harness-config-changes` about every 3 s while it runs. When the server has
a pending change, the card says *<Agent> is signed in here. Save it, and every box that runs it has
it.*, lists what it saves (names and kinds, never a value) and offers *Save this sign-in*. Saving
sends the candidate id and fingerprint that were shown, then removes the box (archive, then purge).
*Cancel* discards the pending change and removes the box; nothing is saved. Either way the app goes
back to the page it started from, and the harness reads *Signed in (saved login)*; on step 1 that
unlocks *Run the check*.

Failures are plain and have *Try again*: *Couldn’t start the sign-in.*, *Couldn’t save the
sign-in.* (the change stays pending), *The sign-in box couldn’t be removed.* (it says where the box
is). A computer that can't watch the harness says so after about 10 s and points to Harness
settings. Only one sign-in runs at a time; pressing the button again returns to it.

## 11. Onboarding conversation (step 2 of 2)

Prototype: `agent.tsx`. **Needs server work** (DESIGN, assumptions).

**Header**: *Getting started with <Agent>*, *Step 2 of 2 · chat rebuilt from <Agent>’s hook
events* (Chat) or *Step 2 of 2 · its live session in the onboarding box* (Terminal), the tabs
*Chat* and *Terminal*, and *Harness settings*.

**Chat**: what you said, what it said, the tools it called, with the caption *Rebuilt from
<Agent>’s hook events: what you said, what it said and the tools it called. Terminal is the
session itself.* Cards in place:

- *Access request · <box>*: what and where, *Only you can answer* (or *Only you can turn it
  on*), *Approve* / *Deny* (or *Turn on* / *Leave off*), *Details…*; then *Approved* or *Waiting*.
- *New manager*: *Works on*, *Standing job*, *Created by* *You, in a box of its own*, *Create
  it*, and *Proposed by <Agent>. Discobox creates it as you; the agent can’t create boxes.*;
  then *Created* and *Open <manager>*.

The composer's placeholder is *Answer the card above* while a card waits, else *Tell it what
you’d like to do*. A refused sign-in turns the composer off under a banner with *Sign in
again*.

**Side column**: *So far*: *Repository*, *Read access*, *What to work on*, *Manager*, *Its
access*, each marked as it's settled; *What it may do*: *Read what you let it read, ask you
questions, and propose. It can’t grant access or create boxes: Discobox creates what you
confirm, as you, and only you turn on Discobox API access.*

**Terminal**: the onboarding box's terminal (Rust), with the waiting cards pinned under it.

**Built so far (slice 10)**: Terminal only (the tab bar shows just Terminal; Chat is slice 12).
*Continue with <Agent>* (enabled once the check passed) makes the onboarding box through
`CreateBox` with the name *Getting started*, tag `onboarding` and the onboarding prompt
(`app::onboarding::PROMPT`, which asks the agent to write `~/.discobox/proposals/<name>.json`),
then selects it; the box stays in the sidebar and Start reads *Back to <Agent>*. The
requests raised for that box pin under its terminal (*Details…* opens the approval sheet; inline
Approve/Deny isn't drawn). *So far* settles *Read access* only (*Waiting for you*, then *Answered*
once a request was seen and none waits); the other rows wait for the proposal (slice 11).
**Real servers (after slice 11)**: `CreateBox` carries the harness and prompt; the name and the tags go in a follow-up `PATCH …/meta` (box action `meta`), as `discobox rename` and `discobox tag` do. The terminal goes live with the keyboard in it once the box runs.

**Built so far (slice 11)**: the *New manager* card under the terminal once the agent has written
`~/.discobox/proposals/<name>.json` (`{name, repo, job, factory}`; read every 5 s while the box
runs, the first `.json` that parses). It shows Works on, Standing job, Source and *Created by: You,
in a box of its own*, and *So far* fills Repository, What to work on and Manager from it. *Create it*
makes the manager as you through `CreateBox` (`name`, `repository` = the factory, tags `manager`,
`factory`, `repo`, no parent, Discobox API on), once: a second press changes nothing. Then the card
reads *Created*, *You created <manager> from <factory>. It’s a box of its own, not part of this one.*
and *Open <manager>*. On a connected computer the box is made, then named and tagged `manager` by `PATCH …/meta`; if that step fails the card says why and *Try again* finishes it without a second box. The manager's create body has `discoboxApi: true`, its source and its standing job as the prompt, and *Its access* says exactly that and that no secret is shared unless one is picked. When the agent marks the proposal ready (read from the box on any page, and on startup), a confirmation sheet opens over whatever page shows: name, repo, harness, access, the GitHub picker below, *Create it* and *Not now*. *Create it* makes the manager with its bindings, opens it and archives the Getting started box, only after the create succeeded; a failure keeps the box and shows the error and *Try again*. *Not now* leaves a *Needs you* item, *Manager proposal ready: <name>*, in the sidebar and on Home, whose *Review* reopens the sheet. *GitHub access for the manager* on the card offers *No GitHub access* (the default), *Use <secret>* for each GitHub secret the server holds, and *Paste a token*. A pasted token becomes a `token` secret `github-<owner>-<repo>` routed to `github.com/<repo>.git/**`, `/<repo>/**`, `api.github.com/repos/<repo>/**` and GraphQL queries, whose bindings never lapse (`maxBindingTTLSeconds: 0`); either kind is bound in the create itself (`CreateSandboxBody.bindings`, a `SandboxBindingInput`: `secret`, `envVar: GH_TOKEN`, `use`, `delegate`), so the box and its binding are one transaction and there is no manager without its binding. A pasted token's secret is made first; if the create then fails, the card says the token is saved as that secret, *Try again* reuses it, and *Delete the saved secret* removes it. The bodies are pinned to the server's OpenAPI by tests. The card says what the choice grants. OAuth device flow (*Sign in with GitHub*) would add a third choice that makes the secret by the flow; it is not built.
**Refused sign-ins are not shown**: the app can't reach the server's refused listing, so Home's card,
the sidebar's *Sign in* and the chat banner wait for it. *Its access* stays open (manager Access isn't
built).

**Behaviour**

- Starting onboarding creates the onboarding box on the chosen harness (`CreateBox`, tagged
  `onboarding`, with the onboarding prompt), and opens this screen.
- Cards come from approvals for the onboarding box (`Approvals`), never from parsing the chat.
- *Create it* creates the manager as you: `CreateBox` with the factory, the target repository,
  `discoboxApi` as you chose, tags `manager`, `factory=<factory>`, `repo=<repo>`; not a child of
  the onboarding box. Then *You created <manager> from <factory>. It’s a box of its own, not
  part of this one.* in the conversation, and the sidebar lists it under Managers.

**Data**: `CreateBox`; `Approvals` / `Answer`; for Chat, the harness's hook events (not yet an
operation); for the proposal, the proposal file (`Files` on `~/.discobox/proposals/`) until the
server carries it (DESIGN).

**Acceptance**: in demo, finishing the conversation creates one box tagged `manager` whose
parent is unset; *Create it* twice creates one box; with hook parsing off, only the Terminal
tab shows and its cards still answer.

## 12. Preferences

| Key | Values | Default | Notes |
| --- | --- | --- | --- |
| `panelDocked` | bool | false | Window-wide dock (§3) |
| `panelCorner` | `topLeft`, `topRight`, `bottomLeft`, `bottomRight` | `topRight` | |
| `inspectorCompactRail` | bool | true | The services rail while the panel isn't docked (§3) |
| `inspectorSection` | `services`, `box` | `services` | Where *Toggle Inspector* expands; `tags` reads as `box` |
| `boxGrouping` | `parent`, `repository`, `harness`, `state`, `tag`, `none` | `parent` | §1. The classic window wrote `repository`, its default, into every file, so `repository` counts only with `boxGroupingChosen` |
| `boxGroupingChosen` | bool | false | The grouping was picked from the menu |
| `boxGroupingTagKey` | string | none | The tag *Group by › Tag…* uses |
| `collapsedComputerRepositoryGroups` | list | empty | Folded groups: `<computer or all>\n<grouping>\n<tag key>\n<group>`. The tag key is empty unless the grouping is `tag` |

The open/tucked state isn't persisted.

**Retired keys.** `shellLayout` and `shellLayoutChosen` belonged to the classic window, which is
removed. A file that still has them loads (they are ignored and dropped on the next save), and
`--classic` and `--new-shell` are accepted and ignored, so launchers that pass them still start
the one window. `inspectorOpen` (now `panelDocked`), `sidebarComputersExpanded`,
`harnessUsageExpanded` and `harnessUsageShelfHeight` went with it, and are ignored the same way.

## 13. Slices

*History: slices 1 to 12 landed behind a `shellLayout` switch that is gone; read them as the
order the window was built in.* Each slice was one commit (or one PR), and
passes `cargo fmt`, both clippy runs, `cargo test` and `tsc -p psycho`. Slices 1 to 8 need no
new server work. Every slice adds its row to [PARITY.md](../../PARITY.md).

### Slice 1. The new shell switch and nav B

- **Scope**: `shellLayout` and `--classic`; the prototype moves behind `--prototype`; the
  sidebar of §1 over the real `boxes` and `approvals` areas, with Managers from the `manager`
  tag (no manager pages yet: a manager opens its box's workspace). Harness dot from
  `Harnesses` (ready = a config exists; checks come in slice 5).
- **Files**: `src/prefs.rs`, `src/main.rs`, `src/app/shell.rs` (new), `src/app/managers.rs`
  (new), `src/ui/psycho/shell.rs` (new), `psycho/shell/sidebar.tsx` (new), `psycho/init.tsx`,
  `src/ui/mod.rs`.
- **Tests**: `scene_shell_sidebar`; behaviour tests for manager derivation (tag, children,
  orphans, a manager under a manager) and for "+" routing; snap `shell-sidebar`.
- **Verify in demo**: `discobox --demo`, switch to the new shell; the demo's boxes list under
  Boxes, a box tagged `manager` lists under Managers with its children; *Review* opens the
  sheet; Classic view switches back.
- **Leaves**: header B, the panel, pages. "+" opens today's harness management while §10 is
  missing.

### Slice 2. Header B for boxes

- **Scope**: §2's box header over the classic workspace, with no rails in the new shell and the
  inspector behind *Details*. The pill bar shows *needs you*, *ports* and the toggle only (no
  panel yet: the pills select the classic inspector's sections).
- **Files**: `psycho/workspace/header.tsx` (new), `src/ui/psycho/workspace.rs`,
  `src/ui/workspace.rs`, `src/app/shell.rs`.
- **Tests**: `parity_header_b_box`, `scene_header_b`; snap `shell-box`.
- **Verify in demo**: open a box; Start/Stop/Desktop/Details work; Terminal/Files switch without
  losing scrollback.
- **Leaves**: the manager header, the panel.

### Slice 3. Managers' header and Terminal/Files tabs

- **Scope**: a manager opens on a page with §2's manager header; Terminal and Files are its
  box's panes; Overview shows workers, access and pending requests from existing data (no
  reports or jobs yet); `managerStatus` from what the box reports (running, waiting, stopped)
  until jobs land.
- **Files**: `psycho/manager/overview.tsx` (new), `src/ui/psycho/managers.rs` (new),
  `src/app/managers.rs`, `src/app/shell.rs`.
- **Tests**: `parity_header_b_manager`, `scene_manager_tabs`; snap `shell-manager`.
- **Verify in demo**: a seeded manager (demo data gains one tagged `manager` with two
  children) opens on Terminal; its workers are under it in the sidebar and on Overview.
- **Leaves**: Reports, Jobs, Activity beyond what the app saw.

### Slice 4. The panel

- **Scope**: §3 in full over existing data: approvals, workers, services and ports, usage from
  the latest reading; tucked, floating, docked, corners, the chord, focus, the window-wide dock.
  Jobs and Activity sections show their empty text until slice 8.
- **Files**: `psycho/panel/panel.tsx` (new), `src/ui/psycho/panel.rs` (new), `src/app/shell.rs`,
  `src/ui/workspace.rs` (placement, from `with_panel`), `src/keys.rs` (`PANEL_CHORD`),
  `src/prefs.rs` (`panelDocked`, `panelCorner`).
- **Tests**: `parity_panel_floating`, `parity_panel_docked`, `scene_panel`; the behaviour tests
  of §3; snaps `shell-panel`, `shell-panel-docked`, `shell-worker-panel`.
- **Verify in demo**: open the panel from each pill; type into the terminal (it tucks, the keys
  arrive); dock it, move manager → worker → manager (stays docked, same terminal width, Terminal
  tab focused).
- **Leaves**: Jobs, Activity contents.

### Slice 5. Harnesses page with the check

- **Scope**: §6's Harnesses tab: the cards over `Harnesses`, *Make default*, sign-in through
  harness management, API key through `CreateSecret`, and the check. The harness state of §1 and
  §5 now includes checks and refused (refused is never set yet; slice 11).
- **Files**: `psycho/harnesses/harnesses.tsx` (new), `src/ui/psycho/harnesses.rs` (new),
  `src/app/harness_check.rs` (new), `src/harness_management.rs`, `src/app.rs`.
- **Tests**: `scene_harnesses`; behaviour tests of the check against inline jobs: each step, a
  failure at each step, the box purged after success and failure, one check at a time;
  snaps `shell-harnesses`, `shell-harness-check`.
- **Verify in demo only** (the check creates and purges a box): run the check on the demo's
  harness, watch the steps, confirm no `harness-check` box remains.
- **Leaves**: Usage tab, onboarding card's *Open the conversation*.

### Slice 6. Usage tab: limits and resets

- **Scope**: §7 without the chart and By manager: the limit cards side by side, *No usage
  reported*, *Where this comes from*; the panel's usage section and pill already read the same
  reading.
- **Files**: `psycho/harnesses/usage.tsx` (new), `src/ui/psycho/harnesses.rs`, `src/usage.rs`
  (expose windows per harness to the model if not already).
- **Tests**: `scene_usage`; the 80 % verdict; snap `shell-usage`.
- **Verify in demo**: two harnesses' cards side by side with resets; a harness on an API key
  shows *No usage reported*.
- **Leaves**: history chart, By manager (slice 13).

### Slice 7. Home

- **Scope**: §5's four states.
- **Files**: `psycho/shell/home.tsx` (new), `src/ui/psycho/shell.rs`.
- **Tests**: `scene_home` per state; snaps `shell-home`, `shell-home-first-run`,
  `shell-home-none-ready`.
- **Verify in demo**: with a fresh config the demo opens on Home with managers; removing the
  demo's harness configs (demo data switch) shows first run.
- **Leaves**: *New manager* goes to onboarding once slice 10 lands; until then it
  opens harness setup or today's New box sheet with the `manager` tag preset (decide in slice).

### Slice 8. Reports, Jobs and Activity

- **Scope**: §4's Reports and Jobs from the manager box's files; Overview's latest report;
  the panel's Jobs and Activity sections.
- **Files**: `psycho/manager/reports.tsx`, `psycho/manager/jobs.tsx` (new),
  `src/app/managers.rs` (file reads through `Jobs`), `src/ui/psycho/managers.rs`.
- **Tests**: behaviour tests for parsing wake files (time from modification time, title from
  the first line, `.done/` ignored) and report listing; `scene_manager_tabs`; snaps
  `shell-manager-reports`, `shell-manager-jobs`.
- **Verify in demo**: the demo manager's box has a report and two wakes; they show on Reports,
  Jobs, Overview and the panel.
- **Leaves**: *Make it a job*.

### Slice 9. Harness setup, first run

- **Scope**: §10, reached from first run and "+" with no harness ready; *Start onboarding with
  <Agent>* is off until slice 10 and says so.
- **Files**: `psycho/onboarding/harness.tsx` (new), `src/app/onboarding.rs` (new),
  `src/ui/psycho/onboarding.rs` (new).
- **Tests**: `scene_harness_step`; snap `shell-harness-step`.
- **Verify in demo**: from first run, set up the demo harness and pass its check.
- **Leaves**: step 2.

### Slice 10. Onboarding box, Terminal tab

- **Scope**: §11 without Chat: create the onboarding box with the onboarding prompt, show its
  terminal with approval cards pinned under it, the *So far* column from approvals answered and
  boxes created, *Harness settings*. The Harnesses page's *Open the conversation*.
- **Server**: none new; the prompt is the app's. Decide whether the onboarding box is kept or
  archived after (DESIGN, risk 5).
- **Files**: `psycho/onboarding/agent.tsx` (new), `src/app/onboarding.rs`,
  `src/ui/psycho/onboarding.rs`, `src/ui/workspace.rs` (terminal placement).
- **Tests**: behaviour tests for starting onboarding (one box, tags, prompt), cards from
  approvals; snap `shell-onboarding-terminal`.
- **Verify in demo**: start onboarding; the demo agent's access request shows as a card and
  answers.
- **Leaves**: *Create it*, Chat.

### Slice 11. The app creates the manager, and refused sign-ins

- **Scope**: the *New manager* card from the proposal file, *Create it* creating the manager
  as you (§11), its line in the conversation and *Open <manager>*. Refused sign-in, if the
  server's refused listing is reachable from the app: Home's card, the sidebar's *Sign in*, the
  chat banner.
- **Server**: `CreateBox` accepting a repository from a factory (TODO 6 and 7); the refused
  listing (TODO). Without them: the card says what it would create and points at the terminal;
  refused is not shown.
- **Tests**: *Create it* creates exactly one untagged-parent box tagged `manager`,
  `factory=…`, `repo=…`; idempotent on double press; snap `shell-onboarding-created`.
- **Verify in demo**: finish onboarding and land on the new manager.

### Slice 12. Hook-event chat, and retire the prototype

- **Scope**: §11's Chat tab rebuilt from hook events for the harnesses whose hooks are parsed;
  `shellLayout` defaults to `managers`; `--prototype` and `src/app/prototype*.rs`,
  `psycho/prototype/` are deleted; decide search, filters and multi-selection (DESIGN, risk 1)
  before Classic view goes.
- **Server**: a hook-event read for a box (ADR 0137's payloads), per harness.
- **Tests**: hook payload parsing per harness from recorded fixtures; snap
  `shell-onboarding-chat`.

### Slice 13. Usage history and By manager

- **Scope**: keep readings (bounded, per computer and harness, persisted with the app's state),
  the By day / By week chart with pace, and By manager from per-box request counts in the audit
  log. Both stay hidden until they have data.
- **Files**: `src/usage.rs`, `src/client/usage_api.rs`, `psycho/harnesses/usage.tsx`.
- **Tests**: history retention and bucketing by day and week; share of requests per manager
  including its workers; snaps `shell-usage-history`.
- **Verify in demo**: the demo's seeded history renders both charts.

## Real-data notes: a sign-in that leads nothing

Run against a real server with a box's own identity, the app is refused much of what a person's
own sign-in is allowed: harness configs (`sandbox role permission required for GET
/projects/default/harness-configs`), pending requests, and the terminal, files and reads of any
box it does not lead (`direct parent permission required: … run \`discobox adopt …\``). The client
rewrites those two sentences (`server_error_message`) into *This sign-in doesn’t lead this box, so
Discobox can’t open it from here.* and *This sign-in isn’t allowed to read that here.* Pages that
had an empty state say what they couldn’t read instead of claiming nothing is there: Home (*Harnesses
can’t be read with this sign-in, so their state isn’t shown.*), the sidebar (*Couldn’t read
requests.*), a manager's Overview, Reports and Jobs (*Can’t read its reports and jobs*), Usage
(*No usage to show*). A refused read of a manager's folders is retried after two minutes.
`--demo --refused` reproduces it without a server.

### What the app asks a real server, and how often

`DISCOBOX_UI_TRACE=1` prints one line per request. With the new shell on a real computer, Focused:
the project's sandbox list every 15 s while the event stream is current (every 3 s when it isn't;
a stream picked up again from an accepted cursor is current at once, which it wasn't before); the
event stream itself (re-opened about every two minutes by the server); harness configs and the
default every 30 s; requests every 5 s (2 s on the active computer) and on events; usage every
20 s; the open box's terminals every 30 s, its services every 30 s and its ports every 2 s; and a
manager's `~/reports` and `~/.discobox/wake` every 15 s while its page or the panel shows, and every
running manager's while Home shows. Anything
the server refuses to this sign-in (403) is asked again after five minutes (two for a manager's
folders; the longest port backoff for ports), not on those intervals.


## Addendum: what a manager watches, its fork and its own repo

The proposal JSON the Getting started agent writes also carries `watch` (every repository it
watches, `owner/name`), `fork` (the person's fork its work goes through, or empty), `self` (its own
configuration repository, which it also watches) and `source` (`factory-demo`, or the fork it starts
from). The agent asks for each in the conversation, one question at a time. The proposal card and the
confirmation sheet show *Watches*, *Fork*, *Its own repo* and *Source*. A pasted token's routes follow
them: read on watched upstreams (and `git fetch`), pushes on the fork and the config repo, and pull
requests opened upstream; with no fork the watched repositories are written directly. Step 2 offers
*Start it* when the Getting started box has stopped.
