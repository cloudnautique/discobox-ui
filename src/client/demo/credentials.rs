//! The offline demo's approvals and credentials.

use super::{DemoClient, Inner, approval_fixtures, demo_github_logins, demo_secret, ok};
use crate::client::approval_contract::{self as contract, Proof};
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
                let kind = request.kind.as_deref().unwrap_or_default();
                let action = request.action.as_deref().unwrap_or_default();
                // As the server does: the request read again, by its kind and id, must be pending.
                let live = Self::pending(inner, kind, id)?;
                let empty = json!({});
                let submitted = request.payload.as_ref().unwrap_or(&empty);
                match contract::proof(kind, action, &live).map_err(ClientError::new)? {
                    Proof::Refresh if action == "deny" => {}
                    Proof::Refresh => {
                        contract::refresh_value(submitted).map_err(ClientError::new)?;
                    }
                    Proof::Consent | Proof::Pending => {}
                    Proof::Shown => contract::check_shown(&live, request.shown.as_ref()).map_err(ClientError::new)?,
                    Proof::Context => {
                        let context = Self::context(inner, live);
                        contract::check_context(&context, submitted).map_err(ClientError::new)?;
                    }
                }
                inner.answered_requests.insert(id.to_string());
                ok(json!({}))
            }
            Operation::ApprovalContext => {
                let id = request.request_id.as_deref().unwrap_or_default();
                let live = Self::pending(inner, "credential", id)?;
                ok(Self::context(inner, live))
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

    /// The pending request of `kind` with `id`, as the server would read it again: one that was
    /// answered, or never existed, is refused the way the server refuses it.
    fn pending(inner: &Inner, kind: &str, id: &str) -> Result<Value> {
        if inner.answered_requests.contains(id) {
            return Err(ClientError::new(contract::ANSWERED));
        }
        approval_fixtures(inner)
            .into_iter()
            .find_map(|row| (row["kind"] == kind && row[kind]["id"] == id).then(|| row[kind].clone()))
            .ok_or_else(|| ClientError::new(contract::ANSWERED))
    }

    /// A scoped request's context as the demo's server has it now, with the fingerprint the real
    /// client computes: it changes when the demo's credential does.
    fn context(inner: &Inner, request: Value) -> Value {
        let secrets = if inner.credential_choice {
            // A login or token connected from the review is listed beside board 28's.
            let mut all = super::asks::choice_secrets();
            all.extend(inner.made_secrets.iter().cloned());
            all
        } else if inner.deleted_demo_secret {
            Vec::new()
        } else {
            vec![inner.demo_secret.clone().unwrap_or_else(demo_secret)]
        };
        contract::context(request, json!(secrets), json!([]), json!([]))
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
