//! The app's state and what changes it. Views read this; handlers and landed jobs write it.
//! Nothing here draws, so it is tested without a window.
//!
//! The app knows several computers (hosts): the one the CLI would talk to, the CLI's other
//! saved servers, and the connections saved in Settings. Each connects, polls and recovers on its
//! own; the sidebar shows one of them or all of them (the scope).

mod approvals_glue;
pub mod audit_tools;
mod box_selection;
mod boxes_glue;
pub mod editor;
mod harness_glue;
mod home_glue;
mod managers_glue;
pub mod new_box;
mod onboard;
mod shell_glue;
pub mod shells;
pub mod task_rail;
pub(crate) mod terminal;

use crate::client::{ClientError, ErrorKind, Operation, Request, SharedClient, decode};
use crate::features::onboarding;
use crate::jobs::{Jobs, Scope};
pub mod pool_resources;
use crate::keys::{AppShortcuts, CommandBindings, Leader};
use crate::model::{Exec, ExecList, Lifecycle, Sandbox, SandboxList, Screen};
use crate::prefs::{Grouping, Prefs};
use crate::work::{self, WorkState};
use rune::TextEdit;
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

/// Recovery waits between attempts after a transport failure (§5.4), before jitter.
const BACKOFF: [f64; 5] = [2.0, 4.0, 8.0, 16.0, 30.0];
const MAX_FAILURES: u32 = 20;
/// A selected scope re-reads an inventory older than this.
const STALE_SECONDS: f64 = 5.0;
/// A read the server refused for this sign-in is asked again after this long.
const REFUSED_SECONDS: f64 = 300.0;
/// How long a box's first terminal read may take before the pane says so and offers Retry.
/// How long a just-started box is read often for its harness, and how often.
const BOOT_WINDOW: f64 = 90.0;
const BOOT_POLL: f64 = 2.0;
const EXECS_TIMEOUT: f64 = 20.0;
/// Preferences are written this long after the last change.
const SAVE_DELAY: f64 = 0.6;

#[derive(Clone, Debug, PartialEq)]
pub enum Connection {
    Connecting,
    Connected,
    /// A transport failure; recovery retries on its own at `retry_at` (infinite while a retry
    /// is in flight).
    Recovering {
        error: String,
        retry_at: f64,
    },
    /// A failure recovery won't retry (refused, certificate, protocol): it needs the person.
    NeedsAction(String),
    /// The person disconnected this computer.
    Disconnected,
}

impl Connection {
    pub fn is_connected(&self) -> bool {
        matches!(self, Connection::Connected)
    }

    /// The connection badge's text (§2.17).
    pub fn badge(&self, demo: bool) -> &'static str {
        match self {
            Connection::Connected if demo => "Demo",
            Connection::Connected => "Connected",
            Connection::Connecting => "Connecting…",
            Connection::Recovering { retry_at, .. } if retry_at.is_infinite() => "Retrying…",
            Connection::Recovering { .. } => "Reconnecting…",
            Connection::NeedsAction(_) => "Connection issue",
            Connection::Disconnected => "Disconnected",
        }
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Connection::Recovering { error, .. } | Connection::NeedsAction(error) => Some(error),
            _ => None,
        }
    }
}

/// How present the window is, which sets how often hosts are polled (§5.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    #[default]
    Focused,
    Visible,
    Hidden,
}

/// The sidebar's two views.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SidebarMode {
    /// Work grouped by orchestrator and issue (the work inbox).
    #[default]
    Inbox,
    Boxes,
}

/// The inbox's state filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InboxFilter {
    #[default]
    All,
    NeedsYou,
    Working,
    Running,
    Stopped,
}

impl InboxFilter {
    pub const ALL: [InboxFilter; 5] =
        [InboxFilter::All, InboxFilter::NeedsYou, InboxFilter::Working, InboxFilter::Running, InboxFilter::Stopped];

    pub fn title(self) -> &'static str {
        match self {
            InboxFilter::All => "All",
            InboxFilter::NeedsYou => "Needs you",
            InboxFilter::Working => "Working",
            InboxFilter::Running => "Running",
            InboxFilter::Stopped => "Stopped",
        }
    }

    pub fn admits(self, state: WorkState) -> bool {
        match self {
            InboxFilter::All => true,
            InboxFilter::NeedsYou => state == WorkState::NeedsYou,
            InboxFilter::Working => state == WorkState::Working,
            InboxFilter::Running => matches!(state, WorkState::Working | WorkState::Ready | WorkState::Running),
            InboxFilter::Stopped => state == WorkState::Stopped,
        }
    }
}

/// Which boxes the Boxes view lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActivityFilter {
    #[default]
    All,
    Running,
    NeedsAttention,
    Archived,
}

impl ActivityFilter {
    pub const ALL: [ActivityFilter; 4] =
        [ActivityFilter::All, ActivityFilter::Running, ActivityFilter::NeedsAttention, ActivityFilter::Archived];

    pub fn title(self) -> &'static str {
        match self {
            ActivityFilter::All => "All",
            ActivityFilter::Running => "Running",
            ActivityFilter::NeedsAttention => "Attention",
            ActivityFilter::Archived => "Archived",
        }
    }

    pub fn admits(self, b: &Sandbox) -> bool {
        match self {
            ActivityFilter::All => !b.is_archived(),
            ActivityFilter::Running => b.is_running(),
            ActivityFilter::NeedsAttention => !b.is_archived() && b.needs_attention(),
            ActivityFilter::Archived => b.is_archived(),
        }
    }
}

/// A box on a computer: box ids are only unique per server.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BoxRef {
    pub host: String,
    pub id: String,
}

impl BoxRef {
    pub fn new(host: &str, id: &str) -> BoxRef {
        BoxRef { host: host.to_string(), id: id.to_string() }
    }
}

/// One computer the app talks to.
pub struct Host {
    pub id: String,
    pub name: String,
    /// The canonical address (`unix:///…`, `discobox://d1-…`, `https://…`).
    pub address: String,
    pub local: bool,
    pub client: SharedClient,
    pub connection: Connection,
    /// The error that put the connection in trouble, for Diagnostics: which step failed.
    pub failure: Option<ClientError>,
    pub project_id: Option<String>,
    pub boxes: Vec<Sandbox>,
    pub loaded: bool,
    /// How the host's client was configured (address, relays, direct-only); a change to it in
    /// Settings replaces the client.
    pub config: String,
    pub editor_server: Option<crate::editor::Server>,
    pub(crate) generation: u64,
    pub reads: crate::read_counts::ReadCounts,
    refreshing: bool,
    events: crate::event_inventory::EventInventory,
    created_during_refresh: Vec<Sandbox>,
    next_refresh: f64,
    last_read: f64,
    failures: u32,
    pub notifications: crate::notifications::HostNotices,
}

impl Host {
    /// Which step of connecting failed, the route tried and the error, to read or send back.
    pub fn diagnosis(&self) -> Option<String> {
        self.failure.as_ref().map(|e| crate::net::diagnosis::report(&self.address, e))
    }

    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        address: impl Into<String>,
        local: bool,
        client: SharedClient,
    ) -> Host {
        Host {
            id: id.into(),
            name: name.into(),
            address: address.into(),
            local,
            client,
            connection: Connection::Connecting,
            failure: None,
            project_id: None,
            boxes: Vec::new(),
            loaded: false,
            config: String::new(),
            editor_server: None,
            generation: 0,
            reads: Default::default(),
            refreshing: false,
            events: Default::default(),
            created_during_refresh: Vec::new(),
            next_refresh: 0.0,
            last_read: f64::NEG_INFINITY,
            failures: 0,
            notifications: Default::default(),
        }
    }

    pub fn is_demo(&self) -> bool {
        self.client.is_demo()
    }

    pub fn find(&self, id: &str) -> Option<&Sandbox> {
        self.boxes.iter().find(|b| b.id == id)
    }

    /// Seconds until the next retry, for the banner's countdown.
    pub fn retry_in(&self, now: f64) -> Option<u64> {
        match &self.connection {
            Connection::Recovering { retry_at, .. } if retry_at.is_finite() => {
                Some((retry_at - now).max(0.0).ceil() as u64)
            }
            _ => None,
        }
    }
}

/// The selected box's terminals and the screen of the one shown. Screens are read with
/// `/screen`, which never attaches, resizes, wakes a box or counts as activity.
pub struct Details {
    pub previews: std::collections::HashMap<String, shells::Preview>,
    pub(crate) generation: u64,
    pub target: BoxRef,
    pub execs: Vec<Exec>,
    pub loaded: bool,
    pub error: Option<String>,
    /// The server refused the read: who is asking isn't allowed, so asking again won't help.
    pub error_refused: bool,
    /// The terminal shown (a concrete exec id).
    pub exec: Option<String>,
    pub screen: Option<Screen>,
    pub screen_error: Option<String>,
    running: bool,
    loading_execs: bool,
    /// When the read in flight began.
    reading_since: f64,
    exec_revision: u64,
    loading_screen: bool,
    next_execs: f64,
    next_screen: f64,
    /// A box just started is still booting until then: its terminal list is read again soon,
    /// not at the idle cadence, until the harness shows as running.
    booting_until: f64,
}

impl Details {
    pub fn demo_exec_snapshot(&self, execs: Vec<Exec>) -> Msg {
        Msg::Execs {
            target: self.target.clone(),
            generation: self.generation,
            revision: self.exec_revision,
            result: Ok(ExecList { execs, observed_at: None }),
        }
    }

    pub fn is_saved_screen(screen: &Screen, exec: Option<&Exec>) -> bool {
        screen.exited || screen.observed_at.is_some() || exec.is_some_and(|exec| !exec.is_running())
    }

    fn new(target: BoxRef, generation: u64, running: bool) -> Details {
        Details {
            target,
            generation,
            previews: Default::default(),
            execs: Vec::new(),
            loaded: false,
            error: None,
            error_refused: false,
            exec: None,
            screen: None,
            screen_error: None,
            running,
            loading_execs: false,
            reading_since: 0.0,
            exec_revision: 0,
            loading_screen: false,
            next_execs: 0.0,
            booting_until: 0.0,
            next_screen: f64::INFINITY,
        }
    }

    /// The terminal tabs: the agent first, then shells.
    pub fn terminals(&self) -> Vec<&Exec> {
        let mut v: Vec<&Exec> = self.execs.iter().filter(|e| e.id != "primary" && e.is_harness() && e.tty).collect();
        v.sort_by_key(|e| !e.primary);
        v.extend(self.execs.iter().filter(|e| e.is_shell()));
        v
    }

    pub fn agent(&self) -> Option<&Exec> {
        self.execs.iter().filter(|e| e.id != "primary" && e.is_harness() && e.tty).min_by_key(|e| !e.primary)
    }

