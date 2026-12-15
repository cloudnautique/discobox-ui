//! The Settings window (UX-SPEC §1.1, §2.17, §3.4, §4). It is a second Rune window with its own
//! state. It edits the main window's preferences through the main window's handle, and the main
//! window sends back a [`Snapshot`] of preferences and computers whenever they change, so both
//! windows show the same thing.

use crate::app::{Connection, State};
use crate::client::ClientError;
use crate::client::{ApiClient, ErrorKind};
use crate::jobs::Jobs;
use crate::keys::{AppAction, AppShortcuts, Command, CommandBindings};
use crate::net::endpoint::Endpoint;
use crate::net::iroh::{IrohOptions, validate_relay};
use crate::net::peerid::PeerId;
use crate::prefs::{ConnectionProfile, Prefs};
use crate::settings_catalog::{Panel, Project, Scope};
use rune::{AppHandle, TextEdit, Tx, Waker};
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts", rename = "SettingsTab"))]
#[serde(rename_all = "camelCase")]
pub enum Tab {
    Appearance,
    Notifications,
    Connections,
    Diagnostics,
    Keybindings,
    Harnesses,
    Credentials,
}

impl Tab {
    pub const ALL: [Tab; 7] = [
        Tab::Appearance,
        Tab::Notifications,
        Tab::Connections,
        Tab::Diagnostics,
        Tab::Keybindings,
        Tab::Harnesses,
        Tab::Credentials,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Appearance => "Appearance",
            Tab::Notifications => "Notifications",
            Tab::Connections => "Connections",
            Tab::Diagnostics => "Diagnostics",
            Tab::Keybindings => "Keybindings",
            Tab::Harnesses => "Harnesses",
            Tab::Credentials => "Credentials",
        }
    }
}

/// How a computer's connection reads in the Connections list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowStatus {
    Connected,
    Busy(&'static str),
    Issue,
    Saved,
}

pub fn status_label(status: RowStatus) -> &'static str {
    match status {
        RowStatus::Connected => "Connected",
        RowStatus::Busy(label) => label,
        RowStatus::Issue => "Connection issue",
        RowStatus::Saved => "Not connected",
    }
}

/// Everything Diagnostics knows about connecting, as text to send back when something fails.
pub fn diagnostics_text(w: &Settings) -> String {
    let mut out =
        format!("Discobox {} on {} {}\n", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    if w.legacy_identity_used {
        out.push_str("Key: the CLI key was used because the OS secure store was unavailable.\n");
    } else if let Some(file) = crate::net::identity::file_used() {
        out.push_str(&format!("Key: kept in {} because the OS secure store was unavailable.\n", file.display()));
    }
    for h in &w.hosts {
        out.push_str(&format!(
            "\n{} ({})\nRoute: {}\n",
            h.name,
            status_label(h.status),
            crate::net::diagnosis::route(&h.address)
        ));
        if let Some(failure) = &h.diagnosis {
            out.push_str(failure);
            out.push('\n');
        }
    }
    // The text is copied out to be sent to someone: nothing in it may be a credential.
    crate::diag::redact(&out)
}

/// One computer in Settings › Connections, as the main window sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct HostRow {
    pub id: String,
    pub name: String,
    pub address: String,
    pub local: bool,
    /// Its place in `savedConnections`; None for this computer and the CLI's servers, which
    /// Settings can't edit.
    pub saved: Option<usize>,
    pub status: RowStatus,
    pub error: Option<String>,
    /// Which step failed, the route tried and the error.
    pub diagnosis: Option<String>,
    /// Connected, connecting or recovering: something Disconnect can stop.
    pub live: bool,
    pub project: Option<Project>,
    pub reads: crate::read_counts::ReadCounts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComputerAction {
    ShowBoxes,
    Connect,
    Retry,
}

impl ComputerAction {
    pub fn title(self) -> &'static str {
        match self {
            Self::ShowBoxes => "Show Boxes",
            Self::Connect => "Connect",
            Self::Retry => "Retry now",
        }
    }

    fn apply(self, s: &mut State, id: &str) {
        match self {
            Self::ShowBoxes => s.show_boxes_from_settings(id),
            Self::Connect => {
                if s.host(id).is_some_and(|h| *h.connection() == Connection::Disconnected) {
                    s.connect_from_settings(id);
                }
            }
            Self::Retry => s.retry(id),
        }
    }
}

impl HostRow {
    pub fn connection_action(&self) -> (ComputerAction, bool) {
        match self.status {
            RowStatus::Connected => (ComputerAction::ShowBoxes, true),
            RowStatus::Issue => (ComputerAction::Retry, true),
            RowStatus::Busy(_) if self.error.is_some() => (ComputerAction::Retry, true),
            RowStatus::Busy(_) => (ComputerAction::Connect, false),
            RowStatus::Saved => (ComputerAction::Connect, true),
        }
    }

    pub fn subtitle(&self) -> &'static str {
        if self.local { "Default local Discobox server" } else { kind_of(&self.address).subtitle() }
    }
}

/// What the main window shares with Settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub prefs: Prefs,
    pub hosts: Vec<HostRow>,
    pub legacy_identity_used: bool,
    pub active_host: Option<String>,
}

