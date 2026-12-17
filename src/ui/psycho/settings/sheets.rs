//! The sheets over the Settings window: remove, connection editor, credential.

use super::*;

/// A sheet over the Settings window, drawn by `psycho/settings/sheets.tsx`. Its frame and its
/// default button stay Rust.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
pub struct Change {
    pub from: String,
    pub to: String,
}

/// The credential sheet's body. Its fields are the slots `credential-host`, `credential-limit`,
/// `credential-route-draft`, `credential-token` (secure) and `credential-expiry`; the title and
/// every footer button (Save, Confirm save, Rotate token, Delete, …) stay Rust.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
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
