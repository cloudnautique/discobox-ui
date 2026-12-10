use crate::client::{ClientError, Operation, Request, decode};
use crate::model::SandboxList;
use crate::settings::{Msg, Settings};
use crate::settings_catalog::{Catalog, Scope};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Default)]
pub struct Panel {
    serial: u64,
    pub current: Option<Manager>,
}

pub struct Manager {
    scope: Scope,
    pub id: String,
    pub name: String,
    pub computer: String,
    pub endpoint: String,
    pub source: Option<String>,
    pub sources: Vec<(String, String)>,
    pub details: Value,
    pub preview: Option<Value>,
    pub receipt: Option<Value>,
    pub expanded: Option<String>,
    pub reviewed: bool,
    pub confirm_discard: bool,
    pub busy: bool,
    pub error: Option<String>,
}

pub struct Reply {
    serial: u64,
    op: Operation,
    result: Result<Value, ClientError>,
}

impl Manager {
    pub fn project(&self) -> &str {
        &self.scope.project
    }

    pub fn changes(&self) -> &Value {
        self.preview.as_ref().map_or(&Value::Null, |p| &p["changes"])
    }

    pub fn legacy(&self) -> bool {
        self.details["harness"]["configured"].as_bool().is_some()
    }

    pub fn can_save(&self) -> bool {
        saveable(self.changes())
    }

    pub fn can_discard(&self) -> bool {
        self.changes()["state"] == "pending" && candidate(self.changes()).is_some()
    }
}

pub(crate) fn candidate(preview: &Value) -> Option<&str> {
    preview["candidateId"].as_str().filter(|id| !id.is_empty())
}

pub(crate) fn saveable(preview: &Value) -> bool {
    candidate(preview).is_some()
        && (preview["state"] == "saved-handoff-pending"
            || preview["state"] == "pending"
                && ["files", "credentials"]
                    .iter()
                    .any(|field| preview[field].as_array().is_some_and(|v| !v.is_empty())))
}

/// The preview's hash, independent of the order its fields arrived in.
pub fn fingerprint(preview: &Value) -> String {
    format!("{:x}", Sha256::digest(crate::client::canonical_json(preview)))
}

pub fn candidate_action<'a>(request: &Request, preview: &'a Value) -> Result<(&'static str, &'a str), ClientError> {
    let input = request.payload.as_ref().unwrap_or(&Value::Null);
    let reviewed = candidate(preview)
        .filter(|id| input["candidateId"].as_str() == Some(*id) && input["fingerprint"] == fingerprint(preview))
        .ok_or_else(|| {
            ClientError::new("The harness candidate changed. Review its current preview before continuing.")
        })?;
    match request.operation {
        Operation::SaveHarnessChanges if saveable(preview) => Ok(("save", reviewed)),
        Operation::DiscardHarnessChanges if preview["state"] == "pending" => Ok(("discard", reviewed)),
        _ => Err(ClientError::new("This candidate is no longer available for that action.")),
    }
}

impl Settings {
    pub fn manage_catalog_harness(&self, id: String, name: String) {
        let Some(host) = self.catalog_host.clone() else { return };
        let snapshot = crate::settings::Snapshot {
            prefs: self.prefs.clone(),
            hosts: self.hosts.clone(),
            legacy_identity_used: self.legacy_identity_used,
            active_host: Some(host.clone()),
        };
        crate::settings::open_harness_window(snapshot, host, id, name, None);
    }

    pub fn new_box_for_managed_harness(&self) {
        if let Some(m) = &self.harness_manager.current
            && self.harness_current()
            && self.catalog_project().is_some_and(|project| project.client.is_demo())
        {
            crate::settings::new_box_for_harness(m.scope.host.clone(), m.id.clone());
        }
    }

    pub fn open_harness(&mut self, id: String, name: String, source: Option<String>) {
        let Some(project) = self.catalog_project() else { return };
        let Some(row) = self.catalog_row() else { return };
        if self.harness_manager.current.as_ref().is_some_and(|m| m.busy) {
            return;
        }
        self.harness_manager.current = Some(Manager {
            scope: project.scope.clone(),
            id,
            name,
            computer: row.name.clone(),
            endpoint: row.address.clone(),
            source,
            sources: Vec::new(),
            details: Value::Null,
            preview: None,
            receipt: None,
            expanded: None,
            reviewed: false,
            confirm_discard: false,
            busy: false,
            error: None,
        });
        self.load_harness();
    }

    pub fn harness_current(&self) -> bool {
        self.harness_manager
            .current
            .as_ref()
            .zip(self.catalog_project())
            .is_some_and(|(m, project)| m.scope == project.scope)
    }

