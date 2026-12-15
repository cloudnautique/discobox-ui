//! The `settings` area (docs/PSYCHOSCRIPT.md, "Area models and actions"): the Settings window's
//! Appearance, Notifications and Diagnostics pages, drawn by `psycho/settings/pages.tsx`.
//!
//! The model is the preferences those pages show and what this launch started with; the
//! script lays them out with discobox-ui's copy. A change is a [`Pref`] set through
//! [`Action::SetPref`], which `apply` re-checks against what the page would have disabled and
//! saves through `Settings::patch`, so the main window applies and stores it.

use super::Action;
use crate::settings::{Settings, Tab};
use crate::theme::Appearance;
use rune::{PopupItem, PopupMenu, Tx};
use serde::{Deserialize, Serialize};

/// The page the script draws; the other tabs are still Rust.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Pref {
    /// `confirmShellClose`.
    ConfirmShellClose,
    /// `inspectorCompactRail`.
    CompactRail,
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum RowTone {
    Connected,
    Busy,
    Issue,
    Saved,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ConnectButton {
    pub title: String,
    pub enabled: bool,
}

/// Settings ▸ Connections. The computer name field is the slot `computer-name`.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
    pub github: Option<super::github::GithubModel>,
    pub credentials: Vec<CatalogCredential>,
    /// `No stored credentials`, `No matching credentials` or `Loading…` in place of rows.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty: Option<String>,
}

/// What a credential's button opens.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum CredentialMode {
    Rotate,
    Details,
    Delete,
}

/// One tab in the window's toolbar.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TabItem {
    pub tab: Tab,
    pub title: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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

/// A sheet over the Settings window, drawn by `psycho/settings/sheets.tsx`. Its frame and its
/// default button stay Rust.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "sheet", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SettingsSheet {
    /// "Remove saved computer?", for the saved connection named `name`.
    Remove { name: String },
    /// Add or edit a connection. Its fields are the slots `connection-name`,
    /// `connection-address` and `relay-urls`; Cancel, Test Connection and Save stay Rust.
    Editor(EditorModel),
    /// A stored credential's details, route editor, save review, rotation or deletion.
    Credential(CredentialModel),
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct EditorModel {
    /// Editing a saved connection rather than adding one.
    pub editing: bool,
    pub kind: crate::settings::Kind,
    /// The kind's title, for the "Connect to" menu button.
    pub kind_title: String,
    pub enrollment: bool,
    pub loading_identity: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_id: Option<String>,
    pub advanced: bool,
    pub direct_only: bool,
    /// The name a test verified.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tested: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What the fields show (text, caret, focus), so typing renders again.
    #[cfg_attr(test, ts(skip))]
    #[serde(skip)]
    pub fields: u64,
}

pub fn editor_sheet(e: &crate::settings::Editor) -> SettingsSheet {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for edit in [&e.name, &e.address, &e.relays] {
        (&edit.text, edit.anchor, edit.focus, edit.focused).hash(&mut h);
    }
    SettingsSheet::Editor(EditorModel {
        editing: e.original.is_some(),
        kind: e.kind,
        kind_title: e.kind.title().to_owned(),
        enrollment: e.enrollment,
        loading_identity: e.loading_identity,
        peer_id: e.peer_id.clone(),
        advanced: e.advanced,
        direct_only: e.direct_only,
        tested: e.tested.clone(),
        error: e.error.clone(),
        fields: h.finish(),
    })
}

/// The step a credential sheet is on (`credentials::Mode`).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum CredentialStep {
    Details,
    EditRoutes,
    ReviewLimits,
    Rotate,
    Rotated,
    Delete,
}

/// A value a save would change, before and after. An empty host or route list is shown as
/// "Any host" or "No allowed destinations".
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
pub struct Change {
    pub from: String,
    pub to: String,
}

/// The credential sheet's body. Its fields are the slots `credential-host`, `credential-limit`,
/// `credential-route-draft`, `credential-token` (secure) and `credential-expiry`; the title and
/// every footer button (Save, Confirm save, Rotate token, Delete, …) stay Rust.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CredentialModel {
    pub step: CredentialStep,
    pub name: String,
    pub busy: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Details: the server's metadata has arrived; its `type`; a legacy single-host credential.
    pub loaded: bool,
    pub kind: String,
    pub legacy: bool,
    /// Details: the routes, when this client can edit them.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routes: Option<String>,
    /// Details: the server reports an editable lifetime limit, and why the draft can't be saved.
    pub has_limit: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit_error: Option<String>,
    /// Edit routes: the draft is blank.
    pub draft_empty: bool,
    /// Review: what the save changes.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lifetime: Option<Change>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<Change>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_routes: Option<Change>,
    /// Rotate: record the new token's expiry.
    pub expires: bool,
    #[cfg_attr(test, ts(skip))]
    #[serde(skip)]
    pub fields: u64,
}

