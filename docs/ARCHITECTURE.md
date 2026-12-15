# Architecture

This is the target structure for discobox-ui and how the code gets there. It is written against the code at `proto/new-shell` (a9904bcf..HEAD, July–Dec 2026 state) and adjusted to what is actually in it. Nothing here changes behaviour: every step is a move or an interface change that keeps the test count, the snapshots and the user-visible copy as they are.

## 1. What is wrong today

The only boundaries are horizontal:

```
TSX view ──Action──▶ State ──Jobs<Msg>──▶ trait Client::perform(&Request) -> Vec<u8>
 (psycho/)           (app.rs)             (worker threads)         (api.rs | demo.rs)
                       ▲                         │
                       └──────── Msg ◀───────────┘
```

- `State` (`src/app.rs`, 4.9k lines) has ~49 `pub` fields and a flat `Msg` of 34 variants (plus ~100 more that feature modules add as `Update`s). A "feature" is an `impl State` block in `src/app/*.rs` that may read and write any field.
- `Action` (153 variants, generated into `psycho/model.ts`) is one flat enum routed by one large match.
- **Staleness is a convention.** Each feature hand-carries the host id and generation, and re-checks them in its reply handler (and some forget: ~35 review findings are cross-feature races or wrong-computer answers).
- **Every caller builds a `Request` and decodes bytes by hand** (`Operation` has 46 variants; `decode::<T>(Operation::X, &body)` is repeated across 20 files).
- **Destructive calls are scattered.** Archive/purge are reachable from `box_action(&target, "archive", …)` with a string, from onboarding's source archive, from harness-check removal, from the sign-in box removal, the orphan paths and the sheets. There is no single place that says what may be destroyed, by whom and on whose say-so.

## 2. Target

```
                 ┌────────────────────────── TSX views (psycho/) ───────────────────────────┐
                 │  model(&FeatureState, &ViewCx) -> FeatureModel          dispatch(Action)  │
                 └──────────────▲────────────────────────────────────────────────┬──────────┘
                                │ typed models (ts-rs)                           │ nested Action
        ┌───────────────────────┴──────────────── State (composition) ───────────▼─────────┐
        │  hosts · prefs · notices · effects outbox · now                                    │
        │  one field per feature:  boxes, github, onboarding, harness, approvals, shell, …   │
        │                                                                                    │
        │  dispatch:  Msg::Feature(m)    -> feature.update(&mut Cx, m)                       │
        │             Action::Feature(a) -> feature.act(&mut Cx, a)                          │
        │             then drain Cx.effects (Effect::OpenBox, RefreshHost, …) and apply them │
        └───────▲───────────────────────────────┬────────────────────────────────▲──────────┘
                │ Scoped<T> results             │ Cx { hosts (read), api(host),   │
                │ (stale ones dropped           │      jobs, prefs, notices, now, │
                │  by the dispatcher)           │      effects }                  │
        ┌───────┴────────┐               ┌──────▼─────────────┐          ┌────────┴────────┐
        │  Jobs (scoped) │◀──────────────│  Api (typed)       │          │ Features        │
        │  spawn_scoped  │               │  boxes, secrets,   │          │ (private state, │
        └────────────────┘               │  harnesses, files… │          │  own Msg/Action)│
                                         └──────┬─────────────┘          └─────────────────┘
                                                │ Request / decode live ONLY here
                                         ┌──────▼─────────────┐
                                         │ trait Client       │  transport: real API | DemoClient
                                         └────────────────────┘
```

### 2.1 A typed API over `Client`

`src/api/` (new) wraps `SharedClient`:

