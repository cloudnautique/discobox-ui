//! Building the window's model from its state.

use super::*;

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
                .filter(|c| {
                    // Whatever the GitHub section doesn't list is listed here.
                    let secret = serde_json::json!({"name": c.name, "routes": c.routes});
                    !crate::features::github::accounts::is_github_account(&secret)
                })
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
        github: (w.tab == Tab::Credentials).then(|| crate::ui::psycho::github::model(w, true)),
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
        w.github_form.existing_org.hash(&mut h);
        let edit = &w.catalog.search;
        (&edit.text, edit.anchor, edit.focus, edit.focused).hash(&mut h);
        for edit in [&w.github_form.token, &w.github_form.scope] {
            (edit.text.len(), edit.anchor, edit.focus, edit.focused).hash(&mut h);
        }
        for edit in [
            &w.github_form.app_name,
            &w.github_form.app_owner,
            &w.github_form.existing_url,
            &w.github_form.existing_id,
            &w.github_form.existing_owner,
        ] {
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
pub(super) fn reads_paused(w: &Settings) -> bool {
    w.prefs.discobox_refresh_policy.manual || w.launch_guest_reads_disabled
}
