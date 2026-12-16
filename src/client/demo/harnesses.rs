//! The offline demo's harnesses and their saved changes.

use super::{DemoClient, Inner, ok};
use crate::client::{ClientError, Operation, Request, Result};
use serde_json::json;

impl DemoClient {
    pub(super) fn harnesses(inner: &mut Inner, request: &Request, sandbox: String) -> Result<Vec<u8>> {
        match request.operation {
            Operation::Harnesses => {
                // Each harness declares the variable it takes (`HarnessConfig.secrets`), which is what says it
                // needs a sign-in.
                let key = json!([{"name":"AGENT_TOKEN","required":true}]);
                let mut unavailable =
                    json!({"id":"demo-unconfigured","name":"Unavailable agent","configured":false,"secrets":key});
                if inner.signed_in.contains("demo-unconfigured") {
                    unavailable = json!({"id":"demo-unconfigured","name":"Unavailable agent","secrets":key});
                }
                ok(json!({"harnessConfigs":[
                    {"id":"demo-harness","name":"Demo agent","secrets":key},
                    {"id":"demo-review","name":"Review agent","secrets":key},
                    {"id":"demo-legacy","name":"Legacy agent","configured":true,"secrets":key},
                    unavailable
                ]}))
            }
            Operation::HarnessDetails => {
                let main = request.harness_id.as_deref() == Some("demo-harness");
                let saved = main && inner.harness_saved;
                let revision = if saved { 3 } else { 2 };
                let configured_files = if main {
                    json!([{"path":"~/.config/agent/settings.json","content":if saved { "{\"theme\":\"dark\"}" } else { "{}" }}])
                } else {
                    json!([])
                };
                let configured = match request.harness_id.as_deref() {
                    Some("demo-legacy") => Some(true),
                    Some("demo-unconfigured") if !inner.signed_in.contains("demo-unconfigured") => Some(false),
                    _ => None,
                };
                let name = match request.harness_id.as_deref() {
                    Some("demo-review") => "Review agent",
                    Some("demo-legacy") => "Legacy agent",
                    Some("demo-unconfigured") => "Unavailable agent",
                    _ => "Demo agent",
                };
                let bindings = match request.harness_id.as_deref() {
                    Some("demo-harness") => {
                        json!([{"bindingId":"login","secretId":"demo-login","secretName":"Agent subscription","envVar":"AGENT_TOKEN","use":true,"from":"harnessConfig"}])
                    }
                    Some(id) if inner.signed_in.contains(id) => {
                        json!([{"bindingId":"login","secretId":"demo-login","secretName":"Agent subscription","envVar":"AGENT_TOKEN","use":true,"from":"harnessConfig"}])
                    }
                    // Until it is signed in again, a saved login whose access token ran out: a secret existing isn't a sign-in.
                    Some("demo-review") => {
                        json!([{"bindingId":"login","secretId":"demo-login-expired","secretName":"Old subscription","envVar":"AGENT_TOKEN","use":true,"from":"harnessConfig"}])
                    }
                    Some("demo-legacy") => {
                        json!([{"bindingId":"key","secretId":"demo-key","secretName":"API key","envVar":"AGENT_API_KEY","use":true,"from":"harnessConfig"}])
                    }
                    _ => json!([]),
                };
                ok(
                    json!({"harness":{"id":request.harness_id,"name":name,"configured":configured,"revision":revision,"saveBack":{"version":1},"configuredFiles":configured_files},
                    "bindings":bindings,"secrets":[{"id":"demo-login","type":"oauth","name":"Agent subscription","oauth":{"accessTokenExpiresAt":(chrono::Utc::now().timestamp() + 3600) * 1000,"refreshable":true}},
                    {"id":"demo-login-expired","type":"oauth","name":"Old subscription","oauth":{"accessTokenExpiresAt":(chrono::Utc::now().timestamp() - 86400) * 1000,"refreshable":false}},
                    {"id":"demo-key","type":"token","name":"API key"}],"rejections":[]}),
                )
            }
            Operation::HarnessChanges | Operation::SaveHarnessChanges | Operation::DiscardHarnessChanges => {
                let owner = Self::all_boxes(inner).into_iter().any(|b| {
                    b["id"] == sandbox
                        && b["runtime"]["runtimeState"] == "running"
                        && b["config"]["harnessConfigId"].as_str() == request.harness_id.as_deref()
                });
                if !owner {
                    return Err(ClientError::new("Choose a running task using this harness."));
                }
                let mut state = inner.harness_candidates.get(&sandbox).cloned().unwrap_or_else(|| "pending".into());
                if sandbox.starts_with("demo-new-")
                    && request.operation == Operation::HarnessChanges
                    && state == "pending"
                {
                    // A box made for a sign-in has nothing to save until the person has signed in.
                    let reads = inner.change_reads.entry(sandbox.clone()).or_default();
                    *reads += 1;
                    if *reads < 3 {
                        state = "idle".into();
                    }
                }
                let preview = if state == "pending" {
                    json!({"candidateId":"demo-candidate","harnessConfigId":request.harness_id,"state":"pending",
                        "configRevision":if inner.harness_saved { 3 } else { 2 },
                        "files":[{"path":"~/.config/agent/settings.json","previous":{"content":"{}"},"file":{"content":"{\"theme\":\"dark\"}"}}],
                        "credentials":[{"provider":"claude-code","envName":"AGENT_TOKEN","type":"oauth","account":"Demo subscription","hosts":["api.agent.example"]}],"diagnostics":[]})
                } else {
                    json!({"state":"idle","harnessConfigId":request.harness_id})
                };
                if request.operation == Operation::HarnessChanges {
                    return ok(
                        json!({"changes":preview,"fingerprint":crate::harness_management::fingerprint(&preview)}),
                    );
                }
                let (action, candidate) = crate::client::candidate::candidate_action(request, &preview)?;
                let state = if action == "save" { "saved" } else { "discarded" };
                inner.harness_candidates.insert(sandbox, state.into());
                inner.harness_saved |= action == "save";
                if action == "save"
                    && let Some(id) = request.harness_id.clone()
                {
                    inner.signed_in.insert(id);
                }
                ok(
                    json!({"candidateId":candidate,"harnessConfigId":request.harness_id,"configRevision":if inner.harness_saved { 3 } else { 2 },"state":state}),
                )
            }
            Operation::SetDefaultHarness => {
                let harness = request
                    .harness_id
                    .as_deref()
                    .filter(|id| matches!(*id, "demo-harness" | "demo-review"))
                    .ok_or_else(|| ClientError::new("Harness not found"))?;
                inner.default_harness = Some(harness.to_owned());
                ok(json!({"id":"demo","defaultHarnessConfigId":harness}))
            }
            _ => unreachable!("routed by `perform`"),
        }
    }
}