pub fn credential_sheet(e: &crate::credentials::Editor) -> SettingsSheet {
    use crate::credentials::{Mode, display_routes, limit_field};
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for edit in [&e.host, &e.limit, &e.route_draft, &e.expiry, &e.routes] {
        (&edit.text, edit.anchor, edit.focus, edit.focused).hash(&mut h);
    }
    // The secure field shows dots, so its length is what it draws: the token isn't hashed.
    (e.token.text.len(), e.token.anchor, e.token.focus, e.token.focused).hash(&mut h);
    let step = match e.mode {
        Mode::Details => CredentialStep::Details,
        Mode::EditRoutes => CredentialStep::EditRoutes,
        Mode::ReviewLimits => CredentialStep::ReviewLimits,
        Mode::Rotate => CredentialStep::Rotate,
        Mode::Rotated => CredentialStep::Rotated,
        Mode::Delete => CredentialStep::Delete,
    };
    let review = e.review.as_ref().filter(|_| step == CredentialStep::ReviewLimits);
    let lifetime = review.and_then(|changes| {
        let field = limit_field(&e.original)?;
        let next = changes[field].as_i64()?;
        Some(Change { from: lifetime(e.original[field].as_u64().unwrap_or_default()), to: lifetime(next as u64) })
    });
    let host = review.and_then(|changes| {
        let to = changes["host"].as_str()?;
        Some(Change { from: e.original["host"].as_str().unwrap_or_default().to_owned(), to: to.to_owned() })
    });
    let shared_routes = review.filter(|changes| changes["routes"].is_array()).map(|changes| Change {
        from: display_routes(&e.original["routes"]).unwrap_or_default(),
        to: display_routes(&changes["routes"]).unwrap_or_default(),
    });
    let has_limit = limit_field(&e.original).is_some();
    SettingsSheet::Credential(CredentialModel {
        step,
        name: e.name.clone(),
        busy: e.busy,
        error: e.error.clone(),
        loaded: !e.original.is_null(),
        kind: e.original["type"].as_str().unwrap_or("credential").to_owned(),
        legacy: e.legacy(),
        routes: e.routes_valid.then(|| e.routes.text.clone()),
        has_limit,
        limit_error: if has_limit { e.changes().err() } else { None },
        draft_empty: e.route_draft.text.trim().is_empty(),
        lifetime,
        host,
        shared_routes,
        expires: e.expires,
        fields: h.finish(),
    })
}

/// A grant lifetime in words: "1 day, 2 hours", or "No expiry limit" for zero.
fn lifetime(seconds: u64) -> String {
    if seconds == 0 {
        return "No expiry limit".into();
    }
    let mut remaining = seconds;
    let mut parts = Vec::new();
    for (unit, span) in [("day", 86400), ("hour", 3600), ("minute", 60), ("second", 1)] {
        let count = remaining / span;
        remaining %= span;
        if count > 0 {
            parts.push(format!("{count} {unit}{}", if count == 1 { "" } else { "s" }));
        }
    }
    parts.join(", ")
}

/// "Remove saved computer?" for the saved connection at `index`.
pub fn remove_sheet(w: &Settings, index: usize) -> SettingsSheet {
    SettingsSheet::Remove { name: w.prefs.saved_connections.get(index).map(|c| c.name.clone()).unwrap_or_default() }
}

