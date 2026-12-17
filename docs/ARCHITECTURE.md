# Architecture

This describes the structure of discobox-ui and how the code got there. Sections 2 and 6 were the plan; §2 now reads as the design the code follows, and anything not built says so. It is written against the code at `proto/new-shell` (a9904bcf..HEAD, July–Dec 2026 state) and adjusted to what is actually in it. Nothing here changes behaviour: every step is a move or an interface change that keeps the test count, the snapshots and the user-visible copy as they are.

## 1. What was wrong at the start

The only boundaries are horizontal:

```
TSX view ──Action──▶ State ──Jobs<Msg>──▶ trait Client::perform(&Request) -> Vec<u8>
 (psycho/)           (app.rs)             (worker threads)         (api.rs | demo.rs)
                       ▲                         │
                       └──────── Msg ◀───────────┘
```

- `State` (`src/app.rs`, 4.9k lines) has ~49 `pub` fields and a flat `Msg` of 34 variants (plus ~100 more that feature modules add as `Update`s). A "feature" is an `impl State` block in `src/app/*.rs` that may read and write any field.
- `Action` (153 variants, generated into `psycho/model.ts`) is one flat enum routed by one large match. (Since split by area: §7.)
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
pub struct ApiError { /* private: the `ClientError` and a class */ }  // Refused (the server answered), Unconfirmed (no answer: a change may have been made), Unreadable
```

- Methods return typed values (`Vec<Sandbox>`, `Secret`, …) and `ApiError`. The error's class lets a feature tell a definite refusal (the server answered, with its status) from an unconfirmed outcome (no answer); several round-2 fixes depend on that distinction.
- `Request` building and `decode` live in `src/api/` (`boxes`, `approvals`, `secrets`, `harness`, `pools`, `usage`, `tools`, `read`, `destroy`) and in `src/client/` (the transport), nowhere else; `src/api/guard.rs` is the test that fails if another file builds one (one allowlisted: `desktop/workspace.rs` implements `Client`).
- `trait Client` stays the transport (`perform`, events, attach). `client::api` (the HTTP route table: `route`, `errors`) and `client::demo` (by family: `boxes`, `credentials`, `harnesses`, `pool`) stay as the two transports; the demo keeps implementing the same wire operations, so the typed layer is exercised unchanged in `--demo` and in tests.
- **Destructive methods** (`archive`, `purge`, `unarchive`, delete-box) are defined with `pub(in crate::api::destroy)` visibility, so only `api::destroy` can call them. See 2.4.

Migration: introduce the layer; move GitHub secrets and box operations first; move each other feature's calls when that feature is extracted. A feature that has moved never imports `Request`, `Operation` or `decode`.

### 2.2 Scoped jobs

```rust
pub struct Scope { pub host: HostId, pub generation: u64 }     // what a result was asked of
pub struct Attempts(u64);  // a feature's counter: begin() -> u64, cancel(), current(), accept(Scoped<T>)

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

**Effects** are the only way one feature asks another (or `State`) to do something. They are a closed enum owned by `State`: `Effect::SelectBox(BoxRef)`, `RefreshHost(host)`, `OpenPage(Page)`, `AttachTerminal(BoxRef)`, `BoxAction(BoxRef, action)` (refuses archive and purge), `Destroy(Destruction)`, `BoxMade{…}`, `LedgerRecord{…}`, `Github(Command)`, `OpenOnboarding(Step)`, … (the list is `cx::Effect`) `State` drains the outbox after the dispatch and applies the effects **in the order they were emitted** (FIFO). An effect may emit further effects; those queue behind the ones already waiting, and the chain is cut at a **depth of 8** (an effect emitted while applying an effect at depth 8 is dropped, logged through `diag`, and trips a `debug_assert!`). A test routes a deliberate cycle (`A` emits `B` emits `A` …) and asserts the cut, the order and the log. A feature that needs a *fact* about another feature reads it through `cx` (hosts) or through a `pub(crate)` accessor on that feature's type that returns a plain value; it never gets `&mut`.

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

`authorise` is the only way to an automatic removal, and it refuses a box the ledger does not hold for that reason's purpose (check, sign-in, onboarding). Every automatic reason is asked of the ledger. `Boxes::destroy` calls it for every target; the worker-thread removals (`remove_blocking`) take the `Authorised` it returned. The request itself is built in `src/api/destroy.rs` and nowhere else.

