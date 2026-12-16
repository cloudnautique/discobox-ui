//! Applying the actions the pages ask for, and the menus they open.

use super::build::reads_paused;
use super::*;

/// What a script may ask of the Settings pages with no area of their own (`SettingsAction::Page`):
/// the tab bar, Appearance, Notifications and Diagnostics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PageAction {
    Tab {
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
    CopyDiagnostics {},
    /// *Reveal diagnostics log*.
    RevealDiagnosticsLog {},
}

pub fn apply_page(w: &mut Settings, action: PageAction, tx: Option<&mut Tx>) {
    match action {
        PageAction::Tab { tab } => w.set_tab(tab),
        PageAction::SetTheme { theme } => w.patch(move |p| p.app_appearance = theme.into()),
        PageAction::SetPref { pref, on } => set(w, pref, on),
        PageAction::TestNotification {} => w.test_notification(),
        PageAction::RestoreNormalRefresh {} => w.restore_normal_refresh(),
        PageAction::CompactRailMenu {} => {
            if let Some(tx) = tx {
                compact_rail_menu(w.prefs.inspector_compact_rail, tx);
            }
        }
        PageAction::CopyDiagnostics {} => {
            if let Some(tx) = tx {
                tx.copy(crate::settings::diagnostics_text(w));
            }
        }
        PageAction::RevealDiagnosticsLog {} => crate::diag::reveal(),
    }
}

/// What a script may ask of Keybindings (`SettingsAction::Keybindings`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum KeybindingsAction {
    Save {},
    Restore {},
    /// Opens the leader key menu.
    LeaderMenu {},
}

pub fn apply_keybindings(w: &mut Settings, action: KeybindingsAction, tx: Option<&mut Tx>) {
    match action {
        // `save_keybindings` refuses drafts that are invalid or unchanged.
        KeybindingsAction::Save {} => w.save_keybindings(),
        KeybindingsAction::Restore {} => w.restore_default_keybindings(),
        KeybindingsAction::LeaderMenu {} => {
            if let Some(tx) = tx {
                leader_menu(w.leader, tx);
            }
        }
    }
}

/// What a script may ask of Connections and the connection editor (`SettingsAction::Connections`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ConnectionsAction {
    /// Selects a computer, by id.
    Select {
        id: String,
    },
    Add {},
    /// Opens the editor for the selected saved connection.
    Edit {},
    /// Asks to remove the selected saved connection (the Rust confirmation).
    Remove {},
    /// Show Boxes, Connect or Retry now, whichever the computer offers.
    Connect {
        id: String,
    },
    Disconnect {
        id: String,
    },
    // The editor sheet.
    KindMenu {},
    ToggleEnrollment {},
    ToggleAdvanced {},
    SetDirectOnly {
        on: bool,
    },
    ShowPeerId {},
    CopyPeerId {},
    CopyEnrollment {},
}

pub fn apply_connections(w: &mut Settings, action: ConnectionsAction, tx: Option<&mut Tx>) {
    match action {
        ConnectionsAction::Select { id } => {
            if w.hosts.iter().any(|h| h.id == id) {
                w.selected = Some(id);
            }
        }
        ConnectionsAction::Add {} => w.edit(None),
        ConnectionsAction::Edit {} => {
            if let Some(i) = w.selected_row().and_then(|h| h.saved) {
                w.edit(Some(i));
            }
        }
        // Opens the "Remove saved computer?" confirmation; nothing is removed until it's confirmed.
        ConnectionsAction::Remove {} => {
            if let Some(i) = w.selected_row().and_then(|h| h.saved) {
                w.removing = Some(i);
            }
        }
        ConnectionsAction::Connect { id } => {
            let action = w.hosts.iter().find(|h| h.id == id).map(|h| h.connection_action());
            if let Some((action, true)) = action {
                w.connect(&id, action);
            }
        }
        ConnectionsAction::Disconnect { id } => {
            if w.hosts.iter().any(|h| h.id == id && h.live) {
                w.disconnect(&id);
            }
        }
        ConnectionsAction::KindMenu {} => {
            if let (Some(e), Some(tx)) = (&w.editor, tx) {
                kind_menu(e.kind, tx);
            }
        }
        ConnectionsAction::ToggleEnrollment {} => {
            if let Some(e) = &mut w.editor {
                e.enrollment = !e.enrollment;
            }
        }
        ConnectionsAction::ToggleAdvanced {} => {
            if let Some(e) = &mut w.editor {
                e.advanced = !e.advanced;
            }
        }
        ConnectionsAction::SetDirectOnly { on } => {
            if let Some(e) = &mut w.editor {
                e.direct_only = on;
            }
        }
        ConnectionsAction::ShowPeerId {} => {
            if w.editor.as_ref().is_some_and(|e| !e.loading_identity) {
                w.load_identity();
            }
        }
        // These copy only what the editor shows: the peer ID once loaded, and its enrollment command.
        ConnectionsAction::CopyPeerId {} => {
            if let (Some(peer), Some(tx)) = (shown_peer(w), tx) {
                tx.copy(peer);
            }
        }
        ConnectionsAction::CopyEnrollment {} => {
            if let (Some(peer), Some(tx)) = (shown_peer(w), tx) {
                tx.copy(crate::settings::enrollment_command(&peer, &w.resolved_name()));
            }
        }
    }
}

fn shown_peer(w: &Settings) -> Option<String> {
    w.editor.as_ref().and_then(|e| e.peer_id.clone())
}

/// What a script may ask of Harnesses, Credentials and the credential sheet
/// (`SettingsAction::Catalog`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum CatalogAction {
    ComputerMenu {},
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
        mode: CredentialMode,
    },
    Refresh {},
    // The credential sheet.
    EditRoutes {},
    ToggleExpiry {},
}

pub fn apply_catalog(w: &mut Settings, action: CatalogAction, tx: Option<&mut Tx>) {
    match action {
        CatalogAction::ComputerMenu {} => {
            if let Some(tx) = tx {
                catalog_computer_menu(w, tx);
            }
        }
        // `make_default_harness` refuses a harness that is already the default, unknown, or
        // needs setup, and the request waits while the catalog is busy.
        CatalogAction::MakeDefaultHarness { id } => {
            if !w.catalog.busy {
                w.make_default_harness(id);
            }
        }
        CatalogAction::ManageHarness { id } => {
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
        CatalogAction::OpenCredential { id, mode } => {
            if w.catalog.busy {
                return;
            }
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
        CatalogAction::Refresh {} => {
            if !w.catalog.busy {
                w.refresh_catalog();
            }
        }
        // `edit_credential_routes` also refuses routes it can't edit, and a busy sheet.
        CatalogAction::EditRoutes {} => {
            if w.credentials.editor.as_ref().is_some_and(|e| e.mode == crate::credentials::Mode::Details) {
                w.edit_credential_routes();
            }
        }
        CatalogAction::ToggleExpiry {} => {
            if let Some(e) =
                w.credentials.editor.as_mut().filter(|e| e.mode == crate::credentials::Mode::Rotate && !e.busy)
            {
                e.expires = !e.expires;
            }
        }
    }
}

fn set(w: &mut Settings, pref: Pref, on: bool) {
    match pref {
        Pref::ConfirmShellClose => w.patch(move |p| p.confirm_shell_close = on),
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