    pub fn load_harness(&mut self) {
        self.harness_job(Operation::HarnessDetails, None);
    }

    pub fn choose_harness_source(&mut self, id: String) {
        let Some(m) = self.harness_manager.current.as_mut().filter(|m| !m.busy) else { return };
        m.source = Some(id);
        m.preview = None;
        m.receipt = None;
        m.reviewed = false;
        m.confirm_discard = false;
        m.expanded = None;
    }

    pub fn review_harness(&mut self) {
        if let Some(m) = self.harness_manager.current.as_mut().filter(|m| m.source.is_some() && !m.busy && !m.legacy())
        {
            m.preview = None;
            m.reviewed = false;
            m.confirm_discard = false;
            m.expanded = None;
            self.harness_job(Operation::HarnessChanges, None);
        }
    }

    pub fn close_harness(&mut self) {
        let Some(m) = self.harness_manager.current.as_mut().filter(|m| !m.busy) else { return };
        if m.confirm_discard {
            m.confirm_discard = false;
        } else if m.preview.take().is_some() {
            m.reviewed = false;
            m.expanded = None;
        } else {
            self.harness_manager.current = None;
            if self.is_harness_window {
                crate::settings::hide_harness_window();
            }
        }
    }

    pub fn commit_harness(&mut self, discard: bool) {
        let Some(m) = self.harness_manager.current.as_mut().filter(|m| !m.busy) else { return };
        if (discard && !(m.confirm_discard && m.can_discard())) || (!discard && !(m.reviewed && m.can_save())) {
            return;
        }
        let Some(preview) = m.preview.as_ref() else { return };
        let payload = json!({"candidateId":preview["changes"]["candidateId"],"fingerprint":preview["fingerprint"]});
        m.reviewed = false;
        m.confirm_discard = false;
        self.harness_job(
            if discard { Operation::DiscardHarnessChanges } else { Operation::SaveHarnessChanges },
            Some(payload),
        );
    }

    pub fn toggle_harness_manager_default(&mut self) {
        let Some(m) = self.harness_manager.current.as_ref().filter(|m| !m.legacy() && !m.busy && !m.details.is_null())
        else {
            return;
        };
        if !self.harness_current() {
            return;
        }
        let key = crate::prefs::HarnessLaunchDefaults::key(&m.endpoint, &m.scope.project, &m.id);
        let enabled = !self.prefs.harness_launch_defaults.enabled(&key);
        self.patch(move |prefs| prefs.harness_launch_defaults.set(key.clone(), enabled));
    }

    pub fn harness_default_enabled(&self) -> bool {
        self.harness_manager.current.as_ref().is_some_and(|m| {
            self.prefs.harness_launch_defaults.enabled(&crate::prefs::HarnessLaunchDefaults::key(
                &m.endpoint,
                &m.scope.project,
                &m.id,
            ))
        })
    }

    pub fn open_harness_source(&mut self) {
        if !self.harness_current() {
            return;
        }
        if let Some(m) = &self.harness_manager.current
            && let Some(id) = &m.source
        {
            let target = crate::app::BoxRef::new(&m.scope.host, id);
            crate::settings::open_harness_box(target);
        }
    }

    fn harness_job(&mut self, op: Operation, payload: Option<Value>) {
        if !self.harness_current() {
            return;
        }
        let project = self.catalog_project().unwrap().clone();
        let Some(m) = self.harness_manager.current.as_mut().filter(|m| !m.busy) else { return };
        let mut req = Request::new(op).project(project.scope.project.clone());
        req.harness_id = Some(m.id.clone());
        req.sandbox_id = m.source.clone();
        req.payload = payload;
        m.busy = true;
        m.error = None;
        self.harness_manager.serial += 1;
        let serial = self.harness_manager.serial;
        self.jobs.spawn(move || {
            let result = (|| {
                let mut value: Value = decode(op, &project.client.perform(&req)?)?;
                if op == Operation::HarnessDetails {
                    let boxes = Request::new(Operation::Sandboxes).project(project.scope.project);
                    let rows: SandboxList = decode(boxes.operation, &project.client.perform(&boxes)?)?;
                    let mut sources: Vec<_> = rows
                        .sandboxes
                        .into_iter()
                        .filter(|b| {
                            b.is_running()
                                && !b.is_archived()
                                && b.config.harness_config_id.as_ref() == req.harness_id.as_ref()
                        })
                        .map(|b| (b.id.clone(), b.title().to_owned()))
                        .collect();
                    sources.sort_by(|a, b| a.1.cmp(&b.1));
                    value["sources"] = json!(sources);
                }
                Ok(value)
            })();
            Msg::HarnessManagement(Reply { serial, op, result })
        });
    }