/// The model for the page `tab` shows, or none for a tab that is still Rust.
pub fn model(w: &Settings) -> Option<SettingsModel> {
    let page = SettingsPage::of(w.tab)?;
    let p = &w.prefs;
    let policy = p.discobox_refresh_policy;
    let count = |n: u64| u32::try_from(n).unwrap_or(u32::MAX);
    Some(SettingsModel {
        page,
        mac: cfg!(target_os = "macos"),
        theme: p.app_appearance.into(),
        confirm_shell_close: p.confirm_shell_close,
        compact_rail: p.inspector_compact_rail,
        approval_notifications: p.approval_notifications_enabled,
        box_attention_notifications: p.box_attention_notifications_enabled,
        testing_notification: w.testing_notifications,
        notification_sent: matches!(w.notification_test, Some(Ok(()))),
        notification_error: w.notification_test.as_ref().and_then(|r| r.as_ref().err().cloned()),
        manual_refresh: policy.manual,
        pause_details: policy.pause_details,
        pause_usage: policy.pause_usage,
        pause_recovery: p.disable_terminal_recovery,
        launch_recovery_disabled: w.launch_recovery_disabled,
        launch_guest_reads_disabled: w.launch_guest_reads_disabled,
        guest_reads_override: p.disable_automatic_guest_reads,
        refresh_shortcut: crate::keys::display(crate::keys::REFRESH_SHORTCUT),
        reads: w
            .hosts
            .iter()
            .map(|h| HostReads {
                name: h.name.clone(),
                in_flight: count(h.reads.in_flight),
                finished: count(h.reads.finished),
                cancelled: count(h.reads.cancelled),
            })
            .collect(),
        computers: w
            .hosts
            .iter()
            .map(|h| ComputerDiagnosis {
                name: h.name.clone(),
                status: crate::settings::status_label(h.status).to_owned(),
                route: crate::net::diagnosis::route(&h.address),
                failure: h.diagnosis.clone(),
            })
            .collect(),
        legacy_identity_used: w.legacy_identity_used,
        identity_file: crate::net::identity::file_used().map(|p| p.display().to_string()).unwrap_or_default(),
        keybindings: (page == SettingsPage::Keybindings).then(|| keybindings(w)),
        connections: (page == SettingsPage::Connections).then(|| connections(w)),
        catalog: matches!(page, SettingsPage::Harnesses | SettingsPage::Credentials).then(|| catalog(w)),
        fields: fields_hash(w, page),
    })
}

fn keybindings(w: &Settings) -> KeybindingsModel {
    let shortcut_errors = w.shortcut_errors();
    let command_errors = w.command_errors();
    KeybindingsModel {
        shortcuts: w
            .shortcut_drafts
            .iter()
            .map(|(a, _)| Binding {
                id: a.id().to_owned(),
                title: a.title().to_owned(),
                error: shortcut_errors.get(a).cloned(),
            })
            .collect(),
        commands: w
            .command_drafts
            .iter()
            .map(|(c, _)| Binding {
                id: String::new(),
                title: c.title().to_owned(),
                error: command_errors.get(c).cloned(),
            })
            .collect(),
        leader: w.leader.to_string(),
        shortcuts_error: w.draft_shortcuts().validate().err(),
        bindings_error: w.draft_bindings().validate().err(),
        can_save: w.keybindings_valid() && w.keybindings_changed(),
    }
}

fn connections(w: &Settings) -> ConnectionsPage {
    use crate::settings::RowStatus;
    let rows = w
        .hosts
        .iter()
        .map(|h| {
            let (status, tone) = match h.status {
                RowStatus::Connected => ("Connected", RowTone::Connected),
                RowStatus::Busy(t) => (t, RowTone::Busy),
                RowStatus::Issue => ("Needs authorization", RowTone::Issue),
                RowStatus::Saved => ("Saved", RowTone::Saved),
            };
            ConnectionRow {
                id: h.id.clone(),
                name: if h.local { format!("{} (This computer)", h.name) } else { h.name.clone() },
                local: h.local,
                subtitle: h.subtitle().to_owned(),
                status: status.to_owned(),
                tone,
                selected: w.selected.as_deref() == Some(h.id.as_str()),
            }
        })
        .collect();
    let selected = w.selected_row();
    ConnectionsPage {
        rows,
        editable: selected.is_some_and(|h| h.saved.is_some()),
        live: selected.is_some_and(|h| h.live),
        connect: selected.map(|h| {
            let (action, enabled) = h.connection_action();
            ConnectButton { title: action.title().to_owned(), enabled }
        }),
        error: selected.and_then(|h| h.error.clone()),
    }
}

