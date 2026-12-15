//! The new shell (docs/design/new-shell): which window the app shows, what its sidebar needs
//! that the inventory doesn't hold (where harnesses stand), and where "+" and Review lead.
//!
//! Everything here is behind `shellLayout`: with the classic layout nothing in this module reads
//! the server or changes what the window shows.

use super::{Msg, State};
use crate::approvals::Key as ApprovalKey;
use crate::client::{Operation, Request, Result, decode};
use crate::prefs::ShellLayout;
use serde::Deserialize;
use std::collections::BTreeMap;

/// How often a computer's harness configurations are read again.
const HARNESS_SECONDS: f64 = 30.0;
/// A sign-in that may not list harnesses isn't let in a few seconds later.
const REFUSED_SECONDS: f64 = 300.0;

/// What the sidebar's workspace area shows when no box is open.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Page {
    /// The selected box's workspace.
    Box,
    /// Home (§5): shown instead of any box until a box is opened, and what the window opens on.
    #[default]
    Home,
    /// Harnesses (§6) and its Usage tab (§7), from the sidebar's Setup.
    Harnesses(HarnessTab),
    /// Onboarding (§10, §11): the harness step, then the conversation in its box.
    Onboarding(super::onboarding::Step),
    /// Signing a harness in: the sign-in box's terminal under its header (`signin.rs`).
    SignIn,
}

/// The tabs of the Harnesses page.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum HarnessTab {
    #[default]
    Harnesses,
    Usage,
}

/// A manager's tabs (§2), in the header's order. Terminal and Files are its box's panes; the rest
/// are pages.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum ManagerTab {
    #[default]
    Terminal,
    Files,
    Overview,
    Reports,
    Jobs,
}

impl ManagerTab {
    /// A page the app draws, rather than one of the box's own panes.
    pub fn is_page(self) -> bool {
        matches!(self, Self::Overview | Self::Reports | Self::Jobs)
    }
}

/// A worker's tabs, in the header's order (Act 4): Activity is a page, Terminal and Files are its
/// box's panes. A worker opens on Activity.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum WorkerTab {
    #[default]
    Activity,
    Terminal,
    Files,
}

/// The panel's sections (§3). Workers and Activity are a manager's.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum PanelTab {
    #[default]
    Overview,
    /// The box's facts and tags (what the separate Details view used to show).
    Details,
    Services,
    Workers,
    Activity,
}

/// The panel's session state: tucked by default and not persisted. Docked and its corner are
/// preferences (`panelDocked`, `panelCorner`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Panel {
    /// Floating and open over the terminal. A docked panel always shows.
    pub open: bool,
    /// The section it last opened at.
    pub tab: PanelTab,
    /// The room a floating panel has (the terminal's area), and its own size, as last laid out.
    pub area: [f32; 2],
    pub size: [f32; 2],
    /// Where a drag began: the panel's left and top, in points inside the area.
    pub grab: Option<[f32; 2]>,
}

/// The gap a floating panel keeps from the window's edges, and how near an edge a drop snaps.
pub const PANEL_MARGIN: f32 = 8.0;
pub const PANEL_SNAP: f32 = 12.0;

/// One harness configuration, as `…/harness-configs` lists it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HarnessConfig {
    pub id: String,
    pub name: String,
    /// `false`: listed but not set up. Absent: sign-in happens inside a box.
    #[serde(default)]
    pub configured: Option<bool>,
    /// The environment variables the harness declares it takes (`HarnessConfig.secrets`).
    #[serde(default)]
    pub secrets: Option<Vec<DeclaredSecret>>,
    /// The sign-ins the harness saves back (`HarnessConfig.saveBack.providers`).
    #[serde(default)]
    pub save_back: Option<SaveBack>,
}

/// `HarnessConfigSecret`: a variable the harness expects.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct DeclaredSecret {
    #[serde(default)]
    pub name: String,
}

/// `HarnessConfigSaveBack`, as far as sign-in goes.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct SaveBack {
    #[serde(default)]
    pub providers: Option<Vec<serde_json::Value>>,
}

