//! The app's state and what changes it. Views read this; handlers and landed jobs write it.
//! Nothing here draws, so it is tested without a window.
//!
//! The app knows several computers (hosts): the one the CLI would talk to, the CLI's other
//! saved servers, and the connections saved in Settings. Each connects, polls and recovers on its
//! own; the sidebar shows one of them or all of them (the scope).

pub mod actions;
mod approvals_glue;
pub mod audit_tools;
pub mod editor;
mod harness_glue;
pub mod home;
pub mod manager_files;
pub mod managers;
pub mod new_box;
mod onboard;
pub mod shell;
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
    HomeSecrets(Vec<home::Credential>),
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
    ShellHarnesses(shell::Reply),
    HarnessLogin(Box<shell::LoginReply>),
    HarnessDefault(shell::DefaultReply),
    Harness(Box<crate::features::harness::HarnessMsg>),
    ManagerFiles(manager_files::Reply),
    Onboarding(Box<onboarding::OnboardingMsg>),
    /// An answer for one connection of one computer; dropped, in one place, once that connection
    /// has been replaced.
    Host(Scope, HostMsg),
    PoolResources(pool_resources::Target, pool_resources::Reply),
    ActionDone {
        target: BoxRef,
        generation: u64,
        action: String,
        sheet: Option<u64>,
        result: Result<(), ClientError>,
    },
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
    pub shell: shell::Shell,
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
    notice_seen: Option<(String, (crate::app::shell::Page, Option<BoxRef>))>,
    pub pending_actions: Vec<(BoxRef, String)>,
    /// Boxes created with a repository, while the server takes their source, and why one failed.
    pub source_deliveries: std::collections::HashMap<BoxRef, new_box::SourceDelivery>,
    pub box_selection: Vec<BoxRef>,
    box_selection_anchor: Option<BoxRef>,
    pub action_sheet: Option<actions::ActionSheet>,
    action_sheet_id: u64,
    action_run: Option<actions::Run>,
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
            pending_actions: Vec::new(),
            source_deliveries: std::collections::HashMap::new(),
            box_selection: Vec::new(),
            box_selection_anchor: None,
            action_sheet: None,
            action_sheet_id: 0,
            action_run: None,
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
        s.shell.archived_open = s.prefs.shell_archived_open;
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
            shell: &self.shell,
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
            Effect::OpenPage(page) => self.shell.page = page,
            Effect::Deselect => {
                self.selected = None;
                self.live_selection = None;
            }
            Effect::AttachTerminal(target) => {
                self.live_selection = Some(target);
                self.task_rail.focus_terminal = true;
            }
            Effect::BoxAction(target, action) => self.box_action(&target, action, None),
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
            self.open_panel(shell::PanelTab::Details);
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
        let home = self.managers_shell() && self.shell.page != shell::Page::Box;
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
        let here = (self.shell.page, self.selected.clone());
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
            Msg::ShellHarnesses(reply) => self.apply_shell_harnesses(reply, now),
            Msg::HarnessLogin(reply) => self.apply_harness_login(*reply, now),
            Msg::HarnessDefault(reply) => self.apply_harness_default(reply),
            Msg::Harness(message) => self.update_harness(*message),
            Msg::ManagerFiles(reply) => self.apply_manager_files(reply),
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
            Msg::ActionDone { target, generation, action, sheet, result } => {
                if self.host(&target.host).is_none_or(|h| h.generation != generation) {
                    if let Some(sheet) = sheet {
                        self.apply_box_action_progress(
                            sheet,
                            &target,
                            Err(ClientError::new("The connection changed. Check the box’s current state.")),
                        );
                    }
                    return;
                }
                self.pending_actions.retain(|(b, a)| !(b == &target && a == &action));
                if result.is_ok() && action == "start" && self.selected.as_ref() == Some(&target) {
                    self.live_selection = Some(target.clone());
                }
                if result.is_ok() && action == "archive" && self.managers_shell() {
                    // The section opens so the box is easy to find, but it isn't ticked: a purge is
                    // permanent, and only a deliberate tick (or Purge on a row) starts one. Ticks the
                    // person made on other boxes, here or on another computer, are theirs and stay.
                    self.shell.archived_open = true;
                    self.shell.archive_picks.retain(|t| t != &target);
                }
                if let Some(sheet) = sheet {
                    if result.is_ok() && action == "purge" {
                        if let Some(h) = self.edit_host_inventory(&target.host) {
                            h.boxes.retain(|b| b.id != target.id);
                        }
                        self.reconcile_inventory_selection(&target.host);
                        self.shell.archive_picks.retain(|t| t != &target);
                    }
                    self.apply_box_action_progress(sheet, &target, result);
                    return;
                }
                match result {
                    Ok(()) => {
                        let title = self.box_title(&target);
                        self.notice = Some((format!("{} {}.", past_tense(&action), title), false));
                        self.refresh_host(&target.host);
                    }
                    Err(e) => self.notice = Some((e.message, true)),
                }
            }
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
            self.shell.manager_tab = None;
            self.shell.worker_tab = None;
            self.shell.steps_open = None;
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

    /// Run an explicit box action from the workspace or start prompt.
    pub fn box_action(&mut self, target: &BoxRef, action: &str, name: Option<String>) {
        let Some(action) = actions::Action::parse(action).filter(|a| self.can_box_action(target, *a)) else { return };
        if action == actions::Action::Purge {
            self.open_box_action(action, vec![target.clone()]);
            return;
        }
        self.dispatch_box_action(target, action, name, None);
    }

    fn dispatch_box_action(
        &mut self,
        target: &BoxRef,
        action: actions::Action,
        name: Option<String>,
        sheet: Option<u64>,
    ) {
        let Some(h) = self.host(&target.host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        let action = action.id();
        self.pending_actions.push((target.clone(), action.to_string()));
        if sheet.is_none() {
            self.notice = Some((format!("{} {}…", present_participle(action), self.box_title(target)), false));
        }
        let (target, action) = (target.clone(), action.to_string());
        self.jobs.spawn(move || {
            let mut req = Request::new(Operation::BoxAction).project(project).sandbox(&target.id).action(&action);
            if let Some(n) = name {
                req = req.named(n);
            }
            let result = client.perform(&req).map(|_| ());
            Msg::ActionDone { target, generation, action, sheet, result }
        });
    }

    pub fn is_pending(&self, target: &BoxRef) -> bool {
        self.pending_actions.iter().any(|(b, _)| b == target)
    }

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

fn past_tense(action: &str) -> &'static str {
    match action {
        "start" => "Started",
        "stop" => "Stopped",
        "restart" => "Restarted",
        "archive" => "Archived",
        "unarchive" => "Restored",
        "rename" => "Renamed",
        "purge" => "Purged",
        "upgrade" => "Upgraded",
        "repair" => "Repaired",
        _ => "Updated",
    }
}

fn present_participle(action: &str) -> &'static str {
    match action {
        "start" => "Starting",
        "stop" => "Stopping",
        "restart" => "Restarting",
        "archive" => "Archiving",
        "unarchive" => "Restoring",
        "rename" => "Renaming",
        "purge" => "Purging",
        "upgrade" => "Upgrading",
        "repair" => "Repairing",
        _ => "Updating",
    }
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
mod tests {
    use super::*;
    use crate::client::DemoClient;
    use std::sync::Arc;

    fn demo_host(id: &str, name: &str) -> Host {
        Host::new(id, name, "demo://", true, Arc::new(DemoClient::new(false)))
    }

    fn connected(hosts: Vec<Host>, prefs: Prefs) -> State {
        let mut s = State::new(hosts, prefs);
        s.jobs.set_inline(true);
        s.connect_all();
        s.tick(0.0);
        s.tick(0.0);
        s
    }

    fn demo() -> State {
        connected(vec![demo_host("local", "This Computer")], Prefs::default())
    }

    fn r(id: &str) -> BoxRef {
        BoxRef::new("local", id)
    }

    fn files_demo() -> State {
        let mut s = demo();
        s.select(r("demo-ui"));
        for _ in 0..4 {
            s.tick(0.0);
        }
        s.toggle_files();
        s.load_files("/workspace/discobox".into());
        s.tick(0.0);
        assert!(s.files.loaded);
        s
    }

    #[test]
    fn files_switch_to_the_selected_boxes_workdir_after_details_arrive() {
        let mut s = demo();
        let second = r("demo-api");
        s.box_action(&second, "start", None);
        s.select(r("demo-ui"));
        for _ in 0..4 {
            s.tick(0.0);
        }
        assert!(s.find_box(&second).unwrap().is_running());
        s.toggle_files();
        s.tick(0.0);
        assert!(s.files.loaded);
        assert_eq!(s.files.directory, "/workspace/discobox");

        s.load_files("/workspace/discobox/src".into());
        let stale_listing = s.jobs.drain().into_iter().find(|msg| matches!(msg, Msg::Files { .. })).unwrap();

        s.select(second);
        s.tick(1.0);
        assert!(!s.details.as_ref().unwrap().loaded);
        assert!(s.files.loading);
        assert!(s.files.entries.is_empty());
        assert!(s.files.error.is_none());
        let waiting_for_workdir = s.files.directory.is_empty();

        s.tick(1.0);
        s.tick(1.0);
        assert!(s.files.loaded, "new box's listing failed: {:?}", s.files.error);
        assert_eq!(s.files.directory, "/workspace/pagination");
        assert!(waiting_for_workdir, "the pane should wait for the new box's workdir");

        // Match the old listing's sequence so the box identity must reject it.
        s.load_files(s.files.directory.clone());
        s.tick(1.0);
        s.apply(stale_listing, 1.0);
        assert_eq!(s.files.directory, "/workspace/pagination");
        assert!(!s.files.entries.is_empty());
        assert!(s.files.entries.iter().all(|entry| entry.path.starts_with("/workspace/pagination/")));

        s.select(r("demo-ui"));
        for _ in 0..3 {
            s.tick(2.0);
        }
        assert!(s.files.loaded);
        assert_eq!(s.files.directory, "/workspace/discobox");
    }

    #[test]
    fn files_open_workspace_when_exec_details_have_no_primary_workdir_or_fail() {
        let shell = Exec { workdir: Some("/workspace/discobox".into()), ..Exec::default() };
        let relative = Exec { primary: true, workdir: Some("src".into()), ..Exec::default() };
        for (case, result) in [
            ("no primary exec", Ok(ExecList { execs: vec![shell], observed_at: None })),
            ("relative primary workdir", Ok(ExecList { execs: vec![relative], observed_at: None })),
            ("failed exec listing", Err(ClientError::new("Execs unavailable"))),
        ] {
            let mut s = demo();
            let target = r("demo-ui");
            s.select(target.clone());
            s.details = None;
            s.tick(0.0);
            s.jobs.drain(); // Replace the demo exec listing with this case's reply.
            s.toggle_files();
            assert!(s.files.loading);

            let details = s.details.as_ref().unwrap();
            s.apply(
                Msg::Execs { target, generation: details.generation, revision: details.exec_revision, result },
                0.0,
            );
            s.tick(0.0);
            s.tick(0.0);
            assert!(!s.files.loading && s.files.loaded, "{case} should fall back to a workspace listing");
            assert_eq!(s.files.directory, "/workspace");
            assert!(s.files.error.is_none());
            assert!(s.files.can_navigate());

            s.load_files("/workspace/discobox/src".into());
            s.tick(0.0);
            assert_eq!(s.files.directory, "/workspace/discobox/src");
        }
    }

    #[test]
    fn file_drag_debounces_hover_and_ignores_a_completion_after_leaving_the_row() {
        use crate::files::DragStatus;
        let mut s = files_demo();
        let row = "/workspace/discobox/README.md";
        s.hover_file_drag(row, true, 1.0);
        let due = s.file_drag_wake().unwrap();
        assert!(due > 1.0);
        assert!(!s.tick_file_drag(1.0));
        assert!(matches!(s.files.drag.status(row), Some(DragStatus::Downloading(0))));
        assert!(s.file_drag_item(row).is_none());

        s.hover_file_drag(row, false, 1.05);
        assert!(s.file_drag_wake().is_none());
        assert!(!s.tick_file_drag(due));

        s.hover_file_drag(row, true, 2.0);
        s.tick(3.0); // Queues the inline worker's result for the next tick.
        s.hover_file_drag(row, false, 3.0);
        s.hover_file_drag(row, true, 3.0);
        s.tick(3.0);
        assert!(matches!(s.files.drag.status(row), Some(DragStatus::Downloading(0))));
        assert!(s.file_drag_item(row).is_none(), "the previous hover's result is stale");

        s.tick(4.0);
        s.tick(4.0);
        assert!(matches!(s.files.drag.status(row), Some(DragStatus::Ready)));
        let item = s.file_drag_item(row).unwrap();
        let path = &item.paths()[0];
        let cache = path.parent().unwrap().parent().unwrap();
        assert!(std::fs::read_to_string(path).unwrap().starts_with("# Discobox"));
        s.finish_file_drag(row, rune::DragOutcome::Cancelled, 4.0);
        s.hover_file_drag(row, false, 4.0);
        assert!(!path.exists(), "leaving removes a path with no native consumers");
        drop(s);
        assert!(!cache.exists(), "the session removes the parent cache on shutdown");
    }