fn catalog(w: &Settings) -> CatalogPage {
    use crate::settings_catalog::Catalog;
    let busy = w.catalog.busy;
    let (mut harnesses, mut credentials, mut empty) = (Vec::new(), Vec::new(), None);
    match &w.catalog.data {
        Catalog::Harnesses { rows, default } => {
            harnesses = rows
                .iter()
                .map(|h| CatalogHarness {
                    id: h.id.clone(),
                    name: h.name.clone(),
                    status: h.status().to_owned(),
                    is_default: default.as_deref() == Some(h.id.as_str()),
                    can_default: h.configured != Some(false),
                })
                .collect();
        }
        Catalog::Credentials(rows) => {
            let matches = w.catalog.matches(rows);
            if matches.is_empty() {
                empty =
                    Some(if rows.is_empty() { "No stored credentials" } else { "No matching credentials" }.to_owned());
            }
            credentials = matches
                .into_iter()
                .filter(|c| !crate::features::github::accounts::is_github_secret(&c.name, &c.host))
                .map(|c| CatalogCredential {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    detail: [&c.kind, &c.host]
                        .into_iter()
                        .filter(|v| !v.is_empty())
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(" · "),
                    rotatable: c.kind == "token",
                })
                .collect();
        }
        Catalog::Empty if busy => empty = Some("Loading…".to_owned()),
        Catalog::Empty => {}
    }
    CatalogPage {
        computer: w.catalog_row().map_or_else(|| "Computer".to_owned(), |row| row.name.clone()),
        connected: w.catalog_project().is_some(),
        busy,
        error: w.catalog.error.clone(),
        harnesses,
        github: (w.tab == Tab::Credentials).then(|| super::github::model(w, true)),
        credentials,
        empty,
    }
}

fn fields_hash(w: &Settings, page: SettingsPage) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    if page == SettingsPage::Keybindings {
        for edit in w.shortcut_drafts.iter().map(|(_, e)| e).chain(w.command_drafts.iter().map(|(_, e)| e)) {
            (&edit.text, edit.anchor, edit.focus, edit.focused).hash(&mut h);
        }
    }
    if page == SettingsPage::Credentials {
        let edit = &w.catalog.search;
        (&edit.text, edit.anchor, edit.focus, edit.focused).hash(&mut h);
        for edit in [&w.github_token, &w.github_scope] {
            (edit.text.len(), edit.anchor, edit.focus, edit.focused).hash(&mut h);
        }
        for edit in [&w.github_app_name, &w.github_app_owner] {
            (&edit.text, edit.anchor, edit.focus, edit.focused).hash(&mut h);
        }
    }
    if page == SettingsPage::Connections {
        let edit = &w.computer_name;
        (&edit.text, edit.anchor, edit.focus, edit.focused).hash(&mut h);
    }
    h.finish()
}

/// Scheduled reads are paused outright, so the two finer pauses are fixed on.
fn reads_paused(w: &Settings) -> bool {
    w.prefs.discobox_refresh_policy.manual || w.launch_guest_reads_disabled
}

