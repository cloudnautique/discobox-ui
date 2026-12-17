//! The pages the window can show and the tabs of the ones that have them.

use serde::Deserialize;

/// What the sidebar's workspace area shows when no box is open.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Page {
    /// The selected box's workspace.
    Box,
    /// Home (§5): shown instead of any box until a box is opened, and what the window opens on.
    #[default]
    Home,
    /// The work inbox (§5a): every lead with the state of its work, from the sidebar's Work.
    Work,
    /// Harnesses (§6) and its Usage tab (§7), from the sidebar's Setup.
    Harnesses(HarnessTab),
    /// Onboarding (§10, §11): the harness step, then the conversation in its box.
    Onboarding(crate::features::onboarding::Step),
    /// Signing a harness in: the sign-in box's terminal under its header (`signin.rs`).
    SignIn,
    /// The Tasks page (Act 6, board 32): every manager's tasks, grouped. On screen it is *Tasks*;
    /// `tasks` already names the work inbox's task rail.
    Taskboard,
    /// The Needs you page (Act 6, board 26): what waits on the person, grouped by manager.
    NeedsYou,
}

/// The tabs of the Harnesses page.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub enum HarnessTab {
    #[default]
    Harnesses,
    Usage,
}

/// A manager's tabs (Act 6, §2): its chat, and its reports. Its terminal, files and services are in
/// the pane beside them (`pane.rs`).
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub enum ManagerTab {
    /// The conversation with the manager: what a manager opens on.
    #[default]
    Chat,
    Reports,
}

/// A worker's tabs, in the header's order (Act 4): Activity is a page, Terminal and Files are its
/// box's panes. A worker opens on Activity.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub enum WorkerTab {
    #[default]
    Activity,
    Terminal,
    Files,
}