    pub fn shown(&self) -> Option<&Exec> {
        let id = self.exec.as_ref()?;
        self.execs.iter().find(|e| &e.id == id)
    }
}

#[derive(Deserialize)]
struct Project {
    id: String,
}

/// What a job for one connection of a computer brings back (see `Msg::Host`).
pub enum HostMsg {
    Project(Result<String, ClientError>),
    Boxes(Result<Vec<Sandbox>, ClientError>),
    Events(crate::client::events::Update),
    /// The server's GitHub credentials, for naming the one a request would use on Home.
    HomeSecrets(Vec<crate::features::home::Credential>),
}

pub enum Msg {
    /// An answer for the GitHub feature; the dispatcher drops it once its connection is replaced.
    Github(crate::features::github::GithubMsg),
    NewBox(new_box::Update),
    SourceDelivered {
        target: BoxRef,
        generation: u64,
        result: Result<(), ClientError>,
    },
    Notifications(Box<crate::notifications::Reply>),
    Shell(shells::Update),
    ReadFinished {
        host: String,
        generation: u64,
        scheduled: bool,
        message: Box<Msg>,
    },
    Task(Box<task_rail::Update>),
    Editor(Box<editor::Update>),
    Extra(audit_tools::Update),
    Services {
        slot: crate::services::Slot,
        epoch: u64,
        update: crate::services::Update,
    },
    Approvals(Box<crate::features::approvals::ApprovalsMsg>),
    Files {
        identity: crate::files::Identity,
        sequence: u64,
        update: crate::files::FilesUpdate,
    },
    Usage(crate::usage::Reply),
    Harness(Box<crate::features::harness::HarnessMsg>),
    Managers(Box<crate::features::managers::ManagersMsg>),
    Onboarding(Box<onboarding::OnboardingMsg>),
    /// An answer for one connection of one computer; dropped, in one place, once that connection
    /// has been replaced.
    Host(Scope, HostMsg),
    PoolResources(pool_resources::Target, pool_resources::Reply),
    Boxes(Box<crate::features::boxes::BoxesMsg>),
    Execs {
        target: BoxRef,
        generation: u64,
        revision: u64,
        result: Result<ExecList, ClientError>,
    },
    Screen {
        target: BoxRef,
        generation: u64,
        exec: String,
        result: Result<Screen, ClientError>,
    },
    Terminal {
        scope: terminal::Scope,
        event: crate::client::attach::Event,
    },
}

/// The box chooser (⌘K, §2.4) while it is open.
#[derive(Default)]
pub struct Chooser {
    pub query: TextEdit,
    /// One computer's boxes, or every connected computer's.
    pub scope: Option<String>,
    pub selected: Option<BoxRef>,
}

/// One row of the chooser, in its group.
pub struct ChooserRow<'a> {
    pub group: String,
    pub rank: u8,
    pub host: &'a Host,
    pub b: &'a Sandbox,
}

struct SearchIndex {
    revision: u64,
    entries: Vec<IndexedBox>,
}

struct IndexedBox {
    target: BoxRef,
    host: usize,
    sandbox: usize,
    fields: Vec<String>,
}

struct WorkCache {
    revision: (u64, u64, u64),
    scope: Option<String>,
    families: Rc<[Rc<work::Family>]>,
}

pub struct State {
    /// The views written in TSX (`psycho/`) and the script that draws them.
    pub psycho: crate::ui::psycho::PsychoUi,
    /// The managers shell (docs/design/new-shell), behind `shellLayout`.
    pub shell: crate::features::shell::Shell,
    /// How a new manager gets GitHub (the onboarding choice).
    pub github: crate::features::github::Github,
    /// The conversation that makes a manager (Getting started).
    pub onboarding: onboarding::Onboarding,
    /// Harness checks and sign-in.
    pub harness: crate::features::harness::Harness,
    pub pool_resources: Option<pool_resources::Resources>,
    pub hosts: Vec<Host>,
    inventory_revision: u64,
    activity_revision: u64,
    report_deadline: Cell<Option<(u64, f64)>>,
    work_cache: RefCell<Option<WorkCache>>,
    search_index: RefCell<Option<SearchIndex>>,
    pub prefs: Prefs,
    /// Where preferences are saved; None keeps them in memory.
    pub prefs_path: Option<PathBuf>,
    /// The boxes this desktop made: only these are ever removed on its own say-so.
    pub(crate) ledger: crate::ledger::Ledger,
    pub shortcuts: AppShortcuts,
    pub bindings: CommandBindings,
    pub leader: Leader,
    pub presence: Presence,
    window_focused: bool,
    pub selected: Option<BoxRef>,
    /// The selection allowed to attach after a direct pick or a successful Start.
    pub(crate) live_selection: Option<BoxRef>,
    /// The reconnect countdowns last reported as a change, so an unchanged second isn't one.
    countdown_shown: Vec<(String, u64)>,
    pub details: Option<Details>,
    pub task_rail: task_rail::TaskRail,
    terminal: Option<terminal::Pane>,
    terminal_cache: Vec<terminal::Pane>,
    task_terminal: Option<terminal::Pane>,
    pub live_terminals: bool,
    /// The id of the box this app runs in, if it runs in one: the server won't let a box open itself.
    pub own_box: Option<String>,
    pub previous_terminal_open: Option<terminal::Slot>,
    pub editor: editor::EditorState,
    pub extras: audit_tools::WorkspaceExtras,
    pub services: crate::services::Session,
    pub task_services: crate::services::Session,
    pub shell_dialog: Option<shells::ShellDialog>,
    shell_layouts: std::collections::HashMap<BoxRef, shells::ShellLayout>,
    shell_operations: std::collections::HashMap<BoxRef, u64>,
    pub approvals: crate::features::approvals::Approvals,
    pub files: crate::files::Browser,
    pub usage: crate::usage::Usage,
    pub desktops: crate::desktop::workspace::Desktops,
    pub search: TextEdit,
    pub filter: ActivityFilter,
    pub sidebar_mode: SidebarMode,
    pub inbox_filter: InboxFilter,
    /// Inbox sections folded shut; Stopped starts folded.
    pub inbox_collapsed: Vec<WorkState>,
    /// Tag selectors (`key` or `key=value`) and whether a box must match all of them.
    pub tag_filters: Vec<String>,
    pub tag_match_all: bool,
    pub sidebar_width: f32,
    /// A one-line notice under the toolbar: what the last command did or why it failed.
    pub notice: Option<(String, bool)>,
    /// Where the notice was first seen: moving to another page or box lets it go.
    notice_seen: Option<(String, (crate::features::shell::Page, Option<BoxRef>))>,
    pub boxes: crate::features::boxes::Boxes,
    pub home: crate::features::home::Home,
    /// What each manager left in its own box (reports and wakes), by computer and box.
    managers: crate::features::managers::Managers,
    /// Boxes created with a repository, while the server takes their source, and why one failed.
    pub source_deliveries: std::collections::HashMap<BoxRef, new_box::SourceDelivery>,
    pub box_selection: Vec<BoxRef>,
    box_selection_anchor: Option<BoxRef>,
    pub jobs: Jobs<Msg>,
    pub reachability: Option<crate::net::reachability::Reachability>,
    pub notification_worker: Option<crate::notifications::NativeWorker>,
    pub now: f64,
    /// The window title last set, so it's set only when it changes.
    pub title: String,
    /// What the Settings window was last sent, so it's sent only what changed.
    pub settings_sent: Option<crate::settings::Snapshot>,
    settings_connect: Option<(String, u64)>,
    settings_boxes_ready: bool,
    pub chooser: Option<Chooser>,
    /// The Commands sheet (Workspace Help, §3.4) is showing.
    pub commands_open: bool,
    /// The `--snap` scene that lays out every light and icon (`ui/kit.rs`); nothing else sets it.
    pub snap_kit: bool,
    /// An open pop-up menu drawn in the window where the platform has no native ones (Linux).
    pub popup: Option<rune::PopupMenuRequest>,
    pub new_box: Option<new_box::NewBox>,
    new_box_ticket: u64,
    pub(crate) save_at: Option<f64>,
    /// What features asked others to do (`cx::Effect`), applied in order by `drain_effects`.
    pub(crate) effects: crate::cx::Effects,
    /// The round of effects being applied: effects asked for meanwhile are one deeper.
    pub(crate) effect_depth: usize,
    /// A feature changed the preferences through its `Cx`; they are saved after the call.
    pub(crate) prefs_patched: bool,
    #[cfg(test)]
    cycles_applied: usize,
}

impl State {
    pub fn new(hosts: Vec<Host>, prefs: Prefs) -> State {
        let shortcuts = prefs.shortcuts();
        let bindings = prefs.bindings();
        let mut s = State {
            psycho: crate::ui::psycho::PsychoUi::start(),
            shell: Default::default(),
            github: Default::default(),
            onboarding: Default::default(),
            harness: Default::default(),
            hosts,
            inventory_revision: 0,
            activity_revision: 0,
            report_deadline: Cell::new(None),
            work_cache: Default::default(),
            search_index: Default::default(),
            prefs,
            prefs_path: None,
            ledger: crate::ledger::Ledger::default(),
            shortcuts,
            bindings,
            leader: Leader::default(),
            presence: Presence::Focused,
            window_focused: true,
            selected: None,
            live_selection: None,
            countdown_shown: Vec::new(),
            details: None,
            task_rail: Default::default(),
            editor: Default::default(),
            extras: Default::default(),
            approvals: crate::features::approvals::Approvals::default(),
            usage: crate::usage::Usage::default(),
            terminal: None,
            terminal_cache: Vec::new(),
            task_terminal: None,
            live_terminals: false,
            own_box: crate::hosts::own_box_id().map(str::to_owned),
            previous_terminal_open: None,
            services: crate::services::Session::default(),
            task_services: crate::services::Session::default(),
            shell_dialog: None,
            shell_layouts: Default::default(),
            shell_operations: Default::default(),
            files: crate::files::Browser::default(),
            desktops: crate::desktop::workspace::Desktops::default(),
            search: TextEdit::new(""),
            filter: ActivityFilter::All,
            sidebar_mode: SidebarMode::Inbox,
            inbox_filter: InboxFilter::All,
            inbox_collapsed: vec![WorkState::Stopped],
            tag_filters: Vec::new(),
            tag_match_all: true,
            sidebar_width: 282.0,
            notice: None,
            notice_seen: None,
            boxes: Default::default(),
            home: Default::default(),
            managers: Default::default(),
            source_deliveries: std::collections::HashMap::new(),
            box_selection: Vec::new(),
            box_selection_anchor: None,
            jobs: Jobs::new(),
            reachability: None,
            notification_worker: None,
            pool_resources: None,
            now: 0.0,
            title: String::new(),
            settings_sent: None,
            settings_connect: None,
            settings_boxes_ready: false,
            chooser: None,
            commands_open: false,
            snap_kit: false,
            popup: None,
            new_box: None,
            new_box_ticket: 0,
            save_at: None,
            effects: Default::default(),
            effect_depth: 0,
            prefs_patched: false,
            #[cfg(test)]
            cycles_applied: 0,
        };
        // A scope naming a computer that is gone shows them all.
        if s.prefs.scope.as_ref().is_some_and(|id| s.host(id).is_none()) {
            s.prefs.scope = None;
        }
        s.boxes.set_archived_open(s.prefs.shell_archived_open);
        s
    }