impl Snapshot {
    /// What the main window shares: its preferences, its computers, and the one in view.
    pub fn of(all: &[crate::app::Host], prefs: &Prefs, active_host: Option<&str>) -> Snapshot {
        let saved: Vec<Option<String>> =
            prefs.saved_connections.iter().map(|c| Endpoint::parse(c.endpoint.trim()).ok().map(|e| e.key())).collect();
        let hosts = all
            .iter()
            .map(|h| {
                let status = match &h.connection() {
                    Connection::Connected => RowStatus::Connected,
                    Connection::Connecting | Connection::Recovering { .. } => {
                        RowStatus::Busy(h.connection().badge(h.is_demo()))
                    }
                    Connection::NeedsAction(_) => RowStatus::Issue,
                    Connection::Disconnected => RowStatus::Saved,
                };
                HostRow {
                    id: h.id().to_owned(),
                    name: h.name().to_owned(),
                    address: h.address().to_owned(),
                    local: h.local(),
                    saved: saved.iter().position(|k| k.as_deref() == Some(h.id())),
                    status,
                    error: h.connection().error().map(str::to_string),
                    diagnosis: h.diagnosis(),
                    live: !matches!(h.connection(), Connection::Disconnected),
                    project: h.project_id().filter(|_| h.connection().is_connected()).map(|project| Project {
                        scope: Scope {
                            host: h.id().to_owned(),
                            generation: h.generation(),
                            project: project.to_owned(),
                        },
                        client: h.transport().clone(),
                    }),
                    reads: h.reads(),
                }
            })
            .collect();
        Snapshot {
            prefs: prefs.clone(),
            hosts,
            legacy_identity_used: crate::net::identity::legacy_used(),
            active_host: active_host.map(str::to_owned),
        }
    }
}

// ---- the connection editor ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts", rename = "ConnectionKind"))]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Remote,
    Socket,
    Http,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Remote, Kind::Socket, Kind::Http];

    pub fn title(self) -> &'static str {
        match self {
            Kind::Remote => "Remote computer",
            Kind::Socket => "Custom local socket",
            Kind::Http => "HTTP/S server",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Kind::Remote => "Remote computer",
            Kind::Socket => "Local socket",
            Kind::Http => "HTTP/S server",
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            Kind::Remote => "Paste a discobox:// address",
            Kind::Socket => "unix:///path/server.sock",
            Kind::Http => "https://server.example.com",
        }
    }
}

/// The kind an address names, by its prefix; None when the prefix says nothing yet.
fn detect_kind(address: &str) -> Option<Kind> {
    let a = address.trim().to_ascii_lowercase();
    if a.starts_with("unix:") || a.starts_with("npipe:") {
        Some(Kind::Socket)
    } else if a.starts_with("http:") || a.starts_with("https:") {
        Some(Kind::Http)
    } else if a.starts_with("discobox:") || a.starts_with("iroh:") {
        Some(Kind::Remote)
    } else {
        None
    }
}

fn kind_of(address: &str) -> Kind {
    detect_kind(address).unwrap_or(Kind::Remote)
}

/// discobox-ui's `ConnectionProfiles.validated`, with its messages.
pub fn validated(name: &str, endpoint: &str, relays: &str, direct_only: bool) -> Result<ConnectionProfile, String> {
    let name = name.trim();
    let raw = endpoint.trim();
    let (scheme, rest) = raw.split_once("://").unwrap_or(("", raw));
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if raw.contains('#') || authority.contains('@') {
        return Err("Server addresses must not contain credentials or a fragment.".into());
    }
    if name.is_empty() {
        return Err("Give this connection a name.".into());
    }
    let schemes: &[&str] = if cfg!(windows) {
        &["unix", "npipe", "discobox", "iroh", "http", "https"]
    } else {
        &["unix", "discobox", "iroh", "http", "https"]
    };
    if !schemes.contains(&scheme.as_str()) {
        return Err("Use a Discobox address, an absolute unix:/// socket address, or an HTTP/S URL.".into());
    }
    if ["unix", "npipe", "http", "https"].contains(&scheme.as_str()) && raw.contains('?') {
        return Err("Socket and HTTP/S server addresses must not contain a query.".into());
    }
    if scheme == "unix" && !(rest.is_empty() || rest.starts_with('/')) {
        return Err("Use an absolute socket address, such as unix:///path/server.sock.".into());
    }
    if authority.is_empty() && !["unix", "npipe"].contains(&scheme.as_str()) {
        return Err("The server address is missing its host or peer ID.".into());
    }
    let parsed = Endpoint::parse(raw).map_err(|e| {
        if ["discobox", "iroh"].contains(&scheme.as_str()) {
            "Use the server’s peer address, with only optional ?addr=IP:port hints.".to_string()
        } else {
            e
        }
    })?;
    let remote = matches!(parsed, Endpoint::Iroh { .. } | Endpoint::Named { .. });
    let relays = if remote { relays.trim().to_string() } else { String::new() };
    let profile = ConnectionProfile {
        name: name.into(),
        endpoint: raw.into(),
        relay_urls: relays,
        direct_only: remote && direct_only,
    };
    if !profile.direct_only {
        for r in profile.relays() {
            validate_relay(&r).map_err(|e| e.message)?;
        }
    }
    Ok(profile)
}

/// discobox-ui's `ComputerIdentity.enrollmentCommand`: what to run on the remote computer.
pub fn enrollment_command(peer: &str, name: &str) -> String {
    let quote = |v: &str| format!("'{}'", v.replace('\'', "'\\''"));
    format!("discobox admin peer add {} --name {}", quote(peer), quote(name))
}

pub struct Editor {
    /// The endpoint of the saved profile being edited; None adds one.
    pub original: Option<String>,
    pub name: TextEdit,
    pub address: TextEdit,
    pub kind: Kind,
    pub relays: TextEdit,
    pub direct_only: bool,
    pub enrollment: bool,
    pub advanced: bool,
    pub peer_id: Option<String>,
    pub loading_identity: bool,
    /// The in-flight test for this draft.
    test_id: Option<u64>,
    /// The name of the profile a test verified.
    pub tested: Option<String>,
    pub error: Option<String>,
    /// The draft the last test or error belongs to; editing it clears them.
    seen: (String, String, String, bool, Option<Kind>),
}

