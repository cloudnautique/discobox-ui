//! Settings operations for the selected computer's shared credentials.

mod routes;
pub use routes::{display_routes, parse_routes};

use crate::settings::{Msg, Settings};
use crate::settings_catalog::Scope;
use rune::TextEdit;
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Details,
    EditRoutes,
    ReviewLimits,
    Rotate,
    Delete,
    Rotated,
}

pub struct Editor {
    scope: Scope,
    id: String,
    pub name: String,
    pub mode: Mode,
    pub busy: bool,
    pub error: Option<String>,
    pub original: Value,
    pub routes: TextEdit,
    pub route_draft: TextEdit,
    pub routes_valid: bool,
    pub host: TextEdit,
    pub limit: TextEdit,
    pub token: TextEdit,
    pub expires: bool,
    pub expiry: TextEdit,
    pub review: Option<Value>,
}

/// What the credential sheet asked the computer to do.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    CredentialDetails,
    UpdateSecretLimits,
    RotateToken,
    DeleteSecret,
}

pub struct Reply {
    serial: u64,
    operation: Operation,
    result: Result<Value, String>,
}

#[derive(Default)]
pub struct Panel {
    pub editor: Option<Editor>,
    serial: u64,
}

pub fn limit_field(value: &Value) -> Option<&'static str> {
    ["maxBindingTTLSeconds", "maxGrantTTLSeconds"].into_iter().find(|name| value[name].is_u64())
}

pub fn expiry(text: &str) -> Result<String, String> {
    let expires = OffsetDateTime::parse(text.trim(), &Rfc3339)
        .map_err(|_| "Enter a valid expiry with its time zone.".to_string())?;
    if expires <= OffsetDateTime::now_utc() {
        return Err("The replacement token expiry must be in the future.".into());
    }
    expires.format(&Rfc3339).map_err(|_| "Enter a valid expiry.".into())
}

impl Editor {
    fn new(scope: Scope, id: String, name: String, mode: Mode) -> Editor {
        let default_expiry = (OffsetDateTime::now_utc() + time::Duration::days(1)).format(&Rfc3339).unwrap_or_default();
        let mut token = TextEdit::default();
        token.set_secure(true);
        Editor {
            scope,
            id,
            name,
            mode,
            busy: false,
            error: None,
            original: Value::Null,
            routes: TextEdit::default(),
            route_draft: TextEdit::default(),
            routes_valid: false,
            host: TextEdit::default(),
            limit: TextEdit::default(),
            token,
            expires: false,
            expiry: TextEdit::new(default_expiry),
            review: None,
        }
    }

    pub fn legacy(&self) -> bool {
        limit_field(&self.original) == Some("maxGrantTTLSeconds")
    }

    pub fn changes(&self) -> Result<Option<Value>, String> {
        let field = limit_field(&self.original).ok_or("This server does not report editable lifetime limits.")?;
        let mut changes = json!({});
        let ttl = self
            .limit
            .text
            .trim()
            .parse::<i64>()
            .ok()
            .filter(|ttl| *ttl >= 0)
            .ok_or("Enter a whole number of seconds, zero or greater.")?;
        if ttl as u64 != self.original[field].as_u64().unwrap_or_default() {
            changes[field] = json!(ttl);
        }
        if self.legacy() {
            let original = self.original["host"].as_str().unwrap_or("").trim();
            if self.host.text.trim() != original {
                changes["host"] = json!(self.host.text.trim());
                changes[field] = json!(ttl);
            }
        } else if self.routes_valid {
            let old = display_routes(&self.original["routes"])?;
            if old != self.routes.text {
                changes["routes"] = parse_routes(&self.routes.text)?;
            }
        }
        Ok((changes != json!({})).then_some(changes))
    }

    fn load(&mut self, metadata: Value) {
        self.name = metadata["name"].as_str().unwrap_or(&self.name).into();
        self.limit = TextEdit::new(
            limit_field(&metadata).and_then(|f| metadata[f].as_u64()).map_or_else(String::new, |n| n.to_string()),
        );
        self.host = TextEdit::new(metadata["host"].as_str().unwrap_or(""));
        let formatted = display_routes(&metadata["routes"]);
        self.routes_valid = formatted.is_ok();
        self.routes = TextEdit::new(formatted.unwrap_or_default());
        self.original = metadata;
    }
}

impl Settings {
    pub fn open_credential(&mut self, id: String, name: String, mode: Mode) {
        let Some(scope) = self.catalog_project().map(|project| project.scope.clone()) else { return };
        self.credentials.serial += 1;
        self.credentials.editor = Some(Editor::new(scope, id, name, mode));
        if mode == Mode::Details {
            self.credential_job(Operation::CredentialDetails, None);
        }
    }

    pub fn close_credential(&mut self) {
        if self.credentials.editor.as_ref().is_some_and(|editor| editor.busy) {
            return;
        }
        self.reset_credential();
    }

    pub fn reset_credential(&mut self) {
        self.credentials.serial += 1;
        if let Some(editor) = &mut self.credentials.editor {
            editor.token.replace_text("");
        }
        self.credentials.editor = None;
    }

    pub fn edit_credential_routes(&mut self) {
        if let Some(e) = self.credentials.editor.as_mut().filter(|e| e.routes_valid && !e.busy) {
            e.route_draft = TextEdit::new(&e.routes.text);
            e.mode = Mode::EditRoutes;
        }
    }