impl HarnessConfig {
    /// The harness declares a credential: a secret it expects, or a sign-in it saves back.
    pub fn declares_credential(&self) -> bool {
        self.secrets.as_ref().is_some_and(|s| !s.is_empty())
            || self.save_back.as_ref().and_then(|b| b.providers.as_ref()).is_some_and(|p| !p.is_empty())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DefaultProject {
    default_harness_config_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HarnessList {
    harness_configs: Option<Vec<HarnessConfig>>,
}

/// What the server says about how a harness is signed in. Nothing here is guessed from "a config
/// exists": a login is a saved `oauth` secret bound to the harness, a credential is any other
/// bound secret, and a harness with no sign-in of its own says so.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Login {
    /// A login saved from a box's sign-in (an `oauth` secret bound to the harness) that there is
    /// evidence for: its access token hasn't expired, or the last check ran on it. A saved secret
    /// alone is not a sign-in.
    Saved,
    /// A saved login whose access token has expired, with nothing to say it still works.
    Expired,
    /// A saved login the server's own records say it was refused with (a refresh that failed, a
    /// request it rejected).
    Refused,
    /// Bound to a secret that isn't a login: an API key or token.
    Credential,
    /// A harness that has no sign-in (a shell, or one that needs no account).
    NotNeeded,
    /// Read, and nothing is bound.
    NotSignedIn,
    /// Not read yet, or the server wouldn't say.
    Unknown,
}

impl Login {
    /// Signing in (again) is what this harness needs.
    pub fn needs_sign_in(self) -> bool {
        matches!(self, Login::NotSignedIn | Login::Expired | Login::Refused)
    }

    /// A saved login is there to sign out of, whether or not it still works.
    pub fn has_saved_login(self) -> bool {
        matches!(self, Login::Saved | Login::Expired | Login::Refused)
    }

    /// The button's words: a first sign-in, or one again.
    pub fn again(self) -> bool {
        matches!(self, Login::Expired | Login::Refused)
    }

    /// The words on a harness card.
    pub fn title(self) -> &'static str {
        match self {
            Login::Saved => "Signed in (saved login)",
            Login::Expired => "Saved login \u{b7} expired",
            Login::Refused => "Sign-in refused",
            Login::Credential => "Uses a credential",
            Login::NotNeeded => "No sign-in needed",
            Login::NotSignedIn => "Not signed in",
            Login::Unknown => "Sign-in unknown",
        }
    }
}

/// A harness needs no sign-in only when its config declares no credential at all (no `secrets`, no
/// `saveBack.providers`): Shell. A name proves nothing: OpenCode, GitHub Copilot, omp and pi all
/// take a key or a login.
pub fn needs_no_sign_in(config: &HarnessConfig) -> bool {
    !config.declares_credential()
}

/// When an `oauth` secret's access token goes stale, in seconds since the epoch. The spec's
/// `Secret.oauth.accessTokenExpiresAt` is an int64 in unix milliseconds, absent when unknown.
fn token_expiry(secret: &serde_json::Value) -> Option<f64> {
    let ms = secret["oauth"]["accessTokenExpiresAt"].as_i64().filter(|ms| *ms > 0)?;
    Some(ms as f64 / 1000.0)
}

/// Reads what a harness's details say. A saved-login secret existing is not being signed in, so
/// this looks for evidence, in this order:
///
/// 1. the server's rejection records for the secret (`list-secret-rejections`): refused;
/// 2. the secret's `oauth` metadata: an access token that hasn't expired is a sign-in, one that has
///    is an expired saved login unless it is `refreshable`, and a secret that says nothing is unknown.
///
/// The last check's result is weighed by the caller, who has it.
pub fn login_of(details: &serde_json::Value, now: f64) -> Login {
    let Some(bound) = details["bindings"].as_array() else { return Login::Unknown };
    let secrets = details["secrets"].as_array().cloned().unwrap_or_default();
    let secret = |binding: &serde_json::Value| -> Option<serde_json::Value> {
        let id = binding["secretId"].as_str()?;
        secrets.iter().find(|s| s["id"].as_str() == Some(id)).cloned()
    };
    // `SecretRejection`: live state, "a credential an upstream refused that this control plane
    // cannot renew", cleared when the credential is replaced or works again. Any record for the
    // secret (`unrefreshable`, `refresh-failed`, `rejected-after-refresh`) means a person has to
    // sign in again.
    let rejected = |id: &str| -> bool {
        let records = details["rejections"].as_array().cloned().unwrap_or_default();
        records.iter().any(|r| r["secretId"].as_str() == Some(id))
    };
    let used: Vec<_> = bound.iter().filter(|b| b["use"].as_bool() != Some(false)).collect();
    if used.is_empty() {
        return Login::NotSignedIn;
    }
    let found: Vec<serde_json::Value> = used.iter().filter_map(|b| secret(b)).collect();
    if found.iter().any(|s| s["id"].as_str().is_some_and(rejected)) {
        return Login::Refused;
    }
    let Some(login) = found.iter().find(|s| s["type"].as_str() == Some("oauth")) else {
        return if found.is_empty() { Login::Unknown } else { Login::Credential };
    };
    match token_expiry(login) {
        Some(at) if at > now => Login::Saved,
        // An access token that has gone stale renews itself when the secret is `refreshable`, so the
        // expiry says nothing against it; nothing says it worked either.
        Some(_) if login["oauth"]["refreshable"].as_bool() == Some(true) => Login::Unknown,
        Some(_) => Login::Expired,
        None => Login::Unknown,
    }
}

/// What a harness's details held, for the diagnostics log: secret names and kinds, whether each
/// is bound, its expiry, the server's rejection reasons. Never a value.
fn details_summary(details: &serde_json::Value, now: f64) -> String {
    let secrets = details["secrets"].as_array().cloned().unwrap_or_default();
    let name_of = |id: &str| {
        secrets.iter().find(|s| s["id"].as_str() == Some(id)).and_then(|s| s["name"].as_str()).unwrap_or(id).to_owned()
    };
    let bindings: Vec<String> = details["bindings"]
        .as_array()
        .map(|b| {
            b.iter()
                .map(|b| {
                    format!(
                        "{}(use={})",
                        name_of(b["secretId"].as_str().unwrap_or("?")),
                        b["use"].as_bool().map_or("-".to_owned(), |u| u.to_string())
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let kinds: Vec<String> = secrets
        .iter()
        .map(|s| {
            let expiry = token_expiry(s)
                .map(|at| format!(" expires_in={}s refreshable={}", at - now, s["oauth"]["refreshable"]))
                .unwrap_or_default();
            format!("{}:{}{expiry}", s["name"].as_str().unwrap_or("?"), s["type"].as_str().unwrap_or("?"))
        })
        .collect();
    let rejections: Vec<String> = details["rejections"]
        .as_array()
        .map(|r| {
            r.iter()
                .map(|r| {
                    format!(
                        "{}:{}",
                        name_of(r["secretId"].as_str().unwrap_or("?")),
                        r["reason"].as_str().unwrap_or("?")
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    format!(
        "bindings_present={} bindings=[{}] secrets=[{}] rejections=[{}]",
        details["bindings"].is_array(),
        bindings.join(", "),
        kinds.join(", "),
        rejections.join(", ")
    )
}

/// A harness's sign-in as last read.
#[derive(Default)]
pub struct LoginRead {
    pub login: Option<Login>,
    reading: bool,
    next: f64,
}

pub struct LoginReply {
    host: String,
    generation: u64,
    id: String,
    result: Result<Login>,
}

/// One computer's harness configurations, read for the sidebar's Harnesses icon.
#[derive(Default)]
pub struct Harnesses {
    /// Each harness's sign-in, read from its details while a page that shows it is open.
    pub logins: std::collections::HashMap<String, LoginRead>,
    generation: u64,
    reading: bool,
    next: f64,
    /// None until the first read lands.
    pub configs: Option<Vec<HarnessConfig>>,
    /// The project's default harness, as the server last said.
    pub default: Option<String>,
    pub error: Option<String>,
    /// A *Make default* in flight, for this harness.
    pub making_default: Option<String>,
    /// The last *Make default* failure.
    pub default_error: Option<String>,
}

pub struct Reply {
    host: String,
    generation: u64,
    result: Result<(Vec<HarnessConfig>, Option<String>)>,
}

/// *Make default*'s answer.
pub struct DefaultReply {
    host: String,
    generation: u64,
    harness: String,
    result: Result<Option<String>>,
}

/// Where harnesses stand (DESIGN, "Harness first"). Slice 1 knows the first two; `pending` and
/// `refused` come with the harness check (slice 5) and the server's refused listing (slice 11).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Health {
    /// The first read hasn't landed.
    Loading,
    /// No harness is set up.
    None,
    /// Some harness is set up.
    Ready,
    /// The computer refused the read (this sign-in may not list harnesses): neither set up nor not.
    Unreadable,
}

#[derive(Default)]
pub struct Shell {
    pub page: Page,
    /// Files fills the workspace (*Maximize*) instead of splitting it with the terminal. Reset
    /// whenever Files opens.
    pub files_max: bool,
    /// Signing a harness in, from a box of its own.
    pub signin: super::signin::Flow,
    /// The sidebar's Archived section is open.
    pub archived_open: bool,
    /// Archived boxes ticked for Purge.
    pub archive_picks: Vec<super::BoxRef>,
    /// `--classic`: the classic window for this run, whatever `shellLayout` says.
    pub forced_classic: bool,
    /// `--new-shell`: the managers shell for this run.
    pub forced_new: bool,
    /// The page a manager is on, for the manager it names; a manager opens on Terminal.
    pub manager_tab: Option<(super::BoxRef, ManagerTab)>,
    /// The tab a worker is on, for the worker it names; a worker opens on Activity.
    pub worker_tab: Option<(super::BoxRef, WorkerTab)>,
    /// *Show N earlier steps* was pressed for this worker.
    pub steps_open: Option<super::BoxRef>,
    pub panel: Panel,
    harnesses: BTreeMap<String, Harnesses>,
    pub checks: super::harness_check::Checks,
    pub onboarding: super::onboarding::Onboarding,
    /// A manager's reports and wakes, by computer and box.
    pub manager_files: BTreeMap<(String, String), super::manager_files::ManagerFiles>,
    /// Home's feed and when it was last viewed.
    pub home: super::home::HomeState,
    /// The box each running check made, until it is removed.
    pub(super) check_boxes: BTreeMap<(String, String), String>,
    /// The connections whose leftover check boxes were already cleared.
    pub(super) check_swept: std::collections::HashSet<(String, u64)>,
}

impl Shell {
    pub fn configs(&self, host: &str) -> Option<&Harnesses> {
        self.harnesses.get(host)
    }

    /// A computer whose harnesses haven't been read (tests).
    #[cfg(test)]
    pub(crate) fn forget_configs(&mut self, host: &str) {
        self.harnesses.remove(host);
    }

    fn harnesses_mut(&mut self, host: &str) -> Option<&mut Harnesses> {
        self.harnesses.get_mut(host)
    }
}

impl State {
    /// The managers shell is showing.
    pub fn managers_shell(&self) -> bool {
        !self.shell.forced_classic && (self.shell.forced_new || self.prefs.shell_layout == ShellLayout::Managers)
    }

    /// View › New shell and Classic view.
    pub fn set_shell_layout(&mut self, layout: ShellLayout) {
        self.shell.forced_classic = false;
        self.shell.forced_new = false;
        if self.prefs.shell_layout != layout {
            self.prefs.shell_layout = layout;
            self.prefs_changed();
        }
    }

    /// Where harnesses stand across the computers in scope that have listed their boxes.
    pub fn harness_health(&self) -> Health {
        let mut seen = false;
        for h in self.scoped_hosts().filter(|h| h.connection.is_connected()) {
            if let Some(configs) = self.shell.configs(&h.id).and_then(|c| c.configs.as_ref()) {
                seen = true;
                if configs.iter().any(|c| c.configured != Some(false)) {
                    return Health::Ready;
                }
            }
        }
        if seen {
            return Health::None;
        }
        let refused = self
            .scoped_hosts()
            .filter(|h| h.connection.is_connected())
            .any(|h| self.shell.configs(&h.id).is_some_and(|c| c.configs.is_none() && c.error.is_some()));
        if refused { Health::Unreadable } else { Health::Loading }
    }

    /// A sidebar section (`managers`, `boxes`) or one manager's workers (`workers:<host>/<box>`) is
    /// collapsed. Remembered in prefs.
    pub fn sidebar_collapsed(&self, key: &str) -> bool {
        self.prefs.sidebar_collapsed.iter().any(|k| k == key)
    }

    pub fn toggle_sidebar_section(&mut self, key: &str) {
        let list = &mut self.prefs.sidebar_collapsed;
        match list.iter().position(|k| k == key) {
            Some(at) => drop(list.remove(at)),
            None => list.push(key.to_owned()),
        }
        self.prefs_changed();
    }

    /// "+" beside Managers, and Home's buttons for a manager. Never a form (decision 1): the first
    /// step of onboarding is the harness, which is also where a missing one is set up.
    pub fn new_manager(&mut self) {
        // A Getting started box that exists is continued, not started over from step 1.
        if self.onboarding_box().is_some() {
            self.start_onboarding();
            return;
        }
        // From the default harness, whatever was picked the last time.
        self.shell.onboarding.chosen = None;
        self.shell.onboarding.picks += 1;
        self.shell.onboarding.error = None;
        self.shell.onboarding.note = None;
        self.open_onboarding(super::onboarding::Step::Harness);
    }

    /// *Review* on a Needs you row: the approval sheet, on that request.
    pub fn review_approval_row(&mut self, key: ApprovalKey) {
        // The agent's ready proposal is a *Needs you* item of its own, answered in its sheet.
        if key.kind == "proposal" {
            self.review_proposal();
            return;
        }
        if self.approvals.rows().any(|row| row.key == key) {
            self.open_approvals();
            self.review_approval(key);
        }
    }

    /// The selected box, when it is a manager.
    pub fn selected_manager(&self) -> Option<(&super::Host, &crate::model::Sandbox)> {
        self.selected_box().filter(|(_, b)| super::managers::is_manager(b))
    }

    /// The tab the selected manager shows. Files is the box's own Files pane.
    pub fn manager_tab(&self) -> ManagerTab {
        match &self.shell.manager_tab {
            Some((target, tab)) if self.selected.as_ref() == Some(target) => *tab,
            _ if self.files.visible => ManagerTab::Files,
            _ => ManagerTab::Terminal,
        }
    }

    /// Shows one of the selected manager's tabs.
    pub fn set_manager_tab(&mut self, tab: ManagerTab) {
        let Some(target) = self.selected.clone().filter(|_| self.selected_manager().is_some()) else { return };
        if tab.is_page() {
            self.shell.manager_tab = Some((target, tab));
            return;
        }
        self.shell.manager_tab = None;
        if (tab == ManagerTab::Files) != self.files.visible {
            self.toggle_files();
        }
    }

    /// The selected box is a worker: it has a manager and is not one itself.
    pub fn selected_worker(&self) -> bool {
        self.managers_shell()
            && self
                .selected_box()
                .is_some_and(|(h, b)| super::managers::hue_of(self, &h.id, b).is_some_and(|(_, worker)| worker))
    }

    /// The tab the selected worker shows; `None` for any other box. Activity is the page; a pane
    /// follows the Files pane being open.
    pub fn worker_tab(&self) -> Option<WorkerTab> {
        if !self.selected_worker() {
            return None;
        }
        let explicit =
            self.shell.worker_tab.as_ref().filter(|(t, _)| self.selected.as_ref() == Some(t)).map(|(_, t)| *t);
        Some(match explicit {
            Some(WorkerTab::Activity) | None => WorkerTab::Activity,
            _ if self.files.visible => WorkerTab::Files,
            _ => WorkerTab::Terminal,
        })
    }

    /// The selected worker is on its Activity page.
    pub fn worker_page(&self) -> bool {
        self.worker_tab() == Some(WorkerTab::Activity)
    }

    /// Shows one of the selected worker's tabs.
    pub fn set_worker_tab(&mut self, tab: WorkerTab) {
        let Some(target) = self.selected.clone().filter(|_| self.selected_worker()) else { return };
        self.shell.worker_tab = Some((target, tab));
        if tab != WorkerTab::Activity && (tab == WorkerTab::Files) != self.files.visible {
            self.toggle_files();
        }
        if tab == WorkerTab::Terminal {
            self.request_agent_focus();
        }
    }

    /// The leader's `f`: the selected box's Files tab, whichever tab it was on.
    pub fn show_files_tab(&mut self) {
        if self.selected_worker() {
            self.set_worker_tab(WorkerTab::Files);
        } else if self.selected_manager().is_some() {
            self.set_manager_tab(ManagerTab::Files);
        } else if !self.files.visible && self.selected_box().is_some() {
            self.toggle_files();
        }
    }

    /// A workspace the panel can sit on: any open box in the new shell.
    pub fn panel_available(&self) -> bool {
        self.managers_shell() && self.selected_box().is_some()
    }

    /// The panel is on screen, floating over the terminal or docked beside it.
    pub fn panel_showing(&self) -> bool {
        self.panel_available() && (self.shell.panel.open || self.prefs.panel_docked)
    }

    /// Where a pill, the chord or a panel control leaves the keyboard: with the agent, when the
    /// workspace is on its terminal, so typing goes there (and tucks a floating panel).
    fn panel_focus_terminal(&mut self) {
        if !self.files.visible && !self.manager_tab().is_page() && !self.worker_page() {
            self.request_agent_focus();
        }
    }

    /// Files hides the terminal: the classic window's Files pane always does, and the new shell's
    /// does only when maximized. Otherwise the workspace is split and the terminal stays live.
    pub fn files_cover_terminal(&self) -> bool {
        self.files.visible && (!self.managers_shell() || self.shell.files_max)
    }

    /// *Maximize* / *Restore* on the Files split.
    pub fn toggle_files_max(&mut self) {
        if self.files.visible && self.managers_shell() {
            self.shell.files_max = !self.shell.files_max;
            if !self.shell.files_max {
                self.request_agent_focus();
            }
        }
    }

    /// *Close*, or Esc outside the terminal: back to the terminal alone, with the keyboard in it.
    pub fn close_files(&mut self) {
        if self.files.visible {
            self.toggle_files();
            self.shell.files_max = false;
            self.request_agent_focus();
        }
    }

    /// The panel is showing its Details section: the header's *Details* button is lit.
    pub fn details_showing(&self) -> bool {
        self.panel_showing() && self.shell.panel.tab == PanelTab::Details
    }

    /// The header's *Details*: the panel at its Details section, or tucked again.
    pub fn toggle_details(&mut self) {
        if !self.panel_available() {
            return;
        }
        if self.details_showing() {
            if self.prefs.panel_docked {
                self.shell.panel.tab = PanelTab::Overview;
            } else {
                self.shell.panel.open = false;
            }
        } else {
            self.open_panel(PanelTab::Details);
        }
    }

    /// Opens the panel at a section, from a pill. Docked, it stays docked and switches section.
    pub fn open_panel(&mut self, tab: PanelTab) {
        if !self.panel_available() {
            return;
        }
        self.shell.panel = Panel { open: true, tab, ..self.shell.panel };
        self.panel_focus_terminal();
    }

    /// The toggle pill and the chord: opens the panel at its last section, or tucks it. Docked,
    /// it tucks and floats again.
    pub fn toggle_panel(&mut self) {
        if !self.panel_available() {
            return;
        }
        if self.prefs.panel_docked {
            self.prefs.panel_docked = false;
            self.shell.panel.open = false;
            self.prefs_changed();
        } else {
            self.shell.panel.open = !self.shell.panel.open;
        }
        self.panel_focus_terminal();
    }

    /// A key typed in the terminal: a floating panel tucks back into the pill bar. A docked one
    /// stays.
    pub fn tuck_panel(&mut self) -> bool {
        let open = self.managers_shell() && self.shell.panel.open;
        self.shell.panel.open = false;
        open
    }

    /// Docks the panel beside the terminal, or floats it over it again (§3).
    pub fn dock_panel(&mut self, docked: bool) {
        if !self.panel_available() || self.prefs.panel_docked == docked {
            return;
        }
        self.prefs.panel_docked = docked;
        self.shell.panel.open = !docked;
        self.prefs_changed();
        self.panel_focus_terminal();
    }

    /// What the panel may move across: the area less its own size and a margin on each side.
    fn panel_room(&self) -> Option<[f32; 2]> {
        let (a, z) = (self.shell.panel.area, self.shell.panel.size);
        (a[0] > 0.0 && z[0] > 0.0)
            .then(|| [(a[0] - z[0] - 2.0 * PANEL_MARGIN).max(0.0), (a[1] - z[1] - 2.0 * PANEL_MARGIN).max(0.0)])
    }

    /// The floating panel's left and top inside its area: where it was dropped, or its corner.
    /// None until it and its area have been laid out once.
    pub fn panel_offset(&self) -> Option<[f32; 2]> {
        let room = self.panel_room()?;
        let at = self.prefs.panel_position.unwrap_or_else(|| {
            let i = crate::prefs::PanelCorner::ALL.iter().position(|c| *c == self.prefs.panel_corner).unwrap_or(1);
            crate::prefs::PanelPosition { x: if i % 2 == 0 { 0.0 } else { 1.0 }, y: if i < 2 { 0.0 } else { 1.0 } }
        });
        Some([
            PANEL_MARGIN + at.x.clamp(0.0, 1.0) as f32 * room[0],
            PANEL_MARGIN + at.y.clamp(0.0, 1.0) as f32 * room[1],
        ])
    }

    /// Puts the panel's left and top at a point in its area, kept inside it; `snap` pulls it to
    /// an edge it is within `PANEL_SNAP` of.
    fn place_panel(&mut self, left: f32, top: f32, snap: bool) {
        let Some(room) = self.panel_room() else { return };
        let frac = |v: f32, room: f32| {
            let v = v - PANEL_MARGIN;
            if room <= 0.0 || v <= 0.0 || (snap && v < PANEL_SNAP) {
                0.0
            } else if v >= room || (snap && room - v < PANEL_SNAP) {
                1.0
            } else {
                f64::from(v / room)
            }
        };
        let at = crate::prefs::PanelPosition { x: frac(left, room[0]), y: frac(top, room[1]) };
        if self.prefs.panel_position != Some(at) {
            self.prefs.panel_position = Some(at);
        }
    }

    /// A drag of the panel's grip: it follows the pointer, and a drop snaps and is remembered.
    pub fn drag_panel(&mut self, phase: rune::Phase, dx: f32, dy: f32, cancelled: bool) {
        match phase {
            rune::Phase::Down => self.shell.panel.grab = self.panel_offset(),
            rune::Phase::Move => {
                if let Some([x, y]) = self.shell.panel.grab {
                    self.place_panel(x + dx, y + dy, false);
                }
            }
            rune::Phase::Up => {
                if let Some([x, y]) = self.shell.panel.grab.take() {
                    if cancelled {
                        self.place_panel(x, y, false);
                    } else {
                        self.place_panel(x + dx, y + dy, true);
                    }
                    self.prefs_changed();
                }
            }
        }
    }

    /// The grip's arrow keys: the panel moves a step and is remembered.
    pub fn nudge_panel(&mut self, dx: f32, dy: f32) {
        if let Some([x, y]) = self.panel_offset() {
            self.place_panel(x + dx, y + dy, false);
            self.prefs_changed();
        }
    }

    /// Home, shown instead of a box's workspace.
    /// Setup's Harnesses icon, and the panel's Usage link: the page in place of any box.
    pub fn open_harnesses(&mut self, tab: HarnessTab) {
        self.shell.page = Page::Harnesses(tab);
        self.selected = None;
        self.live_selection = None;
        self.box_selection.clear();
    }

    /// *Make default*: the server's `SetDefaultHarness`, confirmed by its answer.
    pub fn make_default_harness(&mut self, host: &str, harness: &str) {
        let Some(h) = self.host(host).filter(|h| h.connection.is_connected()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        let Some(state) = self.shell.harnesses_mut(host) else { return };
        let offered =
            state.configs.as_ref().is_some_and(|c| c.iter().any(|c| c.id == harness && c.configured != Some(false)));
        if !offered || state.making_default.is_some() || state.default.as_deref() == Some(harness) {
            return;
        }
        state.making_default = Some(harness.to_owned());
        state.default_error = None;
        let (host, harness) = (host.to_owned(), harness.to_owned());
        self.jobs.spawn(move || {
            let mut request = Request::new(Operation::SetDefaultHarness).project(&project);
            request.harness_id = Some(harness.clone());
            let result = client
                .perform(&request)
                .and_then(|body| decode::<DefaultProject>(Operation::SetDefaultHarness, &body))
                .map(|p| p.default_harness_config_id);
            Msg::HarnessDefault(DefaultReply { host, generation, harness, result })
        });
    }

    pub(super) fn apply_harness_default(&mut self, reply: DefaultReply) {
        let Some(state) = self.shell.harnesses.get_mut(&reply.host).filter(|s| s.generation == reply.generation) else {
            return;
        };
        state.making_default = None;
        match reply.result {
            Ok(default) if default.as_deref() == Some(&reply.harness) => state.default = default,
            Ok(_) => state.default_error = Some("The server did not confirm the default harness. Try again.".into()),
            Err(error) => state.default_error = Some(error.message),
        }
    }

    pub fn open_home(&mut self) {
        self.shell.page = Page::Home;
        self.selected = None;
        self.live_selection = None;
        self.box_selection.clear();
    }

    /// Reads each computer's harness configurations while the new shell shows.
    pub(super) fn tick_shell(&mut self, now: f64) -> bool {
        if !self.managers_shell() {
            return false;
        }
        // A box opened from anywhere leaves Home.
        self.sync_onboarding();
        // The Getting started row opens its step, with the box selected and shown together.
        if let Some(sel) = self.onboarding_row_selected() {
            self.open_onboarding_agent(&sel);
        }
        self.tick_onboarding(now);
        self.tick_signin(now);
        self.sweep_check_boxes();
        if self.selected.is_some() && !self.on_onboarding_agent() && !self.on_signin() {
            self.shell.page = Page::Box;
        }
        let manual = self.prefs.discobox_refresh_policy.manual;
        let mut changed = false;
        let live: Vec<String> =
            self.hosts.iter().filter(|h| h.connection.is_connected()).map(|h| h.id.clone()).collect();
        let before = self.shell.harnesses.len();
        self.shell.harnesses.retain(|id, state| {
            self.hosts.iter().any(|h| h.id == *id && h.connection.is_connected() && h.generation == state.generation)
        });
        changed |= before != self.shell.harnesses.len();
        changed |= self.tick_manager_files(now);
        changed |= self.tick_home(crate::activity::now());
        for id in live {
            let Some(host) = self.hosts.iter().find(|h| h.id == id) else { continue };
            let Some(project) = host.project_id.clone() else { continue };
            let state = self.shell.harnesses.entry(id.clone()).or_insert_with(|| Harnesses {
                generation: host.generation,
                next: now,
                ..Default::default()
            });
            if state.reading || state.next > now || (manual && state.configs.is_some()) {
                continue;
            }
            state.reading = true;
            let (client, generation) = (host.client.clone(), host.generation);
            self.jobs.spawn(move || {
                let result = client
                    .perform(&Request::new(Operation::Harnesses).project(&project))
                    .and_then(|body| decode::<HarnessList>(Operation::Harnesses, &body))
                    .map(|list| list.harness_configs.unwrap_or_default())
                    .map(|configs| {
                        // The default is a second read; without it the page just names none.
                        let default = client
                            .perform(&Request::new(Operation::DefaultProject))
                            .and_then(|body| decode::<DefaultProject>(Operation::DefaultProject, &body))
                            .ok()
                            .and_then(|p| p.default_harness_config_id);
                        (configs, default)
                    });
                Msg::ShellHarnesses(Reply { host: id, generation, result })
            });
        }
        changed |= self.tick_logins(now);
        changed
    }

    /// Reads each set-up harness's bound secrets (read-only) while a page that shows its sign-in is
    /// open: Harnesses, Home or onboarding.
    fn tick_logins(&mut self, now: f64) -> bool {
        if !matches!(self.shell.page, Page::Harnesses(_) | Page::Home | Page::Onboarding(_)) {
            return false;
        }
        let mut jobs = Vec::new();
        for h in self.hosts.iter().filter(|h| h.connection.is_connected()) {
            let (Some(project), Some(state)) = (h.project_id.clone(), self.shell.harnesses.get(&h.id)) else {
                continue;
            };
            for c in state.configs.iter().flatten() {
                if c.configured == Some(false) || needs_no_sign_in(c) {
                    continue;
                }
                let read = state.logins.get(&c.id);
                if read.is_some_and(|r| r.reading || r.next > now) {
                    continue;
                }
                jobs.push((h.id.clone(), h.generation, h.client.clone(), project.clone(), c.id.clone()));
            }
        }
        let changed = !jobs.is_empty();
        for (host, generation, client, project, id) in jobs {
            let read = self.shell.harnesses.get_mut(&host).unwrap().logins.entry(id.clone()).or_default();
            read.reading = true;
            let mut request = Request::new(Operation::HarnessDetails).project(&project);
            request.harness_id = Some(id.clone());
            self.jobs.spawn(move || {
                let result = client
                    .perform(&request)
                    .and_then(|body| decode::<serde_json::Value>(Operation::HarnessDetails, &body))
                    .map(|details| {
                        let now = crate::usage::unix_now() as f64;
                        let login = login_of(&details, now);
                        crate::diag::log(
                            "signin",
                            format!("read {id}: {} -> {}", details_summary(&details, now), login.title()),
                        );
                        login
                    });
                if let Err(e) = &result {
                    crate::diag::log("signin", format!("read {id} failed: {}", e.message));
                }
                Msg::HarnessLogin(Box::new(LoginReply { host, generation, id, result }))
            });
        }
        changed
    }

    /// Forgets what was read of a harness, so its configuration and sign-in are read again now.
    pub(super) fn reread_harness(&mut self, host: &str, harness: &str) {
        if let Some(state) = self.shell.harnesses.get_mut(host) {
            state.next = 0.0;
            if let Some(read) = state.logins.get_mut(harness) {
                read.next = 0.0;
                read.login = None;
            }
        }
    }

    pub(super) fn apply_harness_login(&mut self, reply: LoginReply, now: f64) {
        let Some(state) = self.shell.harnesses.get_mut(&reply.host).filter(|s| s.generation == reply.generation) else {
            return;
        };
        let read = state.logins.entry(reply.id).or_default();
        read.reading = false;
        match reply.result {
            Ok(login) => {
                read.login = Some(login);
                read.next = now + 2.0 * HARNESS_SECONDS;
            }
            // Refused, or unreadable: say Unknown and don't ask again for a while.
            Err(e) => {
                read.login = Some(Login::Unknown);
                let refused =
                    e.kind == crate::client::ErrorKind::Unauthorized || matches!(e.http_status, Some(401 | 403));
                read.next = now + if refused { REFUSED_SECONDS } else { 2.0 * HARNESS_SECONDS };
            }
        }
    }

    /// How a harness is signed in, as the server says (never guessed from "a config exists").
    pub fn harness_login(&self, host: &str, config: &HarnessConfig) -> Login {
        let login = self.harness_login_decided(host, config);
        let declared: Vec<&str> = config.secrets.iter().flatten().map(|s| s.name.as_str()).collect();
        let read = self.shell.harnesses.get(host).and_then(|h| h.logins.get(&config.id)).and_then(|r| r.login);
        let checked = self.harness_check(host, &config.id).map(|c| format!("{:?}", c.outcome));
        crate::diag::log_changed(
            &format!("signin.{host}.{}", config.id),
            "signin",
            format!(
                "{} ({}): declared_secrets={declared:?} declares_credential={} read={:?} last_check={:?} -> {}",
                config.id,
                config.name,
                config.declares_credential(),
                read.map(Login::title),
                checked,
                login.title()
            ),
        );
        login
    }

    fn harness_login_decided(&self, host: &str, config: &HarnessConfig) -> Login {
        if needs_no_sign_in(config) {
            return Login::NotNeeded;
        }
        let read = self
            .shell
            .harnesses
            .get(host)
            .and_then(|h| h.logins.get(&config.id))
            .and_then(|r| r.login)
            .unwrap_or(Login::Unknown);
        // A check that started the harness and got its answer is evidence it is signed in, for a
        // saved login that is expired or says nothing. A refusal the server recorded stands.
        let checked =
            self.harness_check(host, &config.id).is_some_and(|c| c.outcome == super::harness_check::Outcome::Passed);
        if checked && matches!(read, Login::Expired | Login::Unknown) { Login::Saved } else { read }
    }

    /// Sets what a computer's harnesses read as, for tests and snap scenes.
    pub fn set_harness_configs_for_test(&mut self, host: &str, configs: Vec<HarnessConfig>) {
        if let Some(h) = self.shell.harnesses.get_mut(host) {
            h.configs = Some(configs);
            h.next = f64::INFINITY;
        }
    }

    pub(super) fn shell_wake(&self) -> Option<f64> {
        if !self.managers_shell() || self.prefs.discobox_refresh_policy.manual {
            return None;
        }
        self.shell
            .harnesses
            .values()
            .filter(|h| !h.reading)
            .map(|h| h.next)
            .chain(self.manager_files_wake())
            .chain(self.signin_wake())
            .reduce(f64::min)
    }

    pub(super) fn apply_shell_harnesses(&mut self, reply: Reply, now: f64) {
        let Some(state) = self.shell.harnesses.get_mut(&reply.host).filter(|s| s.generation == reply.generation) else {
            return;
        };
        state.reading = false;
        state.next = now + HARNESS_SECONDS;
        match reply.result {
            Ok((configs, default)) => {
                state.configs = Some(configs);
                // A *Make default* in flight owns the answer until it lands.
                if state.making_default.is_none() {
                    state.default = default;
                }
                state.error = None;
            }
            Err(error) => {
                if error.kind == crate::client::ErrorKind::Unauthorized || matches!(error.http_status, Some(401 | 403))
                {
                    state.next = now + REFUSED_SECONDS;
                }
                state.error = Some(error.message);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts;
    use crate::prefs::Prefs;

    fn shell_state() -> State {
        let mut s = State::new(vec![hosts::demo()], Prefs::default());
        s.prefs.shell_layout = ShellLayout::Managers;
        s.jobs.set_inline(true);
        s.connect_all();
        for t in 0..4 {
            s.tick(f64::from(t));
        }
        s
    }

    #[test]
    fn the_shell_switch_follows_the_pref_and_the_run_flags() {
        let mut s = State::new(vec![hosts::demo()], Prefs::default());
        assert!(!s.managers_shell(), "classic until told otherwise");
        s.set_shell_layout(ShellLayout::Managers);
        assert!(s.managers_shell());
        s.shell.forced_classic = true;
        assert!(!s.managers_shell(), "--classic wins for the run");
        s.set_shell_layout(ShellLayout::Classic);
        assert!(!s.managers_shell() && !s.shell.forced_classic);
        s.shell.forced_new = true;
        assert!(s.managers_shell(), "--new-shell shows it for the run");
    }

    #[test]
    fn harnesses_are_read_only_while_the_new_shell_shows() {
        let mut s = State::new(vec![hosts::demo()], Prefs::default());
        s.jobs.set_inline(true);
        s.connect_all();
        for t in 0..4 {
            s.tick(f64::from(t));
        }
        assert_eq!(s.harness_health(), Health::Loading, "classic never reads them");
        s.set_shell_layout(ShellLayout::Managers);
        for t in 4..8 {
            s.tick(f64::from(t));
        }
        assert_eq!(s.harness_health(), Health::Ready, "the demo has configured harnesses");
    }

    #[test]
    fn a_refused_sign_in_asks_for_harnesses_and_requests_every_five_minutes_not_every_few_seconds() {
        let mut s = State::new(vec![hosts::demo_refused()], Prefs::default());
        s.set_shell_layout(ShellLayout::Managers);
        s.jobs.set_inline(true);
        s.connect_all();
        for t in 0..8 {
            s.tick(f64::from(t));
        }
        assert_eq!(s.harness_health(), Health::Unreadable);
        s.shell_wake().expect("it asks again, eventually");
        let harnesses = s.shell.harnesses.values().map(|h| h.next).fold(f64::INFINITY, f64::min);
        assert!(harnesses >= 300.0, "harness configs wait minutes after a refusal: {harnesses}");
        // Home's read of the manager's folders, refused too, waits its own two minutes.
        let folders = s.manager_files_wake().expect("Home reads the manager");
        assert!(folders >= 120.0, "a manager's folders wait minutes after a refusal: {folders}");
        let requests = s.approvals_wake().expect("so do requests");
        assert!(requests >= 300.0, "requests wait minutes after a refusal: {requests}");
    }

    #[test]
    fn a_refused_box_details_read_is_not_repeated_every_thirty_seconds() {
        let mut s = State::new(vec![hosts::demo_refused()], Prefs::default());
        s.set_shell_layout(ShellLayout::Managers);
        s.jobs.set_inline(true);
        s.connect_all();
        for t in 0..8 {
            s.tick(f64::from(t));
        }
        s.select(crate::app::BoxRef::new("demo", "demo-ui"));
        for t in 8..16 {
            s.tick(f64::from(t));
        }
        let d = s.details.as_ref().expect("details of the open box");
        assert!(d.error.is_some(), "the refusal is shown");
        assert!(d.next_execs >= 300.0, "its terminals are asked again in minutes: {}", d.next_execs);
    }

    #[test]
    fn plus_opens_the_harness_step_of_onboarding_whether_or_not_one_is_ready() {
        let mut s = shell_state();
        s.new_manager();
        assert_eq!(s.shell.page, Page::Onboarding(super::super::onboarding::Step::Harness));
        assert!(s.new_box.is_none(), "never a form");
        assert!(s.selected.is_none(), "the step replaces the box");
        s.open_home();
        s.shell.harnesses.get_mut("demo").unwrap().configs = Some(Vec::new());
        s.new_manager();
        assert_eq!(s.shell.page, Page::Onboarding(super::super::onboarding::Step::Harness));
    }

    #[test]
    fn a_stale_harness_read_is_dropped() {
        let mut s = shell_state();
        let generation = s.host("demo").unwrap().generation;
        s.apply_shell_harnesses(
            Reply { host: "demo".into(), generation: generation + 1, result: Ok((Vec::new(), None)) },
            9.0,
        );
        assert_eq!(s.harness_health(), Health::Ready, "an answer for an old connection changes nothing");
    }

    #[test]
    fn home_clears_the_selection_and_opening_a_box_leaves_it() {
        let mut s = shell_state();
        assert_eq!(s.shell.page, Page::Home, "the window opens on Home");
        assert!(s.selected.is_none(), "and a refresh doesn't pick a box for it");
        s.select(crate::app::BoxRef::new("demo", "demo-ui"));
        s.tick(5.0);
        assert_eq!(s.shell.page, Page::Box);
        s.open_home();
        assert!(s.selected.is_none());
        assert_eq!(s.shell.page, Page::Home);
        let (rows, generation) = (s.hosts[0].boxes.clone(), s.hosts[0].generation);
        s.apply(Msg::Host(crate::jobs::Scope::new("demo", generation), crate::app::HostMsg::Boxes(Ok(rows))), 50.0);
        assert!(s.selected.is_none(), "a refresh doesn't undo Home");
        s.select(crate::app::BoxRef::new("demo", "demo-ui"));
        s.tick(10.0);
        assert_eq!(s.shell.page, Page::Box);
    }

    #[test]
    fn review_opens_the_approval_sheet_on_that_request_and_ignores_an_unknown_one() {
        let mut s = shell_state();
        let key = s.approvals.rows().next().expect("the demo has requests").key.clone();
        s.review_approval_row(ApprovalKey { host: "demo".into(), kind: "credential".into(), id: "nope".into() });
        assert!(!s.approvals.open, "a request that is gone opens nothing");
        s.review_approval_row(key.clone());
        assert!(s.approvals.open);
        assert_eq!(s.approvals.review.as_ref().map(|r| r.item.key.clone()), Some(key));
    }

    fn details(secret: serde_json::Value, rejections: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "bindings": [{"bindingId":"b","secretId":"s","use":true}],
            "secrets": [secret],
            "rejections": rejections,
        })
    }

    /// A saved-login secret existing is not being signed in: the evidence decides.
    #[test]
    fn a_saved_login_is_signed_in_only_with_evidence() {
        let now = 1_800_000_000.0;
        // `Secret.oauth`: accessTokenExpiresAt is unix milliseconds, refreshable a bool.
        let oauth = |ms: i64, refreshable: bool| serde_json::json!({"id":"s","type":"oauth","oauth":{"accessTokenExpiresAt":ms,"refreshable":refreshable}});
        let none = serde_json::json!([]);
        // An access token that hasn't expired.
        assert_eq!(login_of(&details(oauth(1_800_003_600_000, true), none.clone()), now), Login::Saved);
        // One that ran out and can't renew itself: expired. One that can renew itself says nothing
        // against the login, and nothing for it either.
        assert_eq!(login_of(&details(oauth(1_700_000_000_000, false), none.clone()), now), Login::Expired);
        assert_eq!(login_of(&details(oauth(1_700_000_000_000, true), none.clone()), now), Login::Unknown);
        // Seconds are not milliseconds: a seconds value reads as 1970, long expired.
        assert_eq!(login_of(&details(oauth(1_800_003_600, false), none.clone()), now), Login::Expired);
        // A secret that says nothing about itself proves nothing; 0 is "unknown" too.
        let bare = serde_json::json!({"id":"s","type":"oauth"});
        assert_eq!(login_of(&details(bare.clone(), none.clone()), now), Login::Unknown);
        assert_eq!(login_of(&details(oauth(0, true), none.clone()), now), Login::Unknown);
        // The server's own record that it refused the secret wins over a token that still looks
        // valid: any of the schema's three reasons.
        for reason in ["unrefreshable", "refresh-failed", "rejected-after-refresh"] {
            let rejections = serde_json::json!([{"secretId":"s","reason":reason,"host":"api.example.com"}]);
            assert_eq!(login_of(&details(oauth(1_800_003_600_000, true), rejections), now), Login::Refused, "{reason}");
        }
        // A rejection of some other secret doesn't count against this one.
        let other = serde_json::json!([{"secretId":"elsewhere","reason":"refresh-failed"}]);
        assert_eq!(login_of(&details(oauth(1_800_003_600_000, true), other), now), Login::Saved);
        // Nothing bound: not signed in. A token that isn't a login is a credential.
        assert_eq!(login_of(&serde_json::json!({"bindings":[],"secrets":[]}), now), Login::NotSignedIn);
        let key = serde_json::json!({"id":"s","type":"token"});
        assert_eq!(login_of(&details(key, none), now), Login::Credential);
        // The words.
        assert_eq!(Login::Expired.title(), "Saved login \u{b7} expired");
        assert_eq!(Login::Refused.title(), "Sign-in refused");
        assert!(Login::Expired.needs_sign_in() && Login::Refused.needs_sign_in() && !Login::Saved.needs_sign_in());
    }
}