impl Editor {
    pub fn new(profile: Option<&ConnectionProfile>) -> Editor {
        let p = profile.cloned().unwrap_or_default();
        let mut e = Editor {
            original: profile.map(|p| p.endpoint.clone()),
            name: TextEdit::new(p.name.clone()),
            address: TextEdit::new(p.endpoint.clone()),
            kind: if profile.is_some() { kind_of(&p.endpoint) } else { Kind::Remote },
            relays: TextEdit::new(p.relay_urls.clone()),
            direct_only: p.direct_only,
            enrollment: false,
            advanced: false,
            peer_id: None,
            loading_identity: false,
            test_id: None,
            tested: None,
            error: None,
            seen: Default::default(),
        };
        e.seen = e.draft_key();
        e
    }

    fn draft_key(&self) -> (String, String, String, bool, Option<Kind>) {
        (self.name.text.clone(), self.address.text.clone(), self.relays.text.clone(), self.direct_only, Some(self.kind))
    }

    pub fn testing(&self) -> bool {
        self.test_id.is_some()
    }

    pub fn fields_empty(&self) -> bool {
        self.name.text.trim().is_empty() || self.address.text.trim().is_empty()
    }

    pub fn profile(&self) -> Result<ConnectionProfile, String> {
        let remote = self.kind == Kind::Remote;
        validated(
            &self.name.text,
            &self.address.text,
            if remote { &self.relays.text } else { "" },
            remote && self.direct_only,
        )
    }

    /// Follow edits: the kind follows the address's prefix, and a changed draft drops the last
    /// test result and error.
    fn observe(&mut self) -> bool {
        let mut key = self.draft_key();
        if key == self.seen {
            return false;
        }
        if key.1 != self.seen.1
            && let Some(kind) = detect_kind(&key.1)
        {
            self.kind = kind;
            key.4 = Some(kind);
        }
        self.seen = key;
        self.test_id = None;
        self.tested = None;
        self.error = None;
        true
    }
}

// ---- the window's state ---------------------------------------------------------------------

pub enum Msg {
    HarnessManagement(crate::harness_management::Reply),
    Tested { id: u64, name: String, result: Result<(), (String, bool)> },
    PeerId(Result<String, String>),
    NotificationTest(Result<(), String>),
    Catalog(crate::settings_catalog::Reply),
    Credential(crate::credentials::Reply),
    Github(Box<crate::features::github::accounts::Update>),
}

pub struct Settings {
    pub is_harness_window: bool,
    /// The window still has to be fitted to the screen it opens on (each time it is opened).
    pub fit_pending: bool,
    pub harness_manager: crate::harness_management::Panel,
    pub tab: Tab,
    pub testing_notifications: bool,
    pub notification_test: Option<Result<(), String>>,
    pub prefs: Prefs,
    pub hosts: Vec<HostRow>,
    pub legacy_identity_used: bool,
    /// The row picked in the Connections list, by host id.
    pub selected: Option<String>,
    pub computer_name: TextEdit,
    pub system_computer_name: &'static str,
    pub catalog: Panel,
    pub credentials: crate::credentials::Panel,
    /// Settings ▸ Credentials' GitHub section: the logins and pasted tokens.
    pub github: crate::features::github::accounts::Accounts,
    /// The name the GitHub app is made with: asked for in the setup card.
    pub github_app_name: TextEdit,
    pub github_app_owner: TextEdit,
    /// "Let other accounts install it": off unless ticked.
    pub github_app_public: bool,
    /// "Let it create repositories and forks": off unless ticked.
    pub github_app_admin: bool,
    pub github_token: TextEdit,
    pub github_scope: TextEdit,
    pub catalog_host: Option<String>,
    pub editor: Option<Editor>,
    next_test_id: u64,
    /// A saved profile awaiting "Remove saved computer?", by its index.
    pub removing: Option<usize>,
    pub shortcut_drafts: Vec<(AppAction, TextEdit)>,
    pub command_drafts: Vec<(Command, TextEdit)>,
    pub leader: char,
    /// Launch-only switches as they were when the app started.
    pub launch_recovery_disabled: bool,
    pub launch_guest_reads_disabled: bool,
    pub jobs: Jobs<Msg>,
    pub title: String,
    /// An open in-window pop-up menu (Linux).
    pub popup: Option<rune::PopupMenuRequest>,
    /// The pages written in TSX (`psycho/settings/`) and the script that draws them.
    pub psycho: crate::ui::psycho::PsychoUi,
}

thread_local! {
    static MAIN: RefCell<Option<AppHandle<State>>> = const { RefCell::new(None) };
    static HARNESS_WINDOW: RefCell<Option<AppHandle<Settings>>> = const { RefCell::new(None) };
    static WINDOW: RefCell<Option<AppHandle<Settings>>> = const { RefCell::new(None) };
}

/// Connect the two windows. Called once, before the app runs.
pub fn install(main: AppHandle<State>, window: AppHandle<Settings>) {
    MAIN.with(|m| *m.borrow_mut() = Some(main));
    WINDOW.with(|w| *w.borrow_mut() = Some(window));
}

/// Run `f` on the main window's state.
fn to_main(f: impl FnOnce(&mut State, &mut Tx) + Send + 'static) {
    MAIN.with(|m| {
        if let Some(h) = m.borrow().as_ref() {
            h.update(f);
        }
    });
}

pub fn install_harness_window(window: AppHandle<Settings>) {
    HARNESS_WINDOW.with(|w| *w.borrow_mut() = Some(window));
}

