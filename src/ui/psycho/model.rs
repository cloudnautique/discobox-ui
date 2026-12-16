//! What a script may ask the app to do.
//!
//! Every view's model is a Rust type in that view's module (`inspector.rs`), and [`Action`] lists
//! every request a script can make. In tests `ts-rs` writes all of them to `psycho/model.ts`, so
//! `tsc -p psycho` checks the scripts against the Rust definitions, and CI fails when the
//! committed file and the Rust types disagree. Requests are decoded with serde, which enforces
//! the same types at run time.

use super::boxes::BoxKey;
use super::settings::{Pref, Theme};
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
    // Details' services (`inspector.rs`).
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
    // The services rail (`rail.rs`).
    /// A press on a port of the rail: Desktop opens, a web port opens in the browser, another TCP
    /// port asks how, and a UDP port's address is copied.
    RailPort {
        port: u16,
        udp: bool,
    },
    /// What the rail's error opens: the panel's Services.
    RailServices {},
    // Boxes (`boxes.rs`).
    /// A press on a box row: `shift` extends the selection, `add` (⌘, or Ctrl off macOS)
    /// toggles the box in it.
    SelectBox {
        key: BoxKey,
        shift: bool,
        add: bool,
    },
    /// A sidebar section or a manager's workers collapses or expands: `managers`, `boxes` or
    /// `workers:<host>/<box>`.
    ToggleSidebar {
        key: String,
    },
    /// *Pool resources* for one computer.
    OpenPoolResources {
        host: String,
    },
    // The workspace header (`workspace.rs`).
    /// Shows the Files pane, or the terminal again.
    ToggleFiles {},
    /// *Details*: the panel at its Details section, or tucked again.
    ToggleDetails {},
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
    /// Opens the selected box's desktop in its own window.
    OpenDesktopWindow {},
    /// Opens the header's box in an editor, by the editor's id.
    OpenEditor {
        key: BoxKey,
        editor: String,
    },
    /// The editor picker's menu (Rust popup).
    EditorMenu {
        key: BoxKey,
    },
    /// The workspace tools menu: Audit and Tools (Rust popup).
    ToolsMenu {
        key: BoxKey,
    },
    /// The box menu, anchored at the header's `box-more` button (Rust popup).
    BoxMenu {
        key: BoxKey,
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
    /// *When inspector is collapsed*: the services rail, or nothing (a Rust popup).
    CompactRailMenu {},
    TestNotification {},
    RestoreNormalRefresh {},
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
    // Home (`home.rs`).
    /// *Review* under a computer: selects its stopped boxes that hold a lot of disk.
    HomeReview {
        host: String,
    },
    /// *Recognise existing managers* on Home: records the managers it listed ticked, and only
    /// those, as the person's own. None is *Not now*; either way the question is not asked again.
    HomeRecognise {
        ids: Vec<BoxKey>,
    },
    /// *Show N more* under the feed: all its rows show until Home is left.
    HomeFeedMore {},
    /// *N more* under the computers: all of them show until Home is left.
    HomeComputersMore {},
    /// A tick beside a manager in that list.
    HomeRecogniseToggle {
        key: BoxKey,
    },
    /// What a person does to the approval queue (`features/approvals`).
    Approvals {
        action: crate::features::approvals::ApprovalsAction,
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
    /// The setup card's switch between making an App and using one the person has.
    IdentityUseExisting {},
    IdentityAddExisting {},
    /// "Owner" of an existing App: the person's account, or an organisation.
    IdentityToggleExistingOrg {},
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
    /// `scope` and `login` are what the chooser was asked for (`FlowModel`).
    IdentityConnectWith {
        client_id: String,
        bot: bool,
        again: Option<String>,
        scope: String,
        login: String,
        question: u32,
    },
    /// `scope` is the computer the row was drawn for (`AccountRow::scope`).
    IdentityReconnect {
        id: String,
        scope: String,
    },
    IdentityRemove {
        id: String,
        scope: String,
    },
    IdentityOpenSettings {},
    IdentityOpenInstall {},
    // Onboarding (`onboarding.rs`).
    /// *Cancel* on step 1: back to Home.
    OnboardingCancel {},
    /// The work inbox (`work.rs`).
    Work {
        action: WorkAction,
    },
    /// The task rail and the header's buttons for it (`tasks.rs`).
    Tasks {
        action: TasksAction,
    },
    /// A press in the task rail's Services tab; `pane` is the tab it was drawn for.
    TaskServices {
        pane: String,
        action: Box<Action>,
    },
    /// What a person does to boxes: the confirmation sheet, the Archived section, Start.
    Boxes {
        action: BoxesAction,
    },
    /// What a person does to the shell: pages, tabs, the panel, the sidebar's menus and links.
    Shell {
        action: ShellAction,
    },
    /// What a person does on the onboarding pages (`features/onboarding`).
    Onboarding {
        action: crate::features::onboarding::OnboardingAction,
    },
    /// The GitHub choice of the manager being made (`features/github`).
    Github {
        action: crate::features::github::GithubAction,
    },
    // The new shell's Harnesses page (`harnesses.rs`).
    /// *Make default* on a harness card.
    HarnessMakeDefault {
        host: String,
        id: String,
    },
    /// A harness's check or sign-in (`features/harness`).
    Harness {
        action: crate::features::harness::HarnessAction,
    },
    /// *Set up* and *Sign out*: harness management, where a harness signs out.
    HarnessManage {},
    /// *Settings…* on a harness card: harness management for that harness on that computer.
    HarnessSettings {
        host: String,
        id: String,
    },
    // Signing a harness in (`signin.rs`).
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

/// What a script may ask of the box actions (`Action::Boxes`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum BoxesAction {
    /// Opens the confirmation sheet for a box action by id (`start`, `stop`, `archive`, …),
    /// as the box menu does. Nothing runs until it is confirmed there.
    Confirm {
        key: BoxKey,
        action: String,
    },
    ToggleArchived {},
    PickArchived {
        key: BoxKey,
    },
    PickAllArchived {},
    PurgePicked {},
    /// The filter and grouping menu beside the search field (Rust popup).
    FilterMenu {},
    /// A filter chip's ×: the tag it names, or the state filter with none.
    RemoveFilter {
        #[cfg_attr(test, ts(optional))]
        tag: Option<String>,
    },
    /// Search, state and tags: every box again.
    ClearFilters {},
    /// *Show all computers*, when the one in scope has no match.
    ShowAllComputers {},
    /// Folds a group shut, or opens it.
    ToggleGroup {
        name: String,
    },
    /// Picks every box the sidebar draws on one computer (the bulk bar's *Select All*).
    SelectAll {},
    /// Opens the bulk bar's *Actions…* menu; an item opens that action's confirmation sheet.
    BulkMenu {},
    /// Starts the selected box, as the header's Start button and the stopped bar do.
    Start {
        key: BoxKey,
    },
}

/// What a script may ask of the shell (`Action::Shell`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "what", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ShellAction {
    Home {},
    Work {},
    NewManager {},
    Review {
        host: String,
        kind: String,
        id: String,
    },
    Menu {},
    ComputerMenu {},
    Setup {
        target: super::shell::SetupTarget,
    },
    ManagerTab {
        tab: crate::features::shell::ManagerTab,
    },
    WorkerTab {
        tab: crate::features::shell::WorkerTab,
    },
    OpenPanel {
        tab: crate::features::shell::PanelTab,
    },
    TogglePanel {},
    ToggleInspector {},
    DockPanel {
        docked: bool,
    },
    PanelBoxMenu {},
    HarnessesTab {
        tab: crate::features::shell::HarnessTab,
    },
    // The bar at the window's foot (`statusbar.rs`).
    /// Shows or hides the sidebar.
    ToggleSidebar {},
    /// Reads every computer in scope again, now.
    Refresh {},
    /// *Shells · N*: shows or hides the shells of the box the button was drawn for.
    ToggleShells {
        key: super::boxes::BoxKey,
    },
    /// *New shell*: opens the first one in the box the button was drawn for.
    NewShell {
        key: super::boxes::BoxKey,
    },
    /// Reads the open box's terminals again.
    ReloadTerminals {},
    /// Connects the computer the bar named, if it is still the same server and isn't connected.
    Reconnect {
        host: String,
        server: String,
    },
}

/// What a script may ask of the work inbox (`Action::Work`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum WorkAction {
    /// Opens a lead: its agent, with its tasks beside it.
    OpenLead {
        key: BoxKey,
    },
    ToggleSection {
        state: crate::work::WorkState,
    },
    Filter {
        filter: crate::features::work_inbox::InboxFilter,
    },
}

/// What a script may ask of the task rail (`Action::Tasks`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum TasksAction {
    /// The header's *Show tasks* / *Hide tasks*.
    Toggle {},
    Close {},
    /// *Maximize agent*, and *Restore agent layout* in the header.
    Maximize {},
    Open {
        key: BoxKey,
    },
    /// An issue or pull request the list shows.
    Link {
        url: String,
    },
    /// *Tasks*: from the open task back to the list.
    Back {},
    Tab {
        tab: crate::features::task_rail::TaskTab,
    },
    Reload {},
    /// *Start Box* for the open task, naming the one it was drawn for.
    Start {
        key: BoxKey,
    },
    /// *Review approvals*, likewise.
    Review {
        key: BoxKey,
    },
}