```rust
pub struct Api { client: SharedClient, project: String }   // cheap to clone, per host
impl Api {
    pub fn boxes(&self) -> Boxes<'_>;        // list, create, meta, start, stop, restore …
    pub fn secrets(&self) -> Secrets<'_>;    // list, create, rotate, delete, bind
    pub fn requests(&self) -> Requests<'_>;  // secret requests: list, answer
    pub fn harnesses(&self) -> Harnesses<'_>;
    pub fn files(&self, box_id: &str) -> Files<'_>;
    …
}
pub enum ApiError { Refused { status: u16, message: String }, Transport(String), Decode(String) }
```

- Methods return typed values (`Vec<Sandbox>`, `SecretId`, …) and `ApiError`. `Refused` carries the HTTP status, so a feature can tell a definite refusal from an unconfirmed outcome (today `ClientError.http_status`); several round-2 fixes depend on that distinction.
- `Request` building and `decode` move into `src/api/*` and nowhere else. The existing `src/client/{credential_api,approval_api,usage_api,files}.rs` helpers become the bodies of these methods.
- `trait Client` stays the transport (`perform`, events, attach). `client::api` (the HTTP route table) and `client::demo` stay as the two transports; the demo keeps implementing the same wire operations, so the typed layer is exercised unchanged in `--demo` and in tests.
- **Destructive methods** (`archive`, `purge`, `unarchive`, delete-box) are defined with `pub(in crate::api::destroy)` visibility, so only `api::destroy` can call them. See 2.4.

Migration: introduce the layer; move GitHub secrets and box operations first; move each other feature's calls when that feature is extracted. A feature that has moved never imports `Request`, `Operation` or `decode`.

### 2.2 Scoped jobs

```rust
pub struct Scope { pub host: HostId, pub generation: u64 }     // what a result was asked of
pub struct Attempt(u64);                                       // feature-local "which try is this"
pub struct Attempts(u64);  // next() -> Attempt, current() -> Attempt, supersede()

jobs.spawn_scoped(scope, attempt, |api: Api| -> Result<T, ApiError> { … })  // delivers Scoped<T>
pub struct Scoped<T> { pub scope: Scope, pub attempt: Attempt, pub value: T }
```

- The **dispatcher** (one place, `State::apply`) drops any `Scoped` whose `scope.generation` is no longer the host's. No feature re-checks generations.
- The **feature** drops results from superseded attempts with one helper: `if !self.attempts.is_current(s.attempt) { return }`. An attempt is bumped when the conversation, computer, or form the work belonged to changes. (Rounds 1–3 fixed this by hand per feature: onboarding `attempt`, GitHub `attempt`, `proposal_reading`, sign-in `run`, harness check `run`.)
- Jobs that are not about one host (prefs writes, file dialogs) use `spawn` unchanged.
- The existing hand-rolled checks are deleted as each feature moves over, not before.

### 2.3 Feature modules and `Cx`

A feature is a directory module that owns its state and speaks only through its own types:

```rust
// src/features/<name>/mod.rs
pub struct Onboarding { … private fields … }        // FooState
pub enum OnboardingMsg { … }                        // async results, ticks (all Scoped where they come from a host)
pub enum OnboardingAction { … }                     // what the view may ask for (ts-rs → TSX)
impl Onboarding {
    pub fn update(&mut self, cx: &mut Cx<'_>, msg: OnboardingMsg);
    pub fn act(&mut self, cx: &mut Cx<'_>, action: OnboardingAction);
    pub fn tick(&mut self, cx: &mut Cx<'_>);        // only if it has timers
    pub fn model(&self, view: &ViewCx<'_>) -> OnboardingModel;   // for TSX
}
```

`Cx` is the narrow context a feature gets, built by `State` for one dispatch by splitting its own borrows:

| `Cx` gives | Not given |
|---|---|
| `cx.host(id) -> Option<&Host>` read-only (boxes, harnesses, connection, generation) | `&mut State`, other features' state |
| `cx.api(host) -> Option<(Api, Scope)>` | a raw `Client` |
| `cx.jobs` (`spawn_scoped`), `cx.now` | |
| `cx.prefs()` read, `cx.patch_prefs(…)` | direct `Prefs` writes |
| `cx.notice(text, is_error)` | |
| `cx.emit(Effect)` | calling another feature |