pub fn hide_harness_window() {
    HARNESS_WINDOW.with(|w| {
        if let Some(h) = w.borrow().as_ref() {
            h.hide();
        }
    });
}

pub fn open_harness_box(target: crate::app::BoxRef) {
    to_main(move |s, _| {
        if s.host(&target.host).is_some_and(|h| h.connection().is_connected() && h.find(&target.id).is_some()) {
            s.select(target);
            MAIN.with(|m| {
                if let Some(handle) = m.borrow().as_ref() {
                    handle.focus();
                }
            });
        }
    });
    hide_harness_window();
}

pub fn new_box_for_harness(host: String, harness: String) {
    to_main(move |s, tx| {
        if s.new_box.is_none() && s.host(&host).is_some_and(|h| h.is_demo() && h.connection().is_connected()) {
            s.open_new_box();
            if s.new_box.as_ref().is_some_and(|d| d.host != host) {
                s.choose_new_box_host(&host);
            }
            if let Some(d) = &mut s.new_box {
                d.harness = harness;
            }
            tx.focus("new-box-repository", false);
        }
        MAIN.with(|m| {
            if let Some(handle) = m.borrow().as_ref() {
                handle.focus();
            }
        });
    });
    hide_harness_window();
}

pub fn open_harness_window(snapshot: Snapshot, host: String, id: String, name: String, source: Option<String>) {
    HARNESS_WINDOW.with(|w| {
        let Some(h) = w.borrow().clone() else { return };
        h.update(move |w: &mut Settings, _| {
            w.load(snapshot);
            w.catalog_host = Some(host);
            w.set_tab(Tab::Harnesses);
            w.open_harness(id, name, source);
        });
        h.open();
        h.show();
        h.focus();
    });
}

/// What *Settings…* on a harness card opens: that harness's management, on the card's computer.
/// None when the computer doesn't list it.
pub fn harness_settings_request(s: &State, host: &str, id: &str) -> Option<(Snapshot, String, String, String)> {
    let name = s.harness.configs(host)?.configs().as_ref()?.iter().find(|c| c.id == id)?.name.clone();
    let snapshot = Snapshot { active_host: Some(host.to_owned()), ..s.settings_snapshot() };
    Some((snapshot, host.to_owned(), id.to_owned(), name))
}

pub fn open_harness_settings(s: &State, host: &str, id: &str) {
    if let Some((snapshot, host, id, name)) = harness_settings_request(s, host, id) {
        open_harness_window(snapshot, host, id, name, None);
    }
}

pub fn open_box_harness(s: &State, target: &crate::app::BoxRef) {
    let Some(b) = s.host(&target.host).and_then(|h| h.find(&target.id)) else { return };
    let Some(id) = &b.config.harness_config_id else { return };
    let name = b.harness_name().unwrap_or_else(|| id.clone());
    open_harness_window(s.settings_snapshot(), target.host.clone(), id.clone(), name, Some(target.id.clone()));
}

pub fn open(s: &State, tab: Option<Tab>) {
    let snapshot = s.settings_snapshot();
    WINDOW.with(|w| {
        let Some(h) = w.borrow().clone() else { return };
        h.update(move |w: &mut Settings, _| {
            w.fit_pending = true;
            w.load(snapshot);
            w.reset_keybinding_drafts();
            if let Some(tab) = tab {
                w.set_tab(tab);
            }
        });
        h.open();
        h.show();
        h.focus();
    });
}

/// Called from the main window's poll: send Settings what changed, while it is showing.
pub fn sync(s: &mut State) {
    if s.take_settings_boxes_ready() {
        // Let Rune request activation while the Settings window can still supply the input serial.
        MAIN.with(|m| {
            if let Some(h) = m.borrow().as_ref() {
                h.open();
            }
        });
        WINDOW.with(|w| {
            if let Some(h) = w.borrow().as_ref() {
                h.close();
            }
        });
        return;
    }
    let handles = [WINDOW.with(|w| w.borrow().clone()), HARNESS_WINDOW.with(|w| w.borrow().clone())];
    if !handles.iter().flatten().any(AppHandle::is_visible) {
        return;
    }
    let snapshot = s.settings_snapshot();
    if s.settings_sent.as_ref() == Some(&snapshot) {
        return;
    }
    s.settings_sent = Some(snapshot.clone());
    for handle in handles.into_iter().flatten() {
        if handle.is_visible() {
            let snapshot = snapshot.clone();
            handle.update(move |w: &mut Settings, _| w.load(snapshot));
        }
    }
}

fn drafts<K: Copy, F: Fn(K) -> String>(keys: &[K], value: F) -> Vec<(K, TextEdit)> {
    keys.iter().map(|k| (*k, TextEdit::new(value(*k)))).collect()
}

impl Settings {
    pub fn new(prefs: Prefs) -> Settings {
        let mut s = Settings {
            tab: Tab::Appearance,
            testing_notifications: false,
            notification_test: None,
            launch_recovery_disabled: prefs.disable_terminal_recovery,
            launch_guest_reads_disabled: prefs.disable_automatic_guest_reads,
            prefs,
            hosts: Vec::new(),
            legacy_identity_used: crate::net::identity::legacy_used(),
            selected: None,
            computer_name: TextEdit::new(""),
            system_computer_name: crate::prefs::system_computer_name(),
            catalog: Panel::default(),
            harness_manager: Default::default(),
            is_harness_window: false,
            fit_pending: true,
            credentials: crate::credentials::Panel::default(),
            github: Default::default(),
            github_app_name: TextEdit::new(crate::features::github::app::suggested_name()),
            github_app_owner: TextEdit::new(""),
            github_app_public: false,
            github_app_admin: false,
            github_token: TextEdit::new(""),
            github_scope: TextEdit::new(""),
            catalog_host: None,
            editor: None,
            next_test_id: 0,
            removing: None,
            shortcut_drafts: Vec::new(),
            command_drafts: Vec::new(),
            leader: 'a',
            jobs: Jobs::new(),
            title: String::new(),
            popup: None,
            psycho: crate::ui::psycho::PsychoUi::start_settings(),
        };
        s.computer_name = TextEdit::new(s.prefs.computer_name.clone().unwrap_or_default());
        s.reset_keybinding_drafts();
        s
    }