- **Input is an explicit `Vec<BoxRef>`.** No "all archived boxes", no tag or name matching inside `destroy`; callers resolve what to destroy and the plan is shown or logged.
- **Ledger.** Automatic destruction acts only on box ids this desktop recorded creating (a small file in the state directory: id, purpose, time), **keyed by server identity** (the host's peer id, else its address), not by host id: a renamed or re-added connection, or one pointed at another server, never inherits an old ledger's authority. A connection whose identity can't be established has no ledger and no automatic destruction. A tag value alone never authorises a purge (review L2/N8). Old-build leftovers are listed once in a notice (see UX-SPEC); a *Clean up* button that would go through the sheet is **not built yet**.
- **Enforced by a scan and by visibility**: only `src/api/destroy.rs` builds an archive or purge request (`other` serves the non-destructive box actions and refuses those two), and `Confirmed`'s constructors are `pub(super)`. `features/boxes/guard.rs` walks `src/` and fails if any other file builds one, with a non-literal action or in a test module's tail.
- Every call is logged through `diag` with its reason (never box contents).

### 2.5 The Settings window

The Settings window (`src/settings/`, `ui/psycho/settings/`) is a second window on the same features, not a parallel copy: the GitHub accounts and the credentials/harness catalog are the `github` and `harness` features, driven with the same `Api` and `Cx`. What is genuinely separate is *window state* (which tab, which computer is scoped, drafts). Its sync with the main window goes through `Prefs` and an explicit `settings::Snapshot` value, as now: the settings window gets a snapshot, patches go back through `cx.patch_prefs`, and the main window re-reads. That contract is documented on `Snapshot`.

**One source of truth for Apps and logins.** The two windows hold separate *view* state, but the Apps list lives in prefs and the logins live on the server; neither window caches an authoritative copy, and both re-read after any change (the Settings window already refreshes on a prefs change). The one thing that must not run twice is an in-flight flow (device flow, manifest creation, a reconnect). Both windows are in one process, so a process-wide `FlowLease` (`FlowLease` in `features/github/flows.rs`) is taken by `(server identity, App client id or manifest name)` when a flow starts and released when it ends or is dropped. A second window asking for the same key gets *Another window is already signing in with this app.* and starts nothing. A test starts the flow in one instance and asserts the other is refused, and that the lease is released on cancel, failure and drop.

## 3. Module map: who owns what

State a module owns is private to it.

| Module | Owns |
|---|---|
| `api/` | `Api`, `ApiError`, typed methods (`boxes`, `approvals`, `secrets`, `harness`, `pools`, `usage`, `tools`, `read`) and `api::destroy`, the only builder of archive and purge requests; `guard.rs` |
| `client/` | the transport: `Client`, the HTTP route table (`api/`), the offline `demo/`, attach, files |
| `data/` | what every read of the server shares: `Poll` (one resource's reads: running, next, connection, failures, refusal), `Every` (how often, by `Presence`), `REFUSED_SECONDS`; `layers.rs`, the layer rule (§8) |
| `jobs.rs`, `cx.rs` | `Jobs`, `Scope`, `Scoped<T>`; `Cx`, `View`, `Effect` |
| `app.rs` and `app/` | `State`, the composition root: `Msg`, the effect drain (`effects`), clocks and message routing (`run`), layout toggles (`layout`), and one `*_glue.rs` per feature, the only places a feature meets another's data |
| `ledger.rs` | the boxes this desktop made, keyed by server identity; the only authority for automatic destruction |
| `features/boxes/` | list actions, the confirmation sheet, `destroy` (with `Reason`, `Confirmed`, `authorise`), archive |
| `features/github/` | `accounts/{mod,manage,flow,update,secrets}`, `app/{mod,listener}` (Apps and the manifest listener), `access`, `flows` (`FlowLease`), `settings` |
| `features/onboarding/` | `computer`, `conversation`, `proposal`, `create`, `staging`, `prompts` |
| `features/harness/` | harness cards, `check/`, `signin/`, `configs` |
| `features/approvals/` | secret requests: `queue`, `item`, `inline`, `review`, `flow`; `describe` says what a request is in words, and every surface draws it and checks an answer from that |
| `features/shell/`, `home/`, `managers/`, `sidebar/`, `selection/`, `details/`, `chooser/`, `window/` | the new shell's pages, tabs, panel and what each shows; private fields, readers on `&View`, writers on `&mut Cx`. Selection is its own feature because sidebar clicks, details, terminals, onboarding and host loss all move it |
| `features/hosts/` | the computers, their connections and polling (`connect`, `answers`, `model`) |
| `features/{services,terminals,shells,files,box_editor,new_box,pool_resources,audit_tools,usage,notifications}/`, and `focus.rs` (the focus-mode flag and what takes the keyboard) | their own session state |
| `settings/`, `settings_catalog.rs` | the Settings window's state, windows and editor; `Snapshot` shared with the main window |
| `prefs.rs`, `diag.rs`, `net/` | preferences, diagnostics, transport and identity |
| `ui/psycho/*` | views and their typed models; no state. `home/`, `settings/` are split by responsibility; `host.rs` and `sources.rs` run the scripts, and `action.rs` names the areas each window takes actions for |
| `main.rs`, `scenes/`, `menus.rs`, `startup.rs` | args, the `--snap` scenes, menus, window bootstrap |

## 4. Rules

1. **State is private.** Fields of a feature are private. Other code reads through `pub(crate)` accessors returning plain values, or through the feature's `model()`.
2. **Talk through effects.** A feature never calls into another feature. It emits an `Effect`; `State` routes it. The `Effect` enum is the list of cross-feature couplings, and is reviewed as such.
3. **Network only through `Api`, only on a job.** Never on the UI thread. A feature never builds a `Request` or calls `decode`.
4. **Stale answers have one owner each.** The dispatcher drops by host generation; the feature drops by attempt. A message that arrives without a `Scope` is a message with no host (ticks, prefs).
5. **Destruction only through `boxes::destroy`.** See 2.4.
6. **Visibility never widens to make a move compile.** If it must, the boundary is in the wrong place. Prefer `pub(super)`/`pub(crate)`.
7. **Views stay pure.** TSX gets a typed model and asks for changes only through its window's root action (`Action`, `SettingsAction`), one enum per area (§7).
8. **Platform-aware.** `cfg(unix)` for file modes, no hard-coded `/` paths outside remote-box paths; Windows CI is part of the gate.
9. **Files:** aim under ~500 lines; over ~800 needs a reason in the commit message. Tests live next to their code (`#[cfg(test)] mod tests` in the module) or in the feature's `tests/` directory; no shared grab-bag test file.
10. **No privileged demo.** `--demo` runs the same code with a different transport; mutations in tests use the demo client or a recording client.

## 5. How to add a feature

1. Create `src/features/<name>/mod.rs` with `struct <Name>` (private fields), `<Name>Msg`, `<Name>Action`, `<Name>Model`.
2. Implement `update`, `act`, `model` (and `tick` if needed). Take what you need from `Cx`; if it isn't there, ask for an accessor or an effect rather than reaching into `State`.
3. Put server calls in `api/<area>.rs` as typed methods; call them from a `jobs.spawn_scoped`, deliver a `Scoped<…>` result as your `Msg`.
4. Add the field to `State`, the arm to `Msg`/`Action` and to the two routing matches, the sender to `psycho/send.ts`, the model to `psycho/<view>.rs`, and the TSX. Adding an action to an existing area, or a view, is in [PSYCHOSCRIPT.md](PSYCHOSCRIPT.md#adding-an-action).
5. Tests: unit-test `update`/`act` with a demo `State` and inline jobs (as `app.rs`'s tests do today); add a `--snap` scene for a new screen; add a test for each stale-answer path (a result with an old generation, a superseded attempt).
6. If it can destroy a box, it does so only by emitting `Effect::Destroy` with a plan, and its case is added to `Reason` (reviewed) or goes through the sheet.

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
- **Nested action encoding:** `{type:"onboarding", action:{op:"start"}}`. The root tag is `type` and every area's is `op`; the TSX sends through a typed sender per area (`psycho/send.ts`).
- **`Cx` borrows:** `State` splits its fields (`hosts`, `prefs`, `jobs`, `notices`, `effects`) from the feature being called, so no `Rc<RefCell>`; a feature that needs two features' data gets a plain value via an effect round trip.
- **Ledger location:** `<state dir>/discobox/created-boxes.json`, 0600 (Unix), one section per server identity, written on create success, pruned when a box is destroyed.
- **Settings window features:** the Settings window holds its own instance of `github` and `harness` feature state per window (they are windows on the same server data, not shared in-memory state), which is what it does today.

### Actions by area

An area's action enum sits beside its model and the `apply` that matches every variant: in the feature when the
feature handles it (`OnboardingAction`, `GithubAction`, `IdentityAction`), and in the view's module when its payloads are
view types such as `BoxKey` or `SetupTarget`, because features must not depend on the views (`BoxesAction` in `boxes.rs`,
`ShellAction` in `shell.rs`). `src/ui/psycho/action.rs` only names the areas. Each window has its own root: `Action` runs
against `State`, `SettingsAction` against `Settings`, and neither decodes the other's. `ts-rs`
writes each area's types to its own `psycho/model/<area>.ts`. So an action added to one area touches only that area's files.

### The Settings window and `Cx`

The Settings window has its own state (`Settings`) and its own message type, so the main window's
`Cx<Msg>` doesn't fit it. Rather than making `Cx` generic over the window's message (every feature
would then carry a type parameter it doesn't use), the GitHub accounts, which both windows' pages
share, take an `Ax<M>`: the window's `Env` (computer, demo flag, the App form), its `Jobs<M>` and how to
wrap an `Update` as `M`. It is the only place those three travel together; the accounts' code
itself reaches the server through the same typed `Api` (`Project::api()`) as the main window's
features. The window's sync with the main window stays through `Prefs` and the snapshot types.

## 8. Layers

Three layers, each using only the one below it:

| Layer | Code | Does | Never |
|---|---|---|---|
| **Data** | `src/client/` (the transports: HTTP, demo), `src/api/` (typed calls), `src/data/` (what reads share) | Talks to the server, or to the demo, and nothing else | Names a feature, a view or `State` |
| **Domain** | `src/features/*`, `src/app/` | Holds state, rules, jobs and generations; reads and writes through the data layer, on a job | Names a view |
| **Presentation** | `src/ui/**` (models and Rust views), `psycho/**` (TSX) | Reads feature state, builds models, sends actions | Calls the client or the API |

**Keeping a resource fresh.** A feature that reads something again and again keeps one `data::Poll` per
thing it reads and an `Every` for its cadence. `Poll` says whether a read runs and when the next is due,
which connection (generation) it belongs to so a stale answer is dropped, how many failed in a row, and
whether the server refused this sign-in (`ClientError::refused`: 401, 403, or a refused sign-in), after
which the read waits `REFUSED_SECONDS` (five minutes; manager folders, two). The feature keeps what it
reads, what makes a read due sooner (a reread, an inventory change, a chosen report) and whether Manual
refresh or a pause switches it off. Usage, harness configurations and sign-ins, requests and manager
folders read this way; a new read (a manager's conversation, its questions) starts here.

**One reading of an error status.** `ClientError::from_status` (and `answered`, which takes the
server's reason from the body) is the only place a status becomes an error kind: 401 and 403 are
`Unauthorized`, 502–504 `Transport` (recovery retries), anything else `Other`. A terminal connection
also retries other 5xx answers, and says so with `retry_server_errors`.

**The rule, as a test.** `src/data/layers.rs` reads every `crate::` path in `src/` (in `use` lines,
groups and code): `src/ui/**` may not name `crate::client` or `crate::api`; `src/features/**` may not
name `crate::ui`; `src/client/`, `src/api/` and `src/data/` may not name `crate::features`, `crate::ui`
or `crate::app`. The files that broke it when it was written are listed in the test. **That list may
only shrink**: the test fails when a listed file keeps the rule (take it off) and when an unlisted one
breaks it (move the code instead).

**Recordings instead of a server.** `client::replay` serves recorded, scrubbed exchanges from
`tests/fixtures/act6/<area>/` (how they were made: that folder's README): `harness-hooks` as pages and
`/wait` as the next answer after a point, both in the server's true order (`resumeAfter`), never by
`createdAt` and `id`; `/input` as its recorded answers in turn; and `watch` as frames made from the
records, which `client::loopback::serve_stream` plays to the real client in tests. The demo serves the
same recordings, so `--demo`, the scenes and CI show what a real agent sent.