    pub fn apply_credential_routes(&mut self) {
        let Some(e) = self.credentials.editor.as_mut() else { return };
        match parse_routes(&e.route_draft.text).and_then(|v| display_routes(&v)) {
            Ok(text) => {
                e.routes = TextEdit::new(text);
                e.mode = Mode::Details;
                e.error = None;
            }
            Err(error) => e.error = Some(error),
        }
    }

    pub fn review_credential_limits(&mut self) {
        let Some(e) = self.credentials.editor.as_mut() else { return };
        if let Ok(Some(changes)) = e.changes() {
            e.review = Some(changes);
            e.mode = Mode::ReviewLimits;
        }
    }

    pub fn save_credential_limits(&mut self) {
        let Some(e) = self.credentials.editor.as_ref().filter(|e| e.mode == Mode::ReviewLimits) else { return };
        let Some(changes) = &e.review else { return };
        self.credential_job(Operation::UpdateSecretLimits, Some(json!({"expectedSecret":e.original,"limits":changes})));
    }

    pub fn rotate_credential(&mut self) {
        let Some(e) = self.credentials.editor.as_mut().filter(|e| e.mode == Mode::Rotate && !e.busy) else { return };
        if e.token.text.trim().is_empty() || e.token.text.len() > 65536 {
            e.error = Some("Enter a replacement token of at most 64 KiB.".into());
            return;
        }
        let mut body = json!({});
        if e.expires {
            match expiry(&e.expiry.text) {
                Ok(expiry) => body["expiresAt"] = json!(expiry),
                Err(error) => {
                    e.error = Some(error);
                    return;
                }
            }
        }
        let value = Zeroizing::new(std::mem::take(&mut e.token.text));
        e.token.replace_text("");
        self.credential_request(Operation::RotateToken, Some(body), Some(value));
    }

    pub fn delete_credential(&mut self) {
        if self.credentials.editor.as_ref().is_some_and(|e| e.mode == Mode::Delete) {
            self.credential_job(Operation::DeleteSecret, None);
        }
    }

    fn credential_job(&mut self, operation: Operation, payload: Option<Value>) {
        self.credential_request(operation, payload, None);
    }

    fn credential_request(&mut self, operation: Operation, payload: Option<Value>, value: Option<Zeroizing<String>>) {
        let Some(e) = self.credentials.editor.as_ref().filter(|e| !e.busy) else { return };
        let Some(project) = self.catalog_project().filter(|p| p.scope == e.scope).cloned() else { return };
        let id = e.id.clone();
        let serial = self.credentials.serial;
        let e = self.credentials.editor.as_mut().unwrap();
        e.error = None;
        e.busy = true;
        let api = project.api();
        self.jobs.spawn(move || {
            let secrets = api.secrets();
            let result = match operation {
                Operation::CredentialDetails => secrets.details(&id),
                Operation::UpdateSecretLimits => secrets.update_limits(&id, payload.unwrap_or_default()),
                Operation::RotateToken => match value {
                    Some(value) => secrets.rotate(&id, payload.unwrap_or_default(), value).map(|()| json!({})),
                    None => Ok(json!({})),
                },
                Operation::DeleteSecret => secrets.delete(&id).map(|()| json!({})),
            }
            .map_err(|e| e.message().to_owned());
            Msg::Credential(Reply { serial, operation, result })
        });
    }

    pub fn apply_credential(&mut self, reply: Reply) {
        if self.credentials.serial != reply.serial {
            return;
        }
        let Some(e) = self.credentials.editor.as_mut() else { return };
        e.busy = false;
        match reply.result {
            Ok(metadata) => match reply.operation {
                Operation::CredentialDetails => e.load(metadata),
                Operation::UpdateSecretLimits => {
                    e.load(metadata);
                    e.mode = Mode::Details;
                    e.review = None;
                    self.refresh_catalog();
                }
                Operation::DeleteSecret => {
                    self.reset_credential();
                    self.refresh_catalog();
                }
                Operation::RotateToken => {
                    e.mode = Mode::Rotated;
                    self.refresh_catalog();
                }
            },
            Err(error) => {
                e.mode = if e.mode == Mode::ReviewLimits { Mode::Details } else { e.mode };
                e.error = Some(error);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::State;
    use crate::settings::Tab;

    #[test]
    fn credential_limits_and_rotation_run_against_demo_metadata() {
        let mut state = State::new(vec![crate::hosts::demo()], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..4 {
            state.tick(0.0);
        }

        let mut settings = Settings::new(Default::default());
        settings.jobs.set_inline(true);
        settings.tab = Tab::Credentials;
        settings.load(state.settings_snapshot());
        settings.sync_catalog();
        settings.tick();
        settings.open_credential("demo-token".into(), "GitHub token".into(), Mode::Details);
        settings.tick();
        let editor = settings.credentials.editor.as_mut().unwrap();
        assert_eq!(editor.limit.text, "28800");
        editor.limit.replace_text("7200");
        settings.review_credential_limits();
        settings.save_credential_limits();
        settings.tick();
        assert_eq!(settings.credentials.editor.as_ref().unwrap().limit.text, "7200");

        settings.open_credential("demo-token".into(), "GitHub token".into(), Mode::Rotate);
        settings.credentials.editor.as_mut().unwrap().token.replace_text("synthetic-demo-token");
        settings.rotate_credential();
        assert!(settings.credentials.editor.as_ref().unwrap().token.text.is_empty());
        settings.tick();
        assert!(settings.credentials.editor.as_ref().unwrap().mode == Mode::Rotated);
        assert!(expiry("2000-01-01T00:00:00Z").is_err());
    }
}