**Effects** are the only way one feature asks another (or `State`) to do something. They are a closed enum owned by `State`: `Effect::OpenBox(BoxRef)`, `RefreshHost(HostId)`, `SelectManager(BoxRef)`, `Destroy(DestroyPlan)`, `ShowPage(Page)`, `OpenSettings(Section)`, … `State` drains the outbox after the dispatch and applies the effects **in the order they were emitted** (FIFO). An effect may emit further effects; those queue behind the ones already waiting, and the chain is cut at a **depth of 8** (an effect emitted while applying an effect at depth 8 is dropped, logged through `diag`, and trips a `debug_assert!`). A test routes a deliberate cycle (`A` emits `B` emits `A` …) and asserts the cut, the order and the log. A feature that needs a *fact* about another feature reads it through `cx` (hosts) or through a `pub(crate)` accessor on that feature's type that returns a plain value; it never gets `&mut`.

`State` becomes a composition: hosts, prefs, jobs, notices, the effect outbox, and one field per feature. `Msg` and `Action` become nested:

```rust
pub enum Msg    { Onboarding(OnboardingMsg), Github(GithubMsg), … }
pub enum Action { Onboarding(OnboardingAction), Github(GithubAction), … }
```

ts-rs still generates the nested `Action` for the TSX; `psycho/` dispatch calls change from `{type:"onboardingStart"}` to the nested shape (a small helper per area keeps the TSX readable), and `rune_types_match_the_engine` and `tsc` stay the gate.

### 2.4 One destructive path

`src/features/boxes/destroy.rs` owns archive and purge. Nothing else can call them:

```rust
pub struct Confirmed(private);                         // proof; no public constructor
impl Confirmed {
    pub(super) fn sheet() -> Confirmed;                // only the confirmation sheet's button makes it
    pub(super) fn automatic(reason: Reason, id: &str); // for one box; only `authorise` calls it
}
pub enum Reason { HarnessCheck, SignIn, GettingStarted }   // the complete list; adding one is a reviewed change
pub(crate) fn authorise(cx: &Cx, host: &str, id: &str, reason: Reason) -> Option<Authorised>;
                                                       // asks the ledger (as this call will leave it)
```

`authorise` is the only way to an automatic removal, and it refuses a box the ledger does not hold for that reason's purpose (check, sign-in, onboarding). `Boxes::destroy` calls it for every target; the worker-thread removals (`remove_blocking`) take the `Authorised` it returned. The request itself is built in `src/api/destroy.rs` and nowhere else.

