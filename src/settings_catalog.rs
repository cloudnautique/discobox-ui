//! Harness and credential metadata for the computer selected in Settings.

use crate::client::{Operation, Request, SharedClient, decode};
use crate::settings::{Msg, Settings, Tab};
use rune::TextEdit;
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub host: String,
    pub generation: u64,
    pub project: String,
}

#[derive(Clone)]
pub struct Project {
    pub scope: Scope,
    pub client: SharedClient,
}

impl Project {
    /// What this project's computer can be asked.
    pub fn api(&self) -> crate::api::Api {
        crate::api::Api::new(self.client.clone(), self.scope.project.clone())
    }
}

impl std::fmt::Debug for Project {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.scope.fmt(f)
    }
}

impl PartialEq for Project {
    fn eq(&self, other: &Self) -> bool {
        self.scope == other.scope
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Harness {
    pub id: String,
    pub name: String,
    pub configured: Option<bool>,
}

impl Harness {
    pub fn status(&self) -> &'static str {
        match self.configured {
            Some(true) => "Configured",
            Some(false) => "Needs setup",
            None => "Sign in inside a box · review changes to share",
        }
    }
}

#[derive(Deserialize)]
pub struct Credential {
    pub id: String,
    pub name: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub host: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HarnessList {
    harness_configs: Option<Vec<Harness>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProjectMetadata {
    id: Option<String>,
    default_harness_config_id: Option<String>,
}

#[derive(Deserialize)]
struct CredentialList {
    secrets: Option<Vec<Credential>>,
}

#[derive(Default)]
pub enum Catalog {
    #[default]
    Empty,
    Harnesses {
        rows: Vec<Harness>,
        default: Option<String>,
    },
    Credentials(Vec<Credential>),
}

pub struct Reply {
    serial: u64,
    result: Result<Catalog, String>,
}

#[derive(Default)]
pub struct Panel {
    pub data: Catalog,
    pub error: Option<String>,
    pub busy: bool,
    pub search: TextEdit,
    key: Option<(Tab, Scope)>,
    serial: u64,
}

impl Panel {
    pub fn matches<'a>(&self, rows: &'a [Credential]) -> Vec<&'a Credential> {
        let query = self.search.text.to_lowercase();
        let mut rows: Vec<_> = rows
            .iter()
            .filter(|row| [&row.name, &row.kind, &row.host].iter().any(|text| text.to_lowercase().contains(&query)))
            .collect();
        rows.sort_by_cached_key(|row| row.name.to_lowercase());
        rows
    }

    pub fn apply(&mut self, reply: Reply) {
        if self.serial != reply.serial {
            return;
        }
        self.busy = false;
        match reply.result {
            Ok(data) => self.data = data,
            Err(error) => self.error = Some(error),
        }
    }
}

impl Settings {
    pub fn sync_catalog(&mut self) {
        let key = self.catalog_project().map(|project| (self.tab, project.scope.clone()));
        if self.catalog.key == key {
            return;
        }
        self.reset_credential();
        self.catalog = Panel { key, serial: self.catalog.serial + 1, search: TextEdit::new(""), ..Panel::default() };
        self.refresh_catalog();
    }

    pub fn catalog_project(&self) -> Option<&Project> {
        if !matches!(self.tab, Tab::Harnesses | Tab::Credentials) {
            return None;
        }
        self.catalog_row()?.project.as_ref()
    }

    pub fn catalog_row(&self) -> Option<&crate::settings::HostRow> {
        let id = self.catalog_host.as_ref()?;
        self.hosts.iter().find(|row| &row.id == id)
    }

    pub fn refresh_catalog(&mut self) {
        self.show_github();
        self.request_catalog(None);
    }

    pub fn make_default_harness(&mut self, harness: String) {
        let Catalog::Harnesses { rows, default } = &self.catalog.data else { return };
        if default.as_deref() != Some(&harness)
            && rows.iter().any(|row| row.id == harness && row.configured != Some(false))
        {
            self.request_catalog(Some(harness));
        }
    }

