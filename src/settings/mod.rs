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

mod editor;
#[cfg(test)]
mod tests;
mod window;
mod windows;

use editor::kind_of;
pub use editor::{Editor, Kind, enrollment_command};
pub use window::{init, on_key, poll, setup};
pub use windows::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts", rename = "SettingsTab"))]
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
            Self::ShowBoxes => "Show Tasks",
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
    /// "Use an existing GitHub App": its page address and client ID.
    pub github_existing_url: TextEdit,
    pub github_existing_id: TextEdit,
    /// Owner: an organisation (its login below) instead of the person's own account.
    pub github_existing_org: bool,
    pub github_existing_owner: TextEdit,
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
    pub psycho: crate::ui::psycho::PsychoUi<crate::ui::psycho::SettingsAction>,
}
