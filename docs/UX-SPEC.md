# Discobox Desktop — UX Specification (reference for the Rune port)

This reference records the behavior of the [macOS SwiftUI app](https://github.com/cloudnautique/discobox-ui/tree/swift)
for the Rune client on macOS, Windows, and Linux. The file references point to
the Swift branch.

- [`D/`](https://github.com/cloudnautique/discobox-ui/tree/swift/Sources/DiscoboxDesktop) is the Swift desktop app.
- [`C/`](https://github.com/cloudnautique/discobox-ui/tree/swift/Sources/DiscoboxCore) is the Swift core.
- Paths such as `ARCHITECTURE.md` and `Companion/` start at the [Swift repository root](https://github.com/cloudnautique/discobox-ui/tree/swift).

**Rune has one window: the managers shell** ([design/new-shell/SPEC.md](design/new-shell/SPEC.md)).
The Swift app's classic layout is documented here as the reference it was, but the Rune client
no longer implements it: the toolbar (its buttons are in the status bar), the sidebar's Computers section and the
harness usage shelf (see "Removed with the classic window" in
[PARITY.md](PARITY.md)). The work inbox is a page and the task rail a split beside the
terminal (SPEC §5a and §2a). Box search, filters and grouping are in the managers shell's
sidebar, laid out its way (*Finding a box* in
[design/new-shell/SPEC.md](design/new-shell/SPEC.md) §1). Sections about those describe the
Swift app, not the port's requirements. `--classic` and `--new-shell` are accepted and ignored.

Wording conventions:
- **must** marks behaviour the port has to reproduce.
- Strings in quotes are the exact UI copy. Keep them verbatim, including the typographic quotes and ellipses ("…", "’").

---

## 0. Concepts and glossary

Files: `ARCHITECTURE.md`, `C/Models.swift`, `C/ConnectionSession.swift`.

| Term | Meaning |
|---|---|
| Computer / host | One connection to a Discobox server. The UI says "computer"; the code calls it ConnectionSession. There is one session per normalized endpoint, and several can be connected at the same time. |
| Endpoint | One of: `unix:///path.sock` (local; `unix://` means the default local profile), `discobox://<peer>[?addr=…]` or `iroh://…` (remote over Iroh), or `http(s)://host`. |
| Project | Resolved once per connect with `GET /projects/default`. **Never shown in the UI.** It is passed as `projectID` on every request. |
| Box | A sandbox (`sbx_…`). Identity is `BoxLocation = (connection id, box id)`. |
| Exec | A process or terminal inside a box. The *primary* or harness exec is the **Agent**. The others are shells, tools and services. |
| Harness | The agent configuration (for example Claude or Codex), stored as `harnessConfigs`. |
| Pool | The compute pool that a box is placed on. |
| Companion | The `discobox-desktop-bridge` Go helper. It sits next to the app executable and can be overridden with env `DISCOBOX_DESKTOP_BRIDGE`. **All server I/O goes through it.** The UI never speaks HTTP or Iroh directly. |
| Generation | A UUID minted on every (re)connect. Responses that carry an older generation are dropped. |
| Approval request | Something a box asks a human to decide. Kinds: `credential` (legacy, or *binding* with use/delegate), `trust` (certificate), `refresh`, `adoption`, `apiAccess`, and unknown future kinds. |

### 0.1 Words (Act 6, slice 0)

The UI says **task**, not *box* or *worker*, and keeps **manager**. The words below replace the older copy everywhere in this spec: where a section still says *box*, *worker* or *Jobs* for something the app draws, read the word in the tables. These are Act 6's words (slice 0).

| Say | For | Not |
|---|---|---|
| **Manager** | Who you talk to. It starts tasks, watches them and reports back | Lead, box |
| **Task** | One piece of work, with its own agent, terminal, files and services | Box, worker, sandbox |
| **Scheduled** | A task a manager will start later, from its wake files | Job, wake |
| **Report** | What a manager writes down for you | |
| **Computer** | Where managers and tasks run | Host, pool |

Every box on the server is shown as either a manager or a task. A box tagged `manager` is a manager; every other box is a task, with or without a manager. Managers aren't counted as tasks.

In the app today:

| Today | Now |
|---|---|
| *Boxes* (sidebar section, list label), *No matching boxes*, *Loading boxes…* | *Tasks*, *No matching tasks*, *Loading tasks…* |
| *Boxes you start yourself show up here.* | *Tasks you start yourself show up here.* |
| *New box*, *Box secrets*, *Box actions* | *New task*, *Task secrets*, *Task actions* |
| *Open box*, *Open box →* | *Open task*, *Open task →*. In Harnesses, which opens a sign-in box, *Open* |
| *Starting box…*, *Box stopped*, *This box* | *Starting task…*, *Task stopped*, *This task*. On a manager, use its name |
| *Workers*, *N workers*, *Workers it starts show up here.* | *Tasks*, *N tasks*, *Tasks it starts show up here.* |
| *asked by a worker of {manager}* | *asked by a task for {manager}* |
| *A manager follows a factory repo and runs its jobs…* | *A manager follows a factory repo and runs tasks for it…* |
| *Jobs*, *finished N jobs* | The tab goes; *Scheduled* in the pane; *finished N tasks* |
| *Allow this box to lead another box?*, *lead another box* | *Allow this task to lead another task?*, *lead another task*; *this manager* for a manager |
| *the repositories you want boxes to reach* | *the repositories you want tasks to reach* |

In earlier specs, and not found in the app's code. Use the new words if they get built:

| Earlier spec | Now |
|---|---|
| *N other boxes started or stopped* (Act 5) | *N other tasks started or stopped* |
| *Boxes only ever see stand-ins.* (new-shell) | *Managers and tasks only ever see stand-ins.* |
| *Let boxes it starts use this too* (new-shell) | *Let tasks it starts use this too* |

Rules:

- Where a sentence covers both, write *managers and tasks*. Never call a manager a task.
- *Finished N tasks* counts tasks that reached *done*, not scheduled times that passed.
- **Wording only.** The server, its API, the `discobox` command, file paths, tags, preference keys, existing type and action names, menu and shortcut ids keep *box* and *sandbox*. *Full request* shows the server's words as they are. Details keeps a *Box ID* row (and *Copy Box ID*). *Discobox* stays the product's name.
- Slice 0 keeps the *Jobs* and *Overview* tabs (the tab reads *Scheduled*) and the sidebar's sections; later slices replace them.
- Managers write their own replies, so one may still say *worker* or *box*. The onboarding agent's instructions say *task*; what a manager said is never rewritten.
- Claude Code's own `<task-notification>` turns are *updates* on screen, never tasks (nothing draws them today).
- A test (`ui::psycho::tests::new_shell::words`) walks every `--snap` scene's text and fails on *worker*, or on *box*/*boxes* outside *Discobox*, *Box ID* and *Full request*. Its one list of exceptions is in that file.

#### Every string changed in slice 0 (old → new)

| Old | New |
|---|---|
| Boxes (sidebar section, Settings › Notifications section, panel and Home labels), Workers (panel tab and section, Overview heading), Worker (panel switcher) | Tasks |
| Box (Pool resources column, request field, notification fallback name) | Task |
| Box (Details row) | Box ID |
| Show Boxes (Settings), Jobs (manager tab, panel section, Overview heading) | Show Tasks; Scheduled |
| Wakes {when} | Starts {when} |
| {n} worker(s) (pill, sidebar manager row), {n} box(es) (chooser, group rows) | {n} task(s) |
| Every box runs a harness: the coding agent that works in it. Here is each one Discobox has, how it signs in, and which one new managers run. Signing one in sets it up for every box that runs it. | Every manager and task runs a harness: the coding agent that works in it. Here is each one Discobox has, how it signs in, and which one new managers run. Signing one in sets it up for every manager and task that runs it. |
| The check starts a short-lived box on this harness, asks it to say hello, then removes the box. A pass means the harness started, signed in and answered; a failure names the step that failed and why. | The check starts a short-lived task on this harness, asks it to say hello, then removes the task. A pass means the harness started, signed in and answered; a failure names the step that failed and why. |
| Box ${port.port} · ${port.proto.toUpperCase()} | Task ${port.port} · ${port.proto.toUpperCase()} |
| Start this box to open its services and ports. | Start this task to open its services and ports. |
| ${p.owner}${p.name}, ${p.count} ${p.count === 1 ? "box" : "boxes"}${folded && p.needs ? ", needs you" : ""} | ${p.owner}${p.name}, ${p.count} ${p.count === 1 ? "task" : "tasks"}${folded && p.needs ? ", needs you" : ""} |
| Jobs are the manager’s own. It wakes itself in its box, does the job, writes a report there, and sets its next wake. | Scheduled tasks are the manager’s own. It starts each one itself, writes a report on it, and schedules the next. |
| Open box → | Open task → |
| Workers · ${m.workers.length} | Tasks · ${m.workers.length} |
| Workers | Tasks |
| Workers the manager starts show up here. | Tasks the manager starts show up here. |
| Can’t read its reports and jobs | Can’t read its reports and what it has scheduled |
| Reading its box… | Reading its files… |
| Jobs | Scheduled |
| No jobs yet. | Nothing scheduled yet. |
| ${m.name} is stopped. Start it to wake its jobs. | ${m.name} is stopped. Start it to run what it has scheduled. |
| API access lets this box act as a manager: discover boxes, create children and manage boxes it leads, within Discobox’s permissions. It grants no credential access. | API access lets this task act as a manager: discover tasks, create children and manage tasks it leads, within Discobox’s permissions. It grants no credential access. |
| Creating this box also enables its Discobox API access on the selected computer. | Creating this task also enables its Discobox API access on the selected computer. |
| Box secret | Task secret |
| Box secrets | Task secrets |
| API keys and MCP tokens used by this box. Agent sign-in is managed separately in Settings → Harnesses. | API keys and MCP tokens used by this task. Agent sign-in is managed separately in Settings → Harnesses. |
| New box | New task |
| Read what you let it read, ask you questions, and propose. It can’t grant access or create boxes: Discobox creates what you confirm, as you, and only you turn on Discobox API access. | Read what you let it read, ask you questions, and propose. It can’t grant access or create tasks: Discobox creates what you confirm, as you, and only you turn on Discobox API access. |
| Read what you let it read, ask you questions, and draft. It can create boxes for you: the manager, once you say yes in the chat, then hand it over to you. Only you can approve access: that stays with you in Needs you. | Read what you let it read, ask you questions, and draft. It can create tasks for you: the manager, once you say yes in the chat, then hand it over to you. Only you can approve access: that stays with you in Needs you. |
| You, in a box of its own | You, in a task of its own |
| You created ${p.name} from ${p.factory}. It’s a box of its own, not part of this one. | You created ${p.name} from ${p.factory}. It’s a task of its own, not part of this one. |
|  : ""}. Discobox creates it as you; the agent can’t create boxes. |  : ""}. Discobox creates it as you; the agent can’t create tasks. |
| Step 2 of 2 · its live session in the onboarding box${m.computer !== undefined ?  | Step 2 of 2 · its live session in the onboarding task${m.computer !== undefined ?  |
| Every box runs a harness: the coding agent that works in it. Nothing runs without one, so it comes first. Pick one, sign it in, and check that it runs. It then sets you up in a conversation, running in a box of its own, and your managers run it too. | Every manager and task runs a harness: the coding agent that works in it. Nothing runs without one, so it comes first. Pick one, sign it in, and check that it runs. It then sets you up in a conversation, running in a task of its own, and your managers run it too. |
| The check starts a short-lived box on this harness, asks it to say hello, then removes the box. A pass means the harness started, signed in and answered; a failure names the step that failed and why. Fix it and run the check again, or pick another harness. | The check starts a short-lived task on this harness, asks it to say hello, then removes the task. A pass means the harness started, signed in and answered; a failure names the step that failed and why. Fix it and run the check again, or pick another harness. |
| Where the manager runs. Its box, and the managers it makes, live on this computer. | Where the manager runs. It and the managers it makes live on this computer. |
| A box named “${m.nameOnly}” is on this computer, but Discobox didn’t make it. Continue this conversation? It stays yours: it won’t be archived. | A task named “${m.nameOnly}” is on this computer, but Discobox didn’t make it. Continue this conversation? It stays yours: it won’t be archived. |
| ${m.name} signs in the way it always does, in a box of its own. | ${m.name} signs in the way it always does, in a task of its own. |
| Workers it starts show up here. | Tasks it starts show up here. |
| Can’t read its jobs: ${m.jobsError} | Can’t read what it has scheduled: ${m.jobsError} |
| Desktop · Box ${d.port} · ${d.proto.toUpperCase()} | Desktop · Task ${d.port} · ${d.proto.toUpperCase()} |
| ${m.switch}: ${m.name}. Switch the panel to another box | ${m.switch}: ${m.name}. Switch the panel to another task |
| Switch the panel to this box’s manager or workers · ${m.shortcut} tucks it | Switch the panel to this task’s manager or tasks · ${m.shortcut} tucks it |
| Boxes in this pool | Tasks in this pool |
| Boxes in this pool · ${pool.boxes.length} | Tasks in this pool · ${pool.boxes.length} |
| No boxes in this pool. | No tasks in this pool. |
| Box | Task |
| Showing ${pool.rowsFit} of ${pool.boxes.length} boxes. Scroll the list to see the rest. | Showing ${pool.rowsFit} of ${pool.boxes.length} tasks. Scroll the list to see the rest. |
| ${pool.boxes.length} boxes in this pool. Scroll this window to see them all. | ${pool.boxes.length} tasks in this pool. Scroll this window to see them all. |
| ${pool.unplaced} boxes have no reported pool. | ${pool.unplaced} tasks have no reported pool. |
| Every running box on this pool will stop, including boxes started by another client while this window is open. | Every running task on this pool will stop, including tasks started by another client while this window is open. |
| Stop the selected demo boxes. | Stop the selected demo tasks. |
| Workspaces, source files, configuration, and secrets are kept. Boxes are not restarted automatically. | Workspaces, source files, configuration, and secrets are kept. Tasks are not restarted automatically. |
| Stop selected boxes? | Stop selected tasks? |
| Stop Boxes | Stop Tasks |
| Stop Boxes & Clear Caches | Stop Tasks & Clear Caches |
| Show Boxes returns to the main window and shows boxes on this computer. Other computers stay connected. | Show Tasks returns to the main window and shows tasks on this computer. Other computers stay connected. |
| These routes limit every box using this credential. Each box’s own grant and any parent restrictions also apply. | These routes limit every manager and task using this credential. Each one’s own grant and any parent restrictions also apply. |
| Enter one Discobox route per line. Each box’s grant can narrow these routes further. | Enter one Discobox route per line. Each one’s grant can narrow these routes further. |
| These routes apply to every box using this credential. | These routes apply to every manager and task using this credential. |
| Paste the new token from your provider. Boxes using this shared credential will use the replacement with their existing grants. | Paste the new token from your provider. Tasks using this shared credential will use the replacement with their existing grants. |
| The GitHub logins Discobox can act as. Connect one by signing in on github.com; the computer keeps it signed in, so boxes keep working with this app closed. | The GitHub logins Discobox can act as. Connect one by signing in on github.com; the computer keeps it signed in, so tasks keep working with this app closed. |
| The computer keeps this signed in. Give it to a box or a manager when you approve its access. | The computer keeps this signed in. Give it to a task or a manager when you approve its access. |
| Sign in through the app that owns the repositories you want boxes to reach. | Sign in through the app that owns the repositories you want tasks to reach. |
| A personal access token you made on GitHub. It never refreshes, so replace it before it ends. It goes to the computer, not into a box. | A personal access token you made on GitHub. It never refreshes, so replace it before it ends. It goes to the computer, not into a task. |
| GitHub no longer accepts it: the access token ran out and could not be refreshed. Boxes using it get “401 Unauthorized” until you connect it again. | GitHub no longer accepts it: the access token ran out and could not be refreshed. Managers and tasks using it get “401 Unauthorized” until you connect it again. |
| No GitHub accounts yet. Connect one to give boxes access as you, or as a bot. | No GitHub accounts yet. Connect one to give tasks access as you, or as a bot. |
| A login that no box uses for six months signs out. Pasted tokens never refresh: replace them before they end. | A login that no manager or task uses for six months signs out. Pasted tokens never refresh: replace them before they end. |
| These changes are saved on ${m.computer} for boxes using this harness. | These changes are saved on ${m.computer} for tasks using this harness. |
| The shared harness configuration and the box’s local files were left unchanged. | The shared harness configuration and the task’s local files were left unchanged. |
| Saved · finishing the box update | Saved · finishing the task update |
| The shared settings and login are saved. The source box is still being updated; you do not need to sign in again for this save. | The shared settings and login are saved. The source task is still being updated; you do not need to sign in again for this save. |
| The changes were saved, but a newer change now takes precedence for the source box. Refresh saved state to see what applies. | The changes were saved, but a newer change now takes precedence for the source task. Refresh saved state to see what applies. |
| The server does not report a refreshable login. Sign in inside a box, then review and save the login to share it with new boxes. | The server does not report a refreshable login. Sign in inside a task, then review and save the login to share it with new tasks. |
| Sign in inside a box, then save its login here for other boxes using this harness. | Sign in inside a task, then save its login here for other tasks using this harness. |
| New box defaults | New task defaults |
| New boxes can act as managers: discover boxes, create children and manage boxes they lead, within Discobox’s permissions. This grants no credential access. | New tasks can act as managers: discover tasks, create children and manage tasks they lead, within Discobox’s permissions. This grants no credential access. |
| Default in this app for this computer, project and harness. You can override it in New Box. Changing it does not change existing boxes or another account variant. | Default in this app for this computer, project and harness. You can override it in New Task. Changing it does not change existing tasks or another account variant. |
| Check box update | Check task update |
| Save changes from a box | Save changes from a task |
| Choose a running box… | Choose a running task… |
| Open box | Open task |
| Loading running boxes… | Loading running tasks… |
| Start a box with this harness to sign in or change its settings. | Start a task with this harness to sign in or change its settings. |
| New box to sign in… | New task to sign in… |
| Saved · source box update pending | Saved · source task update pending |
| The shared login and settings are saved. The source box still needs its update; you do not need to sign in again. | The shared login and settings are saved. The source task still needs its update; you do not need to sign in again. |
| The box cannot report its harness changes right now. Local changes have not been saved or discarded. | The task cannot report its harness changes right now. Local changes have not been saved or discarded. |
| This harness does not support saving login or settings from a box. Its local changes remain in the box. | This harness does not support saving login or settings from a task. Its local changes remain in the task. |
| There are no changes to share. Sign in or edit settings inside this box, then check again. | There are no changes to share. Sign in or edit settings inside this task, then check again. |
| This updates the shared login and settings for this harness on this server. Other computers and account variants are separate. New boxes receive the saved settings; existing boxes keep their local settings. Replacing a shared login affects boxes already using that credential. Settings may include hooks and commands. | This updates the shared login and settings for this harness on this server. Other computers and account variants are separate. New tasks receive the saved settings; existing tasks keep their local settings. Replacing a shared login affects tasks already using that credential. Settings may include hooks and commands. |
| Open source box | Open source task |
| Your changes are saved. You can retry updating the source box without signing in again. | Your changes are saved. You can retry updating the source task without signing in again. |
| Retry updating the source box with the saved changes | Retry updating the source task with the saved changes |
| Discard the reviewed changes from “${m.source ?? "Selected box"}”? This does not change the shared harness configuration or the box’s local files. | Discard the reviewed changes from “${m.source ?? "Selected task"}”? This does not change the shared harness configuration or the task’s local files. |
| Use Open tools for box tools, advanced review, and additional agent sessions. Use the box’s action menu for start, stop, archive, repair, and upgrade. Command keys are handled by this app and are not forwarded to the remote shell. | Use Open tools for task tools, advanced review, and additional agent sessions. Use the task’s action menu for start, stop, archive, repair, and upgrade. Command keys are handled by this app and are not forwarded to the remote shell. |
| The compact rail keeps the selected box’s services one click away. Change Toggle Inspector in Keybindings to customize its shortcut. | The compact rail keeps the selected task’s services one click away. Change Toggle Inspector in Keybindings to customize its shortcut. |
| Boxes | Tasks |
| Boxes that need you | Tasks that need you |
| Manual mode pauses scheduled reads, including approval checks. Box events continue to arrive. Use ${m.refreshShortcut} to refresh the workspace and open the approval inbox to check requests. | Manual mode pauses scheduled reads, including approval checks. Task events continue to arrive. Use ${m.refreshShortcut} to refresh the workspace and open the approval inbox to check requests. |
| The diagnostics log records what the app decided and why: which box it took for Getting started, terminal attaches, sign-in states, harness checks and proposal reads. Names, ids and states only, never a key or token. | The diagnostics log records what the app decided and why: which task it took for Getting started, terminal attaches, sign-in states, harness checks and proposal reads. Names, ids and states only, never a key or token. |
| Filter and group boxes | Filter and group tasks |
| No matching boxes | No matching tasks |
| Every box runs a harness: the coding agent that works in it, Claude Code, Codex, OpenCode or GitHub Copilot. Nothing runs without one, so set it up first. Then it sets up your first manager with you. | Every manager and task runs a harness: the coding agent that works in it, Claude Code, Codex, OpenCode or GitHub Copilot. Nothing runs without one, so set it up first. Then it sets up your first manager with you. |
| Signed in and checked. Signing in set it up for every box that runs it. | Signed in and checked. Signing in set it up for every manager and task that runs it. |
| A conversation with the harness, in a box of its own. It looks at a repository with you and proposes a manager; Discobox creates it, as you, when you confirm. | A conversation with the harness, in a task of its own. It looks at a repository with you and proposes a manager; Discobox creates it, as you, when you confirm. |
| 1 more worker | 1 more task |
| ${g.moreWorkers} more workers | ${g.moreWorkers} more tasks |
| This box · ${b.lifecycleTitle} | This task · ${b.lifecycleTitle} |
| ${n} ${n === 1 ? "worker" : "workers"} | ${n} ${n === 1 ? "task" : "tasks"} |
| Current box | Current task |
| A manager follows a factory repo and runs its jobs. Ask your harness for one with +. | A manager follows a factory repo and runs tasks for it. Ask your harness for one with +. |
| Boxes you start yourself show up here. | Tasks you start yourself show up here. |
| Signing in happens in a box of its own, the way the command line does it. When the sign-in is done, you save it once and every box that runs this harness has it. The box is removed afterwards. | Signing in happens in a task of its own, the way the command line does it. When the sign-in is done, you save it once and every manager and task that runs this harness has it. The task is removed afterwards. |
| In a box of its own · nothing is saved until you say so | In a task of its own · nothing is saved until you say so |
| Every box that leads work, by what its work needs. Open one to see its agent with its tasks beside it. | Every manager and task that leads work, by what its work needs. Open one to see its agent with its tasks beside it. |
| No child boxes reported. | No child tasks reported. |
| Start Box | Start Task |
| This box | This task |
| ${item.thisBox ? "This box · " : ""}${item.lifecycleTitle} · ${m.sub} | ${item.thisBox ? "This task · " : ""}${item.lifecycleTitle} · ${m.sub} |
| This box · ${item.lifecycleTitle} | This task · ${item.lifecycleTitle} |
| ${pills.workers} ${pills.workers === 1 ? "worker" : "workers"} | ${pills.workers} ${pills.workers === 1 ? "task" : "tasks"} |
| Open this box’s desktop in its own window | Open this task’s desktop in its own window |
| Box actions | Task actions |
| The connection or box list is out of date | The connection or task list is out of date |
| The pool has not confirmed this box’s power state recently | The pool has not confirmed this task’s power state recently |
| Discobox is set to open box links. | Discobox is set to open task links. |
| Couldn’t register box links: {e} | Couldn’t register task links: {e} |
| The box {} was made, but its computer or project has changed, so its repository wasn’t delivered. Refresh to find it. | The task {} was made, but its computer or project has changed, so its repository wasn’t delivered. Refresh to find it. |
| The box {} was made, but its computer has changed. Refresh to find it. | The task {} was made, but its computer has changed. Refresh to find it. |
| details of the open box | details of the open task |
| the step replaces the box | the step replaces the task |
| and a refresh doesn't pick a box for it | and a refresh doesn't pick a task for it |
| Couldn’t read the box: HTTP {} | Couldn’t read the task: HTTP {} |
| Box is not running. Start it to open its services. | Task is not running. Start it to open its services. |
| Start this box to open its files. | Start this task to open its files. |
| Only archived boxes can be purged from the desktop. | Only archived tasks can be purged from the desktop. |
| The server may have created the box. Refresh the box list before retrying. | The server may have created the task. Refresh the task list before retrying. |
| Start this box to open a shell. | Start this task to open a shell. |
| The box failed while it waited for its source: {why} | The task failed while it waited for its source: {why} |
| {} needs Git credentials to be read. Rune can’t lend credentials or send the repository from this computer yet. Create the box from a public repository, or use the discobox command line. | {} needs Git credentials to be read. Rune can’t lend credentials or send the repository from this computer yet. Create the task from a public repository, or use the discobox command line. |
| {} no longer has commit {}. Create the box again to pick up its current commit. | {} no longer has commit {}. Create the task again to pick up its current commit. |
| Timed out waiting for the server to pull the repository. The box is still waiting for its source. | Timed out waiting for the server to pull the repository. The task is still waiting for its source. |
| The box failed while it waited for its source: image pull failed | The task failed while it waited for its source: image pull failed |
| A box can\u{2019}t open itself through the server. | A task can\u{2019}t open itself through the server. |
| This sign-in doesn\u{2019}t lead this box, so Discobox can\u{2019}t open it from here. | This sign-in doesn\u{2019}t lead this task, so Discobox can\u{2019}t open it from here. |
| Choose a running box using this harness. | Choose a running task using this harness. |
| This box’s harness changed. Choose a source again. | This task’s harness changed. Choose a source again. |
| The repository must be read before the box is created. | The repository must be read before the task is created. |
| {other:?} is not a box action | {other:?} is not a task action |
| audit worker failed | audit task failed |
| Start this box to open a session. | Start this task to open a session. |
| The box is no longer available | The task is no longer available |
| The box is no longer running | The task is no longer running |
| {label} worker started, waiting up to {UNMEASURED_WAIT:?} for a pane size | {label} task started, waiting up to {UNMEASURED_WAIT:?} for a pane size |
| Inspect the last terminal screen without waking the box. | Inspect the last terminal screen without waking the task. |
| Open a pull request and share access with a review box. | Open a pull request and share access with a review task. |
| Check the review box’s project status. | Check the review task’s project status. |
| Box not found | Task not found |
| New demo box | New demo task |
| ❯ Build a native workspace for our existing boxes. | ❯ Build a native workspace for our existing tasks. |
|   Existing boxes remain available from every client. |   Existing tasks remain available from every client. |
|   ✓ Project and box navigation |   ✓ Project and task navigation |
| Choose a running box to open a shell. | Choose a running task to open a shell. |
| No box link parser in the demo fixture | No task link parser in the demo fixture |
| fn main() { println!(\"Hello from a box\"); }\n | fn main() { println!(\"Hello from a task\"); }\n |
| Triage new issues\nLabel what came in overnight and start a worker for each.\n | Triage new issues\nLabel what came in overnight and start a task for each.\n |
| Project event has an invalid project or box identifier | Project event has an invalid project or task identifier |
| This box, its pool, or its server does not support the Files API. | This task, its pool, or its server does not support the Files API. |
| No Desktop service is available for this box. Open Services to check its available ports. | No Desktop service is available for this task. Open Services to check its available ports. |
| Allow this box to lead another box? | Allow this task to lead another task? |
| This box’s existing delegation came from another box. Denying sharing leaves it unchanged. | This task’s existing delegation came from another task. Denying sharing leaves it unchanged. |
| This box’s existing access was delegated by another box. This approval cannot replace that grant. | This task’s existing access was delegated by another task. This approval cannot replace that grant. |
| Select a running box. | Select a running task. |
| This is not a supported Discobox box link. | This is not a supported Discobox task link. |
| Box link registration is available outside Demo. | Task link registration is available outside Demo. |
| This box link names a computer that is not connected. Add or connect to it in Settings → Connections, then open the link again. | This task link names a computer that is not connected. Add or connect to it in Settings → Connections, then open the link again. |
| This box ID prefix matches several boxes. Use the complete box link. | This task ID prefix matches several tasks. Use the complete task link. |
| This box is not available in the current project on {}. It may have been purged, or its list could not be refreshed. | This task is not available in the current project on {}. It may have been purged, or its list could not be refreshed. |
| The box or its connection changed. Check its current state and try again. | The task or its connection changed. Check its current state and try again. |
| The box is still starting. Open it in the editor once it is running. | The task is still starting. Open it in the editor once it is running. |
| Start this box and its harness. | Start this task and its harness. |
| Stop this box and its running processes. Workspace data is kept. | Stop this task and its running processes. Workspace data is kept. |
| Restart this box and its harness. | Restart this task and its harness. |
| Remove the container and keep its workspace data. You can restore the box from Archived. Running processes will end. | Remove the container and keep its workspace data. You can restore the task from Archived. Running processes will end. |
| Recreate the container using its retained data. The restored box is left stopped. | Recreate the container using its retained data. The restored task is left stopped. |
| Rebuild and start this box on the harness’s current image. Workspace data and uncommitted changes survive. Running processes and disposable container state are replaced. | Rebuild and start this task on the harness’s current image. Workspace data and uncommitted changes survive. Running processes and disposable container state are replaced. |
| Permanently delete this box, its workspace, configuration, and secrets. This cannot be undone. | Permanently delete this task, its workspace, configuration, and secrets. This cannot be undone. |
| Set a name for this box. Renaming a stopped box starts it so the name can be written into its workspace. | Set a name for this task. Renaming a stopped task starts it so the name can be written into its workspace. |
| The box didn't finish archiving within 90 seconds. | The task didn't finish archiving within 90 seconds. |
| The box or connection changed. No request was sent. | The task or connection changed. No request was sent. |
| {} “{title}”: {error} Check the box’s current state before trying again. | {} “{title}”: {error} Check the task’s current state before trying again. |
| The connection changed. Check the box’s current state. | The connection changed. Check the task’s current state. |
| box actions built outside src/api/destroy.rs: {found:#?} | task actions built outside src/api/destroy.rs: {found:#?} |
| This computer disconnected or reconnected. Cancel and choose the box again. | This computer disconnected or reconnected. Cancel and choose the task again. |
| The box’s state changed. This action is no longer available. | The task’s state changed. This action is no longer available. |
| An action is already in progress for this box. | An action is already in progress for this task. |
| This box's terminal didn\u{2019}t load within {EXECS_TIMEOUT:.0} seconds. | This task's terminal didn\u{2019}t load within {EXECS_TIMEOUT:.0} seconds. |
| No GitHub access. It can use the Discobox API on the boxes it leads, and nothing else. | No GitHub access. It can use the Discobox API on the tasks it leads, and nothing else. |
| Gives it {} as {ENV}, only where that secret’s own routes allow. It can pass it on to the boxes it leads. The token never enters the box. | Gives it {} as {ENV}, only where that secret’s own routes allow. It can pass it on to the tasks it leads. The token never enters the task. |
| Saves your token as {} and gives it {ENV}, to {}, and GraphQL queries. It can pass it on to the boxes it leads, and keeps it until you remove it. The token never enters the box. | Saves your token as {} and gives it {ENV}, to {}, and GraphQL queries. It can pass it on to the tasks it leads, and keeps it until you remove it. The token never enters the task. |
| The login was saved as a new one, because it now reaches other organisations and a saved login’s routes can’t be changed. Boxes that used the old login need to be bound to it again. | The login was saved as a new one, because it now reaches other organisations and a saved login’s routes can’t be changed. Tasks that used the old login need to be bound to it again. |
| The login was saved as a new one, because the old one couldn’t be renewed in place. Boxes that used the old login need to be bound to it again. | The login was saved as a new one, because the old one couldn’t be renewed in place. Tasks that used the old login need to be bound to it again. |
| Start a harness-check box | Start a harness-check task |
| The check box couldn't be removed: {} | The check task couldn't be removed: {} |
| {n} box{} named or tagged “harness-check” {} left alone: nothing records that Discobox made {}. Archive {} yourself if {} not yours. | {n} task{} named or tagged “harness-check” {} left alone: nothing records that Discobox made {}. Archive {} yourself if {} not yours. |
| es | s |
| box | task |
| boxes | tasks |
| The box failed to start. | The task failed to start. |
| This desktop has no record of making that box, so it was left alone. | This desktop has no record of making that task, so it was left alone. |
| {changed} The sign-in box may still be in your boxes as “Sign in to {}”. | {changed} The sign-in task may still be in your tasks as “Sign in to {}”. |
| The sign-in box couldn’t be removed. {} It’s in your boxes as “Sign in to {}”. | The sign-in task couldn’t be removed. {} It’s in your tasks as “Sign in to {}”. |
| The sign-in box was left alone: this desktop didn’t make it, so it won’t remove it. | The sign-in task was left alone: this desktop didn’t make it, so it won’t remove it. |
| {} is signed in. Every box that runs it has the sign-in. | {} is signed in. Every manager and task that runs it has the sign-in. |
| workers in name order | tasks in name order |
| neither the manager nor its workers are plain boxes | neither the manager nor its tasks are plain tasks |
| box {} was created but source delivery failed; do not create again: {} | task {} was created but source delivery failed; do not create again: {} |
| Pool cannot accept a new box | Pool cannot accept a new task |
| The default project changed. Reconnect before creating a box. | The default project changed. Reconnect before creating a task. |
| Creating your box… | Creating your task… |
| Example box | Example task |
| Laptop · Example box\nApprove GitHub\nOpen in Discobox to choose the approval details. | Laptop · Example task\nApprove GitHub\nOpen in Discobox to choose the approval details. |
| Laptop · Box\n | Laptop · Task\n |
| none: no box is named, tagged or recorded as onboarding | none: no task is named, tagged or recorded as onboarding |
| The Getting started box is gone, so onboarding starts again here. | The Getting started task is gone, so onboarding starts again here. |
| Dismissed. The manager’s box was made but never named; it is still on its computer. Refresh to find it there. | Dismissed. The manager’s task was made but never named; it is still on its computer. Refresh to find it there. |
| The manager {name} was made in a project this computer is no longer on, so it isn’t listed here and the Getting started box wasn’t archived. | The manager {name} was made in a project this computer is no longer on, so it isn’t listed here and the Getting started task wasn’t archived. |
| The manager {name} was made after you left its setup, so it wasn’t opened and the Getting started box wasn’t archived. | The manager {name} was made after you left its setup, so it wasn’t opened and the Getting started task wasn’t archived. |
| The manager’s box was made, but its computer or project changed before it could be named. Nothing was sent; refresh to find it. | The manager’s task was made, but its computer or project changed before it could be named. Nothing was sent; refresh to find it. |
| The manager’s box was made, but naming and tagging it failed. {} Try again finishes that; it won’t make a second box. | The manager’s task was made, but naming and tagging it failed. {} Try again finishes that; it won’t make a second task. |
| The onboarding box was made, but naming it failed. {} | The onboarding task was made, but naming it failed. {} |
| Discobox API access, on the boxes it leads only. No secrets are shared unless you pick them. | Discobox API access, on the tasks it leads only. No secrets are shared unless you pick them. |
| Couldn’t read {name} from the Getting started box: {why} | Couldn’t read {name} from the Getting started task: {why} |
| Couldn’t copy the edited files into the manager. {} They are saved in {} on this computer, and still in {FILES_DIR} of the Getting started box. | Couldn’t copy the edited files into the manager. {} They are saved in {} on this computer, and still in {FILES_DIR} of the Getting started task. |
| Couldn’t copy the edited files into the manager. {} They are still in {FILES_DIR} of the Getting started box. | Couldn’t copy the edited files into the manager. {} They are still in {FILES_DIR} of the Getting started task. |
| TSX port: New box sheet | TSX port: New task sheet |
| Running boxes changed. Review cache cleanup again. | Running tasks changed. Review cache cleanup again. |
| {count} boxes stopped. | {count} tasks stopped. |
| Caches cleared. {} boxes stopped. | Caches cleared. {} tasks stopped. |
| Open Services to check the reported ports for this box. The original localhost address wasn’t opened because it could belong to another app on this computer. | Open Services to check the reported ports for this task. The original localhost address wasn’t opened because it could belong to another app on this computer. |
| Couldn’t forward box port {}: {e} | Couldn’t forward task port {}: {e} |
| All boxes | All tasks |
| Some boxes have no reported pool for usage. | Some tasks have no reported pool for usage. |
| New Box | New Task |
| Switch Box | Switch Task |
| Previous Box | Previous Task |
| Next Box | Next Task |
| Already used by New Box | Already used by New Task |
| another server's box with the same id | another server's task with the same id |
| the demo's boxes are never written | the demo's tasks are never written |
| only the real server's box | only the real server's task |
| Open Box Link… | Open Task Link… |
| Register Box Links | Register Task Links |
| Repair in progress. Discobox is rebuilding this box while keeping its workspace data. | Repair in progress. Discobox is rebuilding this task while keeping its workspace data. |
| The pinned image is unavailable. Right-click this box and choose Upgrade… to rebuild on the current harness. | The pinned image is unavailable. Right-click this task and choose Upgrade… to rebuild on the current harness. |
| Right-click this box and choose Repair… to rebuild it while keeping its workspace data. | Right-click this task and choose Repair… to rebuild it while keeping its workspace data. |
| Upgrade available. Right-click this box and choose Upgrade… to update its harness and runtime. | Upgrade available. Right-click this task and choose Upgrade… to update its harness and runtime. |
| Needs repair.\nPinned image was removed.\nThe pinned image is unavailable. Right-click this box and choose Upgrade… to rebuild on the current harness. | Needs repair.\nPinned image was removed.\nThe pinned image is unavailable. Right-click this task and choose Upgrade… to rebuild on the current harness. |
| A server address has no path; a box link is discobox://server/box | A server address has no path; a task link is discobox://server/box |
| Couldn’t connect to box port {}: {error} | Couldn’t connect to task port {}: {error} |
| The box port is unavailable | The task port is unavailable |
| Parent box | Parent task |
| This pool is not accepting new boxes. | This pool is not accepting new tasks. |
| Show Boxes | Show Tasks |
| Sign in inside a box · review changes to share | Sign in inside a task · review changes to share |
| {} {} Selected Boxes… | {} {} Selected Tasks… |
| {} box | {} task |
| Purge {n} archived boxes? | Purge {n} archived tasks? |
| {} {n} boxes? | {} {n} tasks? |
| Permanently delete these boxes, their workspaces, configuration, and secrets. This cannot be undone. | Permanently delete these tasks, their workspaces, configuration, and secrets. This cannot be undone. |
| Type DELETE to permanently delete this box | Type DELETE to permanently delete this task |
| Box name | Task name |
| Starting box… | Starting task… |
| Stopping box… | Stopping task… |
| Restarting box… | Restarting task… |
| Archiving box… | Archiving task… |
| Restoring box… | Restoring task… |
| Upgrading box… | Upgrading task… |
| Repairing box… | Repairing task… |
| Deleting box… | Deleting task… |
| Renaming box… | Renaming task… |
| You can close this window while requests continue. Check the boxes before submitting another action. | You can close this window while requests continue. Check the tasks before submitting another action. |
| Still waiting for Discobox. You can close this window while the request continues. Check the box’s state before submitting it again. | Still waiting for Discobox. You can close this window while the request continues. Check the task’s state before submitting it again. |
| Purged {} of {n} boxes. | Purged {} of {n} tasks. |
| {} accepted for {} of {n} boxes. | {} accepted for {} of {n} tasks. |
| No failed request was retried. Refresh Archived to check the remaining boxes. | No failed request was retried. Refresh Archived to check the remaining tasks. |
| {} {n} Boxes | {} {n} Tasks |
| This request lets the requester manage the box named below. | This request lets the requester manage the task named below. |
| Tools reported by this box appear here. | Tools reported by this task appear here. |
| This tool cannot run in this box. | This tool cannot run in this task. |
| Both refs must be available in this box. Review comments stay in its repository. | Both refs must be available in this task. Review comments stay in its repository. |
| Box tools | Task tools |
| Keep your current agent and open another session in this box. | Keep your current agent and open another session in this task. |
| Uses this box’s harness and working directory. | Uses this task’s harness and working directory. |
| Switch box | Switch task |
| Find a box, harness, or repository | Find a task, harness, or repository |
| Start this box on {} and open its workspace in {}. | Start this task on {} and open its workspace in {}. |
| Couldn’t open box link | Couldn’t open task link |
| Open Box | Open Task |
| Open Box Link | Open Task Link |
| Files are copied to this box. | Files are copied to this task. |
| Files are copied to the selected box. | Files are copied to the selected task. |
| Replace matching files or skip existing names. Folders merge their contents; files copied before a cancellation remain in the box. | Replace matching files or skip existing names. Folders merge their contents; files copied before a cancellation remain in the task. |
| This box port isn’t forwarded | This task port isn’t forwarded |
| Trying again in {n} second{}. Your last-known boxes stay visible. | Trying again in {n} second{}. Your last-known tasks stay visible. |
| Trying again now. Your last-known boxes stay visible. | Trying again now. Your last-known tasks stay visible. |
| new box is open | new task is open |
| The Discobox API, on the boxes it leads only. | The Discobox API, on the tasks it leads only. |
| Finish or close the box action that is open first, then Purge again. | Finish or close the task action that is open first, then Purge again. |
| {modifier}-click or ⇧-click to select boxes. Bulk actions apply to one computer at a time. | {modifier}-click or ⇧-click to select tasks. Bulk actions apply to one computer at a time. |
| Every box runs a harness. Sign one in and run its check before you ask for another manager. | Every manager and task runs a harness. Sign one in and run its check before you ask for another manager. |
| asked {w} by a worker of {m} | asked {w} by a task for {m} |
| asked by a worker of {m} | asked by a task for {m} |
| worker | task |
| workers | tasks |
| No boxes | No tasks |
| Running \u{b7} 1 worker waiting on you | Running \u{b7} 1 task waiting on you |
| Running \u{b7} 3 workers working | Running \u{b7} 3 tasks working |
| Running \u{b7} 2 workers working | Running \u{b7} 2 tasks working |
| job | task |
| jobs | tasks |
| lead another box | lead another task |
| a box menu needs host | a task menu needs host |
| a box menu needs box | a task menu needs task |
| a lead menu needs box | a lead menu needs task |
| Wakes {} | Starts {} |
| Off for this box | Off for this task |
| Enable for this box | Enable for this task |
| Create Manager Box | Create Manager Task |
| Create Box | Create Task |
| Discobox API access, on the boxes it leads only, and GitHub as GH_TOKEN for the repository. | Discobox API access, on the tasks it leads only, and GitHub as GH_TOKEN for the repository. |
| Worker | Task |
| Worker \u{2014} {} | Task \u{2014} {} |
| Its box | Its task |
| Open {name}, local port {}, box port {} | Open {name}, local port {}, task port {} |
| Starting a box for the sign-in… | Starting a task for the sign-in… |
| {name} is signed in here. Save it, and every box that runs it has it. | {name} is signed in here. Save it, and every manager and task that runs it has it. |
| Removing the sign-in box… | Removing the sign-in task… |
| Start this box to open a new shell. | Start this task to open a new shell. |
| a worker of {} | a task for {} |
| {} workers | {} tasks |
| This box waits for its source, and this window isn\u{2019}t delivering it, so it may never start. Do not create it again. | This task waits for its source, and this window isn\u{2019}t delivering it, so it may never start. Do not create it again. |
| Box \u{b7} Needs attention | Task \u{b7} Needs attention |
| Waiting for Discobox to finish preparing this box. | Waiting for Discobox to finish preparing this task. |
| Box stopped | Task stopped |
| Box · {} | Task · {} |
| Restore the box to continue working. Saved terminal output is read-only. | Restore the task to continue working. Saved terminal output is read-only. |
| Saved terminal output is read-only. Start the box to continue working. | Saved terminal output is read-only. Start the task to continue working. |
| Selected box | Selected task |
| Retry box update | Retry task update |
| Find a box | Find a task |
| This box is archived. Restore it to work in it again. | This task is archived. Restore it to work in it again. |
| This box is stopped. Start this box to open its terminal. | This task is stopped. Start this task to open its terminal. |
| This box has no agent terminal yet. | This task has no agent terminal yet. |
| Open this box from Discobox on your own computer instead. | Open this task from Discobox on your own computer instead. |
| To work in it from here, have this sign-in adopt it: run discobox adopt <box> from a box that should lead it, then approve the request in the inbox. | To work in it from here, have this sign-in adopt it: run discobox adopt <task> from a task that should lead it, then approve the request in the inbox. |
| This label is remembered while this box is open in the app. | This label is remembered while this task is open in the app. |
| This ends the terminal’s running process. Other terminals and the box stay running. | This ends the terminal’s running process. Other terminals and the task stay running. |
| Start this box to open its changes. | Start this task to open its changes. |
| Box | Box ID |

---

## 1. Window and layout

### 1.1 Windows / scenes

Files: `D/DiscoboxApp.swift`, `D/AuxiliaryWindows.swift`, `D/DesktopWindow.swift`, `D/HarnessManagementView.swift`.

| Window | Id / kind | Size | Notes |
|---|---|---|---|
| Main workspace | `Window("Discobox", id:"workspace")` | min 1000×650, default 1320×850 | Single instance. Transparent titlebar with the chrome background; content is *not* full-size under the titlebar. |
| Settings | Settings scene | 640×680, TabView | Tabs: Appearance, Notifications ("Approvals"), Connections, Diagnostics, Keybindings, Harnesses, Credentials. The last two carry a ComputerPicker at the top. |
| Desktop | WindowGroup "Desktop", one per box | default 1150×800, min 750×500 | Title "Desktop — Computer › Box". Hosts the box's remote desktop in a web view. |
| Harness login | WindowGroup "Shared login and settings" | 720×640 | Title "<harness> · Shared login and settings". |
| Manage Harnesses | WindowGroup | 900×620 | Harness list and editor. |
| Sheets | Modal on the workspace | Per sheet (see §2) | The key monitor is suspended while any sheet is attached. |

Startup behaviour (`DiscoboxApp.swift`):
- Connect to the local profile `unix://` automatically.
- With `--demo`, start the DemoClient and select the `demo-ui` box.
- Start reachability monitoring (a network-path monitor) and the notification centre.
- Register the URL scheme `discobox://` for box links (§2.20).
- On quit: disconnect all hosts and cancel all in-flight companion requests (SIGTERM).

### 1.2 Main window anatomy

File: `D/WorkspaceView.swift`.

```
┌ titlebar: "Computer › Box"   toolbar: [sidebar] … [New shell|Shells · N] [Editor ▾] [Desktop] [Services] [⋯] ┐
├ notices: recovery banner → commandError banner (Dismiss)                                                       ┤
├────────────── HSplit ─────────────────────────────────────────────────────────────────────────────────────────┤
│ Sidebar 220/282/360 │ Detail (BoxWorkspaceView)                               │ Inspector 320/360/480 or Rail 52 │
├ status bar (30 high, chrome bg) ──────────────────────────────────────────────────────────────────────────────┤
│ [N waiting] | leader hint (mono) …                 [Refresh override] [● Connected] Computer [↻]              │
└─────────────────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

Top-level states of the workspace:

| State | Content |
|---|---|
| Connecting, no inventory yet | Centred spinner, "Connecting to Discobox…", Cancel button. |
| No connections | `WelcomeView`: headline "Your boxes. A native workspace.", an embedded ConnectionSettings list, and the button "Explore demo workspace". |
| Connected | The split layout above. |

Sidebar:
- Width min 220, ideal 282, max 360.
- Toggled with the toolbar button or ⌃⌘S.
- Hidden in *focus mode* (agent maximized).

Inspector:
- Expanded width min 320, ideal 360, max 480.
- Collapsed it becomes the 52-wide **ServiceRail**; when the rail is disabled it is hidden.
- Auto-collapse rule: if the available detail width is less than `requiredDetailMin + 322`, the inspector collapses to the rail. `requiredDetailMin` is:
  - 360 by default;
  - 720 when the workspace is split (agent plus companion);
  - 1080 when shells are side by side.
- Side-by-side shells revert to stacked when the width falls below 1140.

Status bar (30 high, chrome background, left to right):
- Red capsule button "N waiting", shown when approvals are pending. It opens the Approval Inbox.
- "Approval inbox unavailable" (secondary) when the approvals read fails.
- The leader hint in monospace while a leader sequence is in progress (§3.2).
- A spacer.
- `RefreshOverrideBadge`, shown when the refresh policy is not normal (§4).
- `ConnectionStatusBadge`: a dot plus text (§2.17).
- The computer name.
- A reconnect button, shown when the connection is not connected.

Window title: "Computer › Box". It is just "Computer" when no box is selected.

Toolbar (`D/StudioToolbar.swift`, `D/WorkspaceView.swift`, `D/EditorPicker.swift`, `D/WorkspaceDesktopButton.swift`):

| Item | Behaviour |
|---|---|
| Sidebar toggle | Same as ⌃⌘S. |
| Shell button (92 wide) | The label is "New shell" when the box has no shells, otherwise "Shells · N". With no shells it creates one; with shells it toggles the shells area (same as ⌘J). |
| EditorPicker | A primary button showing the editor icon and name (icon only when the content width is under 1150), plus a chevron menu. Details in §2.19. |
| Desktop (83 wide) | Opens the Desktop window for the box (§2.14). |
| Services | Toggles the inspector to its Services section. |
| ⋯ menu | Box Inspector, Files, "Tools & Additional Agent…", a divider, then the box actions available for the box (§2.10). |

### 1.3 Detail area (box workspace)

Files: `D/BoxWorkspaceView.swift`, `D/WorkspaceTabs.swift`, `C/WorkspaceLayout.swift`, `C/WorkspaceSizing.swift`, `D/SplitPersistence.swift`.

Top bars, stacked when present:
1. The detailError notice.
2. The "running-warning" notice.
3. `StoppedBoxBar`. It shows "Box stopped" with a **Start Box** button, or "Starting box…" with a spinner.

Below the bars is an HSplit:
- The **Agent pane** (min 280×180) on the left.
- The **Companion area** on the right: tabs or split panes holding shells, Files, Audit and tools.

Split fraction rules:
- The default preferred fraction is 0.55. The minimum pane size is 360.
- If both minimums cannot fit, split 50/50.
- The fraction is persisted in UserDefaults `paneFraction.<key>`:
  - the main split uses `workspace.<computerID>.<boxID>`;
  - shell splits add the suffix `.horizontal` or `.vertical`.

Workspace layout model, one per box (`WorkspaceLayout`):
- Tab ids: `agent`, `exec:<execID>`, `audit`, `files`.
- State: `selected`, `lastCompanion`, `splitIDs` (at most 2 shells shown split), `shellSideBySide` (bool), `agentFocused` (bool), and `names[tabID]` (custom tab names, max 60 characters).
- `moveTab(±1)` cycles **companion tabs only**.
- `movePane(±1)` cycles the agent plus the visible companions.

Terminal frame: corner radius 7, a 1 px border, and an 8 px inset (`terminalInset`) around the terminal surface.

---

## 2. Screens and views

### 2.1 Sidebar: header, filters, search

Files: `D/WorkspaceView.swift`, `D/BoxActivityFilters.swift`, `C/BoxFilter*.swift`, `C/BoxGrouping*.swift`.

Header row:
- A filter menu (line.3.horizontal.decrease icon).
- `+` (New box, ⌘N), a refresh button, and the box count.

Filter menu contents:
- Filters: "All boxes", "Running", "Needs attention", "Archived".
- "Group by" submenu: Repository, Parent box, Harness, State, None, "Tag…".
- "Filter by tag…".
- "Clear tag filters".

Search field ("Find a box"):
- Multi-term, case-insensitive, AND across terms.
- Each term is matched against: name, id, repository, harness name, model, branch, description, tag values and computer name.

Activity quick-filter chips:
- "Needs you" (states attention, approval, question, signIn, blocked) and "Working".
- Counts are computed *before* the quick filter is applied.
- When a box is selected but filtered out, it is pinned in a "Current box" section so the selection stays visible.

Tag filter capsules:
- Shown when a tag filter is active, with the prefix "All:" or "Any:" followed by one capsule per selector, each with ×.
- Selector syntax: a bare `key` means the tag is present; `key=value` means an exact match.
- Match mode is all or any.

`TagFilterSheet`: a segmented control "Match all" / "Match any", a search field, and a checkbox list of keys and key=value pairs; Done/Cancel.

Grouping:
- Kinds: repository (default), parent, harness, state, tag (needs a key, stored in `boxGroupingTagKey`), none.
- `RepositoryGroupHeader` shows:
  - a disclosure chevron;
  - a symbol (folder for a repository, terminal for a harness, tag for a tag, a circle for state);
  - the text "owner / **repo**" (repo in bold);
  - the count;
  - an accent `+` that creates a box pre-filled with that repository.
- Repository source: `config.source.url`, else `config.source.localDirectory`, else `meta.tags.repository`.
- Branch source: the primary entry of `runtime.agentStatus.sources` (slug "primary"), else `meta.tags.branch`.

### 2.2 Sidebar: computers and box list

File: `D/ComputersSidebar.swift`.

**Computers section**
- Collapsible; the state is stored in `sidebarComputersExpanded`.
- Rows:
  - "All computers".
  - One row per host:
    - icon `desktopcomputer` for unix hosts, `laptopcomputer` otherwise;
    - the name;
    - an orange approval count;
    - a connection status dot;
    - a resources button that opens PoolResources.
- Host context menu: Show All Computers, Show Workspace, "Manage Resources…", "Retry now", Disconnect or Connect.

**Box list sections**, in order:
1. "Current box" (the pin).
2. "New boxes": `CreatedBoxRow` entries for boxes just created this session. Each has a **Reveal** button and a dismiss ×.
3. Grouped rows.

Collapsed groups are persisted in `collapsedComputerRepositoryGroups` as a JSON array of keys of the form `"<computerID|all>\n<grouping>\n<tagKey>\n<group>"`.

Parent grouping shows an outline: indent 12 per depth level, capped at 5 levels.

**BoxRow** (`D/WorkspaceView.swift`):
- Line 1:
  - the status light (§2.18);
  - the title (callout, medium weight, up to 2 lines);
  - a trailing tinted action: "Review" or "Review N" when approvals are pending, else "Open" on hover/selection;
  - maintenance icons (upgrade available, needs repair, and so on; `D/BoxMaintenanceIndicators.swift`).
- Line 2, caption, secondary: "harness · repo · computer". The computer is shown only in the All-computers scope.
  - A mini progress indicator appears while an action is pending.
  - The branch is shown with the `arrow.triangle.branch` symbol, max width 90, truncated in the middle.
- Optional line 3: "N children need attention".

Row interactions:
- Click selects the box and opens its workspace.
- Context menu:
  - "Open Workspace", "Open Shell".
  - "Open in Editor" submenu: the editors found, then "Locate Editor…".
  - A divider, then the box actions (§2.10).
- With a multi-selection the menu shows "<Action> N Selected Boxes…".
- Swipe actions: trailing **Archive** (orange); leading **Start** (green) or **Stop** (orange).
- The Delete key on the selection opens Purge.

Bulk bar:
- Shown in the Archived filter or when two or more rows are selected.
- Contents: "N selected", "Select All", an "Actions…" menu (start, stop, archive, unarchive, upgrade, repair), "Purge Selected…", and a hint caption.

Empty state:
- "No matching boxes".
- Buttons, as applicable: "Clear activity filter", "Show all computers", Connect / "Retry now".

Sheets opened from here: PoolResourcesView (§2.15), BulkBoxActionSheet, BulkPurgeSheet (§2.10).

### 2.3 Harness usage shelf (bottom of sidebar)

Files: `D/HarnessUsageView.swift`, `C/HarnessUsage*.swift`.

Layout:
- A disclosure header; its state is stored in `harnessUsageExpanded` (default true).
- A resizable height via a drag handle, stored in `harnessUsageShelfHeight` (default 150, clamp 120–320).

Rows (one per computer × harness):
- The harness name.
- Window bars "5h" and "Week": a percent bar 5 high, orange at 90% or more.
- "Refresh delayed" when a read is backing off.
- "Last reading …" (relative) when the last reading is older than 15 minutes.

Details sheet:
- Per-window rows with the reset text: "Resets in 2h 10m", "Tomorrow", or a weekday name.
- "No readings · N".
- A "Refresh usage" button that forces a read.

Data reads:
- The `usage` op is paged (`usagePage {host, after, limit}`); `usageHeaders` is also used.
- Polling: every 20 s when focused, 60 s otherwise. It runs only while the shelf is visible and not paused (§5.3).
- The collection budget is 20 s per cycle.

### 2.4 Box chooser (switcher)

File: `D/WorkspaceView.swift` (BoxChooser).

- Opened with ⌘K or the leader key `d`. Sheet size 560×580.
- Header: "Switch box" with a keycap showing the shortcut.
- Search field, auto-focused, 13 pt, accent border. Placeholder: "Find a box, harness, or repository".
- A computer scope menu (200 wide; "All computers" or one host) and a result count.

Groups, ranked:

| Rank | Group | Header colour |
|---|---|---|
| 0 | Needs attention | orange |
| 1 | Running | normal |
| 2 | Status unknown / other | normal |
| 3 | Stopped | normal |

Rows:
- Min height 56, corner radius 7. The selected row has the `selection` fill.
- Contents:
  - status light;
  - name;
  - metadata "harness · repo · branch";
  - maintenance icons;
  - a computer chip (max 125 wide, radius 4);
  - a `↵` glyph on the selected row.

Keys:
- ↑/↓ move the selection.
- ↵ opens the box. For a stopped box the footer label reads "Open…" and ↵ shows `BoxStartPrompt` (§2.11).
- Esc closes.

Footer keycaps: "↑ ↓ Navigate", "↵ Open", "esc Close". Empty state: "No matching boxes".

### 2.5 Agent pane

File: `D/BoxWorkspaceView.swift`.

Header (42 high, chrome background):
- The `sparkles` symbol and "Agent", then the harness name (secondary).
- A red "!" button when approvals are pending for this box.
- `HarnessChangesControl` (§2.16).
- An ⋯ menu: "Manage harness login and settings…", "New Shell", Files, Changes, Audit, Tools.
- A maximize/restore button (leader `z`).

Content states, in priority order:

| Condition | UI |
|---|---|
| Live agent exec | `LiveTerminal` (§2.6) |
| Box creation failed | Title "Box needs attention", the error text, and a "Box Actions" menu |
| Box starting | "Starting your box…" with the `preparationStatus` line |
| Running, no agent exec yet | "Waiting for the agent…" |
| Preparing | "Preparing the box…" |
| No harness | "No harness terminal" |

Maximize ("focus"):
- Snapshots the layout (sidebar, inspector, splits), hides everything except the agent, and restores the snapshot on toggle.

### 2.6 Live terminal

Files: `D/GhosttyTerminal.swift`, `D/TerminalAttachStatus.swift`, `D/TerminalTextView.swift`, `C/Terminal*.swift`.

Rune attaches when a selected running box or open inbox task has a running TTY.
A fresh launch waits for a selection. Stopped boxes keep their Start affordance,
and saved `/screen` output is read-only. Rune keeps up to eight hidden sessions
across computers. Automatic recovery resumes the existing session.
**Reconnect now** starts a fresh session.

The wheel scrolls local primary-screen history unless the program is tracking
mouse input. Alternate-screen programs can receive wheel reports or cursor keys
through DEC mode 1007. Rune retains up to 10,000 history lines and parses the
server's ANSI attach replay, including retained history for the primary screen.
New output stays below the viewport while you read history. Typing returns to
the live screen.

Engine:
- Embedded Ghostty v1.2.3 with font size 13 and JetBrains Mono.
- The child process is the companion in `--attach` mode (§5.5).
- A status FIFO reports the attach state.

Status strip (shown only when not connected), with buttons on the right:

| Attach state | Text | Buttons |
|---|---|---|
| connecting | "Connecting terminal…" | — |
| reconnecting | "Reconnecting terminal…" | Reconnect now |
| disconnected / ended | "Terminal disconnected · output is read-only" | Copy Text, Previous Output…, Reconnect now |
| output-stalled | "Terminal output stalled · output is read-only" | same as disconnected |

Previous Output…:
- A sheet 760 wide showing the saved screen and scrollback text, read-only and selectable, with Copy.

Reconnect policy:
- Recovery is throttled to once per 10 s per terminal identity.
- On screen: an expedited retry after 1–1.25 s.
- Hidden sessions start at 30 s.
- Exponential backoff capped at 5 min.
- Stall handling: no output for 5 s marks the terminal stalled, then the client waits 30 s. Three stalls force a manual reconnect.

Session cache (TerminalStore, per computer):
- Up to 8 hidden live sessions are kept (LRU).
- Previous-output budget is 32 MB in total and 8 MB per screen.
- Fast box switching cache: 12 boxes, 30 s.

Key handling (must match):

| Key | Sends / does |
|---|---|
| Shift-Enter | ESC CR (`\x1b\r`) |
| Ctrl-Enter | LF (`\n`) |
| ⌘C / ⌘V / ⌘A | copy selection / paste / select all |
| Ctrl-<key> | passed to the terminal; the leader is intercepted first (§3.2) |
| ⌘-other | goes to the app menus and shortcuts |

Link clicks:
- A `discobox://` link opens that box (§2.20).
- `http(s)://localhost:<port>` or `127.0.0.1` is rewritten through the box's forwarded port (§2.13). If the port is not forwarded, an alert says "This box port isn’t forwarded".
- Anything else opens in the system browser.

### 2.7 Companion area: shells, tabs, splits

Files: `D/BoxWorkspaceView.swift`, `D/WorkspaceTabs.swift`.

Tab bar:
- The selected tab has a `surface` background with radius 5.
- Titles come from the exec:
  - "Agent" for the primary or harness exec;
  - "Changes" for tool `ai.discobox.diff`;
  - otherwise the basename of the command.
- A custom name overrides the title.
- Duplicate titles are numbered "X 2", "X 3", and so on.

Trailing controls:
- `+` creates a new shell (op `newShell`).
- A Split/Merge menu: "Merge into Tabs", "Stack Shells", "Shells Side by Side", "Split with <tab>", "New Shell and Split".
- An ⋯ tools menu.
- A chevron that hides the companion area (⌘J).

Tab context menu: "Select Tab", "Rename Tab…", "Split with…" (submenu), "Close".

Close flow (`TerminalCloseSheet`):
- Title "Close X?" with a checkbox "Don’t ask again when closing shells", which writes `confirmShellClose=false`.
- Closing calls `closeShell` for a shell or `closeTerminal` for a tool terminal.

ConsoleView states:
- A live terminal.
- A saved screen labelled "Saved terminal state · Read only", read with the `screen` op (scrollback 250).
- "Shell ended".
- "Terminal unavailable".

### 2.8 Files tab

Files: `D/FilesView.swift`, `D/FilesTable.swift`, `C/FileBrowser.swift`.

Toolbar:
- "Source" (jumps to the source directory).
- "Up".
- "Upload…".
- Download (the selection).
- Refresh.
- An editable monospace path field.

In Rune, Files shows loading while it reads the selected box's exec details. It
opens the primary exec's absolute `workdir` when available. If the read completes
or fails without a usable workdir, Files opens `/workspace`.

Table:
- Columns: Name (width 340, min 120) and Size (width 90, range 65–110).
- Row height 32. Directories sort first, then by name.
- Icons: `folder.fill` in accent, `doc`, `link`.
- Double-clicking a folder enters it.
- Row context menu: "Download…", "Copy Path".

Drag and drop:
- Dropping files in uploads them.
- Dragging rows out downloads them to the drop location.

States:
- An overlay "Files unavailable" with "Try Again".
- An empty folder shows "Drop files into this folder".
- A transfer bar with progress and Cancel. Progress comes from the companion's stderr byte counts (§5.2).

Footer:
- Left: "N items" or "N selected".
- Right: the last transfer receipt, or the hint "Drag in to upload · Drag out to save".

`FileConflictSheet`:
- Buttons: Cancel, "Skip Existing" (default), "Replace".
- Replace sends `action:"replace"` on `upload`.

Ops: `files` (list `remotePath`), `upload` (`localPath` → `remotePath`), `download`.

### 2.9 Audit tab

File: `D/WorkspaceActions.swift` (AuditView).

Toolbar:
- A Source menu: All, HTTP, Credentials, Refresh, Hooks, Execs.
- A "Follow" toggle. While on, it polls every 3 s.
- A search field, debounced 180 ms.

Notices:
- Unavailable trails.
- The recent-event limit was reached.
- The retention limit (32 MiB / 50,000 events) was reached.

Layout: a vertical split with the event list on top (2/3) and the detail below (1/3).

HTTP records:
- Buttons "Request body" and "Response body", which load the body with `auditBody`.
- An Export menu with request, response and stream, which calls `saveAuditBody`; the user picks the destination path.

Footer: "N retained events", "Load older", and "Last read <time>".

Paging payloads for `audit`:
- `{since, after}` for newer events.
- `{before}` for older events.

### 2.10 Box actions

Files: `C/BoxAction.swift`, `C/BoxLifecycle.swift`, `D/BoxActionViews.swift`, `D/BulkBoxActionView.swift`.

Lifecycle states:
- running, stopped, starting, stopping, pending, archived, archiving, deleted, deleting, repairing, failed, error, unknown.
- The *transitioning* states (starting, stopping, pending, archiving, deleting, repairing) block all actions.

| Action | Label | Available when |
|---|---|---|
| start | Start | not running and `runtime.state == "ready"` |
| stop | Stop | running |
| archive | Archive | not archived |
| unarchive | Restore | archived |
| upgrade | Upgrade | `runtime.upgrade.available` |
| repair | Repair | needs repair / failed |
| purge | Purge… / Delete | any state; it is the *only* action besides Restore for archived boxes |
| rename | Rename… | not archived |

Each action also has:
- its own symbol;
- a progress title (for example "Stopping…");
- an explanation sentence shown in the confirmation sheet.

`BoxActionSheet` (StudioDialog):
- An icon, the title, and the explanation.
- Rename: a text field, max 128 bytes UTF-8.
- Purge: the user must type `DELETE` to enable the button.
- After 10 s in flight it shows "Still waiting…".
- Op: `boxAction` with `action` and, for rename, `name`.

`BulkBoxActionSheet`:
- Title "<Action> N boxes?" followed by a list of boxes with their pool.
- Bulk actions: start, stop, archive, unarchive, upgrade, repair.

`BulkPurgeSheet`: the same, plus the DELETE confirmation.

### 2.11 Stopped box flow

File: `D/BoxStartView.swift`.

`BoxStartPrompt`, shown when opening a stopped box from the chooser or a link:
- Buttons: Cancel, "View Saved" (opens it read-only with saved screens), "Start & Open" (default).

`StoppedBoxBar`: described in §1.3.

### 2.12 Inspector

File: `D/WorkspaceInspector.swift`.

- A segmented control: **Services**, **Box**, **Tags**, plus a close ×.
- The selected section is stored in `inspectorSection` (default "services").

Box section:
- Box: Status, ID, Pool, Platform.
- Agent: Model, Harness, "Manager API access".
- Resources: CPU, Memory, Disk, and "Manage Pool Resources…".
- Observed state: raw runtime fields and their timestamps.

Tags section: key/value rows.

ServiceRail (collapsed, 52 wide):
- One icon per forwarded port: desktop for the desktop service, network for TCP, globe for HTTP. The local port number is printed under the icon.
- Click opens the port.
- Context menu: "Open as HTTP", "Open as HTTPS", "Copy Address".

### 2.13 Services

Files: `D/ServicesView.swift`, `D/ServiceForwards.swift`.

Section order:
1. **Desktop**: service id `ai.discobox.desktop`.
2. Declared services. Each shows:
   - name, status, description;
   - its ports;
   - "Declared ports: … · not forwarded" when declared ports are missing;
   - a problem text.
3. "Other ports".

Port row:
- "Box <port> · <PROTO>".
- An Open button. For TCP it is a menu: HTTP or HTTPS.
- A copy button.
- The caption "On this computer: <url>".

Footer: "Reconnect ports", which restarts `--forward`.

Forwards:
- One `--forward` process runs per open box (§5.5) and lives while the box workspace is visible.
- Data comes from the `services` op plus the NDJSON from `--forward`.

### 2.14 Desktop window

Files: `D/DesktopWindow.swift`, `D/WorkspaceDesktopButton.swift`.

Opening:
- The Desktop button waits up to 10 s for the desktop port to be forwarded.
- If it never appears: "No Desktop service is available…".
- It then runs the companion `--desktop --desktop-url <url>`, which returns `{"url":"http://127.0.0.1:port"}`.

Web view: a non-persistent data store.

Toolbar:
- The status, "Connected" or "Connecting…".
- Copy and Paste.
- A "Terminal shortcuts" checkbox, which passes ⌘-keys through.
- A menu:
  - "Sync remote clipboard" (default on, limit 1 MiB);
  - Reconnect;
  - "Open in Browser";
  - "Full Screen".

⌘C, ⌘X, ⌘A and ⌘V are bridged into the remote session.

### 2.15 Pool resources and network

Files: `D/PoolResourcesView.swift`, `D/PoolNetworkView.swift`, `C/PoolResourceHealth.swift`.

Resources sheet:
- A pool picker, "Sort by" (Disk, CPU, Memory), and Refresh.
- Metric cards: CPU, Memory, Data disk, each with a quota bar.
- A health notice and a storage breakdown.
- A table: Box, CPU cores, Memory, Disk, Processes. Multi-select is allowed.
- Rune reads the flat project sandbox listing when the sheet opens or refreshes.
  The table shows every non-archived box on the selected pool, stopped ones
  included, and identifies each child's current lead. Boxes the event inventory
  has but the listing omits are added from it. A box with no reported pool is on
  the project's only pool; with several pools it is counted in "N boxes have no
  reported pool." Resource sorting applies across all rows.
- Rune's addition (not in the SwiftUI app): the heading counts the rows ("Boxes in this
  pool · 10"). The rows scroll in their own region, sized to the window, while the
  controls above and Close and Refresh below stay in view. When more rows exist than fit,
  a note under the list says "Showing N of M boxes. Scroll the list to see the rest."
  N is exact: the list is sized to a whole number of rows from what the sheet shows
  around it. When the window has no room for two rows, the whole sheet scrolls and the
  note says "M boxes in this pool. Scroll this window to see them all."
- A stopped row shows its disk, reads "Idle" for CPU and memory, and can't be
  selected: only running boxes can be stopped.
- A "Details" disclosure.
- Buttons:
  - "Stop Selected…";
  - "Network & Trust…";
  - "Clear Caches…", which confirms with "Stop Boxes & Clear Caches" and calls `clearPoolCache`.
- Op: `poolResources`.

Health levels:

| Level | Rule |
|---|---|
| unknown | no report |
| stale | report age outside −30…+90 s |
| warning | data disk free < max(2 GiB, 10%); or memory free < max(512 MiB, 5%); or CPU ≥ 90% |
| blocked | data disk free = 0 or the pool is not accepting boxes. Disables Create Box. |
| healthy | otherwise |

Network sheet:
- "Use server defaults" toggle.
- Outbound mode: Direct, Explicit proxy, Inherit.
- Proxy URL and credentials.
- A CA PEM text area.
- The checkbox "I reviewed…", required to save.
- A read-only effective config.
- Save calls `updatePoolProxy`. Reads use `poolConfiguration`.

### 2.16 Harnesses

Files: `D/HarnessManagementView.swift`, `D/HarnessConfigurationView.swift`, `D/HarnessLaunchSettings.swift`, `D/ManagementSettings.swift`.

Harness window sections:
- "Saved login".
- "Configuration": Saved files, Personal overrides, Bundle defaults.
- "Harness software".
- "Save changes from a box": a source-box picker, "Open box", "New box to sign in…", "Review changes".

Review step:
- The checkbox "Share these login and configuration changes".
- "Save changes" (or "Retry box update"), and Back.
- Op: `saveHarnessChanges`.

Window menu: "Refresh saved state", "Advanced console…" (companion `--harness-console`), "Discard unsaved changes…" (op `discardHarnessChanges`).

"NEW BOX DEFAULTS": the toggle "Enable Discobox API access", stored in `harnessLaunchDefaults.v1`.

HarnessChangesControl (agent header):
- Its label is one of "Review harness changes…", "Finish update…" or "Retry harness check".
- It drives an alert "Update the X harness?" with "Review changes…" / "Later".
- Prompting is tracked with `HarnessLoginPrompts` so that each change asks once.
- Ops: `harnessChanges`, `harnessDetails`.

Settings › Harnesses pane:
- A list of harnesses with a "Default" badge.
- Buttons: "Make Default" (`setDefaultHarness`), "Login & Settings…", Refresh.

### 2.17 Connections and recovery

Files: `D/ConnectionSettings.swift`, `D/ConnectionRecoveryView.swift`, `D/IrohIdentity.swift`, `C/ConnectionRecovery.swift`.

Connection list (Settings › Connections and Welcome):
- "This computer" (`unix://`), plus the saved profiles.
- Row status: "Connected", "Needs authorization", or "Saved".
- Row actions: Connect / "Show Boxes" / "Retry now", "Edit…", "Remove…", "Copy Address", Disconnect.
- Rune returns to the main window and scopes it to the computer after **Show Boxes** or a successful **Connect** from Settings. Other computers stay connected.

ConnectionEditor:
- Name.
- "Connect to": Remote computer, Custom local socket, or HTTP/S server. The kind is auto-detected from the address prefix.
- Address: a monospace multi-line field.
- "Authorize this computer" disclosure: "Show My Peer ID", "Copy Peer ID", "Copy Enrollment Command".
- Advanced: "Direct connections only" and "HTTPS relay URLs".
- Buttons: "Test Connection" (`serverPeer`, 5 s timeout) and "Save".

Validation:
- The scheme must be unix, discobox, iroh, http or https.
- No userinfo and no fragment.
- `discobox://` allows only `?addr=` query hints.
- `unix:` needs an absolute path.

Client identity:
- A 32-byte Ed25519 seed.
- On macOS it is stored in the Keychain: service `ai.discobox.desktop.iroh`, account `client-identity-v1`, accessibility WhenUnlockedThisDeviceOnly.
- It is passed to the companion over stdin (`--iroh-proxy` / `--iroh-identity`), never in argv.
- This build (the Rust desktop) makes a new identity in a private file only when the platform has no secure store (no secret service running) or a reachable store was empty and couldn’t be written. A store that is locked or refuses, one that holds an invalid key, or one that didn’t confirm a write never gets a new identity: the connection fails with *Could not access the Discobox identity in the OS secure store: … No new identity was made: unlock the store and try again.* Once the identity has been read from the store a marker is kept beside the state; if that marker can’t be written the launch fails with *Could not record that the Discobox identity is in the OS secure store (…): … Nothing was changed.*

Connection badge:

| Text | Dot |
|---|---|
| "Connecting…" | orange |
| "Reconnecting…" | orange |
| "Retrying…" | orange |
| "Connection issue" (requires action) | gray |
| "Demo" | green |
| "Connected" | green |
| "Disconnected" | gray |

Recovery banner:
- Title: "Reconnecting to X", or "Connection to X needs attention" when action is required.
- Body: "Trying again in N seconds. Your last-known boxes stay visible." (a live countdown).
- Buttons: "Retry now", "Disconnect".
- The last-known inventory stays on screen, dimmed; nothing is cleared on a transient failure.

### 2.18 Status light and agent activity

Files: `D/BoxStatusLight.swift`, `C/AgentActivity.swift`, `C/BoxIndicator.swift`.

Light geometry and states:
- A 6 px dot centred in an 18 px frame.
- Colours:
  - on: green;
  - off: secondary at 0.55 opacity;
  - unavailable: a hollow ring;
  - attention: `activityAttention`;
  - error: `activityFailure`.
- Working adds two halos around the dot that fade together between full and quarter brightness, once per 2.4 s in steps at 12 fps, so a working light doesn’t redraw the window every frame. They hold still at full brightness under reduce-motion or while the window is minimised or hidden. (The SwiftUI app also stops it when the app is inactive; the desktop app keeps it fading in an unfocused window that is still on screen.)

Activity states:

| State | Label | Symbol |
|---|---|---|
| working | Working | waveform.path |
| idle | Idle | minus.circle |
| finished | Finished | checkmark.circle |
| approval | Needs approval | hand.raised |
| question | Needs an answer | bubble.left.and.bubble.right |
| signIn | Needs sign-in | key / person.crop.circle.badge.exclamationmark |
| blocked | Needs input | exclamationmark.triangle |
| failed | Agent failed | exclamationmark.triangle |
| unavailable | Status unavailable | questionmark.circle |
| inactive | Activity unavailable | power |

Rules:
- Pending approvals override the reported state.
- If `agentStatus.observedAt` (or `runtime.stateReportedAt`) is older than 120 s, the label becomes "Status unknown".

StatusLabel dot colours:
- green: running;
- red: failed or error;
- orange: starting, pending, awaiting source, stopping, repairing.

### 2.19 Editor launch

Files: `D/EditorLauncher.swift`, `D/EditorCommand.swift`, `D/EditorPicker.swift`.

Supported editors:

| Editor | Bundle id | Launcher path |
|---|---|---|
| VS Code | `com.microsoft.VSCode` | `Contents/Resources/app/bin/code` |
| Zed | `dev.zed.Zed` | `Contents/MacOS/cli` |

Preferences:
- `lastBoxEditor` (string).
- `editorApp.<vscode|zed>` (URL, from "Locate Editor…").
- `editorDiscoboxCLI` (URL).
- `editorSSHConfigured` (bool).
- Preferred editor: the last one used if it is still installed, else the only one installed, else none. With none, the menu button reads "Editor ⌄".

Picker:
- The primary button tooltip is "Open|Start and open <box> in <Editor>".
- The menu lists "<Editor>", or "Start & Open in <Editor>…" when the box is stopped, then "Locate Editor…". With no editors it shows "No supported editor found".

Enabled when all of these hold:
- connected, no error, not demo;
- the box is not archived or deleted and not transitioning;
- the box is running or startable;
- no pending action on the box;
- the box's pool is not clearing.

Flow:
1. Find the app.
2. Reject remote profiles that are `directOnly`.
3. Find the `discobox` CLI. Search order: the saved path, then `$PATH`, then `~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`. If none is found, show a file picker: "Locate the installed discobox CLI…", with prompt "Use CLI".
4. SSH setup confirm, unless `editorSSHConfigured` is set or `$XDG_STATE_HOME/discobox/cli/ssh/include-preference` contains `enabled`:
   - title "Use Discobox SSH aliases for editors";
   - buttons "Copy Setup Command" (copies `discobox admin ssh-config enable`), "Already Configured", "Cancel".
5. If the box is stopped: "Start “Box”?" → "Start & Open in <Editor>", then start it.
6. Run: `discobox --auto-start-server=false --server <endpoint> --project <p> tools <vscode|zed> --program <launcher> discobox:///<boxID>`.
   - The environment is filtered to HOME, USER, LOGNAME, SHELL, PATH, TMPDIR, LANG, SSH_AUTH_SOCK, XDG_*, LC_*, plus `DISCOBOX_IROH_RELAY_URLS` for remote profiles with relays.
   - Timeout 60 s; the last 8 KiB of output is kept.
7. Errors:
   - For a remote auth failure, run `discobox admin peer id` and show "Authorize the Discobox CLI on X" with "Copy Enrollment Command".
   - "unknown command" / "unknown flag" gives "Update the Discobox CLI…".
   - Anything else: the alert "Couldn’t open “Box” in Editor".

### 2.20 Box links

File: `D/BoxLinkNavigation.swift`.

- Formats: `discobox:///sbx_…` (the current or local computer) and `discobox://<peer>/sbx_…`.
- Resolved through the `boxLink` op.
- An invalid link shows "This is not a supported Discobox box link."
- A link to a stopped box shows BoxStartPrompt.

### 2.21 New box sheet

Files: `D/WorkspaceActions.swift` (NewBoxSheet), `D/NewBoxCredentials.swift`.

Layout:
- Width 560; the scroll body is at most 580 high.
- Header: "New box", subtitle "Create a workspace for your agent.", and a ⌘N keycap.

Card "DESTINATION & AGENT" (destination rows are 43 high):
- Computer.
- Pool, default "Automatic placement".
- Harness: "Default" or a named harness; unconfigured harnesses are marked "not configured". Includes "Saved settings…".

Repository:
- A text field, placeholder "owner/repository or Git URL".
- A recent-repositories menu.

"Starting prompt": a text editor, 100 high.

"MANAGER ACCESS": a menu with "Harness default", "Off", "Enable". The default comes from `harnessLaunchDefaults.v1`.

"Box secrets" (collapsible; count shown, or "Optional"):
- Help text: "API keys and MCP tokens used by this box. Agent sign-in is managed separately in Settings → Harnesses."
- Per secret:
  - "Environment variable" (placeholder `OBOT_MCP_TOKEN`);
  - "Allowed host";
  - "Secret value" (secure field, placeholder "Paste token");
  - remove ×.
- "Add secret" / "Add another secret".
- Help: "Use ${VARIABLE} in your MCP headers…".
- "Token drafts are cleared when you change computers or close this window."

Footer:
- A resource summary for the chosen pool, with a health warning. A blocked pool disables Create.
- Buttons: Cancel and "Create Box". The button reads "Create Manager Box" when API access is enabled.

While creating: "Preparing source and creating your box…".

Op: `createBox`, with `repository`, `prompt`, `harnessID`, `poolID`, `discoboxAPI`, and a payload carrying the secrets.

### 2.22 Tools sheet

File: `D/ToolsView.swift`.

- Title "Tools & review", 620×640.
- The list comes from the `tools` op. A tool is enabled when `runs == "sandbox"` and it has no `problem`. Opening one calls `openTool`.
- "Advanced review": Base and Head ref fields, then "Open review" (tool `ai.discobox.diff`).
- "Open another agent session" calls `newAgent`.

### 2.23 Approvals

Files: `D/ApprovalViews.swift`, `D/ConsentApprovalView.swift`, `D/ScopedCredentialApprovalView.swift`, `D/ApprovalCredentialPicker.swift`, `D/CredentialBindingConflictNotice.swift`, `C/ApprovalDuration.swift`.

Inbox sheet (720 wide):
- Rows: icon, title, intent, box, destination, justification, and a "Review" button.
- ↵ reviews the selected row.
- Footer: Close, refresh, "N pending", "Review selected".
- Review mode adds "Back to requests".

Review routing:

| Request | View |
|---|---|
| credential with binding | Scoped credential view |
| legacy credential, trust (certificate) | Legacy view |
| refresh, adoption, apiAccess | Consent view |
| unknown kind | "Request needs a compatible client" |

Legacy view:
- An identity card.
- Credential picker:
  - existing secrets;
  - "+ New credential…", which opens an inline token form (`createSecret`);
  - "Use the server-configured credential".
- Trust requests: a certificate chooser and the checkbox "I reviewed…", which is required.
- A duration menu.
- "Requested permissions" and a "Full request" disclosure.
- Buttons: "Later" (Esc), "Deny", "Approve" / "Update credential" (default).
- After a decision a receipt view is shown.

Duration presets:
- 15 min (900), 30 min (1800), 1 h (3600), 8 h (28800), 24 h (86400).
- "No expiry" (0), credentials only.
- "Automatic", credentials only.
- "Custom…". Trust durations must be between 1 s and 30 days.

Consent view:
- The body must be scrolled to the end before Approve is enabled; until then it shows "Read to the end to enable approval."
- Approve title by kind: "Enable API access" (apiAccess), "Allow leadership" (adoption), "Update credential" (refresh).
- For refresh, Deny reads "Dismiss request".

Scoped view:
- "Requested access", plus a "More options" disclosure with partial use/share toggles.
- A lifetime menu.
- Delivery: Protected placeholder, Raw env, Raw file. The raw options need `allowRaw`.
- Existing access: Replace or "Add beside".
- Scope: routes, hosts, or anywhere.
- "Effect on existing access", plus a conflict notice with "Keep existing access and add requested use".
- Buttons: Reload, Deny, and the apply button, titled "Approve use & sharing", "Approve sharing", "Approve use only" or "Approve".
- Uses the `approvalContext` fingerprint. The answer is rejected if the request changed in the meantime.

Ops:
- Reads: `approvals`, `approvalContext`, `secrets`.
- Writes: `answer` (`requestID`, `kind`, payload decision), `createSecret`.
- All of these use a 25 s client timeout.

### 2.24 Credentials (Settings pane and details)

Files: `D/ManagementSettings.swift`, `D/CredentialDetailsView.swift`, `D/CredentialRouteEditor.swift`.

Pane:
- Search, then rows "name" over "type · host".
- "Details…".
- "Delete…": a confirmation dialog, then `deleteSecret`.
- Refresh.

Details:
- Routes (`credentialRoutes`), max lifetime, "Edit routes".
- Changes go through a save-review sheet, then `updateSecretLimits`.

### 2.25 Notifications

File: `D/ApprovalNotifications.swift`.

- A local notification is posted per new approval.
- Content:
  - title "Approval needed";
  - subtitle "Computer · Box";
  - body: the request title plus a hint.
- The payload carries only a SHA-256 of the computer key (no secrets).
- The category is always *review*, with actions "Review…", "Deny", "Later". The *direct* category is defined but unused.
- Clicking opens the app on that box's approval.
- If delivery fails, it retries after 30 s.

Settings pane "Approvals":
- Toggle `approvalNotificationsEnabled` (default true).
- "Allow…", "Open Settings…", "Test Notification", "Check Again".

---

## 3. Keyboard

### 3.1 App shortcuts (no leader)

Files: `C/AppShortcuts.swift`, `D/WorkspaceCommands.swift`.

| Action id | Default (mac) | Effect |
|---|---|---|
| newBox | ⌘N | New box sheet |
| switchBox | ⌘K | Box chooser |
| previousTab | ⇧⌘[ | Previous companion tab |
| nextTab | ⇧⌘] | Next companion tab |
| previousPane | ⌘[ | Previous pane (agent ↔ companions) |
| nextPane | ⌘] | Next pane |
| toggleInspector | ⌥⌘I | Inspector expand/collapse |
| toggleShells | ⌘J | Show/hide companion area |
| help | ⌘H | Commands sheet (overrides macOS Hide) |

Fixed shortcuts (not customisable):

| Shortcut | Action |
|---|---|
| ⌘R | Refresh Workspace |
| ⌃⌘S | Toggle sidebar |
| ⌥⌘H | Hide Others |
| ⌘S | Save in Keybindings settings |
| ⌘, | Settings |

Customisation rules:
- Every shortcut must include ⌘ (port: Ctrl on Windows/Linux, see §7). Allowed extra modifiers: ⇧, ⌥, ⌃.
- `{` and `}` are aliases for ⇧[ and ⇧].
- Reserved, cannot be used: plain ⌘ with a, c, v, x, z, q, w, comma, r, s.
- Duplicates are rejected. An empty value disables the action.
- Stored as JSON in `appShortcuts.v1` (map of action id → string such as `"cmd+shift+["`). Invalid data falls back to the defaults.

Routing: app shortcuts are checked first, and they also fire inside text fields.

### 3.2 Leader commands

File: `C/CommandBindings.swift`.

Leader: **Ctrl-A** by default. It can be changed to Ctrl plus any single letter A–Z.

| Command | Default keys | Action |
|---|---|---|
| tools | `o` | Tools sheet |
| changes | `v` | Open tool `ai.discobox.diff` |
| files | `f` | Files tab |
| approvals | `!` | Approval inbox |
| audit | `A` | Audit tab |
| agent | `a`, `0` | Focus agent pane |
| previousTerminal | `h`, `left` | Previous exec tab |
| nextTerminal | `l`, `right` | Next exec tab |
| newShell | `s` | New shell |
| services | `S 0` (sequence) | Inspector › Services |
| boxChooser | `d` | Box chooser |
| previousBox | `[` | Previous box in the sidebar order |
| nextBox | `]` | Next box |
| focus | `z` | Maximize agent toggle |
| refresh | `r` | Refresh |
| help | `?` | Commands sheet |
| disconnect | `q` | Disconnect computer |
| (fixed) | `1`–`9` | Select exec tab N (reserved) |

Grammar:
- `,` separates alternatives; a space separates the keys of a sequence. At most 3 keys per sequence.
- Named tokens: `left`, `right`, `up`, `down`, `tab`, `enter`, `space`.
- Reserved keys: Esc, the leader itself, and the digits 1–9.
- A binding that is a prefix of another is rejected.

Runtime behaviour:
- Pressing the leader twice sends the literal control byte (for example 0x01) to the terminal.
- A partial sequence times out after 3 s; Esc cancels it.
- While in progress, the status bar shows `ctrl+a  <keys so far>…   Esc to cancel`.
- An unknown sequence shows "No command for that sequence · ctrl+a ? shows commands".
- Leader routing is skipped while a text field has focus, and the whole monitor is skipped while a sheet is open.
- Stored as JSON in `commandBindings.v1` (`{leader, bindings:{command:"keys"}}`). Invalid data falls back to the defaults.

### 3.3 Other keys

| Context | Key | Effect |
|---|---|---|
| Chooser / Inbox | ↑ ↓ ↵ Esc | Navigate, open/review, close |
| Approval sheet | Esc | Later |
| Approval sheet | ↵ | Default (Approve) |
| Sidebar | Delete | Purge selected… |
| Terminal | see §2.6 | — |

### 3.4 Keybindings settings and Commands sheet

File: `D/WorkspaceCommands.swift`.

Settings › Keybindings:
- Section "App Shortcuts · No Leader Required": one text field per action, validated live with inline errors.
- A "Leader" menu: Control–A … Control–Z.
- Commands: one text field per command.
- Buttons: "Restore Defaults", "Save Keybindings" (⌘S).

CommandsSheet (560 wide):
- Lists both sets as keycap rows.
- Clicking a leader row runs that command.

### 3.5 Menu bar

File: `D/DiscoboxApp.swift`.

| Menu | Items |
|---|---|
| Discobox (app) | About, Settings… ⌘,, Hide Discobox, Hide Others ⌥⌘H, Show All, Quit ⌘Q |
| File | New Box ⌘N, **Refresh Workspace ⌘R**, **Disconnect Selected Computer** |
| Edit | standard |
| Workspace | the app-shortcut actions except help (with current shortcuts), a divider, then every leader command (label, no key equivalent) |
| Window | standard |
| Help | Workspace Help (⌘H) |

---

## 4. Settings and persisted preferences

Files: `D/WorkspaceInspector.swift` (AppearanceSettings), `D/ApprovalNotifications.swift`, `D/ConnectionSettings.swift`, `D/RefreshDiagnosticsSettings.swift`, `D/WorkspaceCommands.swift`, `D/ManagementSettings.swift`, plus the files named per row.

All values below live in UserDefaults on macOS. The port uses a per-user config file (§7).

| Key | Type | Default | Pane / origin | Effect |
|---|---|---|---|---|
| `appAppearance` | enum system/light/dark | system | Appearance (segmented) | App colour scheme |
| `confirmShellClose` | bool | true | Appearance › Terminals "Confirm before closing a shell" | Shows TerminalCloseSheet |
| `inspectorCompactRail` | bool | true | Appearance › Inspector (rail/hidden) | A collapsed inspector shows the 52-wide rail rather than nothing. In Rune the inspector is the docked panel (new-shell SPEC §3) |
| `inspectorSection` | string | "services" | implicit | Last inspector segment. Rune writes `services` or `box` (the panel's Details, which has the tags too) |
| `approvalNotificationsEnabled` | bool | true | Approvals | System notifications |
| `savedConnections` | JSON `[{name,endpoint,relayURLs,directOnly}]` | [] | Connections | Remote profiles |
| `computerName` | string | system name | Connections | Display name of the local computer |
| `serverEndpoint` | string | `unix://` | Connections | Legacy/local endpoint |
| `discoboxRefreshPolicy` | JSON `{manual,pauseDetails,pauseUsage}` | all false | Diagnostics | manual: no scheduled reads; pauseDetails: no exec/service reads; pauseUsage: no usage reads |
| `DiscoboxDisableTerminalRecovery` | bool | false | Diagnostics (applies at launch) | No automatic terminal reconnect |
| `DiscoboxDisableAutomaticGuestReads` | bool | false | Diagnostics (applies at launch) | No automatic in-box reads |
| `commandBindings.v1` | JSON | defaults §3.2 | Keybindings | Leader and commands |
| `appShortcuts.v1` | JSON | defaults §3.1 | Keybindings | App shortcuts |
| `boxGrouping` | string | "repository"; "parent" in Rune | sidebar filter menu | Grouping kind. **In Rune** a saved "repository" counts only with `boxGroupingChosen`: the classic window wrote it, its default, into every file. |
| `boxGroupingChosen` | bool | false | sidebar filter menu | **Rune only.** The grouping was picked from the menu. |
| `boxGroupingTagKey` | string | — | sidebar filter menu | Tag key for tag grouping |
| `sidebarComputersExpanded` | bool | true | sidebar | Computers section open **Retired in Rune:** the classic window is gone; the key is read and dropped. |
| `collapsedComputerRepositoryGroups` | JSON [string] | [] | sidebar | Collapsed groups (§2.2). **In Rune** the key's tag is empty unless the grouping is by tag. |
| `harnessUsageExpanded` | bool | true | sidebar shelf | Shelf open **Retired in Rune:** the classic window is gone; the key is read and dropped. |
| `harnessUsageShelfHeight` | double | 150 (120–320) | sidebar shelf | Shelf height **Retired in Rune:** the classic window is gone; the key is read and dropped. |
| `paneFraction.<key>` | double | 0.55 | splits | Split fractions (§1.3) |
| `harnessLaunchDefaults.v1` | JSON | `{discoboxAPI:false}` | Harness window "NEW BOX DEFAULTS" | Default manager access in New Box |
| `HarnessLoginPrompts.defaultsKey` | JSON | {} | implicit | Harness-change prompts already shown |
| `lastBoxEditor` | string | — | implicit | Preferred editor |
| `editorApp.vscode` / `editorApp.zed` | URL | — | "Locate Editor…" | Editor app location |
| `editorDiscoboxCLI` | URL | — | CLI picker | `discobox` CLI path |
| `editorSSHConfigured` | bool | false | SSH confirm | Skip the SSH alias prompt |
| Keychain `ai.discobox.desktop.iroh` / `client-identity-v1` | 32-byte seed | generated | — | Iroh client identity |

Diagnostics pane (`RefreshDiagnosticsSettings.swift`):
- Toggles: "Manual refresh", "Pause terminal/service inventory reads", "Pause harness usage reads".
- The two launch-only toggles, labelled as such.
- Live read counters per operation and trigger.
- "Restore normal refresh".

Diagnostics log: `~/Library/Logs/Discobox/diagnostics/transport.jsonl` (JSON lines from the companion's `--diagnostic-connection` id).
- The Rust desktop's own log (`discobox.log`) and the text *Copy Diagnostics* puts on the clipboard are scrubbed before they are written or copied: PEM blocks, the user and password in a URL, the value of `password=`, `secret=`, `token=`, `…_key=` and `Authorization:` style pairs whatever its length, token-like runs, and control characters (shown as �). The log’s folder is private to the user (0700) and so is the file (0600).

---

## 5. Data flow

Files: `C/Client.swift`, `C/ConnectionSession.swift`, `C/PollingCadence.swift`, `C/ConnectionRecovery.swift`, `C/ProjectEvents.swift`, `C/Models.swift`, `D/ConnectionRuntime.swift`, `Companion/protocol.json`, `Companion/internal/wire/wire.go`.

### 5.1 Companion op per screen

| Screen | Ops (read unless noted) |
|---|---|
| Connect | `serverPeer` (remote; 5 s), `defaultProject` |
| Sidebar / inventory | `sandboxes` (+ `--events` stream), `harnesses` |
| Box workspace | `execs`, `services`, `screen` (saved output), `newShell` (shell), `closeShell` / `closeTerminal` (manage) |
| Inspector | `sandboxes` (details), `services`, `poolResources` |
| Files | `files`, `upload` / `download` (manage) |
| Audit | `audit`, `auditBody`, `saveAuditBody` (manage) |
| Tools | `tools`, `openTool` / `newAgent` (manage) |
| New box | `harnesses`, `poolResources`, `createBox` (manage) |
| Box actions | `boxAction` (manage) |
| Pool | `poolResources`, `poolConfiguration`, `updatePoolProxy` / `clearPoolCache` (manage) |
| Approvals | `approvals`, `approvalContext`, `secrets`, `answer` / `createSecret` (manage) |
| Credentials | `secrets`, `credentialRoutes`, `updateSecretLimits` / `deleteSecret` (manage) |
| Harness mgmt | `harnesses`, `harnessDetails`, `harnessChanges`, `saveHarnessChanges` / `discardHarnessChanges` / `setDefaultHarness` (manage) |
| Usage shelf | `usage`, `usageHeaders` |
| Links | `boxLink` |

### 5.2 Request/response envelope (one process per request)

Invocation:

```
discobox-desktop-bridge --endpoint <endpoint> [--allow-manage | --allow-shell]
env: DISCOBOX_UI_READ_TRIGGER=scheduled|requested  DISCOBOX_UI_GENERATION=<uuid>
stdin:  exactly one JSON request object, then EOF
stdout: exactly one JSON response object
stderr: progress lines "<bytes>\n" (transfers only)
```

Rules:
- `--allow-manage` is passed for manage ops, `--allow-shell` for `newShell`, and nothing for reads.
- Request:
  - The request carries **no version field**.
  - Nil fields are omitted.
  - The companion rejects unknown fields, bodies over 128 KiB, and trailing data.
  - The fields are `operation`, `projectID`, `sandboxID`, `execID`, `harnessID`, `poolID`, `repository`, `prompt`, `name`, `requestID`, `kind`, `secretID`, `recordID`, `toolID`, `link`, `action`, `payload` (any JSON), `remotePath`, `localPath`, `discoboxAPI` (bool), `usagePage` (`{host, after?, limit}`).
- Response:
  - `{version:2, status:<HTTP status>, body:<base64>, error?, errorKind?: "transport"|"certificate"}`.
  - A version other than 2 gives the error "Unsupported companion protocol version. Rebuild the app and companion together."
  - The response is capped at 12 MiB.

Example: list boxes (`sandboxes`, a scheduled read).

```
$ DISCOBOX_UI_READ_TRIGGER=scheduled DISCOBOX_UI_GENERATION=6f1c…  discobox-desktop-bridge --endpoint unix://
stdin:
{"operation":"sandboxes","projectID":"prj_1"}
stdout:
{"version":2,"status":200,"body":"eyJzYW5kYm94ZXMiOlt7ImlkIjoic2J4XzAxIiwicHJvamVjdElkIjoicHJqXzEiLCJkaXNwbGF5TmFtZSI6ImFwaS1maXgiLCJwb29sSWQiOiJwb29sX2xvY2FsIiwiY29uZmlnIjp7Im5hbWUiOiJhcGktZml4IiwiaGFybmVzc0NvbmZpZ0lkIjoiaGNfY2xhdWRlIn0sInJ1bnRpbWUiOnsic3RhdGUiOiJyZWFkeSIsInJ1bnRpbWVTdGF0ZSI6InJ1bm5pbmciLCJkaXNwbGF5U3RhdGUiOiJydW5uaW5nIn19XX0="}
body (decoded):
{"sandboxes":[{"id":"sbx_01","projectId":"prj_1","displayName":"api-fix","poolId":"pool_local",
  "config":{"name":"api-fix","harnessConfigId":"hc_claude"},
  "runtime":{"state":"ready","runtimeState":"running","displayState":"running"}}]}
```

Failure example: `{"version":2,"status":0,"error":"dial: connection refused","errorKind":"transport"}`.

Route map (in the companion):

| Op | Route |
|---|---|
| serverPeer | GET /peer |
| defaultProject | GET /projects/default |
| harnesses | /projects/{p}/harness-configs |
| sandboxes | /projects/{p}/sandboxes (adds preparationStatus) |
| execs | /api/projects/{p}/sandboxes/{s}/execs |
| services | /api/projects/{p}/sandboxes/{s}/services |
| screen | …/execs/{e}/screen?scrollback=250 (refuses `primary`) |

Response bodies:
- `sandboxes`: `{sandboxes:[Sandbox]}`.
- `execs`: `{execs:[Exec], observedAt}`.
- `services`: `{services:[Service], observedAt}`.
- `harnesses`: `{harnessConfigs:[{id,name,configured?}]}`.
- `approvals`: `{approvalRequests:[{kind, <kind>:{id,status,requesterSandboxId|sandboxId,…}}]}`.
- Project: `{id,name,default,defaultPoolId,defaultHarnessConfigId}`.

Sandbox fields:
- Top level: `id`, `projectId`, `parentSandboxId`, `displayName`, `poolId`, `platform`, `createdAt`, `harnessConfig`, `discoboxApi`, `preparationStatus`.
- `config`: `{name, model, harnessConfigId, source{url|localDirectory}}`.
- `runtime`: `{state, runtimeState, errorMessage, errorReason, lastActiveAt, displayState, stateReportedAt, agentStatus{observedAt, sources[], ports[]…}, resources, upgrade{available,reason}}`.
- `meta`: `{name, description, tags:{string:string}}`.

Exec fields: `{id, status, command, startupCommand, workdir, tty, primary, observedAt, metadata.tool, harnessId}`.

Error mapping (client):

| Condition | Result |
|---|---|
| 401 / 403 | `unauthorized`: "Access refused (N). For Iroh, enroll this app’s peer ID…" (requires action) |
| 408, 425, 429, 500–504, or errorKind transport | `transport`, retryable |
| errorKind certificate | requires action |
| other non-2xx | "HTTP N: <detail>", where detail is the body's `detail`, `error` or `message` |

Timeouts:
- Client-side:
  - approval ops (`approvalContext`, `approvals`, `secrets`, `answer`, `createSecret`): 25 s;
  - `serverPeer`: 5 s.
- Companion-side:
  - default 15 s;
  - lifecycle `boxAction`: 30 min (archive 30 s);
  - `createBox`, upload/download, `clearPoolCache`: 30 min;
  - harness review: 90 s.
- On timeout or cancel the client sends SIGTERM, then SIGKILL after 0.5 s.

### 5.3 Polling cadence

Presence is one of:
- **focused**: the app is active and the window is key;
- **visible**: the window is on screen;
- **hidden**: minimized, occluded or app hidden.

| Loop | focused, active host | focused, other host | visible | hidden |
|---|---|---|---|---|
| Inventory (`sandboxes`) | 3 s | 10 s | 15 s | 60 s |
| Approvals | 2 s | 5 s | 5 s | 10 s |
| Details (`execs` + `services`, active host only) | 30 s | — | 60 s | never |
| Resources | 30 s | 30 s | 30 s | paused |
| Usage (shelf visible) | 20 s | 20 s | 60 s | — |

Rules:
- With a healthy event stream, inventory slows to:
  - 15 s when focused and the computer is shown;
  - else 60 s when visible and (active host or shown);
  - else 300 s.
- Selecting a computer or scope re-reads any inventory older than 5 s.
- The inventory loop waits one interval before its first poll; the other loops poll immediately.
- A recovery retry waits at least 50 ms.
- When `manual` is set, all scheduled reads stop. Only user-requested reads run (trigger `requested`).

### 5.4 Connect and recovery

Connect sequence, per host:
1. New generation UUID.
2. `defaultProject`.
3. Start `--events`.
4. Prefetch the catalog (`harnesses`; cached 60 s).
5. Refresh the inventory.

Retry (`retryConnection`):
- Re-resolve the project. If it changed, run a fresh connect.
- Triggered automatically (`probeHealthy`) when the network path becomes satisfied or the machine wakes from sleep.

Backoff for transient (retryable) errors:
- 2, 4, 8, 16, 30 s, each with ×0.85–1.15 jitter, capped at 30 s.
- The failure count caps at 20.
- A non-retryable error sets `requiresAction`: there is no automatic retry, and the banner says "needs attention".

During recovery the last-known inventory remains visible. Responses from an old generation are discarded.

### 5.5 Long-running companion modes (wire formats)

**`--attach`** (Ghostty child, one per terminal):

```
discobox-desktop-bridge --attach --endpoint E --project P --box B --exec X \
  --diagnostic-connection <uuid> [--no-auto-reconnect] [--attach-status <fifo>]
```

- Every argument is single-quote shell-escaped, because Ghostty runs the command through a shell.
- The terminal byte stream is the process stdio.
- The status FIFO carries JSON lines: `{"state":"connecting|connected|reconnecting|reconnected|disconnected|ended|output-stalled","error":"…"}`. `error` is at most 512 bytes.
- Pane visibility is signalled by creating or removing `<fifo>.visible`. The companion attaches more lazily when the file is absent.

**`--events`** (one per host):

```
discobox-desktop-bridge --events --endpoint E --project P --diagnostic-connection <uuid> [--after-event-id N]
```

- It proxies SSE from `/api/projects/{p}/events`, using Last-Event-ID.
- stdout is NDJSON: `{"version":1,"kind":"event|checkpoint|reset|heartbeat|retry|unsupported|error","id":"…","type":"sandbox.created|sandbox.updated|sandbox.deleted","data":{…},"retry":<ms>}`.
- `data` is `{projectId, sandboxId, name, state, displayState, runtimeState?, errorMessage?, tags?, program{state,kind}?, parentSandboxId?}`.
- The server pings at least every 15 s; the helper exits after 50 s idle. An HTTP 404 or 405 produces `unsupported`.
- stderr is discarded. Lines are limited to 1 MiB and replay to 16 MiB.

Client replay rules:
- Events before the first `checkpoint` are staged. The checkpoint replaces the inventory with the staged set.
- After that, events patch the inventory.
- `reset` restages.
- The cursor (last id) survives reconnects.

Event-stream reconnect:
- Delay `min(60, hint × 2^failures)` seconds plus up to 20% jitter.
- `hint` is 2 s by default, or the `retry` frame value.
- `failures` caps at 6 and resets on a heartbeat.
- After `unsupported`, stop and rely on polling.

**`--forward`** (one per open box):

```
discobox-desktop-bridge --forward --endpoint E --project P --box B
```

- stdin is held open; EOF stops it.
- Every 2 s it reads the box's `runtime.agentStatus.ports` and binds loopback forwards.
- stdout is NDJSON: `{"ports":[{"port":3000,"local":53121,"protocol":"tcp|http","serviceId":"…","serviceName":"…"}],"error":"…"}`.

**`--desktop`**: `--desktop --desktop-url <url>` prints `{"url":"http://127.0.0.1:<port>"}` or `{"error":"…"}`.

**Others**:
- `--iroh-proxy` and `--iroh-identity`: the identity seed goes over stdin.
- `--harness-console --project P`: Advanced console.
- `--terminal-demo`.

---

## 6. Visual identity

Files: `D/DiscoboxApp.swift` (DiscoboxAppearance), `D/BrandTokens.swift`, `D/BrandTypography.swift`, `D/StudioDialog.swift`, `D/StudioToolbar.swift`.

### 6.1 Studio palette (used by the app UI)

Values are sRGB 0–1 (hex in parentheses).

| Token | Light | Dark |
|---|---|---|
| accent | .50 .37 .72 (#805EB8) | .74 .64 .90 (#BDA3E6) |
| canvas | .985 .985 .993 (#FBFBFD) | .125 .125 .14 (#202024) |
| chrome | .972 .972 .98 (#F8F8FA) | .162 .16 .18 (#29292E) |
| sidebar | .943 .939 .96 (#F0EFF5) | .147 .145 .164 (#25252A) |
| surface | .958 .954 .973 (#F4F3F8) | .18 .175 .20 (#2E2D33) |
| border | .86 .85 .89 (#DBD9E3) | .225 .22 .25 (#393840) |
| activityAttention | .588 .388 .078 (#966314) | .898 .702 .427 (#E5B36D) |
| activityFailure | .729 .271 .306 (#BA454E) | .925 .557 .592 (#EC8E97) |
| warning / danger / success | system orange / red / green | system |
| selection | accent @ 0.14 | accent @ 0.14 |

Surface usage:

| Surface | Token |
|---|---|
| Window and terminal background | canvas |
| Toolbar, status bar, agent header, dialog footers | chrome |
| Sidebar | sidebar |
| Cards, selected tab | surface |
| Hairlines | border |

### 6.2 Brand tokens

These are generated and lint-checked. They are used for the terminal theme and brand marks; they do **not** override the Studio palette.

| Token | Light | Dark |
|---|---|---|
| ink | #f7f4fa | #0a0410 |
| inkRaised | #ffffff | #150b1f |
| inkSunken | #eee8f4 | #06020a |
| line | #e1d8ea | #2a1839 |
| lineBright | #c9bad8 | #3d2352 |
| text | #1d1424 | #f4ecf9 |
| textMuted | #5e4f6c | #b0a0bf |
| textFaint | #8a7b98 | #7c6a8c |
| magenta | #a81fbd | #f45cff |
| brand | #9e4aa7 | #9e4aa7 |
| violet | #6d22b0 | #8b2fd6 |
| gold / onGold | #e8c200 / #0a0410 | #ffd700 / #0a0410 |
| ok | #1a7a34 | #5fff5f |
| green | #237a3a | #87ff87 |
| salmon | #b4532a | #ffaf87 |
| warn | #a35f00 | #ffaf00 |
| err | #b3261e | #ff6b62 |
| info | #2c5fb8 | #87afff |
| selection | #f3defa | #2a1530 |

### 6.3 Typography

- UI font: the system font (SF Pro). Text styles used: callout (rows, buttons), caption (metadata), title3 semibold (dialog titles), 13 pt (chooser search).
- Monospace: JetBrains Mono Regular, bundled and privately registered. Used for the terminal (13 pt), path fields, address fields and the leader hint.
- Port mapping: Windows uses Segoe UI Variable; Linux uses Inter, or the system sans. Callout ≈ 12 pt, caption ≈ 10 pt, title3 ≈ 15 pt.

### 6.4 Metrics

| Element | Value |
|---|---|
| Status bar height | 30 |
| Agent header height | 42 |
| Service rail width | 52 |
| Terminal inset / radius | 8 / 7 |
| Selected tab radius | 5 |
| Chooser row min height / radius | 56 / 7 |
| Computer chip max width / radius | 125 / 4 |
| Dialog header icon | 36×36, radius 10 |
| Dialog padding / footer vertical padding | 24 / 16 |
| Card radius / border | 6 / 0.5 |
| Keycap radius | 4 |
| Destination row height | 43 |
| Quota bar height | 5 (orange ≥ 90%) |
| Status light dot / frame / working halos | 7 / 18 / 13 and 19 (2.4 s a fade, 12 fps) |
| Default dialog width | 560 |
| Outline indent | 12 per level, max 5 |
| Files row height | 32 |

### 6.5 Glyphs (SF Symbols, with suggested Lucide equivalents)

| Use | SF Symbol | Lucide |
|---|---|---|
| Agent | sparkles | sparkles |
| Local / remote computer | desktopcomputer / laptopcomputer | monitor / laptop |
| Branch | arrow.triangle.branch | git-branch |
| Folder / file / link | folder.fill / doc / link | folder / file / link |
| Group: repository / harness / tag / state | folder / terminal / tag / circle | folder / terminal / tag / circle |
| Activity | waveform.path, hand.raised, bubble.left.and.bubble.right, key, exclamationmark.triangle, checkmark.circle, minus.circle, power, questionmark.circle | activity, hand, messages-square, key-round, triangle-alert, circle-check, circle-minus, power, circle-help |
| Services | desktop / network / globe | monitor / network / globe |
| Editor menu | chevron.left.forwardslash.chevron.right | code |
| Filter | line.3.horizontal.decrease | list-filter |

Keycaps are drawn as rounded rectangles: radius 4, border, caption monospace.

---

## 7. macOS-isms and their Windows / Linux equivalents

Files: `D/DiscoboxApp.swift`, `D/GhosttyTerminal.swift`, `D/ConnectionSettings.swift`, `D/IrohIdentity.swift`, `D/ApprovalNotifications.swift`, `D/DesktopWindow.swift`, `D/EditorLauncher.swift`, `D/FilesTable.swift`, `D/ConnectionRecoveryView.swift`.

| macOS mechanism | Windows | Linux |
|---|---|---|
| ⌘ as the primary modifier | Ctrl. Leader stays Ctrl-A, so app shortcuts become Ctrl+Shift where they would clash with the terminal (e.g. Ctrl+Shift+C/V for copy/paste in terminals) | Same as Windows |
| ⌘H Help (overrides Hide) | F1 or Ctrl+H | F1 or Ctrl+H |
| Global menu bar | In-window menu bar (or a hamburger menu in the titlebar) with the same menus | Same; also export over DBus `com.canonical.AppMenu` when available |
| Settings scene (⌘,) | Settings window, Ctrl+, | Settings window, Ctrl+, |
| Transparent titlebar, unified toolbar | Custom-drawn titlebar with chrome colour, Mica optional | Client-side decorations with chrome colour; respect the server-side decoration preference |
| UserDefaults | JSON at `%APPDATA%\Discobox\settings.json` (same key names) | `$XDG_CONFIG_HOME/discobox/settings.json` |
| Keychain seed | Windows Credential Manager / DPAPI (`ai.discobox.desktop.iroh`/`client-identity-v1`) | Secret Service (libsecret); fallback to an 0600 file in `$XDG_DATA_HOME` |
| UNUserNotificationCenter with actions | Toast notifications with action buttons (AUMID registration) | `org.freedesktop.Notifications` with actions |
| `discobox://` URL scheme | Registry `HKCU\Software\Classes\discobox` | `.desktop` file with `x-scheme-handler/discobox` |
| NWPathMonitor and wake notification | `NetworkListManager` events and `WM_POWERBROADCAST` | NetworkManager DBus / netlink and logind `PrepareForSleep` |
| Ghostty (libghostty) terminal | Embedded VT engine (e.g. alacritty_terminal / wezterm-term) with the same key mappings §2.6 | Same |
| Companion via named FIFO + `.visible` marker | Named pipe `\\.\pipe\…` and a marker file | mkfifo works as-is |
| SIGTERM → SIGKILL after 0.5 s | `CTRL_BREAK_EVENT` to the process group, then `TerminateProcess` | Same as macOS |
| WKWebView (Desktop window, non-persistent) | WebView2 with an in-memory profile | WebKitGTK with an ephemeral context |
| NSWorkspace app lookup by bundle id | Registry App Paths / `code.cmd` on PATH / `zed.exe` | `code` / `zed` on PATH, `.desktop` lookups |
| Editor launcher paths in the .app bundle | `…\Microsoft VS Code\bin\code.cmd`, `Zed\zed.exe` | `/usr/bin/code`, `~/.local/bin/zed` |
| NSOpenPanel sheet | Native file dialog (IFileDialog) | XDG Desktop Portal FileChooser |
| NSAlert sheet | In-window modal dialog styled as StudioDialog | Same |
| NSTableView (Files) | Virtualized list with resizable columns, drag in/out via OLE | Same, drag via XDND |
| Swipe actions on rows | Hover-revealed buttons and the context menu | Same |
| HSplitView with persisted fractions | Splitter widget, same persistence keys | Same |
| SF Symbols | Lucide icon set (§6.5) | Lucide |
| reduceMotion / window hidden | `SPI_GETCLIENTAREAANIMATION` / minimised or occluded | `gtk-enable-animations` / minimised or occluded |
| Log path `~/Library/Logs/Discobox/…` | `%LOCALAPPDATA%\Discobox\Logs\…` | `$XDG_STATE_HOME/discobox/logs/…` |
| `unix://` local socket | Named pipe or AF_UNIX (Win10+), as the server supports | AF_UNIX |
| Hide / Hide Others / Show All | Omit | Omit |
| App-private font registration | `AddFontMemResourceEx` / bundled via the toolkit | fontconfig app font dir / bundled |

---

## 8. Suggested build order (thin vertical slices)

Each slice is shippable and must work on all three OSes.

1. **Companion client.** Spawn the companion, send the request JSON, parse the envelope, decode base64, map errors, apply timeouts and SIGTERM/SIGKILL.
   - Done when a CLI harness prints the `sandboxes` list for `unix://` and every error class in §5.2 is unit-tested.
2. **Window shell and theme.** Main window 1320×850 (min 1000×650), Studio palette light/dark/system, JetBrains Mono, status bar and titlebar.
   - Done when `appAppearance` switches live and screenshots match §6 tokens.
3. **Single-host inventory sidebar.** `defaultProject` → `sandboxes`, BoxRow with status light, 3/15/60 s polling by presence.
   - Done when boxes appear, update within 3 s when focused, and back off when hidden.
4. **Connection recovery.** Badge, banner with countdown, backoff 2–30 s, network and wake triggers, generation guard.
   - Done when killing the server shows "Reconnecting to X", keeps the list, and recovers automatically.
5. **Agent terminal.** `--attach` in the embedded VT, status FIFO strip, key mappings, link handling.
   - Done when you can type into the agent of a running box, and a disconnect shows the read-only strip with working Reconnect now.
6. **Search, filters, grouping.** Search terms, the 4 filters, quick chips, grouping kinds, collapsed-group persistence, tag filter sheet.
   - Done when all §2.1 cases are reproduced and survive a restart.
7. **Box chooser and leader keys.** ⌘K chooser with ranked groups; leader routing, status hint and timeout; app shortcuts; Commands sheet.
   - Done when every §3 default binding works and Ctrl-A Ctrl-A sends 0x01.
8. **Shells and companion tabs.** `execs`, `newShell`, tabs, split/merge/side-by-side, rename, close confirm, saved screens, pane fractions.
   - Done when two shells are side by side next to the agent, and the layout persists per box.
9. **Box actions and stopped flow.** Single and bulk actions, purge with DELETE, StoppedBoxBar, BoxStartPrompt, swipe/context menus.
   - Done when start/stop/archive/restore/rename/purge round-trip and the UI blocks transitioning states.
10. **New box.** NewBoxSheet including pool health, harness, repository, prompt, manager access and secrets.
    - Done when a created box appears under "New boxes" and opens with its agent starting.
11. **Approvals.** Inbox, status-bar count, Legacy/Consent/Scoped views, durations, receipts, OS notifications.
    - Done when each approval kind can be approved and denied, and a notification click opens the review.
12. **Multi-host.** Saved connections, ConnectionEditor validation, Iroh identity in the secure store, All-computers scope, per-host cadence.
    - Done when a remote and a local host show together with correct chips and independent recovery.
13. **Event stream.** `--events` with checkpoint staging, cursor, backoff and fallback; slowed polling.
    - Done when box changes appear within about 1 s and polling drops to the §5.3 slow cadence.
14. **Inspector, services, forwards.** Inspector sections, ServiceRail, `--forward`, localhost link rewriting, Desktop window.
    - Done when a box web port opens in the browser via its loopback port and the Desktop window shows the remote desktop.
15. **Files.** Browser, upload/download with progress, drag in/out, conflict sheet.
    - Done when a folder round-trips with Replace/Skip semantics.
16. **Audit and Tools.** Audit list/detail/follow/export; Tools sheet; review refs; another agent.
    - Done when following audit shows new HTTP records within 3 s and Changes opens via leader `v`.
17. **Pool resources and network.** Resources sheet, health levels, stop selected, clear caches, proxy/CA editor.
    - Done when the warning and blocked levels render correctly and blocked disables Create Box.
18. **Harnesses, credentials, usage.** Harness window and review flow, HarnessChangesControl, Credentials pane, usage shelf.
    - Done when a login made in a box can be saved and shared, and the 5h/Week bars refresh at 20 s.
19. **Editor launch and box links.** Editor detection, CLI lookup, SSH confirm, `discobox://` scheme registration.
    - Done when "Open in VS Code" works on a running box, and clicking a `discobox://` link in a browser focuses that box.
20. **Diagnostics and keybinding settings.** Refresh policy, launch-only toggles, counters, keybinding editor with validation.
    - Done when Manual refresh stops all scheduled reads (counters flat), and custom bindings persist and validate per §3.

## 9. New shell: Act 4 copy

The strings the Act 4 visual direction (`docs/design/act4/DESIGN.md`) added or changed in the new shell, verbatim. Section labels are sentence case throughout (*Managers*, not *MANAGERS*).

### 9.1 Home: greeting and briefing

- Date, `label` weight, locale day and month: *Monday, 14 December*.
- Greeting: *Good morning.* before 12:00, *Good afternoon.* before 18:00, *Good evening.* from 18:00.
- Briefing, at most two sentences, from fixed templates over what the feed holds for the last 24 hours (the manager does not write it). The names and counts are in `text`, the rest in `text-secondary`:
  - Something done, nothing waiting: *{manager} finished {N} jobs and wrote {M} reports. Nothing needs you.* With one manager its name is used, with several *Your managers*. A part with a zero count is left out; *1 job* and *1 report* are singular.
  - Something waiting: *… One thing is waiting on you.* / *… {N} things are waiting on you.*
  - Nothing done: *All quiet since yesterday.* Followed by the waiting sentence when something waits; alone when nothing does.
  - No harness: *A harness needs setting up before your managers can work.*
  - First run: *Let’s set up your first manager.* (the existing first-run content follows).
  - Loading and unreadable: no briefing.
- Home sections: *Your managers* (was *Managers*), *Since you were here* — *Since yesterday* when the last visit was yesterday — and *Your computers*.
- The page is one column below 860 wide, managers first; otherwise managers on the left, the feed and the computers on the right.

### 9.2 Home: the needs-you card

- The newest request is a card: the asking box’s avatar, then *{worker} wants to {action}* (*open a pull request*, *push a branch*, *read issues*, *trust {host}*, *use the Discobox API*, *lead another box*, *use {credential}*), a detail line *to {repository} with your {credential} · asked {when} by a worker of {manager}* (*in* rather than *to* when it only reads; the parts it has no data for are left out), and the box’s branch as a chip.
- *{credential}* names the one the request would use when the computer’s credentials say which: *GitHub token github-acme* (a name that already says *token* is used as it is), else the request’s own name (*GitHub*).
- Buttons: **Deny** (ghost), **Review** (secondary), **Allow once** (primary). *Review* opens the approval sheet on that request.
- Allow once and Deny are offered only for a request for GitHub that reaches exactly one repository (a policy resolving to one, made of exactly one plain `allow` statement with one known action (`read`) on one known resource type (issues, pull requests, repository content), or routes that all name the same one on `github.com` or `api.github.com`; a GET-only route to that repository on `github.com` is a read, as on the API). The card must also be able to say all of it: the request asks for one kind of action (only a pull request, only a push, or only reads),
  and the phrase *read the repository* is used only when the whole grant is within that one repository: a profile, organisation or several-repository read says which credential it uses instead, and nothing to share on to other boxes. A request that mixes actions (a pull request with a push beside it), or that asks to share access, shows only *Review*, where the sheet shows use and sharing apart. Every other request (trust a host, Discobox API, a credential beyond one repository, GraphQL) shows only *Review*, in primary.
- *Allow once* never approves sharing.
- Words a box wrote (its name, the manager’s name, the branch, the justification) are shown on a card without control or invisible characters and cut short (names at 60 characters, the justification at 200, with …), so they can’t push out or imitate the action. A repository counts only when owner and name use GitHub’s characters (letters, digits, `-`, `_`, `.`, not starting with a dot).
- A box can tag itself `manager` and copy another’s `hue`, so an approval card on Home shows a manager’s colour on the asking box’s avatar, and *… by a worker of {manager}*, only for a manager this desktop made (made by *Create it*) or that a Getting started box this desktop made created (`createdBySandboxId`). Any other manager’s workers show a neutral avatar and no *worker of* line on the card (the sidebar and the pages are unchanged). Once, Home asks *Recognise existing managers?* (*A manager on your computers wasn’t made by Discobox on this desktop, so approval cards show it without a colour. Recognise it if it is yours.* for one, else *These managers on your computers weren’t made by Discobox on this desktop, so approval cards show them without a colour. Tick the ones that are yours.*, with *{n} more aren’t listed and stay as they are.* added when some are left out, then the managers by name and computer, each with a checkbox, none ticked until the person ticks it (at most 20 are listed, and the rest are left as they are; a blank name reads *Unnamed manager ({short id})* and two listed managers with the same name each add the box’s short id, so they can be told apart), **Recognise** and **Not now**); either answer ends the question, and **Recognise** records only the managers that were listed and are ticked (never one that appeared after the list was drawn).
- *Allow once* approves what was asked with the sheet’s defaults: the requested routes, an automatic duration and the one credential that fits: GitHub’s own (its `wellKnownId` is `github`) and routed to every host the request reaches. A credential that only has a fitting name, or other hosts, never fits. If none or more than one fits it says *No single GitHub credential fits this request. Open Review to choose.* and leaves the request waiting. The card’s *with your …* names that credential by its real name on the computer, or just *GitHub* when it isn’t known; the name the box gave the request is never shown there.
- While the answer is on its way the buttons are disabled and the card says *Allowing…* or *Denying…*. The result then shows in the card’s place for 2 seconds: *Allowed once* or *Denied*, then the request’s title; then the card leaves.
- With more than one request, the card is the newest and a link below it says *{N} more need you* and opens the Needs you list.
- Rows that are not requests (a box with a problem, one waiting for you, no harness) stay as a list under the card, with their own buttons.
- Accessible names: *Allow once: {card title}*, *Deny: {card title}*; the card is a region labelled by its title.

### 9.3 Home: a manager's activity bars

- At the right of a manager card’s header: 24 hourly bars (140 × 28, `accent`) over the caption *last 24 h*. The bars are the feed’s events about the manager and its workers, one bar per hour, oldest first; the busiest hour is full height and full opacity, a quiet hour a 2 px stub at 35%, in between scaled.
- Accessible name: *Activity, last 24 hours: {N} events* (*1 event*).
- The feed starts empty when the app starts and fills as it runs, so the bars fill the same way.

### 9.4 A worker’s Activity tab

- A worker (a box that works under a manager) has the tabs *Activity*, *Terminal*, *Files*, in that order, and opens on Activity. A manager keeps *Terminal, Files, Overview, Reports, Jobs*, and a box that works for no manager keeps *Terminal, Files*, each with Terminal first.
- Activity is a page: a timeline and a 280 wide rail. The timeline is headed *What it did* and lists steps newest first, each with a marker (done: a check; waiting on you: the attention light; working: the working light), a title, the time at the right (*now*, *4 min*, *1 hr*) and optional detail.
- Where the steps come from (what the app already sees): requests waiting on the box (*Wants to {action}*, then the request’s text (the same words, from the same function, as Home’s card: *to {repo} with your {credential}*, the credential being the one Allow once would bind, never the name the box gave; what a box wrote is cleaned and cut short) and **Allow once**, **Deny** and **Review**; only **Review**, in primary, when the request isn’t a repository-scoped GitHub one, as on Home), what the agent says it is doing now (its label, and its last message under it), *Said its work is ready*, the feed’s events about the box (*Started working*, *Finished its work*, *Went idle*, *Waited for you*, *Stopped*, *Archived*, *Deleted*, *Wrote the report {title}*), and *Created* with its repository and branch as chips.
- More than 20 steps: the oldest fold into *Show {N} earlier steps* (*Show 1 earlier step*), which unfolds them.
- Empty: *Nothing yet. Steps show here as it works.*
- Rail, *Asked to* (only for a manager this desktop made, as on Home’s card; its name and the description are cleaned and cut short): its manager’s avatar, name and how long ago the box was made, with the box’s description quoted when it has one. Rail, *This box*: Status, Harness, Repository, Branch, Memory and Disk, those the box reports. Under them a button, *Open the terminal*, which shows the Terminal tab.
- Not in this release: terminal excerpts, diff counts and the manager’s instruction as given (the app does not hold them yet), and *Allow for this box*.

### 9.5 The floating panel: move it, switch its box

- A floating panel is moved by dragging the grip above its title (three dots; the cursor is an open hand, label *Move the panel*, tooltip *Drag to move the panel. Arrow keys nudge it.*), and stays where it is dropped. With the grip focused, the arrow keys move it 16 points (Shift: 64). It keeps 8 points from the window’s edges and never leaves the window; a drop within 12 points of an edge or corner snaps to it. A cancelled drag puts it back.
- The position is kept in `panelPosition` as `{x, y}`, each a fraction (0 to 1) of the room the panel has, so it follows a resized window and stays inside it. Until it has been dragged it sits where `panelCorner` says (top right by default). There is no corner picker.
- The title has the whole row (the shortcut button, *Ctrl+Shift+I*, sits at its right): it wraps to two lines before it is cut off, and the full name is its tooltip and accessible label. The shortcut button’s tooltip and label are *Tuck the panel ({shortcut})*.
- Under the title, a worker or manager has *Showing* and a menu button, *Worker* or *Manager*, label *{Worker}: {name}. Switch the panel to another box*, tooltip *Switch the panel to this box’s manager or workers · {shortcut} tucks it*. Its menu lists *Manager — {name}* and *Worker — {name}* for each of its workers, the current one checked; choosing one selects that box and the panel stays open. A manager’s menu also ends with *Manager page* (or *Its box* on the page). A box with no manager has no switcher.
- The footer is the hint and one button: floating, *Typing in the terminal tucks it back into the pill bar.* and **Dock** (beside the terminal, not over it); docked, *Docked beside the terminal.* and **Undock**, which puts it back where it was last dropped.

### 9.6 Home: the two columns end on the same line

- Replaced by Act 5 (§10.1): cards end where their content ends, and the shorter column simply ends.

### 9.7 Settings ▸ Credentials ▸ GitHub: several apps, start over, a deleted app

- The section lists **GitHub apps**: a row each with its name, *Owner: Your account* or *Owner: {org}*, *private* or *any account can install it*, how many logins came through it, and a pill: *Ready*, *Turn on Device Flow to finish*, *Install it to finish* or *Not found on GitHub*. An unfinished app has **Continue setup**; every app has **Remove from Discobox** (a deleted one also has **Check again** and **Set up again**). Under the list: *Remove from Discobox: This forgets the app here. If it still exists on GitHub, delete it there too.* Beside the heading: **Add another GitHub App**.
- The setup card is *Set up a GitHub app* (*Set up {name}* once GitHub has made it): *Discobox signs in to GitHub through an app that you own, so nothing is shared and there is no secret to keep. Three steps, once for each app.* Step 1 has *App name*, **Owner**, *Only {owner} can install it.* (*Any account can install it.* once ticked) and a switch **Let other accounts install it**, off, which makes the app public; an app is private by default. A private app owned by you, when your logins reach an org, warns *A private app can only be installed on its owner. Create one owned by the org.* Step 1 has **Owner** (*Your own login, or the name of an org that should own the app. For an org you need to be one of its owners.*, your login by default). An org's app is made at `/organizations/{org}/settings/apps/new`. **Cancel** closes the card when other apps exist. Steps 2 and 3 end with **Start over** and *This forgets the app here. If it still exists on GitHub, delete it there too.*; it forgets the app on this desktop only and never touches GitHub.
- A deleted app: when Check it (step 2), a sign-in or a probe finds GitHub no longer knows the client ID, the row reads *Not found on GitHub* with *GitHub doesn’t have this app any more; it was probably deleted there. Logins made through it need a new app. “Set up again” forgets it here and starts a new one.* and the message *GitHub doesn’t know this app any more. It was probably deleted on GitHub.* shows. Its logins read **Needs a new app**, with *The app this came through is gone from GitHub, so it can’t refresh. Reconnect it through another app.* A login that ended makes the app ask GitHub once in the background; one 404 there is not enough (a proxy, a captive portal or an outage answers 404 too), so the row reads *May be gone from GitHub* (a warning pill) with *GitHub didn’t recognise this app once. That can be a network or GitHub problem, so nothing was changed. “Check again” asks once more.* and nothing is saved. **Check again** (also shown on *Not found on GitHub*) asks GitHub on the person's say-so: a 404 then marks it not found, an answer that knows the app clears the mark, and no answer leaves it as it was with *Couldn’t reach GitHub to check: …*. On the demo computer it asks nothing and says *This is the demo computer, so nothing was asked of GitHub.* A refusal that isn't one of those (a 404, `incorrect_client_credentials` or `Not Found` mean deleted) is a temporary failure and changes nothing.
- A login's row says *{kind} · through {app}*, or *through a removed app* when its app was removed here (it isn't handed to another app). **Connect GitHub** and **Connect a bot login** ask *Which GitHub app?* (*Sign in through the app that owns the repositories you want boxes to reach.*, **Sign in with this app** per app) when more than one app can sign in; Reconnect uses the app the login came through. Reconnect signs in as the same GitHub account: *You signed in to GitHub as {x}, but this login is {y}. Nothing was changed. …*
- Failures are said: *Couldn’t read this computer’s GitHub logins: {why}* (the last list stays), *Couldn’t check which logins have ended, so one may be shown as refreshing: {why}*, *Couldn’t remove it: {why}*, *You switched computers before approving, so nothing was connected.*
- One sign-in at a time: a second window (the main window and Settings both show this page) that asks to sign in, or to make an app, with an app another window is already using on the same computer says *Another window is already signing in with this app.* and starts nothing. The first window's flow ending, failing or being cancelled, or the window closing, lets another start.

### 9.8 The box header moves the window (macOS)

- On macOS a press on a bare part of a box's header (the title, the space between the tabs and the pills) and a drag moves the window; a double press there does nothing (only the thin strip with the traffic lights zooms). The tabs, pills, Desktop, Details and the primary button keep their presses. Elsewhere the window manager's titlebar does this and the header stays still.

### 9.9 Notices from the review fixes

- A harness check tags its box `harness-check` with this desktop's ID and the time it started (`<desktop>:<time>`). When a computer connects, only a box tagged by *this* desktop that started 30 minutes ago or more *and* that this desktop recorded making (its ledger, `created-boxes.json`, by server address) is archived and purged; a tag alone never authorises it. An old-enough box tagged with this desktop's ID that isn't in the ledger (an earlier build's) is left, and listed once, not on every connect: *{n} left over from an earlier version of Discobox {is/are} not removed: nothing records that this desktop made {it/them}. Archive {it/them} yourself if {it is/they are} finished.* (A *Clean up* button for these is not built yet.) Another desktop's check box is never purged, whatever its age; the notice says *{n} harness check box(es) from another desktop {was/were} left alone, however old. Archive {it/them} yourself if {it is/they are} finished.* A box that is only *named* `harness-check`, or tagged without a time, is never touched; the notice says *{n} box(es) named or tagged “harness-check” {was/were} left alone: nothing records that Discobox made {it/them}. Archive {it/them} yourself if {it is/they are} not yours.*
- Every card on the new shell's Harnesses page has **Settings…** (top right of the card, always enabled, the default harness included). It opens harness management for that harness on that card's computer: Saved login, Configuration, New box defaults and *Save changes from a box*. *Sign out* and *Set up* still open the Harnesses tab of Settings.
- Sign-in boxes (tag `signin`) left by a sign-in that ended unfinished are never purged by the app: when a computer connects, the notice says *{n} sign-in box(es) {is/are} left over from an earlier sign-in. Archive {it/them} yourself if you aren’t signing in.* A sign-in box carries this desktop's ID and is recorded in its ledger of boxes it made (`created-boxes.json`, by server address); only a box recorded there is adopted by *Try again* or removed by *Cancel* or *Save*, and any other is left alone (*The sign-in box was left alone: this desktop didn’t make it, so it won’t remove it.*). A connection that changes during a sign-in keeps the sign-in box and asks again (*The connection changed. …*); *Try again* uses a box the lost answer made instead of making a second. *Save this sign-in* with the computer unreachable says *Couldn’t save the sign-in: the computer isn’t connected. Try again.* and stays where *Cancel* works.
- When the manager was made with the agent's edited files, the Getting started box is archived only after those files are copied into it (it holds the only copy until then); a failed copy keeps the box and the saved folder. Leaving the setup while the manager is still being made keeps the folder and says *The files the agent edited weren’t copied into the manager before you left its setup. They are saved in {folder} on this computer.*
- Step 1 of a new manager: a box on the chosen computer that is only *named* “Getting started”, or tagged `onboarding` without this desktop’s id in the tag’s value (an older build’s, or another desktop’s: a tag alone proves nothing), and is not the recorded one, is not taken as the conversation. A card says *A box named “Getting started” is on this computer, but Discobox didn’t make it. Continue this conversation? It stays yours: it won’t be archived.* with **Continue this conversation**. Saying yes uses it for that session; it is not recorded, and making the manager leaves it unarchived.
- The *Create {name}?* sheet shows what the agent proposed with its words cleaned and cut short (name at 64 characters, standing job at 400), scrolls when it is long, and lists the files the agent changed: *{n} files are copied into it* with every path beneath, in a scrolling list. A file Discobox won’t copy is listed with why: not a plain path inside the repository, inside `.git` (never written to), or a `.github/workflows` file (refused: GitHub would run it with the repository’s secrets). Creating the manager with such a file in the list stops before anything is made, naming the file.
- The page’s own *New manager* card (step 2, after *Not now*) says the same before it uploads anything: *{n} edited files are copied into it*, one cleaned line per path (a file Discobox won’t copy says why), above *GitHub access for the manager* and *Create it*; the agent-made hand-over card lists its files one line each too. *Create it* on the card makes the proposal the card showed: if the agent rewrote it since, nothing is made and the card says *The proposal changed while you were looking. Check it again, then create it.* A repository that isn’t a GitHub `owner/name`, or a source that isn’t one the manager can start from (`owner/name`, a GitHub URL, or `factory-demo`), is shown cleaned (control and bidi characters removed, cut at 100 characters) and can’t be created.
- A secret made from a pasted token that no manager will use (the proposal changed after it was made, or a create failed and the person chose another way, or left) is never deleted behind their back. Switching away from *Paste a token*, or leaving the conversation, says *The GitHub secret {name}, made from the token you pasted, is still in Credentials. Delete it there if you don’t need it.* (*The GitHub secrets {a}, {b}, … are still in Credentials. Delete them there if you don’t need them.* for several).
- *Save this sign-in* lists everything it will save under *This saves*, in a list that scrolls: each credential as *{who} sign-in · type {type} · for {hosts}* (or *hosts not stated*), then every settings file as *File {path}*. Values are never shown. What the box wrote there is cleaned of control and invisible characters and cut short (labels at 60 characters, hosts at 80, paths at 120).
- Step 1 of the GitHub app setup (*Create the app on GitHub*) says exactly what the app asks GitHub for: *Contents, pull requests and issues (read and write), metadata (read-only).* and, only with the switch **Let it create repositories and forks** on (off by default), *, and administration (read and write: to create repositories and forks).* It never asks for workflows. Turning the switch on later means setting the app up again; the app GitHub already made keeps the permissions it was made with.
- *Allow once* approves only what the card showed when it was pressed: the request is read again just before the answer, and if what it asks to use or share, its repository, hosts or policy differ, or the one credential that would be bound isn’t the one the card named, nothing is approved and the card says *The request changed. Open Review.*

## 10. New shell: Act 5 copy

The strings and rules Act 5 (`docs/design/act5/SPEC.md`) adds, verbatim.

### 10.1 Home under load: the feed

- No card stretches: a manager card and a computer card are as tall as their content, and the columns align at the top.
- *Since you were here* is one row per box, with the first outcome that applies, dated by the change that gave it:
  - *{name} failed* (`alert`) when its latest state is *failed*; *{name} is waiting for you* (`bell`) when *waiting*; *{name} is working* (`activity`) when *working*.
  - *{name} finished* (`check`) when it went to *done* at any point.
  - *{manager} wrote {title}* (`doc`) for a manager’s new report; a manager’s reports are one row.
  - *{name} deleted* (`x`) when it was deleted with none of the above.
- A second line when there is something to add: *by {agent}*, *by {agent}, then archived* (*then archived* alone when the agent isn’t known), *and 1 earlier report* / *and {N} earlier reports*.
- Boxes that only were created, started, stopped, went idle or were archived are one last row: *{N} other boxes started or stopped* (*1 other box started or stopped*), dated by the newest of them.
- Six rows (three in one column), the roll-up kept as the last one shown, then *Show {N} more*, which opens the rest in place until Home is left.
- A new row’s icon is `accent`, a seen one’s `text-secondary`; only the name or title is semibold.
- A row opens its box, or a manager’s Reports for a report. A row for a box that is gone, and the roll-up, are not buttons.

### 10.2 Names are names

- Home and the sidebar show a box’s name without the live status the server writes into it: a leading spinner (Braille characters, U+2800–U+28FF, and the spaces after them) is dropped, and the name is split only at endings the server is known to write: *: Running …*, *: Writing …*, *: Reading …*, *: answer: …* and *: N monitor(s) still running*. Any other colon is part of the name (*Review PR #93: new-shell follow-ups*).
- The status shows apart: in `text-secondary` after a worker’s name on a manager card (*Running tests*), and in a manager’s status line (*Running · 3 monitors still running*).
- Avatars take their initials from the name, and the feed names a box by it, so a box that only changes what it is doing is the same box.
- The sidebar shows the name only: the status is on Home. A stopped worker shows no status. Lists sort by the name, so a spinner doesn’t move a box; a name that is only a spinner keeps the stored name.
- Renaming a box still shows and saves the full stored name.

### 10.3 Agent icons

- Each harness shows its agent’s tile: a white glyph at 64% of the tile on the agent’s colour, radius 30% of its size, the same in light and dark. *Claude Code* (`#b0532f`), *Codex* (`#2f62c9`), *OpenCode* (`#57505f`), *GitHub Copilot* (`#a63d6f`), *Gemini* (`#0f7796`); anything else keeps its initials in `text-secondary` on `selection`.
- The agent is decided from the harness config: its id, then its name, lowercased and matched on whole words (*claude*, *codex*, *opencode*, *copilot*, *gemini*). *Codex (team)* is Codex; a usage reading’s provider is never used.
- Sizes: 22 on the sidebar’s usage card, 28 on Harnesses, Usage and setup.
- The tile is decorative: the name is always beside it, and *Default for new managers*, the verdict and the radio still say what the dark letter tile used to.

### 10.4 The usage card

- The card at the sidebar’s foot shows every agent you are running, and any agent close to a limit even when no box runs it; with none of those, the default harness’s reading; with no reading, no card. The same agent and name on two computers is one row, with the reading closer to its limit.
- A row shows the window closest to its own limit (5-hour at 75%, any other at 90%; the 5-hour one on a tie): *81%* then *5h* or *week*. A window whose reset has passed counts for nothing; when all have, the row reads *—* with *Awaiting update* under an empty meter.
- Close: the value semibold, the meter `warning`, and *resets in 40 min* under it.
- Closest to its limit first. Rows reorder only when an agent comes or goes or one crosses its limit; an agent awaiting an update keeps its place.
- Up to three agents get a row each. With four or more, the two closest, then the rest line: *N more, all fine*, *N more, 1 close to its limit* or *N more, N close to their limits* (semibold when one is close), with up to three of their glyphs and a chevron. A hidden agent awaiting an update counts as fine.
- The whole card is one button that opens Harnesses › Usage. Its help is every window and its reset, *Codex: 81% of its 5-hour window, resets in 40 min. 24% of its week, resets Thu 09:00.*; its accessible name is the same after *Usage.*

### 10.5 Home under load: managers, computers and widths

- Up to three managers, a card each. With four or more, a card for each manager that needs you, is working, has a worker that is, or wrote a report since your last visit; the rest are 44 px lines in one card under the cards: avatar, name, status, and *Last report {when}* (*Last report 2 days ago*) or *No reports yet*. If all are quiet, all are lines.
- Order: needs you, then working, then the rest, by name inside each. The order and which are cards are decided when Home opens, and change during a visit only when a manager starts to need you, or one comes or goes.
- A manager’s status line: *Running · {N} workers working* (*1 worker working*), *Running · {N} workers waiting on you* (*1 worker waiting on you*), *Running · nothing to do until {when}* (*18:00* today, *tomorrow 09:00*, *Mon 09:00* within the week, else *20 Dec 09:00*), or *Stopped*. The manager itself comes first and second: *Running · waiting on you* when it asks you something, before its workers; *Running · working* when it works and no worker does (its name may already say at what, and then nothing is added). A manager that works or waits is never *nothing to do*.
- A card lists four workers, waiting, failed, working, done, then stopped, then *{N} more workers* (*1 more worker*), which opens the manager. A card has no *No reports yet* line.
- *Your computers* is one card with a row per computer: the computer icon, its name, then *{N} running · {N} stopped · {disk}*, a zero count left out (*No boxes* when it has none). When stopped boxes hold a lot: *{N} stopped · {N} of them hold {disk}* (*1 of them holds*) with *Review*. The row opens Pool resources and has a chevron. Past four computers, four show, those with *Review* first, then *{N} more*, which shows them all until Home is left.
- Widths are Home’s own, beside the sidebar. Under 860: one column (needs you, managers, the feed’s three rows, computers), 28 from the sides. 860 to 1279: two columns, 1.25 : 1, 20 apart. From 1280: the right column is 400 and 24 from the managers; manager cards go two across, 14 apart, tops aligned, and quiet lines span both; one card alone stays one across, at most 720 wide. Content still stops at 1500 and centres.