    pub fn apply_harness(&mut self, reply: Reply) {
        if reply.serial != self.harness_manager.serial {
            return;
        }
        let current = self.harness_current();
        let Some(m) = &mut self.harness_manager.current else { return };
        m.busy = false;
        if !current {
            m.error = Some("The computer or project changed. Reopen this harness to continue.".into());
            return;
        }
        match reply.result {
            Ok(value) if reply.op == Operation::HarnessDetails => {
                m.sources = serde_json::from_value(value["sources"].clone()).unwrap_or_default();
                m.source = m.source.take().filter(|id| m.sources.iter().any(|b| &b.0 == id));
                if let Some(name) = value["harness"]["name"].as_str().filter(|name| !name.is_empty()) {
                    m.name = name.to_owned();
                }
                m.details = value;
            }
            Ok(value) if reply.op == Operation::HarnessChanges => {
                m.preview = Some(value);
            }
            Ok(value) => {
                m.receipt = Some(value.clone());
                m.preview = None;
                m.expanded = None;
                self.load_harness();
            }
            Err(error) => {
                if matches!(reply.op, Operation::SaveHarnessChanges | Operation::DiscardHarnessChanges) {
                    m.preview = None;
                }
                m.error = Some(error.message);
            }
        }
    }

    pub fn harness_is_default(&self) -> bool {
        matches!((&self.harness_manager.current, &self.catalog.data),
            (Some(m), Catalog::Harnesses { default: Some(current), .. }) if &m.id == current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fingerprint_ignores_field_order() {
        let a: Value =
            serde_json::from_str(r#"{"candidateId":"c","state":"pending","files":[{"path":"a","op":"write"}]}"#)
                .unwrap();
        let b: Value =
            serde_json::from_str(r#"{"files":[{"op":"write","path":"a"}],"state":"pending","candidateId":"c"}"#)
                .unwrap();
        assert_eq!(fingerprint(&a), fingerprint(&b));
        let c: Value =
            serde_json::from_str(r#"{"candidateId":"c","state":"pending","files":[{"path":"b","op":"write"}]}"#)
                .unwrap();
        assert_ne!(fingerprint(&a), fingerprint(&c));
    }

    #[test]
    fn demo_save_updates_the_files_and_default_is_scoped_to_the_fixture() {
        let mut app = crate::app::State::new(vec![crate::hosts::demo()], Default::default());
        app.jobs.set_inline(true);
        app.connect_all();
        for _ in 0..4 {
            app.tick(0.0);
        }
        let mut settings = Settings::new(Default::default());
        settings.jobs.set_inline(true);
        settings.load(app.settings_snapshot());
        settings.set_tab(crate::settings::Tab::Harnesses);
        settings.tick();
        settings.open_harness("demo-harness".into(), "Demo agent".into(), Some("demo-ui".into()));
        settings.tick();
        settings.review_harness();
        settings.tick();
        assert!(settings.harness_manager.current.as_ref().unwrap().can_save());
        settings.harness_manager.current.as_mut().unwrap().reviewed = true;
        settings.commit_harness(false);
        settings.tick();
        settings.tick();
        let m = settings.harness_manager.current.as_ref().unwrap();
        assert_eq!(m.receipt.as_ref().unwrap()["state"], "saved");
        assert_eq!(m.details["harness"]["configuredFiles"][0]["content"], r#"{"theme":"dark"}"#);
        settings.make_default_harness("demo-review".into());
        settings.tick();
        assert!(!settings.harness_is_default());
        settings.toggle_harness_manager_default();
        app.prefs = settings.prefs.clone();
        app.open_new_box();
        app.tick(0.0);
        let draft = app.new_box.as_mut().unwrap();
        draft.harness = "demo-harness".into();
        assert!(app.new_box.as_ref().unwrap().manager(&app));
        app.new_box.as_mut().unwrap().harness = "demo-review".into();
        assert!(!app.new_box.as_ref().unwrap().manager(&app));
    }

    #[test]
    fn writes_require_the_same_reviewed_candidate_and_revision() {
        let mut current =
            json!({"candidateId":"candidate","state":"pending","files":[{"path":"config"}],"configRevision":2});
        let mut request = Request::new(Operation::SaveHarnessChanges);
        request.payload = Some(json!({"candidateId":"candidate","fingerprint":fingerprint(&current)}));
        assert_eq!(candidate_action(&request, &current).unwrap(), ("save", "candidate"));
        current["configRevision"] = json!(3);
        assert!(candidate_action(&request, &current).is_err());
    }
}
