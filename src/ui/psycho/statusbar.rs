//! The bar at the window's foot (docs/design/new-shell/SPEC.md §2, "The status bar"): what the
//! toolbar and the status bar of UX-SPEC §1.2 did. Drawn by `psycho/shell/statusbar.tsx`.

use super::ShellAction;
use crate::app::{Connection, State};
use serde::Serialize;

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ApprovalCount {
    /// *Approvals (2)*, or *Approval inbox unavailable* when a computer refused to list them.
    pub title: String,
    /// Some request waits for an answer.
    pub waiting: bool,
}

/// *New shell*, or *Shells · N* once the box has some.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ShellsControl {
    pub title: String,
    pub enabled: bool,
    /// Why it is off.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
}

/// The active computer, while it isn't connected.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ConnectionNews {
    pub host: String,
    pub name: String,
    /// *Connecting…*, *Disconnected* (UX-SPEC §2.17).
    pub badge: String,
    /// The app is connecting, or will try again by itself.
    pub trying: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
        },
        hint: s.leader.hint(&s.bindings),
        refresh_override: refresh_override.map(str::to_owned),
        shells: shells(s),
        connection: s.active_host().filter(|h| !h.connection().is_connected()).map(|h| ConnectionNews {
            host: h.id().to_owned(),
            name: h.name().to_owned(),
            badge: h.connection().badge(h.is_demo()).to_owned(),
            trying: matches!(h.connection(), Connection::Connecting | Connection::Recovering { .. }),
        }),
    }
}

fn shells(s: &State) -> Option<ShellsControl> {
    let (_, b) = s.selected_box().filter(|_| s.panes_showing())?;
    let count = s
        .details
        .current()
        .filter(|d| Some(d.target()) == s.selection.selected())
        .map_or(0, |d| d.execs().iter().filter(|e| e.is_shell()).count());
    let enabled = count > 0 || s.can_new_shell();
    Some(ShellsControl {
        title: if count == 0 { "New shell".to_owned() } else { format!("Shells \u{b7} {count}") },
        enabled,
        help: (!enabled && !b.has_running_runtime()).then(|| "Start this box to open a new shell.".to_owned()),
    })
}

/// Runs one of the bar's actions.
pub fn apply(s: &mut State, action: ShellAction) {
    match action {
        ShellAction::ToggleSidebar {} => s.toggle_sidebar(),
        ShellAction::Refresh {} => s.refresh(),
        // Only what the bar offers: the script's `disabled` is presentation.
        ShellAction::ToggleShells {} if shells(s).is_some_and(|c| c.enabled) => s.toggle_shells(),
        ShellAction::ReloadTerminals {} if shells(s).is_some() => s.reload_screen(),
        ShellAction::Reconnect { host } => match s.host(&host).map(|h| h.connection()) {
            Some(Connection::Disconnected) => s.connect(&host),
            Some(c) if !c.is_connected() => s.retry(&host),
            _ => {}
        },
        _ => {}
    }
}
