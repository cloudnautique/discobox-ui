//! The bar at the window's foot (docs/design/new-shell/SPEC.md §2, "The status bar"): what the
//! toolbar and the status bar of UX-SPEC §1.2 did. Drawn by `psycho/shell/statusbar.tsx`.

use super::boxes::BoxKey;
use crate::app::{Connection, State};
use crate::ui::bound::suffix;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/statusBar.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ApprovalCount {
    /// *Approvals (2)*, or *Approval inbox unavailable* when a computer refused to list them.
    pub title: String,
    /// Some request waits for an answer.
    pub waiting: bool,
    /// Why the count is narrower than Needs you's, when it is: it counts requests only.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
}

/// *New shell*, or *Shells · N* once the box has some.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/statusBar.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ShellsControl {
    /// The box it acts on.
    pub key: BoxKey,
    /// Key suffix of the button (`ui::bound::suffix`): that box.
    pub bind: String,
    /// The box has shells: the button shows or hides them. Otherwise it opens the first, which is
    /// another action under another key.
    pub any: bool,
    pub title: String,
    pub enabled: bool,
    /// A shell is being opened or closed: a spinner beside the button.
    pub busy: bool,
    /// Why it is off.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
}

/// The active computer, while it isn't connected.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/statusBar.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ConnectionNews {
    pub host: String,
    /// The server it was drawn for (`Host::server_key`): Reconnect carries it back.
    pub server: String,
    /// Key suffix of Reconnect (`ui::bound::suffix`): the computer, its server and its name.
    pub bind: String,
    pub name: String,
    /// *Connecting…*, *Disconnected* (UX-SPEC §2.17).
    pub badge: String,
    /// The app is connecting, or will try again by itself.
    pub trying: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/statusBar.ts"))]
#[serde(rename_all = "camelCase")]
pub struct StatusBarModel {
    pub approvals: ApprovalCount,
    /// A chord waiting for its second key: `ctrl+a  S…   Esc to cancel`.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// Reads are paused or manual: *Manual refresh*, *Details paused*, *Usage paused*.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_override: Option<String>,
    /// The open box's shells, while its terminal shows.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shells: Option<ShellsControl>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<ConnectionNews>,
}

pub fn model(s: &State) -> StatusBarModel {
    let count = s.approvals.count();
    let policy = s.prefs.discobox_refresh_policy;
    let refresh_override = if policy.manual {
        Some("Manual refresh")
    } else if policy.pause_details {
        Some("Details paused")
    } else if policy.pause_usage {
        Some("Usage paused")
    } else {
        None
    };
    StatusBarModel {
        approvals: ApprovalCount {
            // What other computers listed still counts when one can't be read.
            title: if count == 0 && s.approvals.error().is_some() {
                "Approval inbox unavailable".to_owned()
            } else {
                format!("Approvals ({count})")
            },
            waiting: count > 0,
            help: approvals_help(count, s.needs_you_count()),
        },
        hint: s.leader.hint(&s.bindings),
        refresh_override: refresh_override.map(str::to_owned),
        shells: shells(s),
        connection: s.active_host().filter(|h| !h.connection().is_connected()).map(|h| ConnectionNews {
            host: h.id().to_owned(),
            server: h.server_key(),
            bind: suffix(&[h.id(), &h.server_key(), h.name()]),
            name: h.name().to_owned(),
            badge: h.connection().badge(h.is_demo()).to_owned(),
            trying: matches!(h.connection(), Connection::Connecting | Connection::Recovering { .. }),
        }),
    }
}

/// Said by `statusbar.tsx`'s spinner too.
const SHELL_BUSY: &str = "Opening or closing a shell…";

fn shells(s: &State) -> Option<ShellsControl> {
    let (h, b) = s.selected_box().filter(|_| s.panes_showing())?;
    let count = s
        .details
        .current()
        .filter(|d| Some(d.target()) == s.selection.selected())
        .map_or(0, |d| d.execs().iter().filter(|e| e.is_shell()).count());
    let enabled = count > 0 || s.can_new_shell();
    Some(ShellsControl {
        key: BoxKey::of(h, b),
        bind: suffix(&[h.id(), &b.id]),
        any: count > 0,
        title: if count == 0 { "New shell".to_owned() } else { format!("Shells \u{b7} {count}") },
        enabled,
        busy: s.shell_busy(),
        help: if enabled {
            None
        } else if !b.has_running_runtime() {
            Some("Start this task to open a new shell.".to_owned())
        } else {
            s.shell_busy().then(|| SHELL_BUSY.to_owned())
        },
    })
}

/// What a script may ask of the bar at the window's foot (`Action::StatusBar`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/statusBar.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum StatusBarAction {
    /// Shows or hides the sidebar.
    ToggleSidebar {},
    /// Reads every computer in scope again, now.
    Refresh {},
    /// *Shells · N*: shows or hides the shells of the box the button was drawn for.
    ToggleShells { key: BoxKey },
    /// *New shell*: opens the first one in the box the button was drawn for.
    NewShell { key: BoxKey },
    /// Reads the open box's terminals again.
    ReloadTerminals {},
    /// Connects the computer the bar named, if it is still the same server and isn't connected.
    Reconnect { host: String, server: String },
}

/// Runs one of the bar's actions.
pub fn apply(s: &mut State, action: StatusBarAction) {
    match action {
        StatusBarAction::ToggleSidebar {} => s.toggle_sidebar(),
        StatusBarAction::Refresh {} => s.refresh(),
        // Only what the bar offers now, for the box it was drawn for: the script's `disabled` is
        // presentation, and a button that showed shells never makes one.
        StatusBarAction::ToggleShells { key } => {
            if shells(s).is_some_and(|c| c.enabled && c.any && c.key == key) {
                s.toggle_shells();
            }
        }
        StatusBarAction::NewShell { key } => {
            if shells(s).is_some_and(|c| c.enabled && !c.any && c.key == key) {
                s.new_shell(false);
            }
        }
        StatusBarAction::ReloadTerminals {} => {
            if shells(s).is_some() {
                s.reload_screen();
            }
        }
        StatusBarAction::Reconnect { host, server } => {
            match s.host(&host).filter(|h| h.server_key() == server).map(|h| h.connection()) {
                Some(Connection::Disconnected) => s.connect(&host),
                Some(c) if !c.is_connected() => s.retry(&host),
                _ => {}
            }
        }
    }
}

/// *Approvals (N)* counts requests only, on purpose: it is the inbox of answers. When Needs you
/// lists more (tasks that need you, the agent's proposal), the pill says why the two differ.
fn approvals_help(requests: usize, needs_you: usize) -> Option<String> {
    (needs_you > requests).then(|| {
        let things = if needs_you == 1 { "1 thing".to_owned() } else { format!("{needs_you} things") };
        let asks = if requests == 1 { "1 request".to_owned() } else { format!("{requests} requests") };
        format!("{asks} to answer. Needs you lists {things}: it counts tasks that need you too.")
    })
}