    #[test]
    fn a_plain_press_drags_the_selection_and_native_paths_survive_navigation() {
        use crate::files::DragStatus;
        let mut s = files_demo();
        let folder = "/workspace/discobox/src";
        let file = "/workspace/discobox/README.md";
        s.select_file_row(folder, false, true, 1.0);
        s.select_file_row(file, true, true, 1.0);
        s.select_file_row(file, false, true, 1.0);
        assert_eq!(s.files.selected.len(), 2);
        assert!(s.file_drag_item(file).is_none(), "a cold press waits for the download");

        s.tick(2.0);
        s.tick(2.0);
        assert!(matches!(s.files.drag.status(folder), Some(DragStatus::Ready)));
        let item = s.file_drag_item(file).unwrap();
        assert_eq!(item.paths().len(), 2);
        assert!(item.paths()[0].join("main.rs").is_file());
        assert!(item.paths()[1].is_file());

        s.load_files("/workspace".into());
        assert!(s.file_drag_item(file).is_none());
        assert!(item.paths().iter().all(|p| p.exists()));
        s.finish_file_drag(file, rune::DragOutcome::Copied, 2.0);
        let cleanup = s.file_drag_wake().unwrap();
        s.tick(cleanup - 1.0);
        assert!(item.paths().iter().all(|p| p.exists()), "the receiver has time to copy");
        s.tick(cleanup);
        assert!(item.paths().iter().all(|p| !p.exists()));
    }

    #[test]
    fn show_boxes_from_settings_scopes_the_workspace_and_requests_a_single_window_handoff() {
        let mut s = connected(vec![demo_host("local", "This Computer"), demo_host("lab", "Lab")], Prefs::default());
        s.select(r("demo-ui"));
        s.show_boxes_from_settings("lab");
        assert_eq!(s.prefs.scope.as_deref(), Some("lab"));
        assert!(s.selected.as_ref().is_none_or(|selected| selected.host == "lab"));
        assert!(s.host("local").unwrap().connection.is_connected());
        assert!(s.take_settings_boxes_ready());
        assert!(!s.take_settings_boxes_ready());

        s.show_boxes_from_settings("lab");
        assert!(s.take_settings_boxes_ready(), "Show Boxes still closes Settings when already scoped");
    }

    #[test]
    fn settings_connect_shows_boxes_only_after_the_inventory_loads() {
        let mut s = demo();
        s.disconnect("local");
        s.connect_from_settings("local");
        s.tick(0.0);
        assert!(s.host("local").unwrap().connection.is_connected());
        assert!(!s.take_settings_boxes_ready());
        assert!(s.prefs.scope.is_none());

        s.tick(0.0);
        assert_eq!(s.prefs.scope.as_deref(), Some("local"));
        assert!(s.take_settings_boxes_ready());
        assert!(!s.take_settings_boxes_ready());
    }

    #[test]
    fn saving_a_new_settings_computer_opens_its_boxes_after_it_connects() {
        for show_boxes_for in [Some("lab"), None] {
            let mut s = demo();
            s.sync_hosts(vec![demo_host("local", "This Computer"), demo_host("lab", "Lab")], show_boxes_for);
            for _ in 0..4 {
                s.tick(0.0);
            }
            assert!(s.host("lab").unwrap().connection.is_connected());
            assert_eq!(s.prefs.scope.as_deref(), show_boxes_for);
            assert_eq!(s.take_settings_boxes_ready(), show_boxes_for.is_some());
        }
    }

    #[test]
    fn saving_a_computer_supersedes_its_automatic_recovery() {
        let mut s = demo();
        s.hosts[0].connection = Connection::Recovering { error: "offline".into(), retry_at: 0.0 };
        let mut saved = demo_host("local", "This Computer");
        saved.config = "updated connection".into();
        s.sync_hosts(vec![saved], Some("local"));
        for _ in 0..4 {
            s.tick(0.0);
        }

        assert!(s.host("local").unwrap().connection.is_connected());
        assert_eq!(s.prefs.scope.as_deref(), Some("local"));
        assert!(s.take_settings_boxes_ready());
    }

    /// Features asking for each other forever stop at the depth limit, in order, and the app goes on.
    #[test]
    fn effects_that_ask_for_themselves_stop_at_the_depth_limit() {
        let mut s = demo();
        {
            let mut cx = crate::cx!(s);
            cx.emit(crate::cx::Effect::Cycle);
        }
        s.settle();
        assert_eq!(s.cycles_applied, crate::cx::DEPTH_LIMIT);
        assert_eq!(s.effect_depth, 0);
        assert!(s.effects.next().is_none());
    }

    #[test]
    fn a_feature_changing_prefs_through_its_cx_gets_them_saved_and_effects_run_in_order() {
        let mut s = demo();
        s.selected = None;
        let before = s.prefs.confirm_shell_close;
        {
            let mut cx = crate::cx!(s);
            cx.patch_prefs(|p| p.confirm_shell_close = !before);
            cx.emit(crate::cx::Effect::SelectBox(BoxRef::new("local", "demo-ui")));
            cx.emit(crate::cx::Effect::SelectBox(BoxRef::new("local", "demo-api")));
        }
        s.settle();
        assert_eq!(s.prefs.confirm_shell_close, !before);
        assert!(s.save_at.is_some(), "the change is scheduled to be saved");
        assert_eq!(s.selected, Some(BoxRef::new("local", "demo-api")), "the later request was applied last");
    }

    #[test]
    fn effects_open_pages_attach_and_clear_the_selection_in_order() {
        use crate::cx::Effect;
        let mut s = demo();
        let target = BoxRef::new("local", "demo-ui");
        {
            let mut cx = crate::cx!(s);
            cx.emit(Effect::SelectBox(target.clone()));
            cx.emit(Effect::OpenPage(shell::Page::Box));
            cx.emit(Effect::AttachTerminal(target.clone()));
        }
        s.settle();
        assert_eq!((s.selected.clone(), s.shell.page), (Some(target.clone()), shell::Page::Box));
        assert_eq!(s.live_selection, Some(target));
        assert!(s.view().page() == shell::Page::Box && s.view().selected.is_some());
        {
            let mut cx = crate::cx!(s);
            cx.emit(Effect::Deselect);
        }
        s.settle();
        assert!(s.selected.is_none() && s.live_selection.is_none());
    }

