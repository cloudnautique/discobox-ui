//! The offline demo's approvals and credentials.

use super::{DemoClient, Inner, approval_fixtures, demo_github_logins, demo_secret, ok};
use crate::client::{ClientError, Operation, Request, Result};
use serde_json::{Value, json};

impl DemoClient {
    pub(super) fn credentials(inner: &mut Inner, request: &Request) -> Result<Vec<u8>> {
        match request.operation {
            Operation::Approvals => {
                let mut rows = approval_fixtures(inner);
                rows.retain(|row| {
                    let kind = row["kind"].as_str().unwrap();
                    !inner.answered_requests.contains(row[kind]["id"].as_str().unwrap())
                });
                ok(json!({"approvalRequests":rows}))
            }
            Operation::Answer => {
                let id = request.request_id.as_deref().unwrap_or_default();
                let exists = approval_fixtures(inner).iter().any(|row| row[row["kind"].as_str().unwrap()]["id"] == id);
                // As a server read again before the answer: a request that is not what was shown.
                if let (Some(shown), Some(live)) = (
                    request.shown.as_ref(),
                    approval_fixtures(inner).into_iter().find_map(|row| {
                        let data = row[row["kind"].as_str().unwrap()].clone();
                        (data["id"] == id).then_some(data)
                    }),
                ) && crate::features::approvals::request_shape(&live) != *shown
                {
                    return Err(ClientError::new("The request changed. Open Review."));
                }
                if !exists || !inner.answered_requests.insert(id.to_string()) {
                    return Err(ClientError::new("This request has already been answered; refresh the inbox."));
                }
                ok(json!({}))
            }
            Operation::ApprovalContext => {
                let row = approval_fixtures(inner)
                    .into_iter()
                    .find(|row| row["credential"]["id"].as_str() == request.request_id.as_deref())
                    .ok_or_else(|| ClientError::new("Request not found"))?;
                let secrets = if inner.deleted_demo_secret {
                    Vec::new()
                } else {
                    vec![inner.demo_secret.clone().unwrap_or_else(demo_secret)]
                };
                ok(json!({"request":row["credential"],"secrets":secrets,"held":[],"bindings":[],"fingerprint":"demo"}))
            }
            Operation::Secrets => ok(json!({ "secrets": Self::listed_secrets(inner) })),
            Operation::CredentialDetails => {
                // The credential asked for, as the listing has it (cx:t90, cx:t88): the demo's
                // token is only one of them.
                let wanted = request.secret_id.as_deref().unwrap_or("demo-token");
                if wanted == "demo-token" && inner.deleted_demo_secret {
                    return Err(ClientError::new("Credential not found"));
                }
                let found = Self::listed_secrets(inner).into_iter().find(|s| s["id"] == wanted);
                ok(found.ok_or_else(|| ClientError::new("Credential not found"))?)
            }
            Operation::UpdateSecretLimits => {
                let mut metadata = inner.demo_secret.clone().unwrap_or_else(demo_secret);
                let payload = request.payload.as_ref().ok_or_else(|| ClientError::new("No credential changes"))?;
                if metadata != payload["expectedSecret"] {
                    return Err(ClientError::new(
                        "This credential changed elsewhere; reopen its details before saving.",
                    ));
                }
                if let Some(changes) = payload["limits"].as_object() {
                    for (key, value) in changes {
                        metadata[key] = value.clone();
                    }
                }
                inner.demo_secret = Some(metadata.clone());
                ok(metadata)
            }
            // A login (an `oauth` secret) renewed where it is: any secret but the demo's own.
            Operation::RotateToken if request.payload.as_ref().is_some_and(|p| p["type"] == "oauth") => {
                if request.sensitive_value.as_ref().is_none_or(|text| text.is_empty()) {
                    return Err(ClientError::new("Enter a replacement token."));
                }
                ok(json!({}))
            }
            Operation::RotateToken => {
                let present = request.sensitive_value.as_ref().is_some_and(|text| !text.is_empty());
                if inner.deleted_demo_secret || !present {
                    return Err(ClientError::new("Enter a replacement token."));
                }
                let mut metadata = inner.demo_secret.clone().unwrap_or_else(demo_secret);
                metadata["rotatedAt"] = json!("2026-11-01T12:00:00Z");
                inner.demo_secret = Some(metadata);
                ok(json!({}))
            }
            Operation::DeleteSecret
                if request.secret_id.as_deref().is_some_and(|id| id.starts_with("demo-secret-")) =>
            {
                inner.made_secrets.retain(|s| s["id"] != json!(request.secret_id));
                ok(json!({}))
            }
            Operation::DeleteSecret
                if request
                    .secret_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("demo-login-") || id == "demo-registry") =>
            {
                inner.deleted_fixtures.extend(request.secret_id.clone());
                ok(json!({}))
            }
            Operation::DeleteSecret => {
                inner.deleted_demo_secret = true;
                inner.demo_secret = None;
                ok(json!({}))
            }
            Operation::CreateSecret => {
                let present = request.sensitive_value.as_ref().is_some_and(|t| !t.is_empty());
                let mut secret = request.payload.clone().unwrap_or_else(|| json!({}));
                if !present || secret["name"].as_str().is_none_or(str::is_empty) {
                    return Err(ClientError::new("Enter a credential name and token."));
                }
                let id = format!("demo-secret-{}", inner.made_secrets.len() + 1);
                secret["id"] = json!(id);
                inner.made_secrets.push(secret);
                ok(json!({"id": id}))
            }
            Operation::SecretRejections => ok(json!({"secretRejections":[]})),
            Operation::CredentialRoutes => Err(ClientError::new("Editing routes requires a connected computer.")),
            _ => unreachable!("routed by `perform`"),
        }
    }

    /// The credentials the demo's server keeps, as its listing shows them.
    fn listed_secrets(inner: &Inner) -> Vec<Value> {
        let mut all = if inner.deleted_demo_secret {
            Vec::new()
        } else {
            vec![inner.demo_secret.clone().unwrap_or_else(demo_secret)]
        };
        all.extend(demo_github_logins());
        all.push(json!({"id":"demo-registry","type":"token","name":"Registry token","host":"registry.example.test",
            "routes":[{"hosts":["registry.example.test"]}]}));
        all.retain(|s| s["id"].as_str().is_none_or(|id| !inner.deleted_fixtures.contains(id)));
        all.extend(inner.made_secrets.iter().cloned());
        all
    }
}