    pub fn load(&mut self, snapshot: Snapshot) {
        if !self.computer_name.focused {
            self.computer_name = TextEdit::new(snapshot.prefs.computer_name.clone().unwrap_or_default());
        }
        self.prefs = snapshot.prefs;
        self.hosts = snapshot.hosts;
        self.legacy_identity_used = snapshot.legacy_identity_used;
        if self.selected.as_ref().is_none_or(|id| !self.hosts.iter().any(|h| &h.id == id)) {
            self.selected = self.hosts.first().map(|h| h.id.clone());
        }
        if self.catalog_row().is_none() {
            self.catalog_host = snapshot.active_host;
        }
        self.sync_catalog();
    }

    pub fn set_tab(&mut self, tab: Tab) {
        if self.tab == Tab::Credentials && tab != Tab::Credentials {
            self.clear_github_drafts();
            self.github.close_token_form();
        }
        self.tab = tab;
        self.sync_catalog();
    }

    /// Change a preference here and in the main window, which saves it.
    pub fn patch(&mut self, f: impl Fn(&mut Prefs) + Send + 'static) {
        f(&mut self.prefs);
        to_main(move |s, _| {
            f(&mut s.prefs);
            s.prefs_applied();
        });
    }

    /// Change the saved connections; the main window adds, reconfigures or drops computers.
    fn patch_connections(&mut self, saved: Vec<ConnectionProfile>, show_boxes_for: Option<String>) {
        self.prefs.saved_connections = saved.clone();
        to_main(move |s, _| {
            s.prefs.saved_connections = saved;
            s.prefs_applied();
            crate::hosts::sync(s, show_boxes_for.as_deref());
        });
    }

    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        for msg in self.jobs.drain() {
            self.apply(msg);
            changed = true;
        }
        let legacy_used = crate::net::identity::legacy_used();
        if self.legacy_identity_used != legacy_used {
            self.legacy_identity_used = legacy_used;
            changed = true;
        }
        // The computer's name saves as it's typed; blank is the system's name.
        let typed = self.computer_name.text.trim().to_string();
        let typed = if typed.is_empty() { None } else { Some(typed) };
        if typed != self.prefs.computer_name {
            self.patch(move |p| p.computer_name = typed.clone());
            changed = true;
        }
        if let Some(e) = &mut self.editor {
            changed |= e.observe();
        }
        changed
    }

    pub fn test_notification(&mut self) {
        if cfg!(test) || self.testing_notifications {
            return;
        }
        self.testing_notifications = true;
        self.notification_test = None;
        self.jobs.spawn(|| Msg::NotificationTest(crate::features::notifications::Notice::test().deliver()));
    }

    fn apply(&mut self, msg: Msg) {
        if let Msg::NotificationTest(result) = msg {
            self.testing_notifications = false;
            self.notification_test = Some(result);
            return;
        }
        if let Msg::HarnessManagement(reply) = msg {
            self.apply_harness(reply);
            return;
        }
        if let Msg::Catalog(reply) = msg {
            self.catalog.apply(reply);
            return;
        }
        if let Msg::Credential(reply) = msg {
            self.apply_credential(reply);
            return;
        }
        if let Msg::Github(update) = msg {
            self.apply_github(*update);
            return;
        }
        let Some(e) = &mut self.editor else { return };
        match msg {
            Msg::NotificationTest(_)
            | Msg::Catalog(_)
            | Msg::HarnessManagement(_)
            | Msg::Credential(_)
            | Msg::Github(_) => {
                unreachable!()
            }
            Msg::Tested { id, name, result } => {
                e.observe();
                if e.test_id != Some(id) {
                    return;
                }
                e.test_id = None;
                e.tested = None;
                match result {
                    Ok(()) => e.tested = Some(name),
                    Err((message, unauthorized)) => {
                        e.error = Some(message);
                        if unauthorized && e.kind == Kind::Remote {
                            e.enrollment = true;
                            self.load_identity();
                        }
                    }
                }
            }
            Msg::PeerId(result) => {
                e.loading_identity = false;
                match result {
                    Ok(id) => e.peer_id = Some(id),
                    Err(message) => e.error = Some(message),
                }
            }
        }
    }

    // ---- connections ---------------------------------------------------------------------

    pub fn selected_row(&self) -> Option<&HostRow> {
        self.selected.as_ref().and_then(|id| self.hosts.iter().find(|h| &h.id == id))
    }

    pub fn edit(&mut self, saved: Option<usize>) {
        let profile = saved.and_then(|i| self.prefs.saved_connections.get(i));
        self.editor = Some(Editor::new(profile));
    }

    pub fn save_editor(&mut self) {
        let Some(e) = &mut self.editor else { return };
        let profile = match e.profile() {
            Ok(p) => p,
            Err(message) => {
                e.error = Some(message);
                return;
            }
        };
        let original = e.original.clone();
        let mut saved: Vec<ConnectionProfile> = self
            .prefs
            .saved_connections
            .iter()
            .filter(|c| Some(&c.endpoint) != original.as_ref() && c.endpoint != profile.endpoint)
            .cloned()
            .collect();
        if profile.endpoint.trim() != "unix://" {
            saved.push(profile.clone());
        }
        self.selected = Endpoint::parse(&profile.endpoint).ok().map(|e| e.key());
        self.editor = None;
        self.patch_connections(saved, self.selected.clone());
    }

    pub fn confirm_remove(&mut self) {
        let Some(i) = self.removing.take() else { return };
        let mut saved = self.prefs.saved_connections.clone();
        if i < saved.len() {
            saved.remove(i);
        }
        self.selected = self.hosts.first().map(|h| h.id.clone());
        self.patch_connections(saved, None);
    }

    pub fn connect(&mut self, id: &str, action: ComputerAction) {
        let id = id.to_owned();
        to_main(move |s, _| action.apply(s, &id));
    }

    pub fn disconnect(&mut self, id: &str) {
        let id = id.to_string();
        to_main(move |s, _| s.disconnect(&id));
    }

    fn begin_connection_test(&mut self) -> Option<(u64, ConnectionProfile)> {
        let e = self.editor.as_mut()?;
        e.observe();
        e.tested = None;
        let profile = match e.profile() {
            Ok(p) => p,
            Err(message) => {
                e.error = Some(message);
                return None;
            }
        };
        self.next_test_id = self.next_test_id.wrapping_add(1);
        let id = self.next_test_id;
        e.error = None;
        e.test_id = Some(id);
        Some((id, profile))
    }

    /// "Test Connection": read the default project over a fresh client. It only reads, and
    /// never touches the main window's connection.
    pub fn test(&mut self) {
        let Some((id, profile)) = self.begin_connection_test() else { return };
        self.jobs.spawn(move || {
            let name = profile.name.clone();
            let address = profile.endpoint.clone();
            let failed =
                move |e: ClientError| (crate::net::diagnosis::report(&address, &e), e.kind == ErrorKind::Unauthorized);
            let result = Endpoint::parse(&profile.endpoint)
                .map_err(|m| ClientError::new(m).kind(ErrorKind::Transport))
                .and_then(|endpoint| {
                    let options =
                        IrohOptions { relays: profile.relays(), direct_only: profile.direct_only, identity: None };
                    crate::api::Server::new(std::sync::Arc::new(ApiClient::new(endpoint, options)))
                        .reachable()
                        .map_err(ClientError::from)
                })
                .map_err(failed);
            Msg::Tested { id, name, result }
        });
    }

    /// "Show My Peer ID": the enrolled key this app uses for remote connections.
    pub fn load_identity(&mut self) {
        let Some(e) = &mut self.editor else { return };
        if e.loading_identity {
            return;
        }
        e.loading_identity = true;
        self.jobs.spawn(|| {
            Msg::PeerId(
                crate::net::identity::load()
                    .map(|key| PeerId(key.verifying_key().to_bytes()).display())
                    .map_err(|f| format!("{}. {}", f.step.title(), f.message)),
            )
        });
    }

    pub fn resolved_name(&self) -> String {
        self.prefs
            .computer_name
            .as_deref()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(self.system_computer_name)
            .to_owned()
    }

    // ---- keybindings ---------------------------------------------------------------------

    pub fn reset_keybinding_drafts(&mut self) {
        let shortcuts = self.prefs.app_shortcuts.clone().unwrap_or_default();
        let bindings = self.prefs.bindings();
        self.set_drafts(&shortcuts, &bindings);
    }

    fn set_drafts(&mut self, shortcuts: &AppShortcuts, bindings: &CommandBindings) {
        self.shortcut_drafts = drafts(&AppAction::ALL, |a| shortcuts.spec(a).to_string());
        self.command_drafts = drafts(&Command::ALL, |c| {
            bindings.bindings.get(&c).cloned().unwrap_or_else(|| c.default_keys().to_string())
        });
        self.leader = bindings.leader;
    }

    pub fn restore_default_keybindings(&mut self) {
        self.set_drafts(&AppShortcuts::default(), &CommandBindings::default());
    }

    pub fn draft_shortcuts(&self) -> AppShortcuts {
        AppShortcuts(self.shortcut_drafts.iter().map(|(a, t)| (*a, t.text.trim().to_string())).collect())
    }

    pub fn draft_bindings(&self) -> CommandBindings {
        CommandBindings {
            leader: self.leader,
            bindings: self.command_drafts.iter().map(|(c, t)| (*c, t.text.trim().to_string())).collect(),
        }
    }

    pub fn shortcut_errors(&self) -> BTreeMap<AppAction, String> {
        self.draft_shortcuts().errors()
    }

    pub fn command_errors(&self) -> BTreeMap<Command, String> {
        self.draft_bindings().errors()
    }

    pub fn keybindings_valid(&self) -> bool {
        self.draft_shortcuts().validate().is_ok() && self.draft_bindings().validate().is_ok()
    }

    pub fn keybindings_changed(&self) -> bool {
        self.shortcut_drafts.iter().any(|(action, draft)| {
            let saved = self.prefs.app_shortcuts.as_ref().map_or_else(|| action.default_chord(), |s| s.spec(*action));
            draft.text.trim() != saved
        }) || self.draft_bindings() != self.prefs.bindings()
    }

    pub fn save_keybindings(&mut self) {
        if !self.keybindings_valid() || !self.keybindings_changed() {
            return;
        }
        let (shortcuts, bindings) = (self.draft_shortcuts(), self.draft_bindings());
        let shortcuts = if shortcuts == AppShortcuts::default() { None } else { Some(shortcuts) };
        let bindings = if bindings == CommandBindings::default() { None } else { Some(bindings) };
        self.patch(move |p| {
            p.app_shortcuts = shortcuts.clone();
            p.command_bindings = bindings.clone();
        });
    }

    // ---- diagnostics ---------------------------------------------------------------------

    pub fn restore_normal_refresh(&mut self) {
        self.patch(|p| {
            p.discobox_refresh_policy = Default::default();
            p.disable_terminal_recovery = false;
            p.disable_automatic_guest_reads = false;
        });
    }
}