    fn request_catalog(&mut self, default: Option<String>) {
        let Some(project) = self.catalog_project().cloned() else { return };
        if self.catalog.busy {
            return;
        }
        let tab = self.tab;
        self.catalog.busy = true;
        self.catalog.error = None;
        self.catalog.serial += 1;
        let serial = self.catalog.serial;
        self.jobs.spawn(move || {
            let result = read(&project, tab, default).map_err(|error| error.message);
            Msg::Catalog(Reply { serial, result })
        });
    }
}

fn read(project: &Project, tab: Tab, default: Option<String>) -> crate::client::Result<Catalog> {
    let request = |op| Request::new(op).project(&project.scope.project);
    match tab {
        Tab::Harnesses => {
            let load_default = if let Some(harness) = &default {
                let mut req = request(Operation::SetDefaultHarness);
                req.harness_id = Some(harness.clone());
                req
            } else {
                Request::new(Operation::DefaultProject)
            };
            let rows = project.client.perform(&request(Operation::Harnesses))?;
            let rows = decode::<HarnessList>(Operation::Harnesses, &rows)?.harness_configs.unwrap_or_default();
            let body = project.client.perform(&load_default)?;
            let response = decode::<ProjectMetadata>(load_default.operation, &body)?;
            let default = confirmed_default(&project.scope.project, default.as_deref(), response)?;
            Ok(Catalog::Harnesses { rows, default })
        }
        Tab::Credentials => {
            let body = project.client.perform(&request(Operation::Secrets))?;
            Ok(Catalog::Credentials(decode::<CredentialList>(Operation::Secrets, &body)?.secrets.unwrap_or_default()))
        }
        _ => Ok(Catalog::Empty),
    }
}

fn confirmed_default(
    project: &str,
    requested: Option<&str>,
    response: ProjectMetadata,
) -> crate::client::Result<Option<String>> {
    let same_project = response.id.as_deref() == Some(project);
    if let Some(harness) = requested {
        if !same_project || response.default_harness_config_id.as_deref() != Some(harness) {
            return Err(crate::client::ClientError::new(
                "The server did not confirm the default harness. Refresh before retrying.",
            ));
        }
    } else if !same_project {
        return Err(crate::client::ClientError::new("The default project changed. Reconnect before creating a box."));
    }
    Ok(response.default_harness_config_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Host, State};
    use crate::client::DemoClient;
    use std::sync::Arc;

    #[test]
    fn default_changes_require_the_server_to_confirm_project_and_harness() {
        let response = |project: &str, harness: &str| ProjectMetadata {
            id: Some(project.into()),
            default_harness_config_id: Some(harness.into()),
        };
        for wrong in [response("other", "h"), response("p", "other")] {
            assert_eq!(
                confirmed_default("p", Some("h"), wrong).unwrap_err().message,
                "The server did not confirm the default harness. Refresh before retrying."
            );
        }
        assert!(confirmed_default("p", None, response("other", "h")).is_err());
        assert_eq!(confirmed_default("p", Some("h"), response("p", "h")).unwrap().as_deref(), Some("h"));
    }

    #[test]
    fn reads_the_selected_catalog_and_ignores_a_previous_tab_reply() {
        let host = Host::new("demo", "Demo", "demo://", true, Arc::new(DemoClient::new(false)));
        let mut app = State::new(vec![host], Default::default());
        app.jobs.set_inline(true);
        app.connect_all();
        app.tick(0.0);
        app.tick(0.0);
        let mut settings = Settings::new(Default::default());
        settings.jobs.set_inline(true);
        settings.load(app.settings_snapshot());
        settings.set_tab(Tab::Harnesses);
        settings.tick();
        let Catalog::Harnesses { rows, default } = &settings.catalog.data else { panic!("expected harness catalog") };
        assert_eq!(rows[0].name, "Demo agent");
        assert_eq!(default.as_deref(), Some("demo-harness"));

        settings.refresh_catalog();
        settings.set_tab(Tab::Credentials);
        settings.tick();
        let Catalog::Credentials(rows) = &settings.catalog.data else { panic!("expected credentials") };
        settings.catalog.search.text = "GITHUB.COM".into();
        assert_eq!(settings.catalog.matches(rows)[0].name, "GitHub token");
        settings.catalog.search.text = "missing".into();
        assert!(settings.catalog.matches(rows).is_empty());
    }
}