- **Input is an explicit `Vec<BoxRef>`.** No "all archived boxes", no tag or name matching inside `destroy`; callers resolve what to destroy and the plan is shown or logged.
- **Ledger.** Automatic destruction acts only on box ids this desktop recorded creating (a small file in the state directory: id, purpose, time), **keyed by server identity** (the host's peer id, else its address), not by host id: a renamed or re-added connection, or one pointed at another server, never inherits an old ledger's authority. A connection whose identity can't be established has no ledger and no automatic destruction. A tag value alone never authorises a purge (review L2/N8). Old-build leftovers are listed once with a *Clean up* button that goes through the sheet.
- **Enforced by visibility**: the API's archive/purge methods are `pub(in crate::api::destroy)`, and `Confirmed` has no public constructor, so a grep for `archive`/`purge` outside `boxes::destroy` finds nothing but strings in copy. A test walks `src/` and fails if a call to those API methods appears elsewhere.
- Every call is logged through `diag` with its reason (never box contents).

### 2.5 The Settings window

The Settings window (`src/settings*.rs`, `ui/psycho/settings.rs`) is a second window on the same features, not a parallel copy: the GitHub accounts and the credentials/harness catalog are the `github` and `harness` features, driven with the same `Api` and `Cx`. What is genuinely separate is *window state* (which tab, which computer is scoped, drafts). Its sync with the main window goes through `Prefs` and an explicit `PrefsSnapshot` value, as now: the settings window gets a snapshot, patches go back through `cx.patch_prefs`, and the main window re-reads. That contract is documented on `PrefsSnapshot`.

**One source of truth for Apps and logins.** The two windows hold separate *view* state, but the Apps list lives in prefs and the logins live on the server; neither window caches an authoritative copy, and both re-read after any change (the Settings window already refreshes on a prefs change). The one thing that must not run twice is an in-flight flow (device flow, manifest creation, a reconnect). Both windows are in one process, so a process-wide `FlowLease` (an `Arc<Mutex<…>>` in `github::flows`) is taken by `(server identity, App client id or manifest name)` when a flow starts and released when it ends or is dropped. A second window asking for the same key gets *Another window is already signing in with this app.* and starts nothing. A test starts the flow in one instance and asserts the other is refused, and that the lease is released on cancel, failure and drop.

## 3. Module map: who owns what

State in the right-hand column is private to the module. "Today" names where it lives now.

| Module (target) | Owns | Today |
|---|---|---|
| `api/` | `Api`, `ApiError`, typed methods, `api::destroy` (private archive/purge calls) | `client/*_api.rs`, `Request`/`decode` scattered |
| `jobs.rs` | `Jobs`, `Scope`, `Attempt(s)`, `Scoped<T>`, `Task` | `jobs.rs` |
| `state/` (`app.rs` shrinks to this) | `State` composition, `Cx`, `Effect`, dispatch, hosts and connections, notices, ticks | `app.rs` |
| `boxes/` | box list selection, lifecycle actions (start/stop/restore), `boxes::destroy`, the confirmation sheet, the ledger, purge ticks | `app/actions.rs`, `app/pool_resources.rs`, parts of `app.rs`, `app/shell.rs` (`archive_picks`) |
| `github/` (done: `accounts/{mod,manage,flow,update,secrets}`, `app/{mod,listener}`, `settings`; `access` still `app/github_access.rs` until onboarding moves) | the Apps list and setup stages, login (device flow, save, rotate), pasted tokens, the manifest listener, accounts read | `github_accounts.rs`, `github_app.rs`, `settings_github.rs`, `app/github_access.rs` |
| `features/onboarding/` | `computer` (choose computer and harness), `conversation` (find/resume the Getting started box), `proposal` (read and validate), `create` (manager creation), `staging` (edited files), `prompts` | `app/onboarding.rs` |
| `features/harness/` | harness cards, the check (`check`), sign-in (`signin`), harness management data; later the harness detail page | `app/harness_check.rs`, `app/signin.rs`, `harness_management.rs`, `ui/psycho/harness*.rs` |
| `features/approvals/` | secret requests, inline answers, the Home cards' phrasing, `RouteKind` | `approvals.rs`, `app/home.rs` |
| `features/shell/` (done) | page, Files maximize, forced layout, the manager's and worker's tab, the floating panel (`pages`, `tabs`, `panel`); private fields, readers on `&View`, writers on `&mut Cx` | `app/shell_glue.rs` (thin State calls; `new_manager`, `tick_shell`) |
| `features/home/` (done) | the feed, Getting started credentials, what Home shows (`mod`, `feed`) | `app/home_glue.rs` |
| `features/managers/` (done) | `tree` (who works under whom, hues), `files` (reports and wakes), `Managers` (the folder reads, private map) | `app/managers_glue.rs` (which folders are on screen) |
| `features/hosts/` (done) | the computers, their connections and polling (`connect`, `answers`, `model`); lent read-only through `Cx`/`View` | `app/hosts_glue.rs` |
| `features/sidebar/` (done) | search, filters, mode, tag filters, width, the rows it lists (`filters`, `rows`) | `app/sidebar_glue.rs` |
| `features/selection/` (done) | the shown box, its live attach, the sidebar's picks and anchor (`picks`). **Placement:** its own small feature, not part of the shell or the sidebar, because sidebar clicks, details, terminals, onboarding and host loss all move it; what follows a selection (close the shell dialog, forget tabs, hide files, focus the agent) is `Effect::BoxSelected` | `app/selection_glue.rs` |
| `features/details/` (done) | the followed box's terminal list and shown screen: ticking, retry, previews, answers (`Following`, read-only `Details`) | `app/details_glue.rs` |
| `features/chooser/` (done) | the ⌘K box chooser: query, scope, highlight; opening a box is `Effect::OpenChosen` | `app/chooser_glue.rs` |
| `features/window/` (done) | focus and `Presence`; coming forward has the computers read sooner | `app/window_glue.rs` |
| `shells.rs`, `new_box.rs`, `pool_resources.rs` | the box shells, the new-box sheet, the pool sheet | still `impl State` in `app/` |
| `features/terminal/`, `services/`, `files/`, `editor/` | their own session state | `app/terminal.rs`, `services.rs`, `files/`, `editor.rs` |
| `prefs.rs`, `diag.rs`, `net/` | unchanged: preferences, diagnostics, transport and identity | |
| `ui/psycho/*` | views and their typed models; no state | |
| `main.rs` | small: args, then `scenes/` (the `--snap` scenes), `menus`, `window` bootstrap as modules | `main.rs` (1.9k lines) |

## 4. Rules

1. **State is private.** Fields of a feature are private. Other code reads through `pub(crate)` accessors returning plain values, or through the feature's `model()`.
2. **Talk through effects.** A feature never calls into another feature. It emits an `Effect`; `State` routes it. The `Effect` enum is the list of cross-feature couplings, and is reviewed as such.
3. **Network only through `Api`, only on a job.** Never on the UI thread. A feature never builds a `Request` or calls `decode`.
4. **Stale answers have one owner each.** The dispatcher drops by host generation; the feature drops by attempt. A message that arrives without a `Scope` is a message with no host (ticks, prefs).
5. **Destruction only through `boxes::destroy`.** See 2.4.
6. **Visibility never widens to make a move compile.** If it must, the boundary is in the wrong place. Prefer `pub(super)`/`pub(crate)`.
7. **Views stay pure.** TSX gets a typed model and asks for changes only through `Action`.
8. **Platform-aware.** `cfg(unix)` for file modes, no hard-coded `/` paths outside remote-box paths; Windows CI is part of the gate.
9. **Files:** aim under ~500 lines; over ~800 needs a reason in the commit message. Tests live next to their code (`#[cfg(test)] mod tests` in the module) or in the feature's `tests/` directory; no shared grab-bag test file.
10. **No privileged demo.** `--demo` runs the same code with a different transport; mutations in tests use the demo client or a recording client.

## 5. How to add a feature

1. Create `src/features/<name>/mod.rs` with `struct <Name>` (private fields), `<Name>Msg`, `<Name>Action`, `<Name>Model`.
2. Implement `update`, `act`, `model` (and `tick` if needed). Take what you need from `Cx`; if it isn't there, ask for an accessor or an effect rather than reaching into `State`.
3. Put server calls in `api/<area>.rs` as typed methods; call them from a `jobs.spawn_scoped`, deliver a `Scoped<…>` result as your `Msg`.
4. Add the field to `State`, the arm to `Msg`/`Action` and to the two routing matches, the model to `psycho/<view>.rs`, and the TSX.
5. Tests: unit-test `update`/`act` with a demo `State` and inline jobs (as `app.rs`'s tests do today); add a `--snap` scene for a new screen; add a test for each stale-answer path (a result with an old generation, a superseded attempt).
6. If it can destroy a box, it does so only by emitting `Effect::Destroy` with a plan, and its case is added to `Automatic` (reviewed) or goes through the sheet.

## 6. Order of work

Each step is a commit or a short series, pushed, with the gate green, the test count equal or higher (recorded in the message), snapshots pixel-identical (the standard `--snap` scenes are rendered before and after and compared byte-for-byte), and Windows CI in mind.

0. This document.
- **Group A** (review round 3, small local fixes) lands first, before any refactor code: the harness-settings regression (item 0), then N2, N1, N3, M2, M1, M5, M3, M4, M7, M6, L5, L1. The refactor then carries them.
1. `api/`: introduce it; move GitHub secrets and box operations onto it.
2. Scoped jobs and the dispatcher drop.
3. Feature extraction, one at a time: **github**, **onboarding**, **harness** (check + sign-in), **approvals**, **boxes/destroy** (the destructive path), **shell** (home, managers, panel), then the rest of `app.rs` (connections and hosts, details, terminals, services). Group B items ride along where they belong: L2/N8 with `destroy`, N4 with harness check, N5 with sign-in, N6 and N7 with github/onboarding, L3 and L4 with identity and diagnostics when those are touched, L6–L9 with `github` and `approvals`.
4. Nested `Action` and `Msg` as each feature moves (the TSX call sites change with it).
5. `main.rs` as modules.
6. Tests move into the feature that owns them.

**Planned feature, not built now:** harness settings as a page in the new shell (a harness detail view: saved login, configuration, new-box defaults, "save changes from a box"), replacing today's bounce to the Settings window. It is a `features/harness` model and view, built after the extraction. (Until then each harness card on the Harnesses page gets a *Settings…* button that opens harness management for that harness on that computer; that is group A item 0.)

## 7. Open questions (decisions I'm making unless told otherwise)

- **Where the API lives:** `src/api/` as a sibling of `src/client/`, not inside it, because `client::api` already means "the HTTP route table". `client/` stays the transport.
- **Nested action encoding:** adjacently tagged (`{type:"onboarding", action:{type:"start"}}`), with a per-area `dispatch` helper in the TSX.
- **`Cx` borrows:** `State` splits its fields (`hosts`, `prefs`, `jobs`, `notices`, `effects`) from the feature being called, so no `Rc<RefCell>`; a feature that needs two features' data gets a plain value via an effect round trip.
- **Ledger location:** `<state dir>/discobox/created-boxes.json`, 0600 (Unix), one section per server identity, written on create success, pruned when a box is destroyed.
- **Settings window features:** the Settings window holds its own instance of `github` and `harness` feature state per window (they are windows on the same server data, not shared in-memory state), which is what it does today.

### Nested box and shell actions

`Action::Boxes { action: BoxesAction }` (confirm, archived section, start) and `Action::Shell { action: ShellAction }`
(pages, tabs, the panel, the sidebar's menus and links, review rows) replace sixteen flat variants. Unlike the
feature-owned `OnboardingAction`/`HarnessAction`, these two enums are defined beside `Action` in
`src/ui/psycho/model.rs`: their payloads (`BoxKey`, `SetupTarget`) are view types, and the features must not depend on
the views. `ShellAction` is tagged `what` because `Review` carries a field named `kind`; the others are tagged `kind`.
The handlers still sit in the view modules that apply them (`boxes.rs`, `shell.rs`, `panel.rs`, ...).

### The Settings window and `Cx`

The Settings window has its own state (`Settings`) and its own message type, so the main window's
`Cx<Msg>` doesn't fit it. Rather than making `Cx` generic over the window's message (every feature
would then carry a type parameter it doesn't use), the GitHub accounts, which both windows' pages
share, take an `Ax<M>`: the window's `Env` (computer, demo flag, the App form), its `Jobs<M>` and how to
wrap an `Update` as `M`. It is the only place those three travel together; the accounts' code
itself reaches the server through the same typed `Api` (`Project::api()`) as the main window's
features. The window's sync with the main window stays through `Prefs` and the snapshot types.