    /// One place drops every answer for a connection that has been replaced, whichever feature
    /// asked for it.
    #[test]
    fn an_answer_for_a_replaced_connection_is_dropped_by_the_dispatcher() {
        let mut s = demo();
        let generation = s.host("local").unwrap().generation;
        let before = s.host("local").unwrap().boxes.len();
        assert!(before > 0);
        s.apply(Msg::Host(Scope::new("local", generation + 1), HostMsg::Boxes(Ok(Vec::new()))), 1.0);
        assert_eq!(s.host("local").unwrap().boxes.len(), before, "a newer connection's answer isn't ours yet");
        s.apply(Msg::Host(Scope::new("gone", generation), HostMsg::Boxes(Ok(Vec::new()))), 1.0);
        s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Boxes(Ok(Vec::new()))), 1.0);
        assert_eq!(s.host("local").unwrap().boxes.len(), 0, "the current one lands");
        s.apply(Msg::Host(Scope::new("local", generation + 1), HostMsg::HomeSecrets(Vec::new())), 1.0);
        assert!(!s.shell.home.credentials.contains_key("local"));
        s.apply(Msg::Host(Scope::new("local", generation), HostMsg::HomeSecrets(Vec::new())), 1.0);
        assert!(s.shell.home.credentials.contains_key("local"));
    }

    #[test]
    fn a_failed_settings_connect_never_hands_off_on_retry_or_recovery() {
        for automatic in [false, true] {
            let mut s = demo();
            s.disconnect("local");
            s.connect_from_settings("local");
            let generation = s.host("local").unwrap().generation;
            s.apply(
                Msg::Host(
                    Scope::new("local", generation),
                    HostMsg::Project(Err(ClientError::new("offline").kind(ErrorKind::Transport))),
                ),
                0.0,
            );
            s.retry_host("local", automatic);
            for _ in 0..4 {
                s.tick(0.0);
            }
            assert!(s.host("local").unwrap().connection.is_connected());
            assert!(s.prefs.scope.is_none());
            assert!(!s.take_settings_boxes_ready());
        }
    }

    #[test]
    fn disconnecting_cancels_the_settings_handoff_for_an_in_flight_connect() {
        let mut s = demo();
        s.disconnect("local");
        s.connect_from_settings("local");
        s.tick(0.0);
        s.disconnect("local");
        s.tick(0.0);
        assert!(s.prefs.scope.is_none());
        assert!(!s.take_settings_boxes_ready());
    }

    #[test]
    fn file_preview_follows_keyboard_selection_and_limits_large_reads() {
        use crate::files::preview::{Body, FIRST_KB};
        use rune::{Env, Key, KeyEvent, Mods, Runtime};

        let mut s = demo();
        s.select(r("demo-ui"));
        for _ in 0..4 {
            s.tick(0.0);
        }
        s.toggle_files();
        s.tick(0.0);
        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.on_key = Some(crate::on_key);
        rt.frame(0.0);

        let (x, y) = rt.find("file-/workspace/discobox/Preview.md").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.01);
        let press = |rt: &mut Runtime<State>, key| {
            rt.key(KeyEvent { key, mods: Mods::default() });
            rt.frame(0.01);
            rt.state.tick(0.0);
            rt.frame(0.01);
        };

        press(&mut rt, Key::Text(" ".into()));
        let preview = rt.state.files.preview.as_ref().unwrap();
        assert!(preview.document().unwrap().markdown);

        press(&mut rt, Key::Right);
        let preview = rt.state.files.preview.as_ref().unwrap();
        assert_eq!(preview.entry.name, "preview.rs");
        assert_eq!(preview.document().unwrap().language.as_deref(), Some("rs"));
        press(&mut rt, Key::Command('f'));
        rt.state.files.preview.as_mut().unwrap().find.as_mut().unwrap().replace_text("println");
        press(&mut rt, Key::Enter);
        assert_eq!(rt.state.files.preview.as_ref().unwrap().matches.len(), 1);
        press(&mut rt, Key::Escape);
        assert!(rt.state.files.preview.is_none());

        let s = &mut rt.state;
        s.show_file_preview("/workspace/discobox/Discobox.png");
        s.show_file_preview("/workspace/discobox/preview.bin");
        s.tick(0.0);
        let preview = s.files.preview.as_ref().unwrap();
        assert!(matches!(
            preview.loaded.as_ref().unwrap().as_ref().unwrap().body,
            Body::Unavailable { kind: "Binary file", can_read_first: false }
        ));
        s.show_file_preview("/workspace/discobox/large.log");
        s.tick(0.0);
        let preview = s.files.preview.as_ref().unwrap();
        assert!(matches!(
            preview.loaded.as_ref().unwrap().as_ref().unwrap().body,
            Body::Unavailable { can_read_first: true, .. }
        ));
        s.preview_first_bytes();
        s.tick(0.0);
        let doc = s.files.preview.as_ref().unwrap().document().unwrap();
        assert!(doc.partial);
        assert_eq!(doc.text.len(), FIRST_KB * 1000);

        for (name, kind) in [
            ("Discobox.gif", "GIF image"),
            ("Discobox.jpg", "JPEG image"),
            ("Discobox.png", "PNG image"),
            ("Discobox.webp", "WebP image"),
            ("Preview.svg", "SVG image"),
        ] {
            s.show_file_preview(&format!("/workspace/discobox/{name}"));
            s.tick(0.0);
            let preview = s.files.preview.as_ref().unwrap();
            let Body::Image { image, kind: actual } = &preview.loaded.as_ref().unwrap().as_ref().unwrap().body else {
                panic!("{name} should decode as an image");
            };
            assert_eq!(*actual, kind);
            assert!(image.intrinsic_size().is_some());
        }
        s.toggle_files();
        assert!(s.files.preview.is_none());
    }

    #[test]
    fn worker_approval_rolls_up_to_its_lead_and_opens_the_task_review() {
        use crate::client::events::{BoxEvent, Update};

        let client = Arc::new(DemoClient::new(false));
        let studio = Host::new("studio", "Studio", "demo://", true, client.clone());
        let mut s = connected(vec![demo_host("local", "This Computer"), studio], Prefs::default());
        s.prefs.approval_notifications_enabled = false;
        s.prefs.scope = Some("local".into());
        s.select(r("demo-ui"));

        let worker = BoxRef::new("studio", "demo-api");
        let lead = BoxRef::new("studio", "demo-ui");
        let generation = s.host("studio").unwrap().generation;
        let send = |s: &mut State, now| {
            let event: BoxEvent = serde_json::from_value(serde_json::json!({
                "projectId":"demo", "sandboxId":"demo-api", "parentSandboxId":"demo-ui",
                "name":"Review API pagination", "state":"ready", "displayState":"stopped", "runtimeState":"stopped"
            }))
            .unwrap();
            let update = Update::Upsert(Box::new(event));
            s.apply(Msg::Host(Scope::new("studio", generation), HostMsg::Events(update)), now);
            s.tick(now + 0.5);
            s.tick(now + 0.5);
        };
        assert_eq!(s.approvals.count(), 0);

        client.set_worker_approval_pending(true);
        send(&mut s, 0.1);
        assert_eq!(s.active_host().unwrap().id, "local");
        assert_eq!(s.approvals.count(), 1);
        assert_eq!(s.approvals.count_for_box("local", &worker.id), 0);
        assert_eq!(s.approvals.count_for_box(&lead.host, &lead.id), 0);

        s.prefs.scope = None;
        let family = s.inbox_families().into_iter().find(|f| f.lead.key() == ("studio", "demo-ui")).unwrap();
        assert_eq!(family.state(), work::WorkState::NeedsYou);
        let source = family.status_source();
        assert_eq!(source.key(), ("studio", "demo-api"));
        assert_eq!(source.activity.as_ref().unwrap().approvals, 1);
        assert_eq!(work::status_label(source), "Needs approval");

        s.open_lead(lead);
        s.open_task(worker.clone());
        s.tick(0.6);
        let mut runtime = rune::Runtime::new(s, crate::ui::view, (1350.0, 900.0), rune::Env::new(true, 1.0));
        runtime.frame(0.0);
        let tree = runtime.accessibility_json();
        fn find_button(node: &serde_json::Value) -> Option<&serde_json::Value> {
            if node["name"] == "Review approvals (1)" && node["role"] == "button" {
                return Some(node);
            }
            node["children"].as_array()?.iter().find_map(find_button)
        }
        let button = find_button(&tree).expect("worker approval review button in the task pane");
        let key = button["key"].as_str().unwrap();
        assert!(runtime.accessibility_action(key, rune::accesskit::Action::Click, None));
        runtime.frame(0.0);
        let s = &runtime.state;
        assert_eq!(s.approvals.box_scope().as_ref(), Some(&(worker.host, worker.id)));
        assert_eq!(s.approvals.rows().next().unwrap().key.id, "demo-worker-consent");

        runtime.state.close_approvals();
        client.set_worker_approval_pending(false);
        send(&mut runtime.state, 0.7);
        assert_eq!(runtime.state.approvals.count(), 0);
    }

    #[test]
    fn new_box_creates_and_opens_a_demo_manager_with_the_selected_repository() {
        let mut s = demo();
        s.open_new_box();
        s.tick(0.0);

        let d = s.new_box.as_mut().unwrap();
        assert_eq!(d.pool, "local");
        assert_eq!(d.harness, "demo-harness");
        d.repository = TextEdit::new(" example/project ");
        d.prompt = TextEdit::new("Review the new layout.");
        d.manager = new_box::ManagerAccess::On;
        d.pool = "remote".into();
        assert!(s.new_box.as_ref().unwrap().create_blocker(&s).is_some());
        s.create_new_box();
        assert!(!s.new_box.as_ref().unwrap().creating);

        let d = s.new_box.as_mut().unwrap();
        d.pool = "local".into();
        d.add_secret();
        d.secrets[0].environment = TextEdit::new("OBOT_MCP_TOKEN");
        d.secrets[0].host = TextEdit::new("HTTPS://mcp.example.com");
        d.secrets[0].token = TextEdit::new("fixture-token");
        assert!(s.new_box.as_ref().unwrap().create_blocker(&s).is_some());

        let d = s.new_box.as_mut().unwrap();
        d.secrets[0].host = TextEdit::new("MCP.EXAMPLE.COM");
        let payload = d.secret_payload().unwrap().unwrap();
        assert_eq!(payload["secrets"][0]["host"], "mcp.example.com");
        s.create_new_box();
        s.create_new_box();
        for _ in 0..4 {
            s.tick(1.0);
        }
        assert!(s.new_box.is_none());
        let (_, b) = s.selected_box().unwrap();
        assert_eq!(b.id, "demo-new-1");
        assert_eq!(b.discobox_api, Some(true));
        assert_eq!(b.repository().as_deref(), Some("example/project"));
        assert_eq!(s.hosts[0].boxes.len(), 7);
        let screen = s.details.as_ref().unwrap().screen.as_ref().unwrap();
        assert!(screen.lines.iter().any(|line| line.contains("Review the new layout.")));
    }

    #[test]
    fn new_box_on_iroh_dispatches_an_empty_box() {
        use crate::client::Client;
        use std::sync::atomic::{AtomicBool, Ordering};

        struct RemoteFixture {
            demo: DemoClient,
            reject_first: AtomicBool,
        }

        impl Client for RemoteFixture {
            fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
                if request.operation == Operation::CreateBox {
                    assert_eq!(request.repository.as_deref(), Some(""));
                    assert_eq!(request.project_id.as_deref(), Some("demo"));
                    assert_eq!(request.harness_id.as_deref(), Some("demo-harness"));
                    assert_eq!(request.pool_id.as_deref(), Some("local"));
                    assert_eq!(request.prompt.as_deref(), Some("Set up a workspace."));
                    if self.reject_first.swap(false, Ordering::Relaxed) {
                        return Err(ClientError::new("The selected pool is no longer accepting boxes."));
                    }
                }
                self.demo.perform(request)
            }
        }

        let address = "discobox://d1-dtztd73-fe72z95-54a1b3e-nfj0xh3-dw4rebf-6ep2hhn-ebaqm88-eewbp0v";
        assert!(matches!(
            crate::net::endpoint::Endpoint::parse(address),
            Ok(crate::net::endpoint::Endpoint::Iroh { .. })
        ));
        let client = Arc::new(RemoteFixture { demo: DemoClient::new(false), reject_first: AtomicBool::new(true) });
        let mut s = connected(vec![Host::new("lab", "Lab", address, false, client)], Prefs::default());
        s.open_new_box();
        s.tick(0.0);

        let d = s.new_box.as_mut().unwrap();
        d.repository = TextEdit::new("  ");
        d.prompt = TextEdit::new("Set up a workspace.");
        let mut runtime = rune::Runtime::new(s, crate::ui::view, (1350.0, 900.0), rune::Env::new(true, 1.0));
        let click_create = |runtime: &mut rune::Runtime<State>| {
            let (x, y) = runtime.find("new-box-create").unwrap();
            runtime.pointer_down(x, y);
            runtime.pointer_up(x, y);
            runtime.frame(0.01);
        };
        runtime.frame(0.0);
        click_create(&mut runtime);
        assert!(runtime.state.new_box.as_ref().unwrap().creating);
        runtime.update(|s, _| {
            s.tick(0.1);
        });
        runtime.frame(0.01);
        assert!(runtime.accessibility_json().to_string().contains("The selected pool is no longer accepting boxes."));
        click_create(&mut runtime);
        assert!(runtime.state.new_box.as_ref().unwrap().creating);
        click_create(&mut runtime);
        let s = &mut runtime.state;
        for _ in 0..4 {
            s.tick(1.0);
        }
        assert!(s.new_box.is_none());
        let (host, box_) = s.selected_box().unwrap();
        assert_eq!(host.id, "lab");
        assert_eq!(box_.id, "demo-new-1");
        assert_eq!(host.boxes.len(), 7);
    }

    /// A box created with a repository sits in `awaiting_source` while the server takes it. The
    /// fixture answers like a server: the create names the source, and delivery is a request of
    /// its own whose failure the box then says.
    #[test]
    fn new_box_with_a_repository_delivers_its_source_and_says_why_it_could_not() {
        use crate::client::Client;
        use serde_json::json;
        use std::sync::Mutex;

        type Seen = (Operation, Option<String>, Option<String>);

        struct Server {
            demo: DemoClient,
            seen: Mutex<Vec<Seen>>,
            delivery: Mutex<std::collections::VecDeque<crate::client::Result<()>>>,
        }

        impl Client for Server {
            fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
                self.seen.lock().unwrap().push((
                    request.operation,
                    request.repository.clone(),
                    request.sandbox_id.clone(),
                ));
                match request.operation {
                    Operation::CreateBox => {
                        let mut b: serde_json::Value =
                            serde_json::from_slice(&self.demo.perform(request)?).expect("box");
                        b["config"]["source"] = json!({"kind": "git", "slug": "project", "delivery": "cache", "url": "https://example.test/o/project.git"});
                        b["runtime"] = json!({"state": "awaiting_source"});
                        Ok(serde_json::to_vec(&b).unwrap())
                    }
                    Operation::DeliverSource => {
                        self.delivery.lock().unwrap().pop_front().expect("one delivery").map(|()| b"{}".to_vec())
                    }
                    // The inventory a refresh reads still has the box waiting for its source.
                    Operation::Sandboxes => {
                        let mut list: serde_json::Value =
                            serde_json::from_slice(&self.demo.perform(request)?).expect("list");
                        for b in list["sandboxes"].as_array_mut().unwrap() {
                            if b["id"] == "demo-new-1" {
                                b["runtime"] = json!({"state": "awaiting_source"});
                            }
                        }
                        Ok(serde_json::to_vec(&list).unwrap())
                    }
                    _ => self.demo.perform(request),
                }
            }
        }

        for (outcome, failure) in [
            (Ok(()), None),
            (
                Err(ClientError::new("git.example.test/o/project.git needs Git credentials to be read.")),
                Some(
                    "box demo-new-1 was created but source delivery failed; do not create again: git.example.test/o/project.git needs Git credentials to be read.",
                ),
            ),
        ] {
            let server = Arc::new(Server {
                demo: DemoClient::new(false),
                seen: Mutex::new(Vec::new()),
                delivery: Mutex::new([outcome].into()),
            });
            let address = "discobox://d1-dtztd73-fe72z95-54a1b3e-nfj0xh3-dw4rebf-6ep2hhn-ebaqm88-eewbp0v";
            let mut s = connected(vec![Host::new("lab", "Lab", address, false, server.clone())], Prefs::default());
            s.open_new_box();
            s.tick(0.0);
            s.new_box.as_mut().unwrap().repository = TextEdit::new(" example/project@main ");
            assert_eq!(s.new_box.as_ref().unwrap().create_blocker(&s), None);
            s.create_new_box();
            for _ in 0..4 {
                s.tick(1.0);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let target = BoxRef::new("lab", "demo-new-1");
            let (_, created) = s.selected_box().unwrap();
            assert!(created.is_awaiting_source());
            let seen = server.seen.lock().unwrap().clone();
            let create = seen.iter().find(|(op, ..)| *op == Operation::CreateBox).unwrap();
            assert_eq!(create.1.as_deref(), Some("example/project@main"));
            let delivery = seen.iter().find(|(op, ..)| *op == Operation::DeliverSource).unwrap();
            assert_eq!(delivery.2.as_deref(), Some("demo-new-1"));
            match failure {
                None => {
                    assert!(!s.source_deliveries.contains_key(&target));
                    let (_, b) = s.selected_box().unwrap();
                    assert_eq!(s.preparation_status(&target, b).as_deref(), Some("waiting for source delivery"));
                }
                Some(message) => {
                    let (_, b) = s.selected_box().unwrap();
                    assert_eq!(s.preparation_status(&target, b).as_deref(), Some(message));
                }
            }
        }
    }

    #[test]
    fn changing_computers_clears_secrets_and_drops_a_stale_catalog() {
        let mut s = connected(vec![demo_host("local", "This Computer"), demo_host("lab", "Lab")], Prefs::default());
        s.open_new_box();
        let d = s.new_box.as_mut().unwrap();
        d.repository = TextEdit::new("example/project");
        d.add_secret();
        d.secrets[0].token = TextEdit::new("fixture-token");
        s.choose_new_box_host("lab");
        let mut answers = s.jobs.drain();
        let current = answers.pop().unwrap();
        s.apply(current, 0.0);
        s.new_box.as_mut().unwrap().pool = "remote".into();
        for answer in answers {
            s.apply(answer, 0.0);
        }
        let d = s.new_box.as_ref().unwrap();
        assert_eq!(d.host, "lab");
        assert_eq!(d.pool, "remote");
        assert_eq!(d.repository.text, "example/project");
        assert!(d.secrets.is_empty());
    }

    #[test]
    fn bulk_actions_archive_and_purge_only_after_exact_confirmation() {
        use actions::Action;
        let mut s = demo();
        let targets = vec![r("demo-ui"), r("demo-api")];
        s.open_box_action(Action::Purge, targets.clone());
        assert!(s.action_sheet.is_none());

        s.open_box_action(Action::Archive, targets.clone());
        s.submit_action_sheet();
        s.tick(0.1);
        assert_eq!(s.action_sheet.as_ref().unwrap().progress, 1);
        for _ in 0..4 {
            s.tick(0.2);
        }
        assert_eq!(s.action_sheet.take().unwrap().summary.unwrap().accepted, 2);
        assert!(targets.iter().all(|t| s.host("local").unwrap().find(&t.id).unwrap().is_archived()));
        // Archiving takes a moment on a server, and a purge is refused until it is over.
        s.open_box_action(Action::Purge, targets.clone());
        assert!(s.action_sheet.is_none(), "not while archiving");
        for _ in 0..4 {
            s.refresh_host("local");
            s.tick(0.25);
        }

        s.open_box_action(Action::Purge, targets.clone());
        s.action_sheet.as_mut().unwrap().input = TextEdit::new("delete");
        s.submit_action_sheet();
        assert!(!s.action_sheet.as_ref().unwrap().working());
        s.action_sheet.as_mut().unwrap().input = TextEdit::new("DELETE");
        s.submit_action_sheet();
        for _ in 0..4 {
            s.tick(0.3);
        }
        assert!(s.action_sheet.is_none());
        assert!(targets.iter().all(|t| s.host("local").unwrap().find(&t.id).is_none()));
    }

    #[test]
    fn rename_is_validated_and_transitioning_boxes_reject_actions() {
        use actions::Action;
        let mut s = demo();
        let id = r("demo-ui");
        s.open_box_action(Action::Rename, vec![id.clone()]);
        s.action_sheet.as_mut().unwrap().input = TextEdit::new("é".repeat(65));
        s.submit_action_sheet();
        assert!(!s.action_sheet.as_ref().unwrap().working());

        s.action_sheet.as_mut().unwrap().input = TextEdit::new("  Render preview  ");
        s.submit_action_sheet();
        for _ in 0..3 {
            s.tick(1.0);
        }
        assert_eq!(s.box_title(&id), "Render preview");
        assert!(s.action_sheet.is_none());

        let box_ = s.hosts[0].boxes.iter_mut().find(|b| b.id == id.id).unwrap();
        box_.runtime.display_state = Some("archiving".into());
        assert!(Action::ALL.into_iter().all(|a| !s.can_box_action(&id, a)));
        s.box_action(&id, "archive", None);
        assert!(s.pending_actions.is_empty());
    }

    #[test]
    fn settings_notice_is_visible_without_a_selected_box() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");
        std::fs::write(&path, b"{").unwrap();
        let mut s = State::new(Vec::new(), Prefs::default());
        s.notice = Some((Prefs::load_from(&path).unwrap_err(), true));

        let mut rt = rune::Runtime::new(s, crate::ui::view, (1320.0, 850.0), rune::Env::new(true, 1.0));
        rt.frame(0.0);
        assert!(rt.find("notice-dismiss").is_some());
    }

    #[test]
    fn opening_the_last_lead_saves_the_closed_inspector() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");
        let mut s = demo();
        let lead = r("demo-ui");
        s.select(lead.clone());
        s.prefs_path = Some(path.clone());
        s.flush_prefs();
        assert!(Prefs::load_from(&path).unwrap().inspector_open);

        s.open_lead(lead);
        s.tick(SAVE_DELAY);
        assert!(!Prefs::load_from(&path).unwrap().inspector_open);
    }

    #[test]
    fn quit_and_window_close_flush_pending_settings_before_the_debounce() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");
        let mut s = demo();
        s.prefs_path = Some(path.clone());

        crate::flush_prefs_on_exit(&mut s, &mut rune::Tx::default());
        assert!(!path.exists());
        s.set_grouping(Grouping::Parent);
        assert!(s.save_at.unwrap() > s.now);

        crate::flush_prefs_on_exit(&mut s, &mut rune::Tx::default());
        assert_eq!(Prefs::load_from(&path).unwrap().box_grouping, Grouping::Parent);
        assert!(s.save_at.is_none());

        // If Rune runs both hooks, the second flush must leave the saved file alone.
        let original = std::fs::read_to_string(&path).unwrap();
        let with_whitespace = format!("{original}\n");
        std::fs::write(&path, &with_whitespace).unwrap();
        crate::flush_prefs_on_exit(&mut s, &mut rune::Tx::default());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), with_whitespace);
    }

    #[test]
    fn opening_a_lead_restores_layout_and_focuses_the_agent_even_if_it_is_already_selected() {
        let mut s = demo();
        let lead = r("demo-ui");
        s.select(lead.clone());
        for _ in 0..4 {
            s.tick(0.0);
        }
        s.show_terminal("shell-1");
        s.toggle_agent_maximized();
        s.toggle_focus_mode();
        s.prefs.inspector_open = true;
        s.open_lead(lead.clone());
        assert!(!s.in_focus_mode());
        assert!(!s.agent_maximized());
        assert!(!s.prefs.inspector_open);
        assert!(s.task_rail_visible());
        assert!(s.take_agent_focus());
        assert_eq!(s.details.as_ref().unwrap().exec.as_deref(), Some("agent-1"));
        assert_eq!(s.selected.as_ref(), Some(&lead));
        s.toggle_agent_maximized();
        assert!(!s.task_rail_visible());
        s.toggle_agent_maximized();
        s.toggle_inspector();
        assert!(!s.task_rail_visible());
    }

    #[test]
    fn task_files_open_preview_and_stage_worker_files() {
        use rune::{Env, Key, KeyEvent, Mods, Runtime};
        use task_rail::Tab;

        let mut s = demo();
        let lead = r("demo-ui");
        let child = r("demo-api");
        s.open_lead(lead.clone());
        s.open_task(child.clone());
        s.pick_task_tab(Tab::Files);
        settle_terminal(&mut s);
        assert!(!s.find_box(&child).unwrap().has_running_runtime());
        assert!(s.files.identity.is_none());

        s.box_action(&child, "start", None);
        settle_terminal(&mut s);
        assert_eq!(s.files.directory, "/workspace/pagination");
        assert!(s.terminal().is_some());
        assert!(s.terminal_in(terminal::Slot::Task).is_none());

        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.on_key = Some(crate::on_key);
        rt.frame(1.0);
        let (x, y) = rt.find("file-/workspace/pagination/src").unwrap();
        rt.pointer_move(x, y);
        for _ in 0..2 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        }
        rt.frame(1.1);
        settle_terminal(&mut rt.state);
        assert_eq!(rt.state.files.directory, "/workspace/pagination/src");
        rt.invalidate();
        rt.frame(1.2);
        let path = "/workspace/pagination/src/main.rs";
        let (x, y) = rt.find(&format!("file-{path}")).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.21);
        rt.key(KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() });
        rt.frame(1.22);
        settle_terminal(&mut rt.state);
        assert!(rt.state.files.preview.as_ref().unwrap().document().is_some());
        rt.state.close_file_preview();

        rt.state.hover_file_drag(path, true, 1.3);
        let due = rt.state.file_drag_wake().unwrap();
        rt.state.tick(due);
        rt.state.tick(due);
        let staged = rt.state.file_drag_item(path).unwrap();
        assert!(std::fs::read_to_string(&staged.paths()[0]).unwrap().contains("Hello from a box"));
        rt.state.box_action(&r("demo-api"), "stop", None);
        settle_terminal(&mut rt.state);
        assert_eq!(rt.state.files.directory, "/workspace/pagination/src");
        assert_eq!(rt.state.files.entries[0].path, path);
        assert!(rt.state.files.is_saved());
        assert!(!rt.state.files.can_transfer());
        rt.state.close_task_pane();
        settle_terminal(&mut rt.state);
        assert!(rt.state.files.identity.is_none());
        assert!(rt.state.files.entries.is_empty());
        assert_eq!(rt.state.selected.as_ref(), Some(&lead));
    }

    #[test]
    fn task_changes_uses_the_box_diff_and_reads_saved_output_after_stop() {
        use rune::{Env, Runtime};
        use task_rail::{Changes, Tab};

        // The fixture uses the same server-shaped client path without opening a connection.
        let (mut s, client) = live_terminal_fixture_with_prefs(Prefs::default());
        let lead = r("demo-ui");
        let child = r("demo-api");
        s.open_lead(lead.clone());
        s.open_task(child.clone());
        s.pick_task_tab(Tab::Changes);
        settle_terminal(&mut s);
        assert!(!client.operations(&child.id).contains(&Operation::OpenTool));

        s.box_action(&child, "start", None);
        settle_terminal(&mut s);
        let changes = |s: &State| match &s.task_rail.surface.pane().unwrap().changes {
            Changes::Session(session) => session.screen.clone().unwrap(),
            _ => panic!("expected a diff session"),
        };
        assert!(changes(&s).lines.iter().any(|line| line == "+ Verify API pagination."));
        assert!(s.extras.session.is_none());
        assert_eq!(s.selected.as_ref(), Some(&lead));

        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(1.0);
        assert!(rt.find("task-changes-session").is_some());
        rt.state.box_action(&child, "stop", None);
        settle_terminal(&mut rt.state);
        rt.state.close_task_pane();
        rt.state.open_task(child.clone());
        rt.state.pick_task_tab(Tab::Changes);
        settle_terminal(&mut rt.state);
        assert!(changes(&rt.state).exited);
        assert_eq!(client.operations(&child.id).iter().filter(|op| **op == Operation::OpenTool).count(), 1);
        rt.frame(1.1);
        assert!(rt.find("start-task").is_some());
        assert!(rt.find("task-changes-session").is_some());
    }

    #[test]
    fn task_services_opens_and_copies_the_workers_ports() {
        use crate::services::Slot;
        use rune::{Env, Runtime};
        use task_rail::Tab;

        let (mut s, client) = live_terminal_fixture_with_prefs(Prefs::default());
        let lead = r("demo-ui");
        let child = r("demo-api");
        s.open_lead(lead.clone());
        s.open_task(child.clone());
        s.pick_task_tab(Tab::Services);
        settle_terminal(&mut s);
        assert!(!client.operations(&child.id).iter().any(|op| matches!(op, Operation::Sandbox | Operation::Services)));
        assert!(s.services_in(Slot::Task).ports().next().is_none());

        s.box_action(&child, "start", None);
        settle_terminal(&mut s);
        let task_services = s.services_in(Slot::Task);
        assert!(task_services.is_for(&child.host, &child.id));
        assert_eq!(task_services.rows.len(), 2);
        let task_http = task_services.ports().find(|f| f.report.port == 5173).unwrap().address();
        let task_tcp = task_services.ports().find(|f| f.report.port == 5432).unwrap();
        let task_address = task_tcp.address();
        let task_https = task_tcp.url("https").unwrap();
        assert!(s.services.is_for(&lead.host, &lead.id));
        assert_ne!(task_http, s.services.ports().find(|f| f.report.port == 5173).unwrap().address());

        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        rt.frame(1.0);
        let click = |rt: &mut Runtime<State>, key, at| {
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(at);
        };
        click(&mut rt, "port-5173-false/open", 1.01);
        assert_eq!(rt.take_url_requests(), [task_http]);
        click(&mut rt, "port-5432-false/open", 1.02);
        assert!(rt.popup_menu().unwrap().find("copy").is_some());
        rt.resolve_popup(Some("https")).unwrap();
        rt.frame(1.03);
        assert_eq!(rt.take_url_requests(), [task_https]);
        click(&mut rt, "port-5432-false/open", 1.04);
        rt.resolve_popup(Some("copy")).unwrap();
        rt.frame(1.05);
        assert_eq!(clipboard.content().unwrap().text(), task_address);
        assert_eq!(rt.state.selected.as_ref(), Some(&lead));

        rt.state.box_action(&child, "stop", None);
        settle_terminal(&mut rt.state);
        assert_eq!(rt.state.services_in(Slot::Task).rows.len(), 2);
        assert!(rt.state.services_in(Slot::Task).ports().next().is_none());
        assert!(!rt.state.find_box(&child).unwrap().has_running_runtime());
        rt.invalidate();
        rt.frame(1.1);
        assert!(rt.find("start-task").is_some());
    }
    #[test]
    fn task_services_say_finding_ports_until_the_workers_services_arrive() {
        use crate::services::Slot;
        use rune::{Env, Runtime};
        use task_rail::Tab;

        let (mut s, _client) = live_terminal_fixture_with_prefs(Prefs::default());
        let child = r("demo-api");
        s.open_lead(r("demo-ui"));
        s.box_action(&child, "start", None);
        settle_terminal(&mut s);
        s.open_task(child.clone());
        s.pick_task_tab(Tab::Services);
        settle_terminal(&mut s);
        // Reopen the worker's pane with the services read still in flight. Its forwards come
        // back at once; its services take a round trip.
        s.close_task_pane();
        s.tick(2.0);
        s.open_task(child.clone());
        s.pick_task_tab(Tab::Services);
        s.jobs.set_inline(false);
        s.tick(3.0);
        assert!(s.services_in(Slot::Task).reading);
        assert!(s.services_in(Slot::Task).ports().next().is_some());

        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(3.0);
        let tree = rt.a11y_json();
        assert!(tree.contains("Finding ports…"), "no loading state while the services read is in flight");
        assert!(!tree.contains("Other ports"), "ports listed before their services arrived");
        assert!(rt.find("reconnect-ports").is_none());

        rt.state.jobs.set_inline(true);
        settle_terminal(&mut rt.state);
        rt.invalidate();
        rt.frame(4.0);
        let tree = rt.a11y_json();
        assert!(!tree.contains("Finding ports…"));
        assert!(tree.contains("Development server"));
        assert!(rt.find("port-5173-false/open").is_some());

        // Opening the desktop relists the services for a fresh key. The rows on screen stay up
        // while that read is in flight.
        rt.state.jobs.set_inline(false);
        rt.state.open_desktop_in(Slot::Task, child.clone());
        rt.state.tick(5.0);
        assert!(rt.state.services_in(Slot::Task).reading);
        assert!(rt.state.services_in(Slot::Task).desktop_access().is_none(), "the relist forgot the old key");
        rt.invalidate();
        rt.frame(5.0);
        let tree = rt.a11y_json();
        assert!(!tree.contains("Finding ports…"), "a relist flashed the loading state");
        assert!(rt.find("port-5173-false/open").is_some());
    }

    #[test]
    fn local_box_link_uses_the_current_computer_and_does_not_start_a_stopped_box() {
        let mut s = demo();
        s.select(r("demo-ui"));
        s.receive_box_link("discobox:///demo-api");
        s.tick(1.0);
        settle_terminal(&mut s);
        assert!(s.pending_actions.is_empty());
        assert!(!s.can_open_editor());
        assert_eq!(s.selected.as_ref(), Some(&r("demo-api")));
        assert!(s.details.as_ref().unwrap().screen.is_some());
        assert_eq!(s.selected_box().unwrap().1.lifecycle(), Lifecycle::Stopped);
    }

    #[test]
    fn shell_companions_open_split_rename_and_close_in_demo() {
        let mut s = demo();
        s.select(r("demo-ui"));
        for _ in 0..3 {
            s.tick(0.0);
        }
        s.toggle_shells();
        s.new_shell(true);
        s.new_shell(true);
        for _ in 0..5 {
            s.tick(1.0);
        }
        assert_eq!(s.shell_layout().unwrap().visible(), ["shell-1", "shell-2"]);
        s.shell_orientation(true);
        assert!(s.shell_layout().unwrap().side_by_side);
        assert_eq!(s.details.as_ref().unwrap().execs.iter().filter(|e| e.is_shell()).count(), 2);
        assert!(s.details.as_ref().unwrap().previews["agent-1"].screen.is_some());
        s.move_shell_pane(1);
        assert_eq!(s.details.as_ref().unwrap().exec.as_deref(), Some("agent-1"));
        assert_eq!(s.shell_layout().unwrap().visible(), ["shell-1", "shell-2"]);

        s.request_shell_rename("shell-2");
        let Some(shells::ShellDialog::Rename { name, .. }) = &mut s.shell_dialog else { panic!("rename dialog") };
        **name = TextEdit::new(" Build logs ");
        s.confirm_shell_rename();
        let shell = s.details.as_ref().unwrap().execs.iter().find(|e| e.id == "shell-2").unwrap();
        assert_eq!(s.shell_title(shell), "Build logs");

        s.request_shell_close("agent-1");
        assert!(s.shell_dialog.is_none());
        s.request_shell_close("shell-2");
        let Some(shells::ShellDialog::Close { forget, .. }) = &mut s.shell_dialog else { panic!("close dialog") };
        *forget = true;
        s.confirm_shell_close();
        for _ in 0..5 {
            s.tick(2.0);
        }
        assert!(!s.prefs.confirm_shell_close);
        assert_eq!(s.shell_layout().unwrap().visible(), ["shell-1"]);
        assert!(!s.details.as_ref().unwrap().execs.iter().any(|e| e.id == "shell-2"));

        s.hide_shells();
        assert!(s.shell_layout().unwrap().visible().is_empty());
        s.toggle_shells();
        assert_eq!(s.shell_layout().unwrap().visible(), ["shell-1"]);
    }

    #[test]
    fn a_snapshot_pane_becomes_the_live_terminal_when_it_is_clicked() {
        let mut s = demo();
        s.select(r("demo-ui"));
        for _ in 0..3 {
            s.tick(0.0);
        }
        s.toggle_shells();
        s.new_shell(true);
        for _ in 0..5 {
            s.tick(1.0);
        }
        let shown = |s: &State| s.details.as_ref().unwrap().exec.clone().unwrap();
        assert!(shown(&s).starts_with("shell-"), "a shell is live: {}", shown(&s));
        s.bring_pane_forward("agent-1");
        assert_eq!(shown(&s), "agent-1", "the agent's snapshot was clicked");
        let shell = s.details.as_ref().unwrap().execs.iter().find(|e| e.is_shell()).unwrap().id.clone();
        s.bring_pane_forward(&shell);
        assert_eq!(shown(&s), shell, "and a shell's snapshot the same");
        assert!(s.take_terminal_focus(), "a click asks for the keyboard too, once");
        assert!(!s.take_terminal_focus());
        s.bring_pane_forward("nope");
        assert_eq!(shown(&s), shell, "an unknown pane changes nothing");
        assert!(!s.take_terminal_focus(), "and asks for nothing");
        s.bring_pane_forward(&shell);
        assert!(s.take_terminal_focus(), "clicking the pane that is already live still gives it the keyboard");
    }

    #[test]
    fn a_stopped_box_can_show_a_saved_shell_without_starting() {
        let mut s = demo();
        s.select(r("demo-api"));
        for _ in 0..4 {
            s.tick(0.0);
        }
        s.toggle_shells();
        s.new_shell(false);
        s.request_shell_close("shell-1");
        for _ in 0..3 {
            s.tick(1.0);
        }
        assert!(s.shell_dialog.is_none());
        assert_eq!(s.shell_layout().unwrap().visible(), ["shell-1"]);
        assert!(s.details.as_ref().unwrap().screen.as_ref().unwrap().exited);
        assert_eq!(s.selected_box().unwrap().1.lifecycle(), Lifecycle::Stopped);
    }

    #[test]
    fn link_lookups_do_not_connect_to_an_unconfigured_host() {
        let mut s = demo();
        s.receive_box_link("discobox://unconfigured.example/demo-ui");
        s.tick(1.0);
        assert!(s.editor.link_error.as_deref().unwrap().contains("not connected"));
        assert_eq!(s.hosts.len(), 1);
    }

    #[test]
    fn audit_follows_deduplicates_filters_and_exports_a_demo_recording() {
        use audit_tools::Part;
        let mut s = demo();
        s.select(r("demo-ui"));
        s.open_audit();
        s.tick(1.0);
        let audit = s.extras.audit.as_ref().unwrap();
        assert_eq!(audit.records.len(), 2);
        assert_eq!(audit.record().unwrap().source, "HTTP");
        s.tick(4.0);
        s.tick(4.1);
        assert_eq!(s.extras.audit.as_ref().unwrap().records.len(), 2);

        s.read_audit_body(Part::Response);
        s.tick(4.2);
        let preview = s.extras.audit.as_ref().unwrap().body.as_ref().unwrap();
        assert!(preview.value.as_ref().unwrap().as_ref().unwrap().contains("Offline recording"));
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("recording.bin");
        std::fs::write(&path, "Existing recording").unwrap();
        s.save_audit_body(Part::Response, "demo-http", path.clone());
        s.tick(4.3);
        let contents = std::fs::read(&path).unwrap();
        assert_eq!(contents, br#"{"message":"Offline recording"}"#);

        s.extras.audit.as_mut().unwrap().query = TextEdit::new("Agent started");
        s.tick(5.0);
        assert_eq!(s.extras.audit.as_ref().unwrap().filtered().count(), 2);
        s.tick(5.2);
        assert_eq!(s.extras.audit.as_ref().unwrap().filtered().count(), 1);
        assert_eq!(s.extras.audit.as_ref().unwrap().record().unwrap().source, "Hooks");
        s.select(r("demo-api"));
        s.tick(5.3);
        assert!(s.extras.audit.is_none());
    }

    #[test]
    fn manual_refresh_pauses_audit_follow_and_its_wake() {
        let mut s = demo();
        s.select(r("demo-ui"));
        s.open_audit();
        s.tick(1.0);
        assert!(s.extras_wake().is_some());

        s.prefs.discobox_refresh_policy.manual = true;
        s.tick(10.0);
        assert!(s.extras_wake().is_none());
        assert!(!s.extras.audit.as_ref().unwrap().loading);
        s.read_audit(false);
        assert!(s.extras.audit.as_ref().unwrap().loading);
        s.tick(10.1);

        s.prefs.discobox_refresh_policy.manual = false;
        assert!(s.extras_wake().is_some());
        s.tick(20.0);
        assert!(s.extras.audit.as_ref().unwrap().loading);
    }

    #[test]
    fn tools_open_a_demo_review_and_another_agent_beside_the_current_box() {
        let mut s = demo();
        s.select(r("demo-ui"));
        s.open_tools();
        s.tick(0.1);
        let t = s.extras.tools.as_mut().unwrap();
        assert_eq!(t.tools.len(), 3);
        t.base = TextEdit::new("--bad-option");
        t.head = TextEdit::new("feature");
        assert!(!t.can_review());
        t.base = TextEdit::new("main");
        s.launch_tool(Some("ai.discobox.diff"), true);
        for _ in 0..4 {
            s.tick(0.2);
        }
        let session = s.extras.session.as_ref().unwrap();
        assert_eq!(session.exec.title(), "Changes");
        assert_eq!(session.exec.metadata["review"], "true");
        assert!(session.screen.is_some());
        assert_eq!(s.selected.as_ref(), Some(&r("demo-ui")));

        s.open_tools();
        s.tick(0.3);
        s.launch_tool(None, false);
        for _ in 0..3 {
            s.tick(0.4);
        }
        assert!(s.extras.session.as_ref().unwrap().exec.is_harness());
        assert_eq!(s.selected.as_ref(), Some(&r("demo-ui")));
    }

    #[test]
    fn forwards_follow_the_workspace_and_drop_when_the_box_stops() {
        let mut s = demo();
        s.select(r("demo-ui"));
        for _ in 0..3 {
            s.tick(0.0);
        }
        assert!(s.services.ports().any(|f| f.report.port == 5173));
        assert!(s.services.rows.iter().any(|row| row.id == "web"));
        s.toggle_inspector();
        s.tick(0.0);
        assert!(s.services.ports().any(|f| f.report.port == 5173));
        s.box_action(&r("demo-ui"), "stop", None);
        for _ in 0..3 {
            s.tick(2.0);
        }
        assert_eq!(s.services.ports().count(), 0);
    }

    #[test]
    fn connecting_lists_boxes_and_selects_the_first() {
        let s = demo();
        assert!(s.hosts[0].connection.is_connected());
        assert_eq!(s.hosts[0].boxes.len(), 6);
        assert!(s.selected.is_some());
    }

    #[test]
    fn pool_resources_include_children_missing_from_the_event_inventory() {
        use crate::client::events::Update;
        use crate::resources::{GIB, Sort};

        let mut s = demo();
        s.box_action(&r("demo-api"), "start", None);
        for _ in 0..3 {
            s.tick(1.0);
        }
        let lead = serde_json::from_value(serde_json::json!({
            "projectId": "demo", "sandboxId": "demo-ui", "name": "demo-ui",
            "state": "ready", "displayState": "running", "runtimeState": "running"
        }))
        .unwrap();
        s.apply(
            Msg::Host(
                Scope::new("local", s.hosts[0].generation),
                HostMsg::Events(Update::Replace([("demo-ui".into(), lead)].into())),
            ),
            1.0,
        );
        assert!(s.find_box(&r("demo-api")).is_none());

        s.open_pool_resources("local");
        s.tick(1.0);
        let boxes = s.resource_boxes();
        assert_eq!(boxes.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["demo-api", "demo-ui"]);
        let resources = s.pool_resources.as_ref().unwrap();
        assert_eq!(resources.lead_title(boxes[0]), Some(boxes[1].title()));
        assert_eq!(Sort::Disk.reading(boxes[0]), Some(5.0 * GIB));
        assert_eq!(Sort::Cpu.reading(boxes[0]), Some(0.6));
        assert_eq!(Sort::Memory.reading(boxes[0]), Some(GIB));
        let mut pool = resources.snapshot.pools.iter().find(|p| p.id == "local").unwrap().clone();
        // Older reports only contain the pool service readings.
        pool.resources.as_object_mut().unwrap().remove("total");
        assert!((pool.total(Sort::Cpu, &boxes).unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(pool.total(Sort::Memory, &boxes), Some(4.0 * GIB));
        for sort in [Sort::Cpu, Sort::Memory] {
            s.pool_resources.as_mut().unwrap().sort = sort;
            assert_eq!(s.resource_boxes()[0].id, "demo-ui");
        }

        s.toggle_resource_box("demo-api".into());
        s.review_pool_action(false);
        assert!(matches!(
            &s.pool_resources.as_ref().unwrap().confirm,
            Some(pool_resources::Confirm::Stop(ids)) if ids == &["demo-api"]
        ));
        s.commit_pool_action();
        for _ in 0..3 {
            s.tick(2.0);
        }
        let boxes = s.resource_boxes();
        assert!(boxes.iter().any(|b| b.id == "demo-api" && !b.is_running()));
        assert!(boxes.iter().any(|b| b.id == "demo-ui" && b.is_running()));
        assert!(s.find_box(&r("demo-api")).is_none());

        s.choose_resource_pool("remote".into());
        assert!(s.resource_boxes().iter().any(|b| b.id == "demo-tests"));
        // Archive through the demo client while the event inventory still omits the row.
        let client = &s.host("local").unwrap().client;
        client
            .perform(&Request::new(Operation::BoxAction).project("demo").sandbox("demo-tests").action("archive"))
            .unwrap();
        s.read_pool_resources();
        s.tick(2.0);
        assert!(s.resource_boxes().iter().all(|b| b.id != "demo-tests"));
    }

    #[test]
    fn events_update_the_inbox_and_newer_state_survives_an_in_flight_listing() {
        use crate::activity::ActivityState;
        use crate::client::events::Update;

        let mut s = demo();
        let generation = s.hosts[0].generation;
        let send =
            |s: &mut State, update| s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Events(update)), 2.0);
        let rows = s.hosts[0].boxes.clone();
        let original_title = s.find_box(&r("demo-ui")).unwrap().display_name.clone();

        s.refresh_host("local");
        let event = serde_json::from_value(serde_json::json!({
            "projectId": "demo", "sandboxId": "demo-ui", "name": "demo-ui",
            "state": "ready", "displayState": "running",
            "program": { "state": "blocked", "kind": "question" }
        }))
        .unwrap();
        send(&mut s, Update::Replace([("demo-ui".into(), event)].into()));
        send(&mut s, Update::Delete("demo-api".into()));
        assert_eq!(s.inventory_interval("local"), Some(15.0));

        s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Boxes(Ok(rows.clone()))), 3.0);
        assert_eq!(s.hosts[0].boxes.len(), 1);
        let row = s.find_box(&r("demo-ui")).unwrap();
        assert_eq!(row.display_name, original_title);
        assert_eq!(s.approvals.box_activity("local", row, true, crate::activity::now()).state, ActivityState::Question);

        send(&mut s, Update::Offline);
        assert_eq!(s.inventory_interval("local"), Some(3.0));
        s.refresh_host("local");
        s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Boxes(Ok(rows))), 4.0);
        assert_eq!(s.hosts[0].boxes.len(), 6);

        s.disconnect("local");
        send(&mut s, Update::Delete("demo-ui".into()));
        assert_eq!(s.hosts[0].boxes.len(), 6);
    }

    #[test]
    fn read_counts_track_scheduled_jobs_and_retired_results() {
        let mut s = demo();
        assert_eq!(s.hosts[0].reads, Default::default());
        s.refresh();
        s.tick(1.0);
        assert_eq!(s.hosts[0].reads.finished, 0);
        s.read_inventory("local", true);
        assert_eq!(s.hosts[0].reads.in_flight, 1);
        s.tick(2.0);
        assert_eq!(s.hosts[0].reads.finished, 1);
        s.read_inventory("local", true);
        s.disconnect("local");
        s.tick(2.0);
        let reads = s.hosts[0].reads;
        assert_eq!((reads.in_flight, reads.finished, reads.cancelled), (0, 1, 1));
    }

    #[test]
    fn archive_moves_a_box_to_the_archived_filter_and_pins_the_selection() {
        let mut s = demo();
        s.select(r("demo-api"));
        s.box_action(&r("demo-api"), "archive", None);
        for _ in 0..3 {
            s.tick(1.0);
        }
        assert!(!s.visible_boxes().iter().any(|(_, b)| b.id == "demo-api"));
        // Still selected, so it's pinned above the list.
        assert!(matches!(s.sidebar_rows()[0], SidebarRow::Section("Current box")));
        s.filter = ActivityFilter::Archived;
        assert!(s.visible_boxes().iter().any(|(_, b)| b.id == "demo-api"));
        assert_eq!(s.notice.as_ref().unwrap().0, "Archived Review API pagination.");
    }

    #[test]
    fn parent_grouping_nests_children() {
        let mut s = demo();
        s.prefs.box_grouping = Grouping::Parent;
        let depths: Vec<(String, usize)> = s
            .sidebar_rows()
            .iter()
            .filter_map(|r| match r {
                SidebarRow::Box { b, depth, .. } => Some((b.id.clone(), *depth)),
                _ => None,
            })
            .collect();
        let ui = depths.iter().position(|(id, _)| id == "demo-ui").unwrap();
        assert_eq!(depths[ui + 1], ("demo-api".to_string(), 1));
    }

    #[test]
    fn collapsed_groups_are_keyed_by_scope_and_grouping() {
        let mut s = demo();
        let group = match &s.sidebar_rows()[0] {
            SidebarRow::Group { name, .. } => name.clone(),
            _ => panic!("expected a group"),
        };
        s.toggle_group(&group);
        assert_eq!(s.prefs.collapsed_computer_repository_groups, vec![format!("all\nrepository\n\n{group}")]);
        assert!(matches!(&s.sidebar_rows()[0], SidebarRow::Group { collapsed: true, .. }));
        s.set_grouping(Grouping::State);
        assert!(s.sidebar_rows().iter().all(|r| !matches!(r, SidebarRow::Group { collapsed: true, .. })));
    }

    #[test]
    fn two_hosts_list_together_and_scope_narrows() {
        let mut s = connected(vec![demo_host("a", "Studio"), demo_host("b", "Lab")], Prefs::default());
        assert_eq!(s.visible_boxes().len(), 12);
        s.set_scope(Some("b".into()));
        assert!(s.visible_boxes().iter().all(|(h, _)| h.id == "b"));
        assert_eq!(s.selected.as_ref().unwrap().host, "b");
        // The computer's name narrows a search across all computers.
        s.set_scope(None);
        s.search = TextEdit::new("lab");
        assert_eq!(s.visible_boxes().len(), 6);
        assert!(s.visible_boxes().iter().all(|(h, _)| h.id == "b"));
        s.search = TextEdit::new("lab pagination");
        assert_eq!(s.visible_boxes().len(), 1);
    }

    #[test]
    fn cadence_follows_presence_and_the_active_host() {
        let mut s = State::new(vec![demo_host("a", "A"), demo_host("b", "B")], Prefs::default());
        assert_eq!(s.inventory_interval("a"), Some(3.0));
        assert_eq!(s.inventory_interval("b"), Some(10.0));
        s.set_presence(Presence::Visible);
        assert_eq!(s.inventory_interval("a"), Some(15.0));
        s.set_presence(Presence::Hidden);
        assert_eq!(s.inventory_interval("b"), Some(60.0));
        s.prefs.discobox_refresh_policy.manual = true;
        assert_eq!(s.inventory_interval("a"), None);
    }

    #[test]
    fn transport_failure_backs_off_with_jitter_and_keeps_the_boxes() {
        use std::sync::atomic::{AtomicBool, Ordering};
        struct Flaky(AtomicBool);
        impl crate::client::Client for Flaky {
            fn perform(&self, req: &Request) -> crate::client::Result<Vec<u8>> {
                if self.0.load(Ordering::SeqCst) {
                    return Err(ClientError::new("dial: refused").kind(ErrorKind::Transport));
                }
                DemoClient::new(false).perform(req)
            }
        }
        let flaky = Arc::new(Flaky(false.into()));
        let mut s = connected(vec![Host::new("l", "L", "x", true, flaky.clone())], Prefs::default());
        assert_eq!(s.hosts[0].boxes.len(), 6);
        flaky.0.store(true, Ordering::SeqCst);
        s.tick(10.0);
        s.tick(10.0);
        let Connection::Recovering { retry_at, .. } = s.hosts[0].connection else {
            panic!("{:?}", s.hosts[0].connection)
        };
        assert!((10.0 + 2.0 * 0.85..=10.0 + 2.0 * 1.15).contains(&retry_at));
        assert_eq!(s.hosts[0].boxes.len(), 6, "last-known boxes stay");
        assert_eq!(s.troubled_hosts().len(), 1);
        s.tick(retry_at);
        s.tick(retry_at);
        let Connection::Recovering { retry_at: next, .. } = s.hosts[0].connection else { panic!() };
        assert!((retry_at + 4.0 * 0.85..=retry_at + 4.0 * 1.15).contains(&next));
        flaky.0.store(false, Ordering::SeqCst);
        s.retry("l");
        s.tick(next);
        s.tick(next);
        assert!(s.hosts[0].connection.is_connected());
    }

    #[test]
    fn network_hint_retires_the_interrupted_transport_and_resubscribes_to_events() {
        use crate::client::events::{Publish, Update};
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

        #[derive(Default)]
        struct Interrupted {
            stale: AtomicBool,
            reads: AtomicUsize,
            retires: AtomicUsize,
            streams: AtomicUsize,
        }

        impl crate::client::Client for Interrupted {
            fn perform(&self, req: &Request) -> crate::client::Result<Vec<u8>> {
                if matches!(req.operation, Operation::DefaultProject | Operation::Sandboxes) {
                    self.reads.fetch_add(1, SeqCst);
                    if self.stale.load(SeqCst) {
                        return Err(ClientError::new("stale path").kind(ErrorKind::Transport));
                    }
                }
                DemoClient::new(false).perform(req)
            }

            fn retire_transport(&self) {
                self.stale.store(false, SeqCst);
                self.retires.fetch_add(1, SeqCst);
            }

            fn project_events(self: Arc<Self>, _: String, _: Publish) -> Option<crate::client::EventTask> {
                self.streams.fetch_add(1, SeqCst);
                Some(Box::pin(std::future::pending()))
            }
        }

        let interrupted = Arc::new(Interrupted::default());
        let untouched = Arc::new(Interrupted::default());
        let mut s =
            connected(vec![Host::new("sleeping", "Sleeping", "x", false, interrupted.clone())], Prefs::default());
        let generation = s.host("sleeping").unwrap().generation;
        assert_eq!(interrupted.streams.load(SeqCst), 1);
        s.hosts.push(Host::new("disconnected", "Disconnected", "x", false, untouched.clone()));
        s.disconnect("disconnected");
        interrupted.stale.store(true, SeqCst);
        s.refresh();
        s.tick(1.0);
        s.connection_hint();
        s.connection_hint();
        assert_eq!(interrupted.retires.load(SeqCst), 1);
        s.tick(1.1);
        s.tick(1.1);
        assert!(s.host("sleeping").unwrap().connection.is_connected());
        assert_eq!(interrupted.streams.load(SeqCst), 2);
        assert_eq!(untouched.reads.load(SeqCst), 0);
        s.apply(
            Msg::Host(Scope::new("sleeping", generation), HostMsg::Events(Update::Replace(Default::default()))),
            1.1,
        );
        assert_eq!(s.host("sleeping").unwrap().boxes.len(), 6);
        let reads = interrupted.reads.load(SeqCst);
        s.connection_hint();
        s.connection_hint();
        assert_eq!(interrupted.reads.load(SeqCst), reads + 1);
    }

    #[test]
    fn refused_connection_needs_action() {
        struct Refused;
        impl crate::client::Client for Refused {
            fn perform(&self, _: &Request) -> crate::client::Result<Vec<u8>> {
                Err(ClientError::new("certificate").kind(ErrorKind::Certificate))
            }
        }
        let s = connected(vec![Host::new("l", "L", "x", false, Arc::new(Refused))], Prefs::default());
        assert_eq!(s.hosts[0].connection.badge(false), "Connection issue");
        assert_eq!(s.next_wake(), None);
    }

    #[test]
    fn a_failed_connection_says_which_step_failed_the_route_tried_and_the_error() {
        use crate::net::diagnosis::Step;
        struct Failing(ClientError);
        impl crate::client::Client for Failing {
            fn perform(&self, _: &Request) -> crate::client::Result<Vec<u8>> {
                Err(self.0.clone())
            }
        }
        let cases = [
            (ClientError::new("the store is locked").step(Step::KeyRead), "Key store: reading the key"),
            (ClientError::new("not kept").step(Step::KeyCreate), "Key store: creating the key"),
            (ClientError::new("bad pem").step(Step::KeyImport), "Key store: importing the CLI key"),
            (ClientError::new("no route").kind(ErrorKind::Transport), "Route: reaching the server"),
            (ClientError::new("untrusted").kind(ErrorKind::Certificate), "Route: reaching the server"),
            (ClientError::new("not enrolled").step(Step::Enrollment), "Enrollment or sign-in"),
            (
                ClientError { http_status: Some(403), ..ClientError::new("no").kind(ErrorKind::Unauthorized) },
                "The server refused the request",
            ),
        ];
        for (error, step) in cases {
            let message = error.message.clone();
            let s = connected(
                vec![Host::new("l", "L", "https://lab.example.com", false, Arc::new(Failing(error)))],
                Prefs::default(),
            );
            let text = s.hosts[0].diagnosis().expect("a failed connection has a diagnosis");
            assert!(text.contains(&format!("Step that failed: {step}")), "{step}: {text}");
            assert!(text.contains("Route tried: HTTPS https://lab.example.com"), "{text}");
            assert!(text.contains(&format!("Error: {message}")), "{text}");
        }
        let healthy = demo();
        assert_eq!(healthy.hosts[0].diagnosis(), None, "a connected computer has nothing to diagnose");
    }

    #[test]
    fn selection_is_remembered_per_computer() {
        let mut s = demo();
        s.select(r("demo-api"));
        let t = connected(vec![demo_host("local", "This Computer")], s.prefs.clone());
        assert_eq!(t.selected, Some(r("demo-api")));
    }

    #[test]
    fn tag_filters_match_all_or_any() {
        let mut s = demo();
        s.toggle_tag_filter("branch");
        assert_eq!(s.visible_boxes().len(), 1);
        s.toggle_tag_filter("no-such-tag");
        assert_eq!(s.visible_boxes().len(), 0);
        s.tag_match_all = false;
        assert_eq!(s.visible_boxes().len(), 1);
    }

    #[test]
    fn selecting_a_box_reads_its_terminals_and_the_agent_screen() {
        let mut s = demo();
        s.select(r("demo-ui"));
        for _ in 0..4 {
            s.tick(1.0);
        }
        let d = s.details.as_ref().unwrap();
        assert_eq!(d.terminals().iter().map(|e| e.title()).collect::<Vec<_>>(), vec!["Agent", "bash"]);
        assert_eq!(d.exec.as_deref(), Some("agent-1"));
        assert!(d.screen.as_ref().unwrap().lines[0].contains("Claude Code"));
        s.cycle_terminal(1);
        s.tick(1.0);
        assert!(s.details.as_ref().unwrap().screen.as_ref().unwrap().lines.iter().any(|l| l.contains("git status")));
    }

    #[test]
    fn the_demo_terminal_follows_the_selected_running_exec() {
        let mut s = demo();
        s.select(r("demo-ui"));
        for _ in 0..4 {
            s.tick(1.0);
        }
        let terminal = s.terminal_mut().unwrap();
        terminal.paste("one line");
        terminal.select_all();
        assert!(terminal.selected_text().unwrap().contains("one line"));
        s.cycle_terminal(1);
        s.tick(1.0);
        let terminal = s.terminal_mut().unwrap();
        terminal.select_all();
        assert!(!terminal.selected_text().unwrap().contains("one line"));
        s.select(r("demo-api"));
        s.tick(1.0);
        assert!(s.terminal().is_none());
    }

    #[test]
    fn an_attached_pane_keeps_output_across_tab_switches_and_ignores_stale_events() {
        use crate::client::attach::{Event, Status};

        let mut s = demo();
        s.select(r("demo-ui"));
        for _ in 0..4 {
            s.tick(1.0);
        }
        let agent = s.terminal_scope().unwrap();
        s.terminal_scene(Status::Connected);
        s.apply(
            Msg::Terminal { scope: agent.clone(), event: Event::Output(bytes::Bytes::from_static(b"agent output")) },
            1.0,
        );
        s.cycle_terminal(1);
        s.tick(1.0);
        assert!(s.terminal_scope().as_ref() != Some(&agent));
        s.apply(Msg::Terminal { scope: agent.clone(), event: Event::Status(Status::Disconnected(String::new())) }, 1.0);
        assert!(!s.terminal().unwrap().all_text().contains("agent output"));

        s.cycle_terminal(-1);
        s.tick(1.0);
        assert_eq!(s.terminal_status(terminal::Slot::Workspace), Some(&Status::Disconnected(String::new())));
        assert!(s.previous_terminal(terminal::Slot::Workspace).unwrap().contains("agent output"));

        s.connect("local");
        s.tick(1.0);
        s.apply(Msg::Terminal { scope: agent, event: Event::Status(Status::Stalled) }, 1.0);
        assert_ne!(s.terminal_status(terminal::Slot::Workspace), Some(&Status::Stalled));
    }

    fn live_terminal_fixture() -> State {
        live_terminal_fixture_with_prefs(Prefs::default()).0
    }

    fn live_terminal_fixture_with_prefs(prefs: Prefs) -> (State, Arc<terminal::TerminalFixture>) {
        let client = Arc::new(terminal::TerminalFixture::new());
        let host = Host::new("local", "Fixture", "fixture", true, client.clone());
        let mut s = State::new(vec![host], prefs);
        // Inline jobs perform fixture reads and never poll the websocket worker.
        s.live_terminals = true;
        s.jobs.set_inline(true);
        s.connect_all();
        settle_terminal(&mut s);
        (s, client)
    }

    fn settle_terminal(s: &mut State) {
        for _ in 0..4 {
            s.tick(1.0);
        }
    }

    #[test]
    fn selecting_a_running_box_creates_a_session_without_selecting_one_at_launch() {
        use crate::client::attach::Status;

        let mut s = live_terminal_fixture();
        assert!(s.selected.is_none());
        assert!(s.terminal.is_none());
        s.select(r("demo-ui"));
        settle_terminal(&mut s);
        assert_eq!(s.terminal_status(terminal::Slot::Workspace), Some(&Status::Connecting));
        assert!(s.terminal().is_some());
    }

    #[test]
    fn restoring_the_last_running_box_stays_passive_until_the_user_selects_it() {
        let mut prefs = Prefs::default();
        prefs.last_box.insert("local".into(), "demo-ui".into());
        let (mut s, client) = live_terminal_fixture_with_prefs(prefs);
        let target = r("demo-ui");

        assert_eq!(s.selected.as_ref(), Some(&target));
        assert!(s.details.as_ref().unwrap().screen.is_some());
        assert!(s.terminal.is_none());
        assert!(s.terminal_cache.is_empty());
        assert_eq!(client.attach_attempts(), 0);
        assert!(client.operations("demo-ui").contains(&Operation::Screen));

        s.select(target);
        settle_terminal(&mut s);
        assert!(s.terminal().is_some());
        assert_eq!(client.attach_attempts(), 1);
    }

    #[test]
    fn restoring_a_selection_across_computers_keeps_the_saved_box_passive() {
        let (mut s, first) = live_terminal_fixture_with_prefs(Prefs::default());
        let second = Arc::new(terminal::TerminalFixture::new());
        s.hosts.push(Host::new("other", "Second Fixture", "fixture", false, second.clone()));
        s.connect("other");
        settle_terminal(&mut s);

        s.select(r("demo-ui"));
        settle_terminal(&mut s);
        assert_eq!(first.attach_attempts(), 1);

        s.prefs.last_box.insert("other".into(), "demo-ui".into());
        s.set_scope(Some("other".into()));
        settle_terminal(&mut s);
        assert_eq!(s.selected, Some(BoxRef::new("other", "demo-ui")));
        assert!(s.details.as_ref().unwrap().screen.is_some());
        assert!(s.terminal().is_none());
        assert_eq!(second.attach_attempts(), 0);

        s.set_scope(Some("local".into()));
        settle_terminal(&mut s);
        assert_eq!(s.selected, Some(r("demo-ui")));
        assert!(s.details.as_ref().unwrap().screen.is_some());
        assert!(s.terminal().is_none());
        assert_eq!(first.attach_attempts(), 1);
    }

    #[test]
    fn selecting_a_stopped_box_reads_the_snapshot_without_an_attach_or_action() {
        let prefs = Prefs { inspector_open: true, inspector_section: "services".into(), ..Prefs::default() };
        let (mut s, client) = live_terminal_fixture_with_prefs(prefs);
        s.files.visible = true;
        s.select(r("demo-api"));
        settle_terminal(&mut s);
        s.toggle_shells();
        s.new_shell(false);
        s.refresh_services_in(crate::services::Slot::Workspace);
        settle_terminal(&mut s);

        assert!(s.terminal.is_none());
        assert!(s.details.as_ref().unwrap().screen.as_ref().unwrap().exited);
        assert!(s.files.identity.is_none());
        assert!(!s.services.is_available());
        assert!(s.pending_actions.is_empty());
        assert_eq!(client.attach_attempts(), 0);
        let operations = client.operations("demo-api");
        assert!(operations.contains(&Operation::Screen));
        assert!(operations.iter().all(|op| {
            !matches!(
                op,
                Operation::BoxAction
                    | Operation::NewShell
                    | Operation::Files
                    | Operation::Services
                    | Operation::Sandbox
            )
        }));

        s.toggle_files();
        s.start_selected();
        settle_terminal(&mut s);
        assert!(s.terminal().is_some());
        assert_eq!(client.attach_attempts(), 1);
    }

    #[test]
    fn keyboard_navigation_attaches_and_box_links_show_a_preview() {
        use crate::client::attach::Status;
        use terminal::Slot;

        let mut s = live_terminal_fixture();
        let running = r("demo-ui");
        let stopped = r("demo-api");
        let order = s.box_order();
        let row = |target| order.iter().position(|entry| entry == target).unwrap() as isize;

        s.select(stopped.clone());
        settle_terminal(&mut s);
        s.select_relative(row(&running) - row(&stopped));
        settle_terminal(&mut s);
        assert_eq!(s.selected.as_ref(), Some(&running));
        assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connecting));

        s.select(stopped);
        settle_terminal(&mut s);
        s.receive_box_link("discobox:///demo-ui");
        settle_terminal(&mut s);
        assert_eq!(s.selected.as_ref(), Some(&running));
        assert!(s.details.as_ref().unwrap().screen.is_some());
        assert!(s.terminal_in(Slot::Workspace).is_none());
    }

    #[test]
    fn opening_a_running_task_attaches_its_concrete_agent_without_attaching_the_lead() {
        use crate::client::attach::Status;
        use task_rail::TerminalPreview;
        use terminal::Slot;

        let mut s = live_terminal_fixture();
        let lead = r("demo-ui");
        let child = r("demo-api");
        s.box_action(&child, "start", None);
        settle_terminal(&mut s);
        s.receive_box_link("discobox:///demo-ui");
        settle_terminal(&mut s);
        s.pending_actions.push((child.clone(), "rename".into()));
        s.open_task(child.clone());
        settle_terminal(&mut s);
        assert!(s.terminal_in(Slot::Task).is_none());
        assert!(matches!(
            &s.task_rail.surface.pane().unwrap().terminal,
            Some(Ok(TerminalPreview { screen: Some(Ok(_)), .. }))
        ));

        s.pending_actions.clear();
        settle_terminal(&mut s);

        assert_eq!(s.selected.as_ref(), Some(&lead));
        assert!(s.terminal_in(Slot::Workspace).is_none());
        assert_eq!(s.terminal_status(Slot::Task), Some(&Status::Connecting));
        assert!(matches!(
            &s.task_rail.surface.pane().unwrap().terminal,
            Some(Ok(TerminalPreview { exec, screen: None })) if exec.id == "agent-1"
        ));

        s.close_task_pane();
        s.take_agent_focus();
        settle_terminal(&mut s);
        assert!(s.terminal_in(Slot::Workspace).is_none());
        assert!(s.task_terminal.is_none());
        assert!(s.terminal_cache.is_empty());
    }

    #[test]
    fn opening_a_stopped_task_shows_a_saved_screen_and_waits_for_start() {
        use crate::client::attach::Status;
        use rune::{Env, Runtime};
        use task_rail::TerminalPreview;
        use terminal::Slot;

        let (mut s, client) = live_terminal_fixture_with_prefs(Prefs::default());
        let child = r("demo-api");
        s.receive_box_link("discobox:///demo-ui");
        settle_terminal(&mut s);
        s.open_task(child.clone());
        settle_terminal(&mut s);
        assert!(matches!(
            &s.task_rail.surface.pane().unwrap().terminal,
            Some(Ok(TerminalPreview { screen: Some(Ok(screen)), .. })) if screen.exited
        ));
        assert!(s.terminal_in(Slot::Task).is_none());
        assert_eq!(client.attach_attempts(), 0);
        assert_eq!(client.operations(&child.id), [Operation::Execs, Operation::Screen]);
        assert!(!s.find_box(&child).unwrap().has_running_runtime());

        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(1.0);
        let (x, y) = rt.find("start-task").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0);
        settle_terminal(&mut rt.state);
        assert!(client.operations(&child.id).contains(&Operation::BoxAction));
        assert_eq!(rt.state.terminal_status(Slot::Task), Some(&Status::Connecting));
    }

    /// Step 2 of onboarding was stuck on "Connecting terminal…": the attach waits for the pane to
    /// measure itself, so a pane that is never laid out never attaches.
    #[test]
    fn the_onboarding_terminal_attaches_like_a_boxs_own() {
        use crate::client::attach::Status;
        use rune::{Env, Runtime};
        use terminal::Slot;

        let (mut s, client) = live_terminal_fixture_with_prefs(Prefs::default());
        s.open_onboarding_agent(&r("demo-ui"));
        settle_terminal(&mut s);
        assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connecting), "the pane exists");
        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        for t in 1..4 {
            rt.frame(f64::from(t));
        }
        settle_terminal(&mut rt.state);
        assert_eq!(rt.state.shell.page, crate::app::shell::Page::Onboarding(crate::features::onboarding::Step::Agent));
        assert!(client.attach_attempts() > 0, "the attach never started");
    }

    #[test]
    fn clicking_the_task_terminal_routes_typing_and_terminal_keys_to_the_worker() {
        use crate::client::attach::Input;
        use crate::terminal::{Size, Terminal};
        use rune::{Env, Key, KeyEvent, Mods, Runtime};
        use terminal::Slot;

        let mut s = live_terminal_fixture();
        let child = r("demo-api");
        s.box_action(&child, "start", None);
        settle_terminal(&mut s);
        s.open_lead(r("demo-ui"));
        settle_terminal(&mut s);
        s.open_task(child);
        settle_terminal(&mut s);
        let (input, mut worker_input) = Input::channel_for_test();
        let task = s.terminal_mut_in(Slot::Task).unwrap();
        *task = Terminal::live(Size::DEFAULT, Some(input));
        task.set_writable(true);
        // F1 is also an app shortcut. The focused worker should receive its VT sequence.
        s.shortcuts.0.insert(crate::keys::AppAction::Help, "f1".into());

        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.on_key = Some(crate::on_key);
        rt.frame(1.0);
        let (x, y) = rt.find("task-terminal-vt").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for (key, expected) in [
            (Key::Text("hello worker".into()), &b"hello worker"[..]),
            (Key::Enter, &b"\r"[..]),
            (Key::Function(1), &b"\x1bOP"[..]),
        ] {
            rt.key(KeyEvent { key, mods: Mods::default() });
            rt.frame(1.0);
            assert_eq!(worker_input.try_recv().unwrap().as_ref(), expected);
        }
        assert!(!rt.state.commands_open);
        assert_eq!(rt.state.selected.as_ref(), Some(&r("demo-ui")));
    }

    #[test]
    fn switching_tasks_detaches_the_old_worker_and_hands_off_to_the_workspace() {
        use crate::client::attach::{Event, Status};
        use terminal::Slot;

        let mut s = live_terminal_fixture();
        let lead = r("demo-ui");
        let child = r("demo-api");
        let other = r("another-worker");
        s.box_action(&child, "start", None);
        settle_terminal(&mut s);
        let mut second_worker = s.find_box(&child).unwrap().clone();
        second_worker.id = other.id.clone();
        s.edit_host_inventory(&child.host).unwrap().boxes.push(second_worker);
        s.open_lead(lead);
        settle_terminal(&mut s);
        s.open_task(child.clone());
        settle_terminal(&mut s);
        let first_scope = s.terminal_scope_in(Slot::Task).unwrap();

        s.open_task(other.clone());
        assert!(s.terminal_mut_in(Slot::Task).is_none());
        settle_terminal(&mut s);
        assert!(s.terminal_cache.is_empty());
        let other_scope = s.terminal_scope_in(Slot::Task).unwrap();
        assert!(first_scope != other_scope);
        s.apply(Msg::Terminal { scope: other_scope.clone(), event: Event::Status(Status::Connected) }, 1.0);

        s.select(other);
        settle_terminal(&mut s);
        assert!(s.task_terminal.is_none());
        assert!(s.terminal_scope().as_ref() == Some(&other_scope));
        assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connected));
    }

    #[test]
    fn switching_running_boxes_keeps_up_to_eight_hidden_sessions_across_computers() {
        use crate::client::attach::{Event, Status};
        use terminal::{HIDDEN_SESSION_LIMIT, Slot};

        let mut s = live_terminal_fixture();
        s.hosts.push(Host::new(
            "other",
            "Second Fixture",
            "fixture",
            false,
            Arc::new(terminal::TerminalFixture::new()),
        ));
        s.connect("other");
        settle_terminal(&mut s);
        let template = s.hosts[0].find("demo-ui").unwrap().clone();
        let targets: Vec<_> = (0..HIDDEN_SESSION_LIMIT + 2)
            .map(|index| {
                let host = &mut s.hosts[index % 2];
                let mut sandbox = template.clone();
                sandbox.id = format!("running-{index}");
                let target = BoxRef::new(&host.id, &sandbox.id);
                host.boxes.push(sandbox);
                target
            })
            .collect();
        for (index, target) in targets.iter().enumerate() {
            s.select(target.clone());
            settle_terminal(&mut s);
            assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connecting));
            let scope = s.terminal_scope().unwrap();
            s.apply(Msg::Terminal { scope, event: Event::Status(Status::Connected) }, 1.0);
            assert_eq!(s.terminal_cache.len(), index.min(HIDDEN_SESSION_LIMIT));
        }

        s.select(targets[1].clone());
        settle_terminal(&mut s);
        assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connected));
        assert_eq!(s.terminal_cache.len(), HIDDEN_SESSION_LIMIT);

        s.select(targets[0].clone());
        settle_terminal(&mut s);
        assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connecting));
        assert_eq!(s.terminal_cache.len(), HIDDEN_SESSION_LIMIT);
    }

    #[test]
    fn ended_execs_stay_read_only_and_keep_the_saved_screen() {
        let mut s = demo();
        let target = r("demo-ui");
        s.select(target.clone());
        for _ in 0..4 {
            s.tick(1.0);
        }
        assert!(s.terminal().is_some());
        let mut execs = s.details.as_ref().unwrap().execs.clone();
        for exec in &mut execs {
            exec.status = "exited".into();
        }
        s.details.as_mut().unwrap().screen.as_mut().unwrap().lines = vec!["old preview".into()];
        let details = s.details.as_ref().unwrap();
        s.apply(
            Msg::Execs {
                target,
                generation: details.generation,
                revision: details.exec_revision,
                result: Ok(ExecList { execs, observed_at: None }),
            },
            1.0,
        );
        s.tick(1.0);
        assert!(s.terminal_mut().is_none());
        let details = s.details.as_ref().unwrap();
        assert!(Details::is_saved_screen(details.screen.as_ref().unwrap(), details.shown()));
        assert!(details.screen.as_ref().unwrap().lines[0].contains("Claude Code"));
    }

    #[test]
    fn a_reconnecting_computer_redraws_once_a_second_not_every_frame() {
        let mut s = demo();
        s.hosts[0].connection = Connection::Recovering { error: String::new(), retry_at: 100.0 };
        s.tick(90.0);
        // Same second, nothing else going on: no change to draw.
        assert!(!s.tick(90.2));
        assert!(!s.tick(90.9));
        // The countdown moved on.
        assert!(s.tick(91.1));
        assert!(!s.tick(91.5));
    }

    #[test]
    fn a_box_that_just_started_is_read_every_few_seconds_until_its_harness_runs() {
        let mut s = demo();
        let target = r("demo-ui");
        s.select(target.clone());
        for _ in 0..4 {
            s.tick(1.0);
        }
        let mut execs = s.details.as_ref().unwrap().execs.clone();
        for exec in &mut execs {
            exec.status = "exited".into();
        }
        let answer = |s: &mut State, execs: Vec<Exec>, now: f64| {
            let d = s.details.as_ref().unwrap();
            let msg = Msg::Execs {
                target: r("demo-ui"),
                generation: d.generation,
                revision: d.exec_revision,
                result: Ok(ExecList { execs, observed_at: None }),
            };
            s.apply(msg, now);
        };
        // Not booting (a box that was already running): the idle cadence applies.
        answer(&mut s, execs.clone(), 100.0);
        assert!(s.details.as_ref().unwrap().next_execs > 100.0 + BOOT_POLL + 1.0);
        // Booting: the harness is still down, so the next read is soon.
        s.details.as_mut().unwrap().booting_until = 100.0 + BOOT_WINDOW;
        answer(&mut s, execs, 101.0);
        assert!(s.details.as_ref().unwrap().next_execs <= 101.0 + BOOT_POLL + 0.01);
        // Once it runs, back to the idle cadence.
        let running = s.details.as_ref().unwrap().execs.clone();
        let mut up = running;
        for exec in &mut up {
            exec.status = "running".into();
        }
        answer(&mut s, up, 103.0);
        assert!(s.details.as_ref().unwrap().next_execs > 103.0 + BOOT_POLL + 1.0);
    }

    #[test]
    fn a_terminal_list_that_never_arrives_times_out_with_an_error_and_retry() {
        let mut s = demo();
        s.select(r("demo-ui"));
        s.tick_details(0.0, false);
        let d = s.details.as_mut().unwrap();
        d.loaded = false;
        d.error = None;
        d.loading_execs = true;
        d.reading_since = 0.0;
        assert!(!s.tick_details(EXECS_TIMEOUT - 1.0, false) || s.details.as_ref().unwrap().error.is_none());
        assert!(s.tick_details(EXECS_TIMEOUT + 1.0, false));
        let d = s.details.as_ref().unwrap();
        assert!(
            d.error.as_deref().is_some_and(|e| e.contains("didn\u{2019}t load within 20 seconds")),
            "{:?}",
            d.error
        );
        assert!(!d.loading_execs);
        s.now = EXECS_TIMEOUT + 2.0;
        s.retry_details();
        let d = s.details.as_ref().unwrap();
        assert!(d.error.is_none(), "Retry clears the error and reads again");
        assert!(d.loading_execs || d.loaded);
    }

    #[test]
    fn natural_order() {
        let mut v = vec!["box 10", "Box 2", "box 1"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["box 1", "Box 2", "box 10"]);
    }

    #[test]
    fn the_chooser_ranks_filters_and_opens() {
        let mut s = demo();
        s.open_chooser();
        let rows = s.chooser_rows();
        assert!(!rows.is_empty());
        assert!(rows.windows(2).all(|w| w[0].rank <= w[1].rank));
        assert!(rows.iter().all(|r| !r.b.is_archived()));
        let first = BoxRef { host: rows[0].host.id.clone(), id: rows[0].b.id.clone() };
        let second = BoxRef { host: rows[1].host.id.clone(), id: rows[1].b.id.clone() };
        drop(rows);
        s.chooser.as_mut().unwrap().selected = None;
        s.chooser_move(1);
        assert_eq!(s.chooser.as_ref().unwrap().selected.as_ref(), Some(&second));
        s.chooser_move(-5);
        assert_eq!(s.chooser.as_ref().unwrap().selected.as_ref(), Some(&first));
        s.chooser.as_mut().unwrap().query = TextEdit::new("no-such-box-anywhere");
        assert!(s.chooser_rows().is_empty());
        s.chooser_choose();
        assert!(s.chooser.is_some(), "nothing to open keeps the chooser open");
        s.chooser.as_mut().unwrap().query = TextEdit::new("");
        s.chooser_choose();
        assert!(s.chooser.is_none());
        assert_eq!(s.selected.as_ref(), Some(&first));
    }
    #[test]
    fn work_families_are_shared_until_their_inputs_change() {
        use std::rc::Rc;

        let mut s = demo();
        s.select(r("demo-ui"));
        let initial = s.work_families();
        assert!(Rc::ptr_eq(&initial, &s.work_families()));
        s.search.replace_text("pagination");
        assert_eq!(s.inbox_families().len(), 1);
        assert!(Rc::ptr_eq(&initial, &s.work_families()));

        let host = s.edit_host_inventory("local").unwrap();
        host.boxes.iter_mut().find(|b| b.id == "demo-ui").unwrap().display_name = "Renamed lead".into();
        assert_eq!(s.selected_family().unwrap().lead.title(), "Renamed lead");
        assert!(!Rc::ptr_eq(&initial, &s.work_families()));
        let inventory_changed = s.work_families();

        s.approvals.bump_revision();
        assert!(!Rc::ptr_eq(&inventory_changed, &s.work_families()));
        let approvals_changed = s.work_families();
        s.prefs.scope = Some("local".into());
        assert!(!Rc::ptr_eq(&approvals_changed, &s.work_families()));

        let scoped = s.work_families();
        s.report_deadline.set(Some((s.inventory_revision, crate::activity::now() - 1.0)));
        assert!(s.tick(s.now));
        assert!(!Rc::ptr_eq(&scoped, &s.work_families()));
    }

    #[test]
    fn sidebar_search_index_resolves_stale_positions_by_identity() {
        let mut s = demo();
        s.search.replace_text("pagination");
        assert_eq!(s.visible_boxes()[0].1.id, "demo-api");
        s.hosts[0].boxes.reverse();
        assert_eq!(s.visible_boxes()[0].1.id, "demo-api");
        s.hosts[0].boxes.retain(|b| b.id != "demo-api");
        assert!(s.visible_boxes().is_empty());
    }

    #[test]
    fn sidebar_search_index_reuses_order_and_invalidates_on_inventory_edits() {
        let mut s = demo();
        s.search.replace_text("THIS COMPUTER pagINATion");
        let ids = |s: &State| s.visible_boxes().into_iter().map(|(_, b)| b.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&s), ["demo-api"]);
        let revision = s.search_index.borrow().as_ref().unwrap().revision;
        s.search.replace_text("this computer");
        assert!(ids(&s).len() > 1);
        assert_eq!(s.search_index.borrow().as_ref().unwrap().revision, revision);

        let host = s.edit_host_inventory("local").unwrap();
        host.name = "Renamed computer".into();
        assert!(ids(&s).is_empty());
        s.search.replace_text("RENAMED pagination");
        assert_eq!(ids(&s), ["demo-api"]);
    }

    #[test]
    fn memoized_views_update_for_selection_filters_and_inspector_tabs() {
        use rune::{Env, Runtime};

        let mut s = demo();
        s.select(r("demo-ui"));
        s.prefs.inspector_open = true;
        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(0.0);
        assert!(rt.find("workspace-header").is_some());
        assert!(rt.find("lead-local-demo-ui").is_some());
        rt.state.search.replace_text("no matching box");
        rt.state.toggle_files();
        rt.state.set_inspector_section("box");
        rt.invalidate();
        rt.frame(0.0);
        assert!(rt.find("lead-local-demo-ui").is_none());
        assert!(rt.find("inspector-body").is_some());
        assert!(
            rt.elements()
                .iter()
                .any(|e| { e.key.as_deref() == Some("workspace-files") && e.label.as_deref() == Some("Terminal") })
        );
    }

    #[test]
    fn long_new_box_prompt_grows_clips_and_scrolls_inside_the_sheet() {
        use rune::runtime::ElementInfo;
        use rune::{Env, Ime, Key, KeyEvent, Mods, Runtime};

        fn element(rt: &Runtime<State>, key: &str) -> ElementInfo {
            rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap()
        }

        let mut s = demo();
        s.open_new_box();
        s.tick(0.0);
        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        let settle = |rt: &mut Runtime<State>| {
            for _ in 0..60 {
                rt.frame(1.0 / 60.0);
            }
        };
        let viewport = |rt: &Runtime<State>| element(rt, "new-box-prompt-scroll");
        let prompt = |rt: &Runtime<State>| element(rt, "new-box-prompt");
        let bottom = |r: [f32; 4]| r[1] + r[3];

        settle(&mut rt);
        let empty = viewport(&rt).rect;
        let x = empty[0] + 20.0;
        let y = bottom(empty) - 10.0;
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert!(prompt(&rt).focused);

        rt.ime(Ime::Commit("Review the workspace setup and document the steps to run the demo. ".repeat(8)));
        settle(&mut rt);
        let grown = viewport(&rt).rect[3];
        assert!(grown > empty[3], "soft-wrapped text grows the prompt");

        rt.ime(Ime::Commit("\nReview each step with a clean workspace.".repeat(24)));
        settle(&mut rt);
        let scroller = viewport(&rt);
        let input = prompt(&rt);
        assert!(scroller.rect[3] > grown && scroller.rect[3] <= 200.0);
        assert!(scroller.clips && scroller.scroll_axes == [false, true]);
        assert!(input.rect[3] > scroller.rect[3]);
        assert!(input.visible[1] >= scroller.rect[1] - 1.0 && bottom(input.visible) <= bottom(scroller.rect) + 1.0);
        assert!(input.scrolled[1] > scroller.scrolled[1]);

        let manager = element(&rt, "new-box-manager").rect;
        let [x, y, w, h] = scroller.visible;
        rt.wheel(x + w / 2.0, y + h / 2.0, 60.0);
        settle(&mut rt);
        assert!(prompt(&rt).scrolled[1] < input.scrolled[1]);
        assert_eq!(element(&rt, "new-box-manager").rect, manager);

        rt.ime(Ime::Commit("!".into()));
        settle(&mut rt);
        let caret = prompt(&rt).caret.unwrap();
        let visible = viewport(&rt).visible;
        assert!(caret[1] >= visible[1] - 1.0 && bottom(caret) <= bottom(visible) + 1.0);
        assert_eq!(viewport(&rt).rect[3], scroller.rect[3]);
        rt.key(KeyEvent { key: Key::Left, mods: Mods { shift: true, ..Mods::default() } });
        settle(&mut rt);
        let edit = &rt.state.new_box.as_ref().unwrap().prompt;
        let (start, end) = edit.range();
        assert_eq!(&edit.text[start..end], "!");

        let (x, y) = rt.find("new-box-repository").unwrap();
        rt.wheel(x, y, -150.0);
        settle(&mut rt);
        assert!(element(&rt, "new-box-manager").rect[1] < manager[1]);
        assert!(element(&rt, "new-box-secrets").visible[3] > 0.0);
    }

    #[test]
    fn files_materialize_only_the_visible_rows_and_keep_path_handlers() {
        use rune::{Env, Runtime};

        let mut s = demo();
        s.select(r("demo-ui"));
        for _ in 0..4 {
            s.tick(0.0);
        }
        s.toggle_files();
        s.tick(0.0);
        s.files.entries = (0..2000)
            .map(|i| crate::client::files::Entry {
                name: format!("file-{i:04}.txt"),
                path: format!("/workspace/discobox/file-{i:04}.txt"),
                kind: "file".into(),
                size: 1,
                version: String::new(),
                modified: None,
            })
            .collect();
        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let count = rt.elements().iter().filter(|e| e.role == "row").count();
        assert!((1..100).contains(&count), "{count} file rows built for a 2000-entry directory");
        let (x, y) = rt.find("file-/workspace/discobox/file-0001.txt").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.01);
        assert!(rt.state.files.selected.contains("/workspace/discobox/file-0001.txt"));
        assert!(rt.find("file-/workspace/discobox/file-1999.txt").is_none());
    }

    #[test]
    fn the_inbox_groups_leads_and_filters_by_state_and_search() {
        let mut s = demo();
        let all = s.inbox_families();
        let leads: Vec<&str> = all.iter().map(|f| f.lead.b.id.as_str()).collect();
        assert_eq!(leads, ["demo-tests", "demo-ui", "demo-manager"], "needs you first, then working");
        let ui = &all[1];
        assert_eq!((ui.state(), ui.task_count()), (WorkState::Working, 1));
        assert_eq!(ui.work.iter().find(|w| w.id.issue == Some(12)).unwrap().title(), "acme/discobox #12");
        drop(all);
        s.inbox_filter = InboxFilter::NeedsYou;
        assert_eq!(s.inbox_families().len(), 1);
        s.inbox_filter = InboxFilter::All;
        s.search = TextEdit::new("pagination");
        let found = s.inbox_families();
        assert_eq!(found.len(), 1, "a child's match keeps its lead");
        assert_eq!(found[0].lead.b.id, "demo-ui");
    }

    #[test]
    fn the_chooser_opens_a_stopped_box_on_its_saved_screen() {
        let mut s = demo();
        s.select(r("demo-ui"));
        s.open_chooser();
        s.chooser_pick(r("demo-api"));
        settle_terminal(&mut s);

        assert!(s.chooser.is_none());
        assert_eq!(s.selected.as_ref(), Some(&r("demo-api")));
        assert_eq!(s.selected_box().unwrap().1.lifecycle(), Lifecycle::Stopped);
        assert!(s.details.as_ref().unwrap().screen.as_ref().unwrap().exited);
    }
}