/// Runs a `settings` action in the Settings window.
pub fn apply(w: &mut Settings, action: Action, tx: Option<&mut Tx>) {
    match action {
        Action::SetSettingsTab { tab } => w.set_tab(tab),
        Action::IdentityConnect { .. }
        | Action::IdentityReconnect { .. }
        | Action::IdentityOpenDevice {}
        | Action::IdentityApprove {}
        | Action::IdentityCancel {}
        | Action::IdentityAddToken {}
        | Action::IdentitySaveToken {}
        | Action::IdentityBreak {}
        | Action::IdentityAddApp {}
        | Action::IdentityCloseCard {}
        | Action::IdentityTogglePublic {}
        | Action::IdentityToggleAdmin {}
        | Action::IdentityContinueApp { .. }
        | Action::IdentityRemoveApp { .. }
        | Action::IdentitySetUpAgain { .. }
        | Action::IdentityCheckAgain { .. }
        | Action::IdentityConnectWith { .. }
        | Action::IdentityAppStep {}
        | Action::IdentityAppReset {}
        | Action::IdentityOpenSettings {}
        | Action::IdentityOpenInstall {}
        | Action::IdentityRemove { .. } => super::github::apply(w, action),
        Action::SetTheme { theme } => w.patch(move |p| p.app_appearance = theme.into()),
        Action::SetPref { pref, on } => set(w, pref, on),
        Action::TestNotification {} => w.test_notification(),
        Action::RestoreNormalRefresh {} => w.restore_normal_refresh(),
        Action::CompactRailMenu {} => {
            if let Some(tx) = tx {
                compact_rail_menu(w.prefs.inspector_compact_rail, tx);
            }
        }
        // `save_keybindings` refuses drafts that are invalid or unchanged.
        Action::SaveKeybindings {} => w.save_keybindings(),
        Action::RestoreKeybindings {} => w.restore_default_keybindings(),
        Action::SelectConnection { id } if w.hosts.iter().any(|h| h.id == id) => w.selected = Some(id),
        Action::AddConnection {} => w.edit(None),
        Action::EditConnection {} => {
            if let Some(i) = w.selected_row().and_then(|h| h.saved) {
                w.edit(Some(i));
            }
        }
        // Opens the "Remove saved computer?" confirmation; nothing is removed until it's confirmed.
        Action::RemoveConnection {} => {
            if let Some(i) = w.selected_row().and_then(|h| h.saved) {
                w.removing = Some(i);
            }
        }
        Action::ConnectComputer { id } => {
            let action = w.hosts.iter().find(|h| h.id == id).map(|h| h.connection_action());
            if let Some((action, true)) = action {
                w.connect(&id, action);
            }
        }
        Action::DisconnectComputer { id } => {
            if w.hosts.iter().any(|h| h.id == id && h.live) {
                w.disconnect(&id);
            }
        }
        Action::CatalogComputerMenu {} => {
            if let Some(tx) = tx {
                catalog_computer_menu(w, tx);
            }
        }
        // `make_default_harness` refuses a harness that is already the default, unknown, or
        // needs setup, and the request waits while the catalog is busy.
        Action::MakeDefaultHarness { id } if !w.catalog.busy => w.make_default_harness(id),
        Action::ManageHarness { id } => {
            let name = match &w.catalog.data {
                crate::settings_catalog::Catalog::Harnesses { rows, .. } => {
                    rows.iter().find(|h| h.id == id).map(|h| h.name.clone())
                }
                _ => None,
            };
            if let Some(name) = name {
                w.manage_catalog_harness(id, name);
            }
        }
        // Opens the credential sheet; deleting and rotating are confirmed there.
        Action::OpenCredential { id, mode } if !w.catalog.busy => {
            let found = match &w.catalog.data {
                crate::settings_catalog::Catalog::Credentials(rows) => {
                    rows.iter().find(|c| c.id == id).map(|c| (c.name.clone(), c.kind == "token"))
                }
                _ => None,
            };
            if let Some((name, token)) = found
                && (mode != CredentialMode::Rotate || token)
            {
                let mode = match mode {
                    CredentialMode::Rotate => crate::credentials::Mode::Rotate,
                    CredentialMode::Details => crate::credentials::Mode::Details,
                    CredentialMode::Delete => crate::credentials::Mode::Delete,
                };
                w.open_credential(id, name, mode);
            }
        }
        Action::RefreshCatalog {} if !w.catalog.busy => w.refresh_catalog(),
        Action::KindMenu {} => {
            if let (Some(e), Some(tx)) = (&w.editor, tx) {
                kind_menu(e.kind, tx);
            }
        }
        Action::ToggleEnrollment {} => {
            if let Some(e) = &mut w.editor {
                e.enrollment = !e.enrollment;
            }
        }
        Action::ToggleAdvanced {} => {
            if let Some(e) = &mut w.editor {
                e.advanced = !e.advanced;
            }
        }
        Action::SetDirectOnly { on } => {
            if let Some(e) = &mut w.editor {
                e.direct_only = on;
            }
        }
        Action::ShowPeerId {} => {
            if w.editor.as_ref().is_some_and(|e| !e.loading_identity) {
                w.load_identity();
            }
        }
        // Copies only what the editor shows: the peer ID once loaded, and its enrollment command.
        Action::CopyDiagnostics {} => {
            if let Some(tx) = tx {
                tx.copy(crate::settings::diagnostics_text(w));
            }
        }
        Action::RevealDiagnosticsLog {} => crate::diag::reveal(),
        Action::CopyPeerId {} | Action::CopyEnrollment {} => {
            let peer = w.editor.as_ref().and_then(|e| e.peer_id.clone());
            if let (Some(peer), Some(tx)) = (peer, tx) {
                let text = if action == (Action::CopyPeerId {}) {
                    peer
                } else {
                    crate::settings::enrollment_command(&peer, &w.resolved_name())
                };
                tx.copy(text);
            }
        }
        // `edit_credential_routes` also refuses routes it can't edit, and a busy sheet.
        Action::EditCredentialRoutes {} => {
            if w.credentials.editor.as_ref().is_some_and(|e| e.mode == crate::credentials::Mode::Details) {
                w.edit_credential_routes();
            }
        }
        Action::ToggleHarnessSection { .. }
        | Action::ToggleHarnessManagerDefault {}
        | Action::MakeHarnessDefault {}
        | Action::HarnessSourceMenu {}
        | Action::OpenHarnessSource {}
        | Action::ReviewHarness {}
        | Action::NewBoxForHarness {}
        | Action::ToggleHarnessReviewed {} => super::harness::apply(w, action, tx),
        Action::ToggleCredentialExpiry {} => {
            if let Some(e) =
                w.credentials.editor.as_mut().filter(|e| e.mode == crate::credentials::Mode::Rotate && !e.busy)
            {
                e.expires = !e.expires;
            }
        }
        Action::LeaderMenu {} => {
            if let Some(tx) = tx {
                leader_menu(w.leader, tx);
            }
        }
        _ => {}
    }
}