    pub fn host(&self, id: &str) -> Option<&Host> {
        self.hosts.iter().find(|h| h.id == id)
    }

    pub(crate) fn host_mut(&mut self, id: &str) -> Option<&mut Host> {
        self.hosts.iter_mut().find(|h| h.id == id)
    }

    pub(crate) fn edit_host_inventory(&mut self, id: &str) -> Option<&mut Host> {
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        self.host_mut(id)
    }

    pub fn is_demo(&self) -> bool {
        self.hosts.iter().any(Host::is_demo)
    }

    /// The hosts the sidebar shows: the scoped one, or all.
    pub fn scoped_hosts(&self) -> impl Iterator<Item = &Host> {
        crate::cx::scoped_hosts(&self.hosts, &self.prefs)
    }

    /// What a feature may read of the app.
    pub fn view(&self) -> crate::cx::View<'_> {
        crate::cx::View {
            now: self.now,
            hosts: &self.hosts,
            prefs: &self.prefs,
            shell: Some(&self.shell),
            files_visible: self.files.visible,
            approvals: Some(&self.approvals),
            selected: self.selected.as_ref(),
            presence: self.presence,
            ledger: &self.ledger,
            harness: Some(&self.harness),
        }
    }

    pub fn inventory_view_revision(&self) -> (u64, u64, u64) {
        (self.inventory_revision, self.approvals.revision(), self.activity_revision)
    }

    pub fn work_families(&self) -> Rc<[Rc<work::Family>]> {
        let revision = self.inventory_view_revision();
        let mut cache = self.work_cache.borrow_mut();
        if let Some(cached) = cache.as_ref().filter(|c| c.revision == revision && c.scope == self.prefs.scope) {
            return cached.families.clone();
        }
        let now = crate::activity::now();
        let mut items = Vec::new();
        for h in self.scoped_hosts() {
            let reachable = h.connection.is_connected();
            let host: Rc<str> = h.id.as_str().into();
            let computer: Rc<str> = h.name.as_str().into();
            for b in &h.boxes {
                items.push(Rc::new(work::Item {
                    host: host.clone(),
                    computer: computer.clone(),
                    b: b.clone(),
                    activity: Some(self.approvals.box_activity(&h.id, b, reachable, now)),
                    power: crate::activity::Power::of(b, reachable, now),
                }));
            }
        }
        let families: Rc<[_]> = work::families(&items).into_iter().map(Rc::new).collect();
        *cache = Some(WorkCache { revision, scope: self.prefs.scope.clone(), families: families.clone() });
        families
    }

    /// Activity indicators age out even when the inventory itself stays unchanged.
    fn report_wake(&self) -> Option<f64> {
        let expires = match self.report_deadline.get() {
            Some((revision, at)) if revision == self.inventory_revision => at,
            _ => {
                let now = crate::activity::now();
                let at = self
                    .hosts
                    .iter()
                    .filter(|h| h.connection.is_connected())
                    .flat_map(|h| &h.boxes)
                    .map(|b| crate::activity::next_report_boundary(b, now))
                    .fold(f64::INFINITY, f64::min);
                self.report_deadline.set(Some((self.inventory_revision, at)));
                at
            }
        };
        expires.is_finite().then(|| self.now + (expires - crate::activity::now()).max(0.0))
    }

    pub fn box_indicator(&self, h: &Host, b: &Sandbox) -> crate::model::Indicator {
        let now = crate::activity::now();
        let reachable = h.connection.is_connected();
        let power = crate::activity::Power::of(b, reachable, now);
        let activity = self.approvals.box_activity(&h.id, b, reachable, now);
        crate::model::Indicator::of(b, &activity, reachable, &power)
    }

    /// The families the inbox lists, after search and the state filter.
    pub fn inbox_families(&self) -> Vec<Rc<work::Family>> {
        let query = &self.search.text;
        self.work_families()
            .iter()
            .filter(|f| self.inbox_filter.admits(f.state()))
            .filter(|f| f.work.iter().any(|w| w.boxes.iter().any(|b| b.b.matches_search(query))))
            .cloned()
            .collect()
    }

    /// The family the selected box belongs to, if any.
    pub fn selected_family(&self) -> Option<Rc<work::Family>> {
        let r = self.selected.as_ref()?;
        self.work_families().iter().find(|f| f.contains(&r.host, &r.id)).cloned()
    }

    pub fn toggle_inbox_section(&mut self, state: WorkState) {
        if let Some(i) = self.inbox_collapsed.iter().position(|s| *s == state) {
            self.inbox_collapsed.remove(i);
        } else {
            self.inbox_collapsed.push(state);
        }
    }

    /// Open a lead from the inbox: its agent, with the inspector closed (`OrchestratorInboxView.open`).
    pub fn open_lead(&mut self, target: BoxRef) {
        self.show_lead(target, true);
    }

    fn show_lead(&mut self, target: BoxRef, interactive: bool) {
        self.restore_agent_layout();
        if self.inspector_shown() {
            self.toggle_inspector();
        }
        self.task_rail.surface = task_rail::Surface::Tasks;
        self.set_selection(target, interactive);
        self.request_agent_focus();
    }

    /// The host the person works on: the selected box's, else the scoped one, else the first.
    pub fn active_host(&self) -> Option<&Host> {
        self.selected
            .as_ref()
            .and_then(|r| self.host(&r.host))
            .or_else(|| self.prefs.scope.as_ref().and_then(|s| self.host(s)))
            .or_else(|| self.hosts.first())
    }

    pub fn loaded(&self) -> bool {
        self.scoped_hosts().any(|h| h.loaded)
    }

    // ---- preferences ---------------------------------------------------------------------

    /// Settles what a feature asked of its `Cx`: saves patched preferences, then applies the
    /// effects it (and any it caused) asked for, oldest first, to a depth of `cx::DEPTH_LIMIT`.
    pub(crate) fn settle(&mut self) {
        if std::mem::take(&mut self.prefs_patched) {
            self.prefs_changed();
        }
        while let Some((depth, effect)) = self.effects.next() {
            self.effect_depth = depth;
            self.apply_effect(effect);
        }
        self.effect_depth = 0;
        let dropped = self.effects.take_dropped();
        if dropped > 0 {
            crate::diag::log("effects", format!("{dropped} effects dropped past the depth limit"));
        }
    }

    fn apply_effect(&mut self, effect: crate::cx::Effect) {
        use crate::cx::Effect;
        match effect {
            Effect::RefreshHost(id) => self.refresh_host(&id),
            Effect::SelectBox(target) => self.select(target),
            Effect::OpenPage(page) => self.shell.set_page(page),
            Effect::NewestReport { target, newest } => {
                let newest = newest.as_ref().map(|(path, title)| (path.as_str(), title.as_str()));
                self.observe_home_report(&target, newest, crate::activity::now());
            }
            Effect::ToggleFiles => self.toggle_files(),
            Effect::FocusAgent => self.request_agent_focus(),
            Effect::Deselect => {
                self.selected = None;
                self.live_selection = None;
            }
            Effect::AttachTerminal(target) => {
                self.live_selection = Some(target);
                self.task_rail.focus_terminal = true;
            }
            // Archive and purge are not asked for this way: they carry a confirmation (`Destroy`).
            Effect::BoxAction(_, action) if matches!(action, "archive" | "purge") => {
                crate::diag::log("destroy", format!("refused an unconfirmed {action} request"));
            }
            Effect::BoxAction(target, action) => self.box_action(&target, action, None),
            Effect::Destroy(destruction) => self.boxing(|b, cx| b.destroy(cx, destruction)),
            Effect::BoxMade { host, generation, sandbox } => {
                if let Some(h) = self.hosts.iter_mut().find(|h| h.id == host && h.generation == generation)
                    && !h.boxes.iter().any(|x| x.id == sandbox.id)
                {
                    h.boxes.push(*sandbox);
                }
            }
            Effect::ApprovalNotices { host, now } => self.approval_notices_changed(&host, now),
            Effect::OpenOnboarding(step) => self.open_onboarding(step),
            Effect::LedgerRecord { address, id, purpose } => self.ledger.record(&address, &id, purpose),
            Effect::LedgerForget { address, id } => self.ledger.forget(&address, &id),
            Effect::NameBox { target, name, tags } => self.spawn_meta(&target, &name, tags, None),
            Effect::BoxRemoved { host, id } => {
                if let Some(h) = self.hosts.iter_mut().find(|h| h.id == host) {
                    h.boxes.retain(|b| b.id != id);
                }
            }
            Effect::ClearBoxSelection => self.box_selection.clear(),
            Effect::RereadHarness { host, harness } => self.reread_harness(&host, &harness),
            Effect::Unpick(target) => self.box_selection.retain(|id| id != &target),
            Effect::GoLiveIfSelected(target) => {
                if self.selected.as_ref() == Some(&target) {
                    self.live_selection = Some(target);
                }
            }
            Effect::Purged(target) => {
                if let Some(h) = self.edit_host_inventory(&target.host) {
                    h.boxes.retain(|b| b.id != target.id);
                }
                self.reconcile_inventory_selection(&target.host);
            }
            Effect::Github(command) => self.github.apply(command),
            #[cfg(test)]
            Effect::Cycle => {
                self.cycles_applied += 1;
                let mut cx = crate::cx!(self);
                cx.emit(Effect::Cycle);
            }
        }
    }

    /// Note a preference change; it's written shortly after the last one.
    pub fn prefs_changed(&mut self) {
        self.discover_editors(false);
        self.save_at = Some(self.now + SAVE_DELAY);
    }

    /// Write pending settings immediately. Returns true if a save error changed the notice.
    pub fn flush_prefs(&mut self) -> bool {
        if self.save_at.take().is_some()
            && let Some(path) = &self.prefs_path
            && let Err(e) = self.prefs.save_to(path)
        {
            self.notice = Some((format!("Couldn’t save settings: {e}"), true));
            return true;
        }
        false
    }

    pub fn set_grouping(&mut self, g: Grouping) {
        self.prefs.box_grouping = g;
        self.prefs_changed();
    }

    pub fn set_scope(&mut self, scope: Option<String>) {
        if self.prefs.scope == scope {
            return;
        }
        self.prefs.scope = scope;
        self.prefs_changed();
        // A scope chosen shows fresh boxes: re-read inventories older than a few seconds.
        let now = self.now;
        let ids: Vec<String> = self
            .scoped_hosts()
            .filter(|h| h.connection.is_connected() && now - h.last_read > STALE_SECONDS)
            .map(|h| h.id.clone())
            .collect();
        for id in ids {
            self.refresh_host(&id);
        }
        if let Some(host) = self.prefs.scope.clone()
            && self.selected.as_ref().is_none_or(|sel| sel.host != host)
        {
            self.restore_selection(&host);
        }
    }

    pub fn toggle_computers(&mut self) {
        self.prefs.sidebar_computers_expanded = !self.prefs.sidebar_computers_expanded;
        self.prefs_changed();
    }

    /// Preferences changed elsewhere (the Settings window): save them and re-read what derives
    /// from them.
    pub fn prefs_applied(&mut self) {
        self.shortcuts = self.prefs.shortcuts();
        self.bindings = self.prefs.bindings();
        self.sync_notification_preferences();
        self.prefs_changed();
    }

    /// Bring the hosts in line with the configured ones: add and connect new computers, rename
    /// or reconfigure known ones, and drop removed ones unless they are still connected (as in
    /// discobox-ui, removing a saved address leaves an active connection alone).
    pub fn sync_hosts(&mut self, configured: Vec<Host>, show_boxes_for: Option<&str>) {
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        let ids: Vec<String> = configured.iter().map(|h| h.id.clone()).collect();
        let mut added = Vec::new();
        for c in configured {
            match self.host_mut(&c.id) {
                Some(h) => {
                    h.name = c.name;
                    if h.config != c.config || h.editor_server != c.editor_server {
                        h.editor_server = c.editor_server;
                        h.config = c.config;
                        h.client = c.client;
                        added.push(h.id.clone());
                    }
                }
                None => {
                    added.push(c.id.clone());
                    self.hosts.push(c);
                }
            }
        }
        self.hosts.retain(|h| ids.contains(&h.id) || h.is_demo() || h.connection.is_connected());
        if self.selected.as_ref().is_some_and(|r| self.host(&r.host).is_none()) {
            self.selected = None;
            self.live_selection = None;
            self.details = None;
        }
        if self.prefs.scope.as_ref().is_some_and(|id| self.host(id).is_none()) {
            self.prefs.scope = None;
        }
        if self.settings_connect.as_ref().is_some_and(|(id, _)| self.host(id).is_none()) {
            self.settings_connect = None;
        }
        for id in added {
            if show_boxes_for == Some(id.as_str()) {
                self.connect_from_settings(&id);
            } else {
                self.connect(&id);
            }
        }
    }

    /// The inspector shows: the saved preference in the classic window, and *Details* in the
    /// managers shell, where it starts closed.
    pub fn inspector_shown(&self) -> bool {
        // The new shell has no separate Details view: the panel carries those facts.
        !self.managers_shell() && self.prefs.inspector_open
    }

    pub fn show_inspector(&mut self) {
        if self.managers_shell() {
            self.open_panel(crate::features::shell::PanelTab::Details);
        } else {
            self.prefs.inspector_open = true;
        }
    }

    pub fn toggle_inspector(&mut self) {
        if self.managers_shell() {
            self.toggle_details();
        } else {
            self.prefs.inspector_open = !self.prefs.inspector_open;
            self.prefs_changed();
        }
    }

    pub fn toggle_sidebar(&mut self) {
        self.prefs.sidebar_visible = !self.prefs.sidebar_visible;
        self.prefs_changed();
    }

    // ---- connecting and polling ----------------------------------------------------------

    pub fn connect_all(&mut self) {
        let ids: Vec<String> =
            self.hosts.iter().filter(|h| h.connection != Connection::Disconnected).map(|h| h.id.clone()).collect();
        for id in ids {
            self.connect(&id);
        }
    }

    /// Start (or restart) a host: find its default project, then list its boxes. The boxes it
    /// showed stay until the new list lands.
    pub fn connect(&mut self, host_id: &str) {
        self.connect_host(host_id, false);
    }

    pub fn connect_from_settings(&mut self, host_id: &str) {
        let Some(h) = self.host_mut(host_id) else { return };
        // A saved configuration starts its own attempt even if the old one was recovering.
        h.connection = Connection::Connecting;
        self.connect(host_id);
        self.settings_connect = self.host(host_id).map(|h| (h.id.clone(), h.generation));
    }

    pub fn show_boxes_from_settings(&mut self, host_id: &str) {
        if self.host(host_id).is_some_and(|host| host.connection.is_connected()) {
            self.settings_connect = None;
            self.set_scope(Some(host_id.to_owned()));
            self.settings_boxes_ready = true;
        }
    }

    pub fn take_settings_boxes_ready(&mut self) -> bool {
        std::mem::take(&mut self.settings_boxes_ready)
    }

    fn cancel_settings_connect(&mut self, host_id: &str) {
        if self.settings_connect.as_ref().is_some_and(|(id, _)| id == host_id) {
            self.settings_connect = None;
        }
    }

    fn connect_host(&mut self, host_id: &str, retire_transport: bool) {
        self.cancel_settings_connect(host_id);
        self.invalidate_box_actions(host_id);
        self.shell_operations.retain(|target, _| target.host != host_id);
        let Some(h) = self.edit_host_inventory(host_id) else { return };
        h.generation += 1;
        h.events = crate::event_inventory::EventInventory::seeded(h.boxes.clone());
        h.created_during_refresh.clear();
        h.reads.retire();
        // Answers to the old generation are dropped, so nothing is in flight for this one.
        h.refreshing = false;
        h.notifications.reconnect();
        if !matches!(h.connection, Connection::Recovering { .. }) {
            h.connection = Connection::Connecting;
        }
        let (client, generation, host) = (h.client.clone(), h.generation, h.id.clone());
        self.close_interrupted_approval(&host);
        if let Some(details) = self.details.as_mut().filter(|d| d.target.host == host) {
            details.loading_execs = false;
            details.loading_screen = false;
        }
        self.jobs.spawn(move || {
            if retire_transport {
                client.retire_transport();
            }
            let result = client
                .perform(&Request::new(Operation::DefaultProject))
                .and_then(|body| decode::<Project>(Operation::DefaultProject, &body))
                .map(|p| p.id)
                // A client that may not read the project record (a box's own) still reaches it
                // as `default`, the name the CLI uses; a real refusal resurfaces on the list.
                .or_else(|e| if e.kind == ErrorKind::Unauthorized { Ok("default".to_string()) } else { Err(e) });
            Msg::Host(Scope::new(host, generation), HostMsg::Project(result))
        });
    }

    pub fn disconnect(&mut self, host_id: &str) {
        self.cancel_settings_connect(host_id);
        self.clear_host_notifications(host_id);
        self.invalidate_box_actions(host_id);
        self.shell_operations.retain(|target, _| target.host != host_id);
        if let Some(h) = self.edit_host_inventory(host_id) {
            h.generation += 1;
            h.events = Default::default();
            h.created_during_refresh.clear();
            h.reads.retire();
            h.refreshing = false;
            h.connection = Connection::Disconnected;
            self.close_interrupted_approval(host_id);
        }
    }

    /// "Retry now": an interrupted host reconnects using a fresh path.
    pub fn retry(&mut self, host_id: &str) {
        self.retry_host(host_id, false);
    }

    fn retry_host(&mut self, host_id: &str, automatic: bool) {
        let Some(h) = self.host_mut(host_id) else { return };
        let retire = match &h.connection {
            Connection::Recovering { error, retry_at } if retry_at.is_finite() => {
                h.connection = Connection::Recovering { error: error.clone(), retry_at: f64::INFINITY };
                !automatic || h.failures >= 2
            }
            Connection::NeedsAction(_) | Connection::Disconnected if !automatic => false,
            _ => return,
        };
        self.connect_host(host_id, retire);
    }

    /// Wake and restored network paths probe previously connected computers.
    pub fn connection_hint(&mut self) {
        let manual = self.prefs.discobox_refresh_policy.manual;
        let ids: Vec<_> = self.hosts.iter().filter(|h| !h.is_demo()).map(|h| h.id.clone()).collect();
        for id in ids {
            match self.host(&id).map(|h| &h.connection) {
                Some(Connection::Recovering { .. }) => self.retry_host(&id, false),
                Some(Connection::Connected) if !manual => self.refresh_host(&id),
                _ => {}
            }
        }
    }

    /// Refresh what the person sees: every scoped host, now.
    pub fn refresh(&mut self) {
        self.request_ports();
        let ids: Vec<String> = self.scoped_hosts().map(|h| h.id.clone()).collect();
        for id in ids {
            match self.host(&id).map(|h| h.connection.clone()) {
                Some(Connection::Connected) => self.refresh_host(&id),
                Some(Connection::Disconnected) | None => {}
                Some(_) => self.retry(&id),
            }
        }
    }

    pub(crate) fn refresh_host(&mut self, host_id: &str) {
        self.read_inventory(host_id, false);
    }

    fn read_inventory(&mut self, host_id: &str, scheduled: bool) {
        let Some(h) = self.host_mut(host_id) else { return };
        let Some(project) = h.project_id.clone() else {
            self.connect(host_id);
            return;
        };
        if h.refreshing {
            return;
        }
        h.refreshing = true;
        h.events.listing_started();
        if scheduled {
            h.reads.start();
        }
        let (client, generation, host) = (h.client.clone(), h.generation, h.id.clone());
        self.jobs.spawn(move || {
            let result = client
                .perform(&Request::new(Operation::Sandboxes).project(project))
                .and_then(|body| decode::<SandboxList>(Operation::Sandboxes, &body))
                .map(|l| l.sandboxes);
            let message = Msg::Host(Scope::new(host.clone(), generation), HostMsg::Boxes(result));
            Msg::ReadFinished { host, generation, scheduled, message: Box::new(message) }
        });
    }

    fn subscribe_to_project(&mut self, host_id: &str) {
        let Some(h) = self.host(host_id) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (host, generation) = (h.id.clone(), h.generation);
        let send = self.jobs.publisher();
        let publish =
            Box::new(move |update| send(Msg::Host(Scope::new(host.clone(), generation), HostMsg::Events(update))));
        if let Some(subscription) = h.client.clone().project_events(project, publish) {
            let task = self.jobs.spawn_task(subscription);
            if let Some(h) = self.host_mut(host_id) {
                h.events.task = task;
            }
        }
    }

    fn reconcile_inventory_selection(&mut self, host: &str) {
        if let Some(sel) = &self.selected
            && sel.host == host
            && self.host(host).and_then(|h| h.find(&sel.id)).is_none()
        {
            self.selected = None;
        }
        // Home shows no box: a refresh doesn't pick one for it.
        let home = self.managers_shell() && self.shell.page() != crate::features::shell::Page::Box;
        if self.selected.is_none() && !home {
            self.restore_selection(host);
        }
    }

    /// How long until a host's inventory is read again (§5.3); None when nothing is scheduled.
    pub fn inventory_interval(&self, host_id: &str) -> Option<f64> {
        if self.prefs.discobox_refresh_policy.manual {
            return None;
        }
        let active = self.active_host().is_some_and(|h| h.id == host_id);
        if self.host(host_id).is_some_and(|h| h.events.current) {
            let shown = self.prefs.scope.as_deref().is_none_or(|id| id == host_id);
            return Some(match self.presence {
                Presence::Focused if shown => 15.0,
                Presence::Focused | Presence::Visible if shown || active => 60.0,
                _ => 300.0,
            });
        }
        Some(match (self.presence, active) {
            (Presence::Focused, true) => 3.0,
            (Presence::Focused, false) => 10.0,
            (Presence::Visible, _) => 15.0,
            (Presence::Hidden, _) => 60.0,
        })
    }

    /// Working lights turn whenever the window is on screen, focused or not, and stop while it
    /// is minimised or hidden, or when the system asks for reduced motion.
    pub fn animates_lights(&self, reduced_motion: bool) -> bool {
        self.presence != Presence::Hidden && !reduced_motion
    }

    pub fn set_window_focus(&mut self, focused: bool) {
        self.window_focused = focused;
        self.set_window_visible(self.presence != Presence::Hidden);
    }

    pub fn set_window_visible(&mut self, visible: bool) {
        // A covered macOS window can become drawable again without a focus event.
        let presence = match (visible, self.window_focused) {
            (false, _) => Presence::Hidden,
            (true, false) => Presence::Visible,
            (true, true) => Presence::Focused,
        };
        self.set_presence(presence);
    }

    fn set_presence(&mut self, presence: Presence) {
        if self.presence == presence {
            return;
        }
        let was = self.presence;
        self.presence = presence;
        // Coming forward, a host whose next read is further off than its new cadence reads sooner.
        if presence_rank(presence) < presence_rank(was) {
            let now = self.now;
            let soon: Vec<(String, f64)> =
                self.hosts.iter().filter_map(|h| Some((h.id.clone(), self.inventory_interval(&h.id)?))).collect();
            for (id, interval) in soon {
                if let Some(h) = self.host_mut(&id) {
                    h.next_refresh = h.next_refresh.min(h.last_read.max(now - interval) + interval);
                }
            }
        }
    }

    /// Land answers and run the clocks. True when anything a view reads changed.
    /// A notice belongs to the page it appeared on: opening another page or box clears it.
    fn expire_notice(&mut self) -> bool {
        let here = (self.shell.page(), self.selected.clone());
        let Some((text, _)) = &self.notice else {
            self.notice_seen = None;
            return false;
        };
        match &self.notice_seen {
            Some((seen, at)) if seen == text => {
                if *at == here {
                    return false;
                }
                self.notice = None;
                self.notice_seen = None;
                true
            }
            _ => {
                self.notice_seen = Some((text.clone(), here));
                false
            }
        }
    }

    pub fn tick(&mut self, now: f64) -> bool {
        let mut changed = self.action_sheet_wake().is_some_and(|at| now >= at);
        self.now = now;
        if self.report_deadline.get().is_some_and(|(_, at)| at.is_finite() && crate::activity::now() >= at) {
            self.report_deadline.set(None);
            self.activity_revision = self.activity_revision.wrapping_add(1);
            changed = true;
        }
        for msg in self.jobs.drain() {
            changed |= self.apply(msg, now);
        }
        changed |= self.expire_notice();
        let manual = self.prefs.discobox_refresh_policy.manual;
        let due: Vec<(String, bool)> = self
            .hosts
            .iter()
            .filter_map(|h| match &h.connection {
                Connection::Connected if now >= h.next_refresh && !h.refreshing && !manual => {
                    Some((h.id.clone(), false))
                }
                Connection::Recovering { retry_at, .. } if now >= *retry_at => Some((h.id.clone(), true)),
                _ => None,
            })
            .collect();
        for (id, recovering) in due {
            if recovering {
                self.retry_host(&id, true);
                changed = true;
            } else {
                self.read_inventory(&id, true);
            }
        }
        changed |= self.sync_new_box_host();
        self.poll_notifications(now);
        changed |= self.reconcile_task_rail();
        changed |= self.tick_details(now, true);
        changed |= self.tick_box_link();
        changed |= self.tick_extras();
        self.tick_task_changes();
        changed |= self.tick_approvals(now);
        changed |= self.tick_usage(now, false);
        changed |= self.tick_shell(now);
        changed |= self.sync_terminal();
        changed |= self.drain_terminal();
        changed |= self.tick_services(now);
        self.tick_shell_previews();
        changed |= self.sync_files();
        changed |= self.tick_file_drag(now);
        changed |= self.tick_desktop(now);
        if self.leader.expired(now) {
            self.leader.keys = None;
            changed = true;
        }
        if self.save_at.is_some_and(|at| now >= at) {
            changed |= self.flush_prefs();
        }
        // The recovery banner counts down each second: a change only when a shown second moves,
        // or every frame would be redrawn for as long as a computer is reconnecting.
        let counts: Vec<(String, u64)> =
            self.hosts.iter().filter_map(|h| Some((h.id.clone(), h.retry_in(now)?))).collect();
        let moved = counts != self.countdown_shown;
        self.countdown_shown = counts;
        changed || moved
    }

    /// When the next clock fires, for `wake_at`.
    pub fn next_wake(&self) -> Option<f64> {
        let mut at: Vec<f64> = self.next_notification_wake().into_iter().collect();
        for h in &self.hosts {
            match &h.connection {
                Connection::Connected if !self.prefs.discobox_refresh_policy.manual => at.push(h.next_refresh),
                Connection::Recovering { retry_at, .. } if retry_at.is_finite() => {
                    at.push(*retry_at);
                    at.push(self.now.floor() + 1.0);
                }
                _ => {}
            }
        }
        if self.leader.active() {
            at.push(self.leader.started + crate::keys::LEADER_TIMEOUT);
        }
        at.extend(self.save_at);
        at.extend(self.terminal_next_wake());
        at.extend(self.services_wake());
        at.extend(self.task_changes_wake());
        at.extend(self.approvals_wake());
        at.extend(self.report_wake());
        at.extend(self.usage_wake());
        at.extend(self.shell_wake());
        at.extend(self.desktops.next_wake(self.now));
        at.extend(self.file_drag_wake());
        if let Some(d) = &self.details {
            if !d.loading_execs && self.details_interval(false).is_some() {
                at.push(d.next_execs);
            }
            if d.exec.is_some()
                && !d.loading_screen
                && !self.files_cover_terminal()
                && !self.has_live_terminal()
                && self.details_interval(true).is_some()
                && d.next_screen.is_finite()
            {
                at.push(d.next_screen);
            }
        }
        at.extend(self.action_sheet_wake());
        at.extend(self.extras_wake());
        at.extend(self.shell_preview_wake());
        at.into_iter().reduce(f64::min)
    }

    pub fn apply(&mut self, msg: Msg, now: f64) -> bool {
        match msg {
            Msg::Services { slot, epoch, update } => self.apply_services(slot, epoch, update, now),
            Msg::Terminal { scope, event } => self.apply_terminal(&scope, event),
            Msg::Approvals(message) => self.update_approvals(*message, now),
            Msg::Editor(update) => match *update {
                editor::Update::Discovered { id, launchers, cli } => self.apply_editor_discovery(id, launchers, cli),
                update => {
                    self.apply_editor(update);
                    true
                }
            },
            Msg::ReadFinished { host, generation, scheduled, message } => {
                let Some(h) = self.host_mut(&host).filter(|h| h.generation == generation) else { return false };
                if scheduled {
                    h.reads.finish();
                }
                self.apply(*message, now)
            }
            msg => {
                self.apply_other(msg, now);
                true
            }
        }
    }

    fn apply_other(&mut self, msg: Msg, now: f64) {
        match msg {
            Msg::Services { .. }
            | Msg::Approvals(_)
            | Msg::ReadFinished { .. }
            | Msg::Editor(_)
            | Msg::Terminal { .. } => unreachable!(),
            Msg::NewBox(update) => self.apply_new_box(update),
            Msg::SourceDelivered { target, generation, result } => {
                self.apply_source_delivery(target, generation, result)
            }
            Msg::Notifications(reply) => self.apply_notification(*reply, now),
            Msg::Task(update) => self.apply_task_rail(*update),

            Msg::Extra(update) => self.apply_extras(update),
            Msg::Shell(update) => self.apply_shell(update, now),
            Msg::Files { identity, sequence, update } => self.apply_files(identity, sequence, update),
            Msg::Usage(reply) => self.apply_usage(reply, now),
            Msg::Harness(message) => self.update_harness(*message),
            Msg::Managers(message) => self.update_managers(*message),
            Msg::Onboarding(message) => self.update_onboarding(*message),
            Msg::PoolResources(target, reply) => self.apply_pool_reply(target, reply),
            Msg::Github(message) => {
                if self.host(&message.scope().host).is_some_and(|h| h.generation == message.scope().generation) {
                    let mut cx = crate::cx!(self);
                    self.github.update(&mut cx, message);
                    self.settle();
                }
            }
            Msg::Host(scope, message) => {
                if self.host(&scope.host).is_some_and(|h| h.generation == scope.generation) {
                    self.apply_host(scope, message, now);
                }
            }
            Msg::Execs { target, generation, revision, result } => {
                let interval = self.details_interval(false).unwrap_or(f64::INFINITY);
                let Some(d) = self
                    .details
                    .as_mut()
                    .filter(|d| d.target == target && d.generation == generation && d.exec_revision == revision)
                else {
                    crate::diag::log("details", format!("{} execs result dropped as stale", target.id));
                    return;
                };
                d.loading_execs = false;
                d.next_execs = now + interval;
                match result {
                    Ok(list) => {
                        let was_running = d.shown().is_some_and(Exec::is_running);
                        d.execs = list.execs;
                        d.loaded = true;
                        // Just started and the harness isn't up yet: ask again soon, not in 30 s.
                        if d.running && now < d.booting_until && !d.agent().is_some_and(Exec::is_running) {
                            d.next_execs = now + BOOT_POLL;
                        }
                        d.error = None;
                        d.error_refused = false;
                        let keep = d.exec.as_ref().is_some_and(|id| d.execs.iter().any(|e| &e.id == id));
                        if !keep {
                            d.exec = d.agent().or_else(|| d.execs.iter().find(|e| e.is_shell())).map(|e| e.id.clone());
                            d.loading_screen = false;
                        }
                        if !keep || (was_running && d.shown().is_some_and(|exec| !exec.is_running())) {
                            d.screen = None;
                            d.screen_error = None;
                        }
                        if d.screen.is_none() && (d.running || d.screen_error.is_none()) {
                            d.next_screen = now;
                        }
                    }
                    Err(e) => {
                        d.error_refused = e.refused();
                        if d.error_refused {
                            d.next_execs = now + REFUSED_SECONDS;
                        }
                        d.error = Some(e.message);
                    }
                }
                self.reconcile_shells();
                self.tick_details(now, false);
            }
            Msg::Screen { target, generation, exec, result } => {
                let interval = self.details_interval(true).unwrap_or(f64::INFINITY);
                let Some(d) = self
                    .details
                    .as_mut()
                    .filter(|d| d.target == target && d.generation == generation && d.exec.as_deref() == Some(&exec))
                else {
                    return;
                };
                d.loading_screen = false;
                // A terminal that has ended, or a stopped box's saved screen, won't change.
                let settled = !d.running || d.shown().is_none_or(|e| !e.is_running());
                d.next_screen = if settled { f64::INFINITY } else { now + interval };
                match result {
                    Ok(screen) => {
                        d.screen = Some(screen);
                        d.screen_error = None;
                    }
                    Err(e) => d.screen_error = Some(e.message),
                }
            }
            Msg::Boxes(message) => self.update_boxes(*message),
        }
    }

    /// An answer for a connection that is still the current one (`Msg::Host` checked).
    fn apply_host(&mut self, scope: Scope, message: HostMsg, now: f64) {
        let Scope { host, generation } = scope;
        match message {
            HostMsg::Project(result) => {
                let Some(h) = self.edit_host_inventory(&host) else { return };
                match result {
                    Ok(id) => {
                        h.project_id = Some(id.clone());
                        h.connection = Connection::Connected;
                        h.failure = None;
                        self.notification_project(&host, &id);
                        self.refresh_host(&host);
                        self.subscribe_to_project(&host);
                    }
                    Err(e) => self.fail(&host, e, now),
                }
            }
            HostMsg::Boxes(result) => {
                let Some(h) = self.host_mut(&host) else { return };
                h.refreshing = false;
                match result {
                    Ok(mut boxes) => {
                        // The inventory may have been read before the demo accepted a new box.
                        let mut missing_created = false;
                        for created in h.created_during_refresh.drain(..) {
                            if !boxes.iter().any(|b| b.id == created.id) {
                                boxes.push(created);
                                missing_created = true;
                            }
                        }
                        let boxes = h.events.listed(boxes);
                        let inventory_changed = h.boxes != boxes || !h.loaded || !h.connection.is_connected();
                        h.boxes = boxes;
                        h.loaded = true;
                        h.connection = Connection::Connected;
                        h.failure = None;
                        h.failures = 0;
                        h.last_read = now;
                        if inventory_changed {
                            self.inventory_revision = self.inventory_revision.wrapping_add(1);
                        }
                        let interval = self.inventory_interval(&host).unwrap_or(f64::INFINITY);
                        if let Some(h) = self.host_mut(&host) {
                            h.next_refresh = now + interval;
                        }
                        if self
                            .settings_connect
                            .as_ref()
                            .is_some_and(|(id, attempt)| id == &host && *attempt == generation)
                        {
                            self.show_boxes_from_settings(&host);
                        }
                        self.reconcile_inventory_selection(&host);
                        if missing_created {
                            self.refresh_host(&host);
                        }
                        self.notify_about_boxes(&host, now);
                        self.observe_home_boxes(&host, crate::activity::now());
                    }
                    Err(e) => self.fail(&host, e, now),
                }
            }
            HostMsg::Events(update) => {
                use crate::client::events::Update;
                let Some(h) = self.host_mut(&host).filter(|h| h.connection.is_connected()) else {
                    return;
                };
                let rows_changed = !matches!(update, Update::Offline | Update::Current);
                let was_current = h.events.current;
                let hydrate = h.events.apply(update);
                let current = h.events.current;
                let last_read = h.last_read;
                if rows_changed {
                    let boxes = h.events.rows();
                    let inventory_changed = h.boxes != boxes || !h.loaded;
                    h.boxes = boxes;
                    h.loaded = true;
                    if inventory_changed {
                        self.inventory_revision = self.inventory_revision.wrapping_add(1);
                    }
                    self.reconcile_inventory_selection(&host);
                    self.notify_about_boxes(&host, now);
                    self.observe_home_boxes(&host, crate::activity::now());
                }
                if rows_changed || (!was_current && current) {
                    self.approval_inventory_changed(&host, now);
                }
                let interval = self.inventory_interval(&host).unwrap_or(f64::INFINITY);
                if let Some(h) = self.host_mut(&host) {
                    if was_current != current {
                        h.next_refresh = last_read + interval;
                    }
                    if hydrate && !h.refreshing && interval.is_finite() {
                        h.next_refresh = h.next_refresh.min(now + 0.25);
                    }
                }
            }
            HostMsg::HomeSecrets(secrets) => self.apply_home_secrets(&host, secrets),
        }
    }

    fn fail(&mut self, host: &str, e: ClientError, now: f64) {
        self.cancel_settings_connect(host);
        let Some(h) = self.edit_host_inventory(host) else { return };
        h.refreshing = false;
        h.events = crate::event_inventory::EventInventory::seeded(h.boxes.clone());
        h.failure = Some(e.clone());
        if e.kind == ErrorKind::Transport {
            let wait = BACKOFF[(h.failures as usize).min(BACKOFF.len() - 1)] * jitter(&h.id, h.failures);
            h.failures = (h.failures + 1).min(MAX_FAILURES);
            h.connection = Connection::Recovering { error: e.message, retry_at: now + wait.max(0.05) };
        } else {
            h.connection = Connection::NeedsAction(e.message);
        }
    }

    // ---- the selected box's terminals ------------------------------------------------------

    /// How often the box's terminal list (`screen` false) or the shown screen is re-read.
    /// Details are the active host's: never while hidden, and not under a paused policy.
    pub fn details_interval(&self, screen: bool) -> Option<f64> {
        let policy = self.prefs.discobox_refresh_policy;
        if policy.manual || policy.pause_details {
            return None;
        }
        match (self.presence, screen) {
            (Presence::Hidden, _) => None,
            (Presence::Focused, true) => Some(3.0),
            (Presence::Visible, true) => Some(15.0),
            (Presence::Focused, false) => Some(30.0),
            (Presence::Visible, false) => Some(60.0),
        }
    }

    /// Follow the selection, and read terminals and the screen when due.
    fn tick_details(&mut self, now: f64, poll: bool) -> bool {
        let mut changed = false;
        let selection = self.selected.as_ref().and_then(|target| {
            let host = self.host(&target.host)?;
            Some((target, host.generation, host.find(&target.id).is_some_and(Sandbox::has_running_runtime)))
        });
        if self.details.as_ref().map(|d| (&d.target, d.generation))
            != selection.map(|(target, generation, _)| (target, generation))
        {
            self.details =
                selection.map(|(target, generation, running)| Details::new(target.clone(), generation, running));
            changed = true;
        } else if let (Some(d), Some((_, _, running))) = (&mut self.details, selection)
            && d.running != running
        {
            if !running {
                self.live_selection = None;
            }
            d.running = running;
            d.booting_until = if running { now + BOOT_WINDOW } else { 0.0 };
            d.exec_revision += 1;
            d.loading_execs = false;
            d.loaded = false;
            d.error = None;
            d.next_screen = now;
            d.previews.clear();
            changed = true;
        }
        if let Some(d) = self.details.as_mut()
            && d.loading_execs
            && !d.loaded
            && d.error.is_none()
            && now - d.reading_since > EXECS_TIMEOUT
        {
            // The read is still out. Say so instead of loading forever; the late answer is dropped.
            crate::diag::log(
                "details",
                format!("{} execs read timed out after {EXECS_TIMEOUT} s: showing an error with Retry", d.target.id),
            );
            d.loading_execs = false;
            d.exec_revision += 1;
            d.error = Some(format!("This box's terminal didn\u{2019}t load within {EXECS_TIMEOUT:.0} seconds."));
            d.error_refused = false;
            d.next_execs = f64::INFINITY;
            changed = true;
        }
        let Some(d) = &self.details else { return changed };
        let target = d.target.clone();
        let Some(h) = self.host(&target.host).filter(|h| h.connection.is_connected()) else {
            crate::diag::log_changed(
                &format!("details.skip.{}", target.id),
                "details",
                format!("{} not read: host {} is not connected", target.id, target.host),
            );
            return changed;
        };
        let Some(project) = h.project_id.clone() else {
            crate::diag::log_changed(
                &format!("details.skip.{}", target.id),
                "details",
                format!("{} not read: host {} has no project id yet", target.id, target.host),
            );
            return changed;
        };
        // A box can't open itself through the server: say so without asking it.
        if self.own_box.as_deref() == Some(target.id.as_str()) {
            let d = self.details.as_mut().unwrap();
            if d.error.is_none() {
                d.error = Some(crate::client::OWN_BOX.to_owned());
                d.error_refused = true;
                d.loaded = false;
                changed = true;
            }
            return changed;
        }
        let client = h.client.clone();
        let generation = h.generation;
        // First reads and explicit refreshes are requested. Later reads are scheduled by the clock.
        let first_execs = !d.loaded && d.error.is_none();
        let first_screen = d.screen.is_none() && d.screen_error.is_none();
        let execs_due =
            !d.loading_execs && (first_execs || (self.details_interval(false).is_some() && now >= d.next_execs));
        let screen = d.exec.clone().filter(|_| {
            !self.has_live_terminal()
                && !d.loading_screen
                && (first_screen
                    || (!self.files_cover_terminal() && self.details_interval(true).is_some() && now >= d.next_screen))
        });
        if execs_due {
            let (c, t, p) = (client.clone(), target.clone(), project.clone());
            let scheduled = poll && !first_execs;
            let details = self.details.as_mut().unwrap();
            details.loading_execs = true;
            let revision = details.exec_revision;
            details.reading_since = now;
            if scheduled {
                self.host_mut(&target.host).unwrap().reads.start();
            }
            crate::diag::log(
                "details",
                format!("{} execs read started (revision {revision}, scheduled {scheduled})", t.id),
            );
            self.jobs.spawn(move || {
                let began = std::time::Instant::now();
                let result = c
                    .perform(&Request::new(Operation::Execs).project(p).sandbox(&t.id))
                    .and_then(|body| decode::<ExecList>(Operation::Execs, &body));
                crate::diag::log(
                    "details",
                    format!(
                        "{} execs read finished after {} ms: {}",
                        t.id,
                        began.elapsed().as_millis(),
                        match &result {
                            Ok(list) => format!("ok, {} exec(s)", list.execs.len()),
                            Err(e) => format!("error: {}", e.message),
                        }
                    ),
                );
                let host = t.host.clone();
                let message = Msg::Execs { target: t, generation, revision, result };
                Msg::ReadFinished { host, generation, scheduled, message: Box::new(message) }
            });
        }
        if let Some(exec) = screen {
            self.details.as_mut().unwrap().loading_screen = true;
            let scheduled = poll && !first_screen;
            if scheduled {
                self.host_mut(&target.host).unwrap().reads.start();
            }
            self.jobs.spawn(move || {
                let result = client
                    .perform(&Request::new(Operation::Screen).project(project).sandbox(&target.id).exec(&exec))
                    .and_then(|body| decode::<Screen>(Operation::Screen, &body));
                let host = target.host.clone();
                let message = Msg::Screen { target, generation, exec, result };
                Msg::ReadFinished { host, generation, scheduled, message: Box::new(message) }
            });
        }
        changed
    }

    /// Read the selected box's terminals again after a failed or timed-out read (the pane's Retry).
    pub fn retry_details(&mut self) {
        let now = self.now;
        if let Some(d) = self.details.as_mut() {
            d.loading_execs = false;
            d.exec_revision += 1;
            d.error = None;
            d.error_refused = false;
            d.loaded = false;
            d.next_execs = now;
        }
        self.tick_details(now, false);
    }

    /// Show another terminal of the selected box.
    pub fn show_terminal(&mut self, exec: &str) {
        let Some(d) = self.details.as_mut() else { return };
        if d.exec.as_deref() == Some(exec) {
            return;
        }
        d.exec = Some(exec.to_string());
        d.screen = None;
        d.screen_error = None;
        d.loading_screen = false;
        let now = self.now;
        self.tick_details(now, false);
    }

    #[cfg(test)]
    fn cycle_terminal(&mut self, delta: isize) {
        let Some(d) = &self.details else { return };
        let ids: Vec<String> = d.terminals().iter().map(|e| e.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        let at = d.exec.as_ref().and_then(|x| ids.iter().position(|i| i == x)).unwrap_or(0) as isize;
        let next = (at + delta).rem_euclid(ids.len() as isize) as usize;
        self.show_terminal(&ids[next].clone());
    }

    /// Re-read the shown terminal now (its refresh button).
    pub fn reload_screen(&mut self) {
        if let Some(d) = self.details.as_mut() {
            d.next_screen = 0.0;
            d.next_execs = 0.0;
            d.screen_error = None;
        }
        let now = self.now;
        self.tick_details(now, false);
    }

    // ---- selection -----------------------------------------------------------------------

    /// Restore the last box on this computer. Demo fixtures select their first row by default.
    fn restore_selection(&mut self, host: &str) {
        self.live_selection = None;
        self.files.visible = false;
        let last = self.prefs.last_box.get(host).cloned();
        if let Some(id) = last
            && self.host(host).and_then(|h| h.find(&id)).is_some()
            && self.prefs.scope.as_ref().is_none_or(|s| s == host)
        {
            self.selected = Some(BoxRef::new(host, &id));
            return;
        }
        self.selected = if !self.live_terminals || self.host(host).is_some_and(Host::is_demo) {
            self.visible_boxes().first().map(|(h, b)| BoxRef::new(&h.id, &b.id))
        } else {
            None
        };
    }

    pub fn select(&mut self, target: BoxRef) {
        self.set_selection(target, true);
    }

    pub(crate) fn select_preview(&mut self, target: BoxRef) {
        self.set_selection(target, false);
    }

    fn set_selection(&mut self, target: BoxRef, interactive: bool) {
        self.live_selection =
            (interactive && self.find_box(&target).is_some_and(Sandbox::has_running_runtime)).then(|| target.clone());
        if !self.box_selection.contains(&target) {
            self.box_selection.clear();
            self.box_selection_anchor = None;
        }
        if self.selected.as_ref() != Some(&target) {
            self.shell_dialog = None;
            self.shell.forget_tabs();
            if !interactive {
                self.files.visible = false;
            }
        }
        if self.prefs.last_box.get(&target.host) != Some(&target.id) {
            self.prefs.last_box.insert(target.host.clone(), target.id.clone());
            self.prefs_changed();
        }
        self.selected = Some(target);
        // Opening a box with a live terminal, workers and managers alike, lands on that terminal
        // with the keyboard there, ready to type a prompt, docked or not. A box without a live
        // terminal (stopped, sleeping) is only read; nothing is attached to it.
        if interactive
            && self.managers_shell()
            && self.find_box(&self.selected.clone().unwrap()).is_some_and(Sandbox::has_running_runtime)
        {
            self.request_agent_focus();
        }
    }

    // ---- the box chooser -----------------------------------------------------------------

    pub fn open_chooser(&mut self) {
        self.chooser = Some(Chooser { selected: self.selected.clone(), ..Default::default() });
        self.sync_chooser_selection();
    }

    pub fn close_chooser(&mut self) {
        self.chooser = None;
    }

    /// discobox-ui's `BoxBrowser.switcherGroup`: needs attention, running, other states, stopped.
    fn switcher_group(h: &Host, b: &Sandbox) -> (u8, String) {
        if !h.connection.is_connected() {
            return (2, "Status unknown".into());
        }
        if b.needs_attention() {
            return (0, "Needs attention".into());
        }
        if b.is_running() {
            return (1, "Running".into());
        }
        if b.lifecycle() == Lifecycle::Stopped {
            return (3, "Stopped".into());
        }
        (2, b.lifecycle().title().into())
    }

    /// The chooser's boxes: every connected computer's unarchived boxes (or one computer's),
    /// matching the query, ranked by group, then name, then computer.
    pub fn chooser_rows(&self) -> Vec<ChooserRow<'_>> {
        let Some(c) = &self.chooser else { return Vec::new() };
        let query = c.query.text.clone();
        let mut rows: Vec<ChooserRow> = self
            .hosts
            .iter()
            .filter(|h| h.connection.is_connected() && c.scope.as_ref().is_none_or(|s| *s == h.id))
            .flat_map(|h| h.boxes.iter().map(move |b| (h, b)))
            .filter(|(h, b)| {
                !b.is_archived() && {
                    let computer = h.name.to_lowercase();
                    query.split_whitespace().all(|t| computer.contains(&t.to_lowercase()) || b.matches_search(t))
                }
            })
            .map(|(h, b)| {
                let (rank, group) = Self::switcher_group(h, b);
                ChooserRow { group, rank, host: h, b }
            })
            .collect();
        rows.sort_by(|x, y| {
            (x.rank, &x.group)
                .cmp(&(y.rank, &y.group))
                .then_with(|| natural_cmp(&x.b.display_name, &y.b.display_name))
                .then_with(|| natural_cmp(&x.host.name, &y.host.name))
        });
        rows
    }

    /// Keep the highlight on a row that is still shown; else the first.
    pub fn sync_chooser_selection(&mut self) {
        let ids: Vec<BoxRef> =
            self.chooser_rows().iter().map(|r| BoxRef { host: r.host.id.clone(), id: r.b.id.clone() }).collect();
        if let Some(c) = &mut self.chooser
            && c.selected.as_ref().is_none_or(|s| !ids.contains(s))
        {
            c.selected = ids.first().cloned();
        }
    }

    pub fn chooser_move(&mut self, delta: i32) {
        self.sync_chooser_selection();
        let ids: Vec<BoxRef> =
            self.chooser_rows().iter().map(|r| BoxRef { host: r.host.id.clone(), id: r.b.id.clone() }).collect();
        let Some(c) = &mut self.chooser else { return };
        if ids.is_empty() {
            return;
        }
        let at = c.selected.as_ref().and_then(|s| ids.iter().position(|i| i == s)).unwrap_or(0) as i32;
        c.selected = Some(ids[(at + delta).clamp(0, ids.len() as i32 - 1) as usize].clone());
    }

    /// ↵: open the highlighted box (the first, if the highlight hasn't caught up with typing).
    pub fn chooser_choose(&mut self) {
        self.sync_chooser_selection();
        let target = self.chooser.as_ref().and_then(|c| c.selected.clone());
        if let Some(t) = target {
            self.chooser = None;
            if self.prefs.scope.as_ref().is_some_and(|s| *s != t.host) {
                self.set_scope(None);
            }
            self.select(t);
        }
    }

    pub fn find_box(&self, r: &BoxRef) -> Option<&Sandbox> {
        self.host(&r.host)?.find(&r.id)
    }

    /// The selected box's "Start Box" (`StoppedBoxBar`).
    pub fn start_selected(&mut self) {
        if let Some(t) = self.selected.clone() {
            self.box_action(&t, "start", None);
        }
    }

    pub fn chooser_pick(&mut self, target: BoxRef) {
        if let Some(c) = &mut self.chooser {
            c.selected = Some(target);
        }
        self.chooser_choose();
    }

    pub fn box_title(&self, r: &BoxRef) -> String {
        self.host(&r.host).and_then(|h| h.find(&r.id)).map(|b| b.title().to_string()).unwrap_or_else(|| r.id.clone())
    }

    pub fn selected_box(&self) -> Option<(&Host, &Sandbox)> {
        let r = self.selected.as_ref()?;
        let h = self.host(&r.host)?;
        Some((h, h.find(&r.id)?))
    }

    // ---- the sidebar ---------------------------------------------------------------------

    fn admits_sidebar_filters(&self, b: &Sandbox) -> bool {
        if !self.filter.admits(b) {
            return false;
        }
        if !self.tag_filters.is_empty() {
            let hit = |sel: &String| match sel.split_once('=') {
                Some((k, v)) => b.tag(k) == Some(v),
                None => b.tag(sel).is_some(),
            };
            let ok =
                if self.tag_match_all { self.tag_filters.iter().all(hit) } else { self.tag_filters.iter().any(hit) };
            if !ok {
                return false;
            }
        }
        true
    }

    /// The boxes the sidebar shows, in its order: filtered, searched, then by name.
    pub fn visible_boxes(&self) -> Vec<(&Host, &Sandbox)> {
        let mut cache = self.search_index.borrow_mut();
        let index = match cache.as_ref() {
            Some(index) if index.revision == self.inventory_revision => index,
            _ => {
                let mut entries = Vec::new();
                for (host, h) in self.hosts.iter().enumerate() {
                    let computer = h.name.to_lowercase();
                    for (sandbox, b) in h.boxes.iter().enumerate() {
                        let mut fields = b.search_fields();
                        fields.push(computer.clone());
                        entries.push(IndexedBox { target: BoxRef::new(&h.id, &b.id), host, sandbox, fields });
                    }
                }
                entries.sort_by(|a, b| {
                    natural_cmp(
                        self.hosts[a.host].boxes[a.sandbox].title(),
                        self.hosts[b.host].boxes[b.sandbox].title(),
                    )
                });
                cache.insert(SearchIndex { revision: self.inventory_revision, entries })
            }
        };
        let query = self.search.text.to_lowercase();
        index
            .entries
            .iter()
            .filter_map(|entry| {
                // Positions are hints. Resolve by identity if the inventory moved.
                let h = self
                    .hosts
                    .get(entry.host)
                    .filter(|h| h.id == entry.target.host)
                    .or_else(|| self.host(&entry.target.host))?;
                let b = h
                    .boxes
                    .get(entry.sandbox)
                    .filter(|b| b.id == entry.target.id)
                    .or_else(|| h.find(&entry.target.id))?;
                (self.prefs.scope.as_ref().is_none_or(|id| *id == h.id)
                    && self.admits_sidebar_filters(b)
                    && query.split_whitespace().all(|term| entry.fields.iter().any(|field| field.contains(term))))
                .then_some((h, b))
            })
            .collect()
    }

    fn group_name(&self, b: &Sandbox) -> String {
        match self.prefs.box_grouping {
            Grouping::Repository => b.repository().unwrap_or_else(|| "No repository".to_string()),
            Grouping::Harness => {
                b.harness_name().or_else(|| b.config.name.clone()).unwrap_or_else(|| "Unknown harness".to_string())
            }
            Grouping::State => b.lifecycle().title().to_string(),
            Grouping::Tag => {
                let key = self.prefs.box_grouping_tag_key.clone().unwrap_or_default();
                b.tag(&key)
                    .map(|v| if v.is_empty() { key.clone() } else { v.to_string() })
                    .unwrap_or_else(|| format!("No {key}"))
            }
            Grouping::Parent | Grouping::None => String::new(),
        }
    }

    /// The persisted key of a collapsed group: `<computer|all>\n<grouping>\n<tagKey>\n<group>`.
    pub fn group_key(&self, group: &str) -> String {
        format!(
            "{}\n{}\n{}\n{}",
            self.prefs.scope.as_deref().unwrap_or("all"),
            self.prefs.box_grouping.key(),
            self.prefs.box_grouping_tag_key.as_deref().unwrap_or(""),
            group
        )
    }

    /// The sidebar's rows: the selected box pinned when the filters hide it, then groups (by
    /// the chosen grouping) of boxes, each with its depth.
    pub fn sidebar_rows(&self) -> Vec<SidebarRow<'_>> {
        let boxes = self.visible_boxes();
        let mut rows = Vec::new();
        if let Some((h, b)) = self.selected_box()
            && !boxes.iter().any(|(vh, vb)| vh.id == h.id && vb.id == b.id)
        {
            rows.push(SidebarRow::Section("Current box"));
            rows.push(SidebarRow::Box { host: h, b, depth: 0, has_children: false });
            if !boxes.is_empty() {
                rows.push(SidebarRow::Section("Boxes"));
            }
        }
        match self.prefs.box_grouping {
            Grouping::None => rows.extend(boxes.into_iter().map(|(host, b)| SidebarRow::Box {
                host,
                b,
                depth: 0,
                has_children: false,
            })),
            Grouping::Parent => {
                use std::collections::{HashMap, HashSet};
                let ids: HashSet<_> = boxes.iter().map(|(h, b)| (h.id.as_str(), b.id.as_str())).collect();
                let mut children: HashMap<_, Vec<_>> = HashMap::new();
                let mut pending = Vec::new();
                for (h, b) in boxes {
                    if let Some(parent) = b.parent_sandbox_id.as_deref().filter(|p| ids.contains(&(h.id.as_str(), *p)))
                    {
                        children.entry((h.id.as_str(), parent)).or_default().push((h, b));
                    } else {
                        pending.push((h, b, 0));
                    }
                }
                pending.reverse();
                while let Some((host, b, depth)) = pending.pop() {
                    let nested = children.get(&(host.id.as_str(), b.id.as_str()));
                    rows.push(SidebarRow::Box { host, b, depth, has_children: nested.is_some() });
                    if let Some(nested) = nested {
                        pending.extend(nested.iter().rev().map(|&(h, b)| (h, b, depth + 1)));
                    }
                }
            }
            grouping => {
                let mut groups: Vec<(String, Vec<(&Host, &Sandbox)>)> = Vec::new();
                for (h, b) in boxes {
                    let name = self.group_name(b);
                    match groups.iter_mut().find(|(g, _)| *g == name) {
                        Some((_, list)) => list.push((h, b)),
                        None => groups.push((name, vec![(h, b)])),
                    }
                }
                if grouping == Grouping::State {
                    groups.sort_by_key(|(_, l)| state_order(l[0].1.lifecycle()));
                } else {
                    // "No …" groups go last.
                    groups.sort_by(|a, b| {
                        a.0.starts_with("No ").cmp(&b.0.starts_with("No ")).then(natural_cmp(&a.0, &b.0))
                    });
                }
                for (name, list) in groups {
                    let collapsed = self.prefs.collapsed_computer_repository_groups.contains(&self.group_key(&name));
                    rows.push(SidebarRow::Group { name: name.clone(), kind: grouping, count: list.len(), collapsed });
                    if !collapsed {
                        rows.extend(list.into_iter().map(|(host, b)| SidebarRow::Box {
                            host,
                            b,
                            depth: 0,
                            has_children: false,
                        }));
                    }
                }
            }
        }
        rows
    }

    pub fn toggle_group(&mut self, name: &str) {
        let key = self.group_key(name);
        let groups = &mut self.prefs.collapsed_computer_repository_groups;
        if let Some(i) = groups.iter().position(|g| *g == key) {
            groups.remove(i);
        } else {
            groups.push(key);
        }
        self.prefs_changed();
    }

    /// Every tag in scope, as `key` and `key=value` selectors, for the tag filter.
    pub fn tag_selectors(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for h in self.scoped_hosts() {
            for b in &h.boxes {
                if let Some(tags) = b.meta.as_ref().and_then(|m| m.tags.as_ref()) {
                    for (k, v) in tags {
                        out.push(k.clone());
                        if !v.is_empty() {
                            out.push(format!("{k}={v}"));
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| natural_cmp(a, b));
        out.dedup();
        out
    }

    /// The tag keys in scope, for "Group by tag".
    pub fn tag_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.tag_selectors().into_iter().filter(|s| !s.contains('=')).collect();
        keys.dedup();
        keys
    }

    pub fn toggle_tag_filter(&mut self, selector: &str) {
        if let Some(i) = self.tag_filters.iter().position(|t| t == selector) {
            self.tag_filters.remove(i);
        } else {
            self.tag_filters.push(selector.to_string());
        }
    }

    /// The boxes in sidebar order, as the arrows and the previous/next commands walk them.
    pub fn box_order(&self) -> Vec<BoxRef> {
        let mut ids: Vec<BoxRef> = self
            .sidebar_rows()
            .iter()
            .filter_map(|r| match r {
                SidebarRow::Box { host, b, .. } => Some(BoxRef::new(&host.id, &b.id)),
                _ => None,
            })
            .collect();
        // The pinned box appears once.
        let mut seen = std::collections::HashSet::new();
        ids.retain(|r| seen.insert(r.clone()));
        ids
    }

    /// Move the selection by `delta` rows among the visible boxes (↑/↓ in the sidebar).
    pub fn select_relative(&mut self, delta: isize) {
        let ids = self.box_order();
        if ids.is_empty() {
            return;
        }
        let at = self.selected.as_ref().and_then(|s| ids.iter().position(|i| i == s));
        let next = match at {
            Some(i) => (i as isize + delta).clamp(0, ids.len() as isize - 1) as usize,
            None => 0,
        };
        self.select(ids[next].clone());
    }

    // ---- box actions ---------------------------------------------------------------------

    /// Boxes, running boxes and boxes needing attention, across the scope.
    pub fn counts(&self) -> (usize, usize, usize) {
        let live: Vec<&Sandbox> =
            self.scoped_hosts().flat_map(|h| h.boxes.iter()).filter(|b| !b.is_archived()).collect();
        let running = live.iter().filter(|b| b.lifecycle() == Lifecycle::Running).count();
        let attention = live.iter().filter(|b| b.needs_attention()).count();
        (live.len(), running, attention)
    }

    /// Hosts in scope that need the recovery banner: recovering or needing action.
    pub fn troubled_hosts(&self) -> Vec<&Host> {
        self.scoped_hosts()
            .filter(|h| matches!(h.connection, Connection::Recovering { .. } | Connection::NeedsAction(_)))
            .collect()
    }
}

pub enum SidebarRow<'a> {
    Section(&'static str),
    Group { name: String, kind: Grouping, count: usize, collapsed: bool },
    Box { host: &'a Host, b: &'a Sandbox, depth: usize, has_children: bool },
}

fn presence_rank(p: Presence) -> u8 {
    match p {
        Presence::Focused => 0,
        Presence::Visible => 1,
        Presence::Hidden => 2,
    }
}

fn state_order(l: Lifecycle) -> u8 {
    match l {
        Lifecycle::Failed => 0,
        Lifecycle::Running => 1,
        Lifecycle::Starting | Lifecycle::Provisioning => 2,
        Lifecycle::Stopping => 3,
        Lifecycle::Paused => 4,
        Lifecycle::Stopped => 5,
        Lifecycle::Unknown => 6,
        Lifecycle::Archived => 7,
    }
}

/// ×0.85–1.15, fixed per host and attempt so tests can bound it and hosts don't retry in step.
fn jitter(host: &str, attempt: u32) -> f64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (host, attempt, std::process::id()).hash(&mut h);
    0.85 + (h.finish() % 10_000) as f64 / 10_000.0 * 0.30
}

/// Finder-style ordering: case-insensitive, with runs of digits compared by value.
pub fn natural_cmp(mut a: &str, mut b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    while let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) {
        let order = if x.is_ascii_digit() && y.is_ascii_digit() {
            let (n, rest_a) = a.split_at(a.bytes().take_while(u8::is_ascii_digit).count());
            let (m, rest_b) = b.split_at(b.bytes().take_while(u8::is_ascii_digit).count());
            (a, b) = (rest_a, rest_b);
            n.trim_start_matches('0').len().cmp(&m.trim_start_matches('0').len()).then(n.cmp(m))
        } else {
            a = &a[x.len_utf8()..];
            b = &b[y.len_utf8()..];
            x.to_lowercase().cmp(y.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.is_empty().cmp(&b.is_empty()).reverse()
}

#[cfg(test)]
mod tests;
