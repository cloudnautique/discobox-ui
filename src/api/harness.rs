//! Harness configurations, the project's default harness, and the changes a box proposes to a
//! harness's saved sign-in.

use super::{Api, Result};
use crate::client::{Operation, Request};
use crate::model::SandboxList;
use serde::Deserialize;
use serde_json::{Value, json};

/// What the server says about the project: which one it is, and which harness and pool new boxes use.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultProject {
    pub id: Option<String>,
    pub default_harness_config_id: Option<String>,
    pub default_pool_id: Option<String>,
}

/// A box's proposed change to a harness, and the hash the person's review is bound to.
pub struct Changes {
    pub fingerprint: String,
    pub changes: Value,
}

impl Changes {
    /// The two together, as the review sheet holds them.
    pub fn into_preview(self) -> Value {
        json!({"fingerprint": self.fingerprint, "changes": self.changes})
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rows<T> {
    harness_configs: Option<Vec<T>>,
}

impl Api {
    /// The project's harness configurations, each read as the caller's own row type.
    pub fn harnesses<T: serde::de::DeserializeOwned>(&self) -> Result<Vec<T>> {
        let rows: Rows<T> = self.fetch(self.request(Operation::Harnesses))?;
        Ok(rows.harness_configs.unwrap_or_default())
    }

    /// The server's default project (`GET /projects/default`), which names the default harness.
    /// It is asked without a project: it says which one is the default.
    pub fn default_project(&self) -> Result<DefaultProject> {
        self.fetch(Request::new(Operation::DefaultProject))
    }

    /// Makes `harness` the one new boxes use. The answer is the server's word for what is now set.
    pub fn set_default_harness(&self, harness: &str) -> Result<DefaultProject> {
        let mut request = self.request(Operation::SetDefaultHarness);
        request.harness_id = Some(harness.to_owned());
        self.fetch(request)
    }

    /// One harness's saved login, configuration and defaults, as the server reports them.
    pub fn harness_details(&self, harness: &str, box_id: Option<&str>) -> Result<Value> {
        self.fetch(self.harness_request(Operation::HarnessDetails, harness, box_id))
    }

    /// The running boxes that use `harness`, as (id, title), by title: where its changes can come from.
    pub fn harness_sources(&self, harness: &str) -> Result<Vec<(String, String)>> {
        let rows: SandboxList = self.fetch(self.request(Operation::Sandboxes))?;
        let mut sources: Vec<_> = rows
            .sandboxes
            .into_iter()
            .filter(|b| b.is_running() && !b.is_archived() && b.config.harness_config_id.as_deref() == Some(harness))
            .map(|b| (b.id.clone(), b.title().into_owned()))
            .collect();
        sources.sort_by(|a, b| a.1.cmp(&b.1));
        Ok(sources)
    }

    /// What `box_id` proposes to change about `harness`.
    pub fn harness_changes(&self, harness: &str, box_id: Option<&str>) -> Result<Changes> {
        let reply: Value = self.fetch(self.harness_request(Operation::HarnessChanges, harness, box_id))?;
        Ok(Changes {
            fingerprint: reply["fingerprint"].as_str().unwrap_or_default().to_owned(),
            changes: reply["changes"].clone(),
        })
    }

    /// Saves the change the person reviewed: the candidate and the fingerprint of what they saw.
    /// The answer is the server's receipt.
    pub fn save_harness_changes(
        &self,
        harness: &str,
        box_id: Option<&str>,
        candidate: &str,
        fingerprint: &str,
    ) -> Result<Value> {
        self.reviewed(Operation::SaveHarnessChanges, harness, box_id, candidate, fingerprint)
    }

    /// Throws away the change the person reviewed.
    pub fn discard_harness_changes(
        &self,
        harness: &str,
        box_id: Option<&str>,
        candidate: &str,
        fingerprint: &str,
    ) -> Result<Value> {
        self.reviewed(Operation::DiscardHarnessChanges, harness, box_id, candidate, fingerprint)
    }

    fn harness_request(&self, op: Operation, harness: &str, box_id: Option<&str>) -> Request {
        let mut request = self.request(op);
        request.harness_id = Some(harness.to_owned());
        request.sandbox_id = box_id.map(str::to_owned);
        request
    }

    fn reviewed(
        &self,
        op: Operation,
        harness: &str,
        box_id: Option<&str>,
        candidate: &str,
        fingerprint: &str,
    ) -> Result<Value> {
        let mut request = self.harness_request(op, harness, box_id);
        request.payload = Some(json!({"candidateId": candidate, "fingerprint": fingerprint}));
        self.fetch(request)
    }
}