fn set(w: &mut Settings, pref: Pref, on: bool) {
    match pref {
        Pref::ConfirmShellClose => w.patch(move |p| p.confirm_shell_close = on),
        Pref::CompactRail => w.patch(move |p| p.inspector_compact_rail = on),
        Pref::ApprovalNotifications => w.patch(move |p| p.approval_notifications_enabled = on),
        Pref::BoxAttentionNotifications => w.patch(move |p| p.box_attention_notifications_enabled = on),
        Pref::ManualRefresh => w.patch(move |p| p.discobox_refresh_policy.manual = on),
        Pref::PauseDetails if !reads_paused(w) => w.patch(move |p| p.discobox_refresh_policy.pause_details = on),
        Pref::PauseUsage if !reads_paused(w) => w.patch(move |p| p.discobox_refresh_policy.pause_usage = on),
        Pref::PauseRecovery => w.patch(move |p| p.disable_terminal_recovery = on),
        // The page offers only clearing it, and only while this launch has it.
        Pref::GuestReadsOverride if !on && w.launch_guest_reads_disabled && w.prefs.disable_automatic_guest_reads => {
            w.patch(|p| p.disable_automatic_guest_reads = false)
        }
        Pref::PauseDetails | Pref::PauseUsage | Pref::GuestReadsOverride => {}
    }
}

/// "When inspector is collapsed": a Rust popup, anchored to the script's menu button.
fn compact_rail_menu(rail: bool, tx: &mut Tx) {
    let menu = PopupMenu::new()
        .item(PopupItem::new("rail", "Show compact rail").checked(rail))
        .item(PopupItem::new("hidden", "Hide completely").checked(!rail));
    tx.popup_menu(menu, "inspector-collapsed", |w: &mut Settings, picked, _| {
        if let Some(id) = picked {
            let on = id == "rail";
            w.patch(move |prefs| prefs.inspector_compact_rail = on);
        }
    });
}

/// The computer whose catalog Harnesses and Credentials show.
fn catalog_computer_menu(w: &Settings, tx: &mut Tx) {
    let mut menu = PopupMenu::new();
    for host in &w.hosts {
        menu = menu.item(
            PopupItem::new(host.id.clone(), host.name.clone()).checked(w.catalog_host.as_ref() == Some(&host.id)),
        );
    }
    tx.popup_menu(menu, "catalog-computer", |w: &mut Settings, picked, _| {
        if let Some(id) = picked {
            w.catalog_host = Some(id.to_string());
            w.sync_catalog();
        }
    });
}

/// "Connect to": the kind of connection the editor adds.
fn kind_menu(kind: crate::settings::Kind, tx: &mut Tx) {
    use crate::settings::Kind;
    let mut menu = PopupMenu::new();
    for k in Kind::ALL {
        menu = menu.item(PopupItem::new(k.title(), k.title()).checked(k == kind));
    }
    tx.popup_menu(menu, "connection-kind", |w: &mut Settings, picked, _| {
        if let (Some(e), Some(t)) = (w.editor.as_mut(), picked) {
            e.kind = Kind::ALL.into_iter().find(|k| k.title() == t).unwrap_or(Kind::Remote);
        }
    });
}

/// "Start a command with": the leader, Control–A to Control–Z.
fn leader_menu(leader: char, tx: &mut Tx) {
    let mut menu = PopupMenu::new();
    for c in 'a'..='z' {
        menu = menu
            .item(PopupItem::new(c.to_string(), format!("Control–{}", c.to_ascii_uppercase())).checked(c == leader));
    }
    tx.popup_menu(menu, "leader", |w: &mut Settings, picked, _| {
        if let Some(c) = picked.and_then(|s| s.chars().next()) {
            w.leader = c;
        }
    });
}
