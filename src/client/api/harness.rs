use super::{ApiClient, Call, get, get_with_legacy, valid_id};
use crate::client::candidate::candidate_action;
use crate::client::{ClientError, Operation, Request, Result, decode};
use crate::harness_management::fingerprint;
use crate::model::Sandbox;
use serde_json::{Value, json};

impl ApiClient {
    pub(super) fn harness(&self, req: &Request) -> Result<Vec<u8>> {
        let project = valid_id(req.project_id.as_deref(), "project")?;
        let harness = valid_id(req.harness_id.as_deref(), "harness")?;
        let base = format!("/projects/{project}");
        let read = |path| self.call(get(path)).and_then(|bytes| decode::<Value>(req.operation, &bytes));
        if req.operation == Operation::HarnessDetails {
            let config = read(format!("{base}/harness-configs/{harness}"))?;
            let query = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("targetKind", "harnessConfig")
                .append_pair("target", &harness)
                .finish();
            let (bindings, notice) = match read(format!("{base}/bound-secrets?{query}")) {
                Ok(data) => (data["boundSecrets"].clone(), ""),
                Err(e) if e.http_status == Some(404) => {
                    (Value::Null, "This server does not report resolved harness bindings.")
                }
                Err(e) => return Err(e),
            };
            let secrets = read(format!("{base}/secrets"))?;
            // The server's record of secrets it refused or failed to refresh (`list-secret-rejections`)
            // is evidence a saved login no longer works. A server that doesn't offer it, or a sign-in
            // that can't read it, says nothing either way.
            let rejections =
                read(format!("{base}/secret-rejections")).map(|data| rejection_records(&data)).unwrap_or(Value::Null);
            return encode(json!({
                "harness": config, "bindings":bindings, "secrets":secrets["secrets"], "notice":notice,
                "rejections": rejections
            }));
        }

        let sandbox = valid_id(req.sandbox_id.as_deref(), "box")?;
        let owner: Sandbox = decode(req.operation, &self.call(get(format!("{base}/sandboxes/{sandbox}")))?)?;
        if owner.config.harness_config_id.as_deref() != Some(&harness) || !owner.is_running() {
            return Err(ClientError::new("Choose a running task using this harness."));
        }
        let path = format!("{base}/sandboxes/{sandbox}/harness-config-changes");
        let preview =
            match self.call(get_with_legacy(path.clone())).and_then(|bytes| decode::<Value>(req.operation, &bytes)) {
                Ok(preview) => preview,
                Err(e) if e.http_status == Some(404) && req.operation == Operation::HarnessChanges => {
                    return encode(json!({"changes":{"state":"unsupported"}}));
                }
                Err(e) => return Err(e),
            };
        let transient = matches!(preview["state"].as_str(), Some("unsupported" | "initializing" | "unavailable"))
            && preview["candidateId"].as_str().unwrap_or_default().is_empty()
            && ["files", "credentials"].iter().all(|key| preview[key].as_array().is_none_or(Vec::is_empty));
        if preview["harnessConfigId"] != harness
            && !(preview["harnessConfigId"].as_str().unwrap_or_default().is_empty() && transient)
        {
            return Err(ClientError::new("This task’s harness changed. Choose a source again."));
        }
        if req.operation == Operation::HarnessChanges {
            return encode(json!({"fingerprint": fingerprint(&preview), "changes": preview}));
        }
        let (action, candidate) = candidate_action(req, &preview)?;
        let body = serde_json::to_vec(&json!({"candidateId":candidate})).expect("JSON");
        self.call(Call { method: "POST", body: Some(body), ..get_with_legacy(format!("{path}/{action}")) }).map_err(
            |_| ClientError::new(format!("The {action} result could not be confirmed. Review again before retrying.")),
        )
    }
}

fn encode(value: Value) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&value).expect("JSON"))
}

/// `ListSecretRejectionsBody`: `{"secretRejections": [SecretRejection]}`.
pub(crate) fn rejection_records(body: &Value) -> Value {
    body["secretRejections"].clone()
}
