//! What a script may ask the app to do.
//!
//! Every view's model is a Rust type in that view's module (`inspector.rs`), and [`Action`] lists
//! every request a script can make. In tests `ts-rs` writes all of them to `psycho/model.ts`, so
//! `tsc -p psycho` checks the scripts against the Rust definitions, and CI fails when the
//! committed file and the Rust types disagree. Requests are decoded with serde, which enforces
//! the same types at run time.

use super::boxes::{BoxKey, Filter};
use super::inspector::Section;
use super::settings::{Pref, Theme};
use super::work::{Work, WorkFilter};
use crate::keys::Command;
use serde::{Deserialize, Serialize};

/// Everything a script may ask the app to do: `dispatch({ type: "…", … })`. Anything that doesn't
/// decode into one of these is refused with a `TypeError`. Variants without data are empty
/// structs, because serde lets a unit variant of an internally tagged enum ignore extra fields.
///
/// A script's `disabled` is presentation, not permission: each view's `apply` checks again what
/// the Rust view would have disabled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Action {
    // The inspector (`inspector.rs`).
    SetSection {
        section: Section,
    },
    CloseInspector {},
    RefreshServices {},
    ReconnectPorts {},
    OpenDesktop {},
    /// Opens an HTTP or HTTPS port in the browser, with the scheme its forward reports.
    OpenPort {
        port: u16,
        udp: bool,
    },
    PortMenu {
        port: u16,
        udp: bool,
    },
    CopyAddress {
        port: u16,
        udp: bool,
    },
    TaskServices {
        pane: String,
        action: Box<Action>,
    },
    // The usage shelf (`usage.rs`).
    ToggleUsage {},
    UsageDetails {},
    // Boxes (`boxes.rs`).
    /// A press on a box row: `shift` extends the selection, `add` (⌘, or Ctrl off macOS)
    /// toggles the box in it.
    SelectBox {
        key: BoxKey,
        shift: bool,
        add: bool,
    },
    /// Opens the confirmation sheet for a box action by id (`start`, `stop`, `archive`, …),
    /// as the box menu does. Nothing runs until it is confirmed there.
    ConfirmBox {
        key: BoxKey,
        action: String,
    },
    ToggleGroup {
        name: String,
    },
    /// Opens or closes the sidebar's Archived section.
    ToggleArchived {},
    /// A sidebar section or a manager's workers collapses or expands: `managers`, `boxes` or
    /// `workers:<host>/<box>`.
    ToggleSidebar {
        key: String,
    },
    /// *Pool resources* for one computer.
    OpenPoolResources {
        host: String,
    },
    /// Ticks or unticks an archived box for a bulk purge.
    PickArchived {
        key: BoxKey,
    },
    /// Ticks every archived box, or unticks them all when they already are.
    PickAllArchived {},
    /// Opens the Purge confirmation for the ticked archived boxes.
    PurgePicked {},
    SetFilter {
        filter: Filter,
    },
    ClearFilters {},
    // The work inbox (`work.rs`, part of boxes).
    /// Opens a lead's work: selects it and shows its task pane.
    OpenLead {
        key: BoxKey,
    },
    ToggleInboxSection {
        state: Work,
    },
    SetInboxFilter {
        filter: WorkFilter,
    },
    // The workspace header (`workspace.rs`).
    /// Starts the selected box, as the header's Start button and the stopped bar do.
    StartBox {
        key: BoxKey,
    },
    /// Shows the Files pane, or the terminal again.
    ToggleFiles {},
    /// *Details*: shows the classic inspector beside the workspace, or hides it (the new shell).
    ToggleDetails {},
    /// A manager's tab (§2).
    SetManagerTab {
        tab: crate::app::shell::ManagerTab,
    },
    /// A worker's tab: Activity, Terminal or Files.
    SetWorkerTab {
        tab: crate::app::shell::WorkerTab,
    },
    /// *Show N earlier steps* on a worker's Activity.
    ShowEarlierSteps {},
    /// A report on the Reports page, by its path in the manager's box.
    ManagerReport {
        path: String,
    },
    /// *Open in Files* on a report: the Files tab, in its folder.
    ManagerReportInFiles {},
    /// *Open box →* on a worker.
    OpenWorker {
        key: BoxKey,
    },
    /// *Review approvals* on a worker: its pending requests.
    ReviewWorker {
        key: BoxKey,
    },
    /// A pill: opens the panel at a section.
    OpenPanel {
        tab: crate::app::shell::PanelTab,
    },
    /// The toggle pill, and the tuck button: opens the panel at its last section, or tucks it.
    TogglePanel {},
    /// *Dock* and *Undock*.
    DockPanel {
        docked: bool,
    },
    /// Opens the panel's box switcher.
    PanelBoxMenu {},
    /// Opens the selected box's desktop in its own window.
    OpenDesktopWindow {},
    /// Opens (or starts and opens) the selected box in an editor by id (`vscode`, `zed`, …).
    OpenEditor {
        editor: String,
    },
    /// The editor picker's menu (Rust popup).
    EditorMenu {},
    /// The workspace tools menu: Audit and Tools (Rust popup).
    ToolsMenu {},
    /// The box menu, anchored at the header's `box-more` button (Rust popup).
    BoxMenu {
        key: BoxKey,
    },
    // The task rail's task list (`tasks.rs`).
    /// Opens a task box's pane in the rail.
    OpenTask {
        key: BoxKey,
    },
    /// Shows the lead's network services in the rail, or the task list again.
    ToggleTaskServices {},
    /// Opens one of the work's issue or pull request pages in the browser.
    OpenTaskLink {
        url: String,
    },
    // The Pool resources sheet (`pool.rs`).
    ClosePool {},
    RefreshPool {},
    /// Opens the Rust menu of the computer's pools.
    PoolMenu {},
    /// Opens the Rust menu of sort orders.
    PoolSortMenu {},
    /// Reads the pool's network settings and shows the Network & Trust page.
    PoolNetwork {},
    /// Selects or deselects a running box by id.
    TogglePoolBox {
        id: String,
    },
    /// Opens the Stop confirmation for the selected running boxes (demo only).
    ReviewPoolStop {},
    /// Opens the Clear Caches confirmation (demo only).
    ReviewPoolClear {},
    /// Runs the confirmation that is showing.
    CommitPool {},
    // The New box sheet (`new_box.rs`).
    CloseNewBox {},
    /// Opens one of the sheet's Rust menus (computer, pool, harness, recent repositories,
    /// manager access).
    NewBoxMenu {
        picker: super::new_box::NewBoxPicker,
    },
    ToggleNewBoxSecrets {},
    AddNewBoxSecret {},
    RemoveNewBoxSecret {
        id: u32,
    },
    ToggleNewBoxResources {},
    ManageNewBoxResources {},
    // Connections (`connections.rs`).
    /// Scopes the sidebar to one computer by id, or to all with none.
    SetScope {
        #[cfg_attr(test, ts(optional))]
        computer: Option<String>,
    },
    // Settings (`settings.rs`), in the Settings window.
    // Harnesses and Credentials.
    CatalogComputerMenu {},
    MakeDefaultHarness {
        id: String,
    },
    /// Opens the harness window for a harness on the selected computer.
    ManageHarness {
        id: String,
    },
    /// Opens the credential sheet in a mode; nothing is deleted or rotated until it's confirmed.
    OpenCredential {
        id: String,
        mode: super::settings::CredentialMode,
    },
    RefreshCatalog {},
    // The connection editor sheet.
    KindMenu {},
    ToggleEnrollment {},
    ToggleAdvanced {},
    SetDirectOnly {
        on: bool,
    },
    ShowPeerId {},
    CopyPeerId {},
    CopyDiagnostics {},
    /// *Reveal diagnostics log*.
    RevealDiagnosticsLog {},
    CopyEnrollment {},
    // The credential sheet.
    EditCredentialRoutes {},
    ToggleCredentialExpiry {},
    // The harness window's body (`harness.rs`).
    ToggleHarnessSection {
        key: String,
    },
    ToggleHarnessManagerDefault {},
    MakeHarnessDefault {},
    HarnessSourceMenu {},
    OpenHarnessSource {},
    ReviewHarness {},
    NewBoxForHarness {},
    ToggleHarnessReviewed {},
    SetSettingsTab {
        tab: crate::settings::Tab,
    },
    SetTheme {
        theme: Theme,
    },
    SetPref {
        pref: Pref,
        on: bool,
    },
    TestNotification {},
    RestoreNormalRefresh {},
    /// Opens the "When inspector is collapsed" menu.
    CompactRailMenu {},
    SaveKeybindings {},
    RestoreKeybindings {},
    /// Opens the leader key menu.
    LeaderMenu {},
    /// Selects a computer in Settings ▸ Connections, by id.
    SelectConnection {
        id: String,
    },
    AddConnection {},
    /// Opens the editor for the selected saved connection.
    EditConnection {},
    /// Asks to remove the selected saved connection (the Rust confirmation).
    RemoveConnection {},
    /// Show Boxes, Connect or Retry now, whichever the computer offers.
    ConnectComputer {
        id: String,
    },
    DisconnectComputer {
        id: String,
    },
    // The new shell's sidebar (`shell.rs`).
    /// Home, in place of a box's workspace.
    ShellHome {},
    /// "+" beside Managers: harness setup when none is ready, else the onboarding conversation.
    ShellNewManager {},
    /// *Review* on a Needs you row: the approval sheet on that request.
    ShellReview {
        host: String,
        kind: String,
        id: String,
    },
    /// *All* beside Needs you: every pending request.
    ShellInbox {},
    // Home (`home.rs`).
    /// *Review* under a computer: selects its stopped boxes that hold a lot of disk.
    HomeReview {
        host: String,
    },
    /// *Allow once* (`deny` false) or *Deny* on Home's card, for a repository-scoped GitHub request.
    HomeAnswer {
        host: String,
        kind: String,
        id: String,
        deny: bool,
    },
    /// The brand row, where the window has no toolbar menu of its own (not macOS).
    ShellMenu {},
    /// The computer switcher on the brand row: All computers, each computer, and what to do about
    /// one that isn't connected.
    ComputerMenu {},
    /// One of Setup's icons: Harnesses, Credentials or Settings.
    ShellSetup {
        target: super::shell::SetupTarget,
    },
    // GitHub accounts (`identities.rs`, a mocked prototype).
    IdentityConnect {
        bot: bool,
    },
    IdentityOpenDevice {},
    IdentityApprove {},
    IdentityCancel {},
    IdentityAddToken {},
    IdentitySaveToken {},
    IdentityBreak {},
    IdentityAppStep {},
    /// "Start over" in the setup card: forgets the App being set up, on this desktop only.
    IdentityAppReset {},
    IdentityAddApp {},
    IdentityCloseCard {},
    IdentityTogglePublic {},
    IdentityToggleAdmin {},
    IdentityContinueApp {
        client_id: String,
    },
    IdentityRemoveApp {
        client_id: String,
    },
    IdentitySetUpAgain {
        client_id: String,
    },
    IdentityCheckAgain {
        client_id: String,
    },
    IdentityConnectWith {
        client_id: String,
        bot: bool,
        again: Option<String>,
    },
    IdentityReconnect {
        id: String,
    },
    IdentityRemove {
        id: String,
    },
    IdentityOpenSettings {},
    IdentityOpenInstall {},
    // Onboarding (`onboarding.rs`).
    /// Picks a harness on step 1.
    OnboardingChoose {
        host: String,
        id: String,
    },
    /// Picks the computer a new manager runs on, on step 1.
    OnboardingComputer {
        host: String,
    },
    /// *Continue this conversation* on a box that is only named Getting started.
    OnboardingAdopt {},
    /// Continues the Getting started box that is on another computer.
    OnboardingContinueOn {
        host: String,
    },
    /// *Cancel* on step 1: back to Home.
    OnboardingCancel {},
    /// *Continue with <Agent>*.
    OnboardingStart {},
    /// *Start it*: the Getting started box has stopped.
    OnboardingResume {},
    OnboardingCreate {},
    /// How the manager gets GitHub: `none`, `paste`, or a secret's id.
    OnboardingGithub {
        choice: String,
    },
    /// Delete the secret made from the pasted token, after a create that failed.
    OnboardingGithubDiscard {},
    OnboardingOpenManager {},
    // The new shell's Harnesses page (`harnesses.rs`).
    /// The page's tabs: Harnesses and Usage.
    HarnessesTab {
        tab: crate::app::shell::HarnessTab,
    },
    /// *Make default* on a harness card.
    HarnessMakeDefault {
        host: String,
        id: String,
    },
    /// *Run the check* on a harness card.
    HarnessRunCheck {
        host: String,
        id: String,
    },
    /// *Set up* and *Sign out*: harness management, where a harness signs out.
    HarnessManage {},
    /// *Settings…* on a harness card: harness management for that harness on that computer.
    HarnessSettings {
        host: String,
        id: String,
    },
    // Signing a harness in (`signin.rs`).
    /// *Sign X in*: a box of its own on the harness, with its terminal live.
    HarnessSignIn {
        host: String,
        id: String,
    },
    /// *Save this sign-in*, for every box that runs the harness.
    SignInSave {},
    /// *Cancel*: nothing is saved, and the sign-in box is removed.
    SignInCancel {},
    /// *Try again*, after a failure.
    SignInRetry {},
    // The Commands sheet (`commands.rs`).
    /// Closes the sheet and runs a leader command.
    RunCommand {
        command: Command,
    },
}

impl Action {
    /// Decodes what a script passed to `dispatch`.
    pub fn decode(data: &rune_psychoscript::Data) -> Result<Action, String> {
        data.decode::<Action>().map_err(|e| format!("dispatch: {e}"))
    }
}
