//! The models the Settings pages are drawn from.

use super::*;

/// The page the script draws; the other tabs are still Rust.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub enum SettingsPage {
    Appearance,
    Notifications,
    Diagnostics,
    Keybindings,
    Connections,
    Harnesses,
    Credentials,
}

impl SettingsPage {
    pub fn of(tab: Tab) -> Option<SettingsPage> {
        match tab {
            Tab::Appearance => Some(SettingsPage::Appearance),
            Tab::Notifications => Some(SettingsPage::Notifications),
            Tab::Diagnostics => Some(SettingsPage::Diagnostics),
            Tab::Keybindings => Some(SettingsPage::Keybindings),
            Tab::Connections => Some(SettingsPage::Connections),
            Tab::Harnesses => Some(SettingsPage::Harnesses),
            Tab::Credentials => Some(SettingsPage::Credentials),
        }
    }
}

/// `appAppearance`.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl From<Appearance> for Theme {
    fn from(a: Appearance) -> Theme {
        match a {
            Appearance::System => Theme::System,
            Appearance::Light => Theme::Light,
            Appearance::Dark => Theme::Dark,
        }
    }
}

impl From<Theme> for Appearance {
    fn from(t: Theme) -> Appearance {
        match t {
            Theme::System => Appearance::System,
            Theme::Light => Appearance::Light,
            Theme::Dark => Appearance::Dark,
        }
    }
}

/// A switch on these pages, by what it sets.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Pref {
    /// `confirmShellClose`.
    ConfirmShellClose,
    /// `approvalNotificationsEnabled`.
    ApprovalNotifications,
    /// `boxAttentionNotificationsEnabled`.
    BoxAttentionNotifications,
    /// `discoboxRefreshPolicy.manual`.
    ManualRefresh,
    /// `discoboxRefreshPolicy.pauseDetails`; fixed on while refresh is manual or paused for launch.
    PauseDetails,
    /// `discoboxRefreshPolicy.pauseUsage`; the same.
    PauseUsage,
    /// `disableTerminalRecovery`.
    PauseRecovery,
    /// `disableAutomaticGuestReads`, the launch override; a page only turns it off.
    GuestReadsOverride,
}

/// One computer's scheduled read helpers this session.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HostReads {
    pub name: String,
    pub in_flight: u32,
    pub finished: u32,
    pub cancelled: u32,
}

/// One computer's connection on the Diagnostics page: how it is reached and, when it failed, which
/// step did.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ComputerDiagnosis {
    pub name: String,
    /// `Connected`, `Connecting…`, `Connection issue`, `Not connected`.
    pub status: String,
    /// The route it is reached by: socket, pipe, HTTPS or iroh.
    pub route: String,
    /// Which step failed, the route tried and the error, when it did.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
}

/// A binding's row on the Keybindings page. Its field is the slot `shortcut-<id>` or
/// `command-<index>`.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    /// `newBox`, for an app shortcut.
    pub id: String,
    pub title: String,
    /// Why the draft isn't valid.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct KeybindingsModel {
    pub shortcuts: Vec<Binding>,
    pub commands: Vec<Binding>,
    /// The leader key, lower case (`a` for Control–A).
    pub leader: String,
    /// The drafts' first problem, as a whole.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcuts_error: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bindings_error: Option<String>,
    /// The drafts are valid and differ from what is saved.
    pub can_save: bool,
}

/// A computer's state in the Connections list, which picks its badge colour.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub enum RowTone {
    Connected,
    Busy,
    Issue,
    Saved,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ConnectionRow {
    pub id: String,
    /// With "(This computer)" for the local one.
    pub name: String,
    pub local: bool,
    pub subtitle: String,
    /// `Connected`, `Connecting…`, `Needs authorization`, `Saved`.
    pub status: String,
    pub tone: RowTone,
    pub selected: bool,
}

/// The primary button for the selected computer: Show Boxes, Connect or Retry now.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ConnectButton {
    pub title: String,
    pub enabled: bool,
}

/// Settings ▸ Connections. The computer name field is the slot `computer-name`.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ConnectionsPage {
    pub rows: Vec<ConnectionRow>,
    /// The selected computer is a saved connection, so Edit… and Remove… apply.
    pub editable: bool,
    /// Something Disconnect can stop.
    pub live: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connect: Option<ConnectButton>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SettingsModel {
    pub page: SettingsPage,
    /// Copy says "your Mac" there and "your computer" elsewhere.
    pub mac: bool,
    // Appearance.
    pub theme: Theme,
    pub confirm_shell_close: bool,
    pub compact_rail: bool,
    // Notifications.
    pub approval_notifications: bool,
    pub box_attention_notifications: bool,
    /// A test notification is on its way.
    pub testing_notification: bool,
    /// The last test notification arrived.
    pub notification_sent: bool,
    /// Why the last test notification didn't.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notification_error: Option<String>,
    // Diagnostics.
    pub manual_refresh: bool,
    pub pause_details: bool,
    pub pause_usage: bool,
    pub pause_recovery: bool,
    /// The setting the app launched with: recovery off, and guest reads off (the override).
    pub launch_recovery_disabled: bool,
    pub launch_guest_reads_disabled: bool,
    /// The override is still saved for the next launch.
    pub guest_reads_override: bool,
    /// The refresh shortcut as this platform writes it (`⌘R`, `Ctrl+Shift+R`).
    pub refresh_shortcut: String,
    pub reads: Vec<HostReads>,
    pub computers: Vec<ComputerDiagnosis>,
    /// This session fell back to the CLI's identity.
    pub legacy_identity_used: bool,
    /// The identity file this session used because the OS secure store was unavailable, or empty.
    pub identity_file: String,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keybindings: Option<KeybindingsModel>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connections: Option<ConnectionsPage>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<CatalogPage>,
    /// What the page's text fields show (text, caret, focus), so typing renders again.
    #[cfg_attr(test, ts(skip))]
    #[serde(skip)]
    pub fields: u64,
}

/// A harness on the Harnesses page.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CatalogHarness {
    pub id: String,
    pub name: String,
    /// `Configured`, `Needs setup`, …
    pub status: String,
    pub is_default: bool,
    /// Not known to need setup, so it may become the default.
    pub can_default: bool,
}

/// A stored credential on the Credentials page.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CatalogCredential {
    pub id: String,
    pub name: String,
    /// Its kind and host, `token · api.example.com`.
    pub detail: String,
    /// A token, so Rotate token… applies.
    pub rotatable: bool,
}

/// Settings ▸ Harnesses and Credentials: the selected computer's catalog. The credential
/// search field is the slot `credential-search`.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CatalogPage {
    /// The computer the catalog is from, or `Computer` when none is picked.
    pub computer: String,
    /// The computer has a project, so there is a catalog to show.
    pub connected: bool,
    pub busy: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub harnesses: Vec<CatalogHarness>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub github: Option<crate::ui::psycho::github::GithubModel>,
    pub credentials: Vec<CatalogCredential>,
    /// `No stored credentials`, `No matching credentials` or `Loading…` in place of rows.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty: Option<String>,
}

/// What a credential's button opens.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub enum CredentialMode {
    Rotate,
    Details,
    Delete,
}

/// One tab in the window's toolbar.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TabItem {
    pub tab: Tab,
    pub title: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SettingsTabsModel {
    pub tabs: Vec<TabItem>,
}

pub fn tabs_model(w: &Settings) -> SettingsTabsModel {
    SettingsTabsModel {
        tabs: Tab::ALL
            .into_iter()
            .map(|tab| TabItem { tab, title: tab.title().to_owned(), selected: w.tab == tab })
            .collect(),
    }
}
