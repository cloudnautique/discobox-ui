//! Applying the actions the pages ask for, and the menus they open.

use super::build::reads_paused;
use super::*;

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
        | Action::IdentityUseExisting {}
        | Action::IdentityAddExisting {}
        | Action::IdentityToggleExistingOrg {}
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
        | Action::IdentityRemove { .. } => crate::ui::psycho::github::apply(w, action),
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
        | Action::ToggleHarnessReviewed {} => crate::ui::psycho::harness::apply(w, action, tx),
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