// ---- the window ---------------------------------------------------------------------------

pub fn init() -> Settings {
    Settings::new(Prefs::load())
}

pub fn setup(w: &mut Settings, waker: Waker) {
    w.psycho.set_waker(waker.clone());
    w.jobs.set_waker(waker);
}

pub fn poll(w: &mut Settings, now: f64, tx: &mut Tx) -> bool {
    if std::mem::take(&mut w.fit_pending) {
        crate::window_fit::apply(tx, if w.is_harness_window { (760.0, 700.0) } else { (640.0, 680.0) }, (560.0, 480.0));
    }
    let changed = w.tick() | crate::ui::psycho::PsychoUi::poll_settings(w, now, tx);
    let title = if w.is_harness_window {
        w.harness_manager.current.as_ref().map_or_else(|| "Harness".into(), |m| m.name.clone())
    } else {
        w.tab.title().to_string()
    };
    if title != w.title {
        tx.set_title(title.clone());
        w.title = title;
    }
    changed
}

pub fn on_key(w: &mut Settings, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    // ⌘S / Ctrl+S saves keybindings, as discobox-ui's Save Keybindings does.
    if w.tab == Tab::Keybindings && rune::Chord::parse("mod+s").is_ok_and(|c| c.matches(ev)) {
        w.save_keybindings();
        return true;
    }
    // ⌘W closes the window on macOS, Ctrl+W elsewhere.
    if rune::Chord::parse("mod+w").is_ok_and(|c| c.matches(ev)) {
        tx.close_window();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn enrollment_name_uses_the_cached_system_name_as_its_default() {
        let mut settings = Settings::new(Prefs::default());
        settings.system_computer_name = "Cached workstation";
        assert_eq!(settings.resolved_name(), "Cached workstation");
        settings.prefs.computer_name = Some("Custom computer".into());
        assert_eq!(settings.resolved_name(), "Custom computer");
        settings.prefs.computer_name = Some("   ".into());
        assert_eq!(settings.resolved_name(), "Cached workstation");
    }

    use super::*;

    fn settings() -> Settings {
        Settings::new(Prefs::default())
    }

    #[test]
    fn addresses_validate_with_discobox_ui_messages() {
        assert_eq!(validated("", "https://a.example", "", false).unwrap_err(), "Give this connection a name.");
        assert_eq!(
            validated("A", "https://u:p@a.example", "", false).unwrap_err(),
            "Server addresses must not contain credentials or a fragment."
        );
        assert_eq!(
            validated("A", "ftp://a.example", "", false).unwrap_err(),
            "Use a Discobox address, an absolute unix:/// socket address, or an HTTP/S URL."
        );
        assert_eq!(
            validated("A", "https://a.example?x=1", "", false).unwrap_err(),
            "Socket and HTTP/S server addresses must not contain a query."
        );
        assert_eq!(
            validated("A", "discobox://d1-nope?port=1", "", false).unwrap_err(),
            "Use the server’s peer address, with only optional ?addr=IP:port hints."
        );
        let ok = validated(" Studio ", " https://studio.example ", "https://relay.example", true).unwrap();
        assert_eq!(ok.name, "Studio");
        assert_eq!(ok.endpoint, "https://studio.example");
        // Relays and direct-only are for remote computers only.
        assert_eq!(ok.relay_urls, "");
        assert!(!ok.direct_only);
    }

    #[test]
    fn the_editor_follows_the_address_and_drops_stale_results() {
        let mut e = Editor::new(None);
        assert_eq!(e.kind, Kind::Remote);
        e.address = TextEdit::new("https://studio.example");
        e.tested = Some("Studio".into());
        assert!(e.observe());
        assert_eq!(e.kind, Kind::Http);
        assert_eq!(e.tested, None);
        e.address = TextEdit::new("unix:///tmp/s.sock");
        e.observe();
        assert_eq!(e.kind, Kind::Socket);
        assert!(!e.observe());
    }

    #[test]
    fn connection_test_replies_belong_to_the_editor_and_draft_that_started_them() {
        let mut w = settings();
        w.prefs.saved_connections = ["A", "B"]
            .map(|name| ConnectionProfile {
                name: name.into(),
                endpoint: format!("https://{name}.example"),
                ..ConnectionProfile::default()
            })
            .to_vec();
        w.edit(Some(0));
        let (a, _) = w.begin_connection_test().unwrap();
        w.edit(Some(1));
        let (b, _) = w.begin_connection_test().unwrap();
        w.apply(Msg::Tested { id: a, name: "A".into(), result: Ok(()) });
        assert!(w.editor.as_ref().unwrap().testing());
        assert!(w.editor.as_ref().unwrap().tested.is_none());
        w.apply(Msg::Tested { id: b, name: "B".into(), result: Ok(()) });
        assert_eq!(w.editor.as_ref().unwrap().tested.as_deref(), Some("B"));

        let (retry, _) = w.begin_connection_test().unwrap();
        w.apply(Msg::Tested { id: retry, name: "B".into(), result: Err(("Unavailable".into(), false)) });
        assert!(w.editor.as_ref().unwrap().tested.is_none());
        assert_eq!(w.editor.as_ref().unwrap().error.as_deref(), Some("Unavailable"));

        let (edited, _) = w.begin_connection_test().unwrap();
        w.editor.as_mut().unwrap().address.replace_text("https://other.example");
        w.apply(Msg::Tested { id: edited, name: "B".into(), result: Ok(()) });
        assert!(!w.editor.as_ref().unwrap().testing());
        assert!(w.editor.as_ref().unwrap().tested.is_none());
    }

    #[test]
    fn saving_a_connection_replaces_its_old_address() {
        let mut w = settings();
        w.prefs.saved_connections = vec![ConnectionProfile {
            name: "Lab".into(),
            endpoint: "https://lab.example".into(),
            ..Default::default()
        }];
        w.edit(Some(0));
        let e = w.editor.as_mut().unwrap();
        e.address = TextEdit::new("https://lab2.example");
        w.save_editor();
        assert!(w.editor.is_none());
        assert_eq!(w.prefs.saved_connections.len(), 1);
        assert_eq!(w.prefs.saved_connections[0].endpoint, "https://lab2.example");
        assert_eq!(w.selected, Endpoint::parse("https://lab2.example").ok().map(|endpoint| endpoint.key()));

        // An invalid draft stays open with its error.
        w.edit(None);
        w.editor.as_mut().unwrap().name = TextEdit::new("X");
        w.editor.as_mut().unwrap().address = TextEdit::new("ftp://x");
        w.save_editor();
        assert!(w.editor.as_ref().unwrap().error.is_some());
        assert_eq!(w.prefs.saved_connections.len(), 1);

        w.editor = None;
        w.removing = Some(0);
        w.confirm_remove();
        assert!(w.prefs.saved_connections.is_empty());
    }

    #[test]
    fn the_settings_computer_action_follows_the_row_status() {
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        s.jobs.set_inline(true);
        let action = |s: &State| s.settings_snapshot().hosts[0].connection_action();

        s.disconnect("demo");
        assert_eq!(action(&s), (ComputerAction::Connect, true));
        action(&s).0.apply(&mut s, "demo");
        assert_eq!(action(&s), (ComputerAction::Connect, false));
        s.tick(0.0);
        s.tick(0.0);
        assert_eq!(s.prefs.scope.as_deref(), Some("demo"));
        assert!(s.take_settings_boxes_ready());

        assert_eq!(action(&s), (ComputerAction::ShowBoxes, true));
        action(&s).0.apply(&mut s, "demo");
        assert!(s.take_settings_boxes_ready());

        s.set_scope(None);
        *s.hosts[0].connection_mut() = Connection::NeedsAction("Offline".into());
        assert_eq!(action(&s), (ComputerAction::Retry, true));
        action(&s).0.apply(&mut s, "demo");
        s.tick(0.0);
        s.tick(0.0);
        assert!(s.host("demo").unwrap().connection().is_connected());
        assert!(s.prefs.scope.is_none());
        assert!(!s.take_settings_boxes_ready());

        // A Retry picked from a stale menu still cannot become Show Boxes.
        ComputerAction::Retry.apply(&mut s, "demo");
        assert!(s.prefs.scope.is_none());
        assert!(!s.take_settings_boxes_ready());
    }

    #[test]
    fn keybinding_drafts_validate_and_save_only_changes() {
        let mut w = settings();
        assert!(w.keybindings_valid());
        assert!(!w.keybindings_changed());
        w.shortcut_drafts[0].1 = TextEdit::new("shift+q");
        assert!(w.shortcut_errors().contains_key(&AppAction::NewBox));
        assert!(!w.keybindings_valid());
        w.save_keybindings();
        assert_eq!(w.prefs.app_shortcuts, None);

        w.shortcut_drafts[0].1 = TextEdit::new("mod+shift+y");
        assert!(w.keybindings_valid() && w.keybindings_changed());
        w.save_keybindings();
        assert_eq!(w.prefs.shortcuts().0[&AppAction::NewBox], "mod+shift+y");

        w.restore_default_keybindings();
        w.save_keybindings();
        assert_eq!(w.prefs.app_shortcuts, None);
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn unsafe_saved_shortcuts_remain_editable_without_disabling_other_customizations() {
        let mut shortcuts = AppShortcuts::default();
        shortcuts.0.insert(AppAction::NewBox, "mod+g".into());
        shortcuts.0.insert(AppAction::Help, "f2".into());
        let mut w = Settings::new(Prefs { app_shortcuts: Some(shortcuts), ..Prefs::default() });
        assert!(w.prefs.shortcuts().chord(AppAction::NewBox).is_none());
        assert_eq!(w.prefs.shortcuts().spec(AppAction::Help), "f2");
        assert!(w.shortcut_errors().contains_key(&AppAction::NewBox));
        assert!(!w.keybindings_changed());

        w.shortcut_drafts[0].1.replace_text("");
        w.save_keybindings();
        assert!(w.keybindings_valid());
        assert!(!w.keybindings_changed());
    }

    #[test]
    fn the_computer_name_saves_as_typed() {
        let mut w = settings();
        w.computer_name = TextEdit::new("  Studio ");
        w.tick();
        assert_eq!(w.prefs.computer_name.as_deref(), Some("Studio"));
        w.computer_name = TextEdit::new("");
        w.tick();
        assert_eq!(w.prefs.computer_name, None);
    }

    #[test]
    fn enrollment_quotes_for_the_shell() {
        assert_eq!(
            enrollment_command("d1-abc", "Bill’s 'Mac'"),
            "discobox admin peer add 'd1-abc' --name 'Bill’s '\\''Mac'\\'''"
        );
    }
}
