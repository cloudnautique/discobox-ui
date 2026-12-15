use super::{ApiClient, ClientError, ErrorKind, Operation, Request, Result, server_error_message, valid_id};
use bytes::Bytes;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;

const DEADLINE: Duration = Duration::from_secs(25);

impl ApiClient {
    pub(super) async fn approval(&self, req: &Request) -> Result<Vec<u8>> {
        tokio::time::timeout(DEADLINE, self.approval_inner(req))
            .await
            .map_err(|_| ClientError::new("The approval request timed out").kind(ErrorKind::Transport))?
    }

    async fn approval_inner(&self, req: &Request) -> Result<Vec<u8>> {
        let project = format!("/projects/{}", valid_id(req.project_id.as_deref(), "project")?);
        match req.operation {
            Operation::Approvals => {
                self.approval_call("GET", &format!("{project}/approval-requests?status=pending"), None).await
            }
            Operation::Secrets => self.approval_call("GET", &format!("{project}/secrets"), None).await,
            Operation::SecretRejections => {
                self.approval_call("GET", &format!("{project}/secret-rejections"), None).await
            }
            Operation::CreateSecret => self.create_secret(&project, req).await,
            Operation::ApprovalContext => {
                let id = valid_id(req.request_id.as_deref(), "request")?;
                let request = self.pending(&format!("{project}/secret-requests/{id}")).await?;
                let context = self.context(&project, request).await?;
                serde_json::to_vec(&context).map_err(decode_error)
            }
            Operation::Answer => self.answer(&project, req).await,
            _ => Err(ClientError::new("Unknown approval operation")),
        }
    }

    async fn create_secret(&self, project: &str, req: &Request) -> Result<Vec<u8>> {
        #[derive(Serialize)]
        struct Token<'a> {
            token: &'a str,
        }

        #[derive(Serialize)]
        struct Create<'a> {
            #[serde(flatten)]
            metadata: &'a Value,
            value: Token<'a>,
        }

        let metadata = req
            .payload
            .as_ref()
            .filter(|m| m.is_object())
            .ok_or_else(|| ClientError::new("Enter a credential name."))?;
        let token = req
            .sensitive_value
            .as_ref()
            .map(|value| value.as_str())
            .filter(|text| !text.is_empty() && text.len() <= 65536 && !text.contains('\0'))
            .ok_or_else(|| ClientError::new("Enter a credential token."))?;
        let mut bytes = zeroize::Zeroizing::new(Vec::with_capacity(token.len() * 6 + 2048));
        if metadata["type"] == "oauth" {
            // An `oauth` secret's value is an object (token, refresh token, token URL, client ID…),
            // carried as the sensitive text, a JSON object.
            let value: Value = serde_json::from_str(token)
                .ok()
                .filter(|v: &Value| v.is_object() && v["token"].is_string() && v["refreshToken"].is_string())
                .ok_or_else(|| ClientError::new("A GitHub sign-in needs its token and refresh token."))?;
            #[derive(Serialize)]
            struct Oauth<'a> {
                #[serde(flatten)]
                metadata: &'a Value,
                value: &'a Value,
            }
            serde_json::to_writer(&mut *bytes, &Oauth { metadata, value: &value }).map_err(decode_error)?;
        } else {
            serde_json::to_writer(&mut *bytes, &Create { metadata, value: Token { token } }).map_err(decode_error)?;
        }
        let response = self
            .transport
            .request_bytes("POST", &format!("{project}/secrets"), Some(Bytes::from_owner(bytes)), DEADLINE)
            .await?;
        if !(200..300).contains(&response.status) {
            return Err(ClientError::new(format!("Credential creation was refused (HTTP {}).", response.status)));
        }
        let value: Value = serde_json::from_slice(&response.body)
            .map_err(|_| ClientError::new("The server did not confirm the new credential."))?;
        let id = value["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| ClientError::new("The server did not confirm the new credential."))?;
        serde_json::to_vec(&json!({"id": id})).map_err(decode_error)
    }

    async fn answer(&self, project: &str, req: &Request) -> Result<Vec<u8>> {
        let id = valid_id(req.request_id.as_deref(), "request")?;
        let kind = req.kind.as_deref().unwrap_or("");
        let action = req.action.as_deref().unwrap_or("");
        let empty = json!({});
        let submitted = req.payload.as_ref().unwrap_or(&empty);
        if kind == "refresh" {
            let list = self.approval_json(&format!("{project}/secret-refresh-requests?status=pending")).await?;
            let request = list["secretRefreshRequests"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|entry| entry["id"] == id && entry["status"] == "pending")
                .ok_or_else(|| ClientError::new("This request has already been answered; refresh the inbox."))?;
            if action == "deny" {
                return self
                    .approval_call("POST", &format!("{project}/secret-refresh-requests/{id}/dismiss"), None)
                    .await;
            }
            return self.refresh_token(project, request, &id, action, submitted).await;
        }
        let resource = match kind {
            "credential" => "secret-requests",
            "trust" => "trust-requests",
            "adoption" => "adoption-requests",
            "apiAccess" => "api-access-requests",
            _ => return Err(ClientError::new("Request needs a compatible client")),
        };
        let path = format!("{project}/{resource}/{id}");
        let request = self.pending(&path).await?;
        if kind == "credential" && action == "refresh" && request["reason"] == "refresh" {
            return self.refresh_token(project, &request, &id, action, submitted).await;
        }
        if !matches!(action, "approve" | "deny") {
            return Err(ClientError::new("Invalid approval action"));
        }
        let payload = if matches!(kind, "adoption" | "apiAccess") {
            None
        } else if kind == "credential" && action == "approve" && scoped(&request) {
            let metadata = self.context(project, request).await?;
            let candidate = &submitted["approval"];
            if !candidate.is_object() || submitted["contextFingerprint"] != metadata["fingerprint"] {
                return Err(ClientError::new(
                    "The credential or its bindings changed; reload and review the effect before applying.",
                ));
            }
            if let Some(conflict) = crate::features::approvals::binding_conflict(&metadata, candidate) {
                return Err(ClientError::new(conflict));
            }
            Some(candidate)
        } else {
            if kind == "credential" {
                changed_since_shown(&request, req.shown.as_ref())?;
            }
            Some(submitted)
        };
        self.approval_call("POST", &format!("{path}/{action}"), payload).await
    }

    async fn refresh_token(
        &self,
        base: &str,
        request: &Value,
        id: &str,
        action: &str,
        payload: &Value,
    ) -> Result<Vec<u8>> {
        let secret = valid_id(request["secretId"].as_str(), "credential")?;
        let value = payload["value"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 65536)
            .ok_or_else(|| ClientError::new("Enter a replacement token."))?;
        if action != "refresh" {
            return Err(ClientError::new("Invalid credential action"));
        }
        self.approval_call(
            "POST",
            &format!("{base}/secrets/{secret}/refresh"),
            Some(&json!({"value":value,"via":"entered","requestId":id})),
        )
        .await
    }

    async fn pending(&self, path: &str) -> Result<Value> {
        let request = self.approval_json(path).await?;
        if request["status"] != "pending" {
            return Err(ClientError::new("This request has already been answered; refresh the inbox."));
        }
        Ok(request)
    }

    async fn context(&self, base: &str, request: Value) -> Result<Value> {
        let secrets_path = format!("{base}/secrets");
        let (secrets, held, bindings) = if let Some(sandbox) = request["sandboxId"].as_str().filter(|s| !s.is_empty()) {
            let sandbox = valid_id(Some(sandbox), "box")?;
            let held_path = format!("{base}/bound-secrets?targetKind=sandbox&target={sandbox}");
            let bindings_path = format!("{base}/secret-bindings?targetKind=sandbox&target={sandbox}");
            let (secrets, held, bindings) = tokio::try_join!(
                self.approval_json(&secrets_path),
                self.approval_json(&held_path),
                self.approval_json(&bindings_path)
            )?;
            (secrets["secrets"].clone(), held["boundSecrets"].clone(), bindings["secretBindings"].clone())
        } else {
            (self.approval_json(&secrets_path).await?["secrets"].clone(), json!([]), json!([]))
        };
        let mut snapshot = json!({"request":request,"secrets":secrets,"held":held,"bindings":bindings});
        snapshot["fingerprint"] = json!(context_fingerprint(&snapshot));
        Ok(snapshot)
    }

    async fn approval_json(&self, path: &str) -> Result<Value> {
        serde_json::from_slice(&self.approval_call("GET", path, None).await?).map_err(decode_error)
    }

    async fn approval_call(&self, method: &str, path: &str, payload: Option<&Value>) -> Result<Vec<u8>> {
        let encoded = payload.map(serde_json::to_vec).transpose().map_err(decode_error)?;
        let response = self.transport.request(method, path, encoded, DEADLINE).await?;
        if (200..300).contains(&response.status) {
            Ok(response.body)
        } else {
            let detail = server_error_message(&response.body);
            let mut error =
                ClientError::new(if detail.is_empty() { format!("HTTP {}", response.status) } else { detail });
            error.http_status = Some(response.status);
            Err(error)
        }
    }
}

fn decode_error(error: serde_json::Error) -> ClientError {
    ClientError::new(format!("Couldn’t read approval data: {error}"))
}

fn scoped(request: &Value) -> bool {
    !request["use"].is_null() || !request["delegate"].is_null()
}

/// The approval context's hash, over canonical JSON (sorted keys), so the same context read twice
/// hashes the same whatever order the server sent its fields in.
/// A plain credential request is approved only if, read again just now, it is what the person
/// was shown: the same policy, hosts and recipient. Nothing shown means nothing to compare with,
/// which is refused too.
fn changed_since_shown(live: &Value, shown: Option<&Value>) -> Result<()> {
    match shown {
        Some(shown) if crate::features::approvals::request_shape(live) == *shown => Ok(()),
        _ => Err(ClientError::new("The request changed. Open Review.")),
    }
}

fn context_fingerprint(snapshot: &Value) -> String {
    format!("{:x}", Sha256::digest(crate::client::canonical_json(snapshot)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_context_fingerprint_ignores_field_order() {
        let a: Value =
            serde_json::from_str(r#"{"request":{"id":"r","sandboxId":"b"},"secrets":[],"held":[],"bindings":[]}"#)
                .unwrap();
        let b: Value =
            serde_json::from_str(r#"{"bindings":[],"held":[],"secrets":[],"request":{"sandboxId":"b","id":"r"}}"#)
                .unwrap();
        assert_eq!(context_fingerprint(&a), context_fingerprint(&b));
        let c: Value =
            serde_json::from_str(r#"{"request":{"id":"r","sandboxId":"c"},"secrets":[],"held":[],"bindings":[]}"#)
                .unwrap();
        assert_ne!(context_fingerprint(&a), context_fingerprint(&c));
    }

    // The real client against a loopback server that records what it is sent (cx4:t1, t14).

    use crate::client::loopback::serve;
    use crate::net::endpoint::Endpoint;
    use std::sync::{Arc, Mutex};

    /// The answer `action` for credential request `r1`, with `shown`, through the real client.
    fn answer_through(endpoint: Endpoint, action: &str, shown: Option<Value>) -> (Result<Vec<u8>>, ()) {
        let client = ApiClient::new(endpoint, Default::default());
        let mut request = Request::new(Operation::Answer).project("p");
        request.request_id = Some("r1".into());
        request.kind = Some("credential".into());
        request.action = Some(action.into());
        request.payload = Some(json!({}));
        request.shown = shown;
        (crate::net::transport::runtime().block_on(client.approval(&request)), ())
    }

    fn plain() -> Value {
        json!({"id":"r1","status":"pending","sandboxId":"b1","wellKnownId":"github","hosts":["api.github.com"],"reason":"why"})
    }

    fn delegating() -> Value {
        let mut v = plain();
        v["delegate"] = json!({"to":"b2"});
        v
    }

    fn posts(seen: &Arc<Mutex<Vec<String>>>) -> usize {
        seen.lock().unwrap().iter().filter(|l| l.starts_with("POST")).count()
    }

    /// cc3:F4, sec3:t13, cx4 item 9: through `answer`, not the helper. The inbox row and the by-id
    /// body differ in extra fields (the order case is below); the same request is posted, a changed one is not.
    #[test]
    fn a_plain_answer_posts_when_unchanged_and_not_when_changed_or_unshown() {
        let shown = crate::features::approvals::request_shape(&plain());
        for action in ["approve", "deny"] {
            let (endpoint, seen) = serve(plain());
            let mut live = plain();
            live["updatedAt"] = json!("t");
            let (endpoint2, seen2) = serve(live);
            assert!(answer_through(endpoint, action, Some(shown.clone())).0.is_ok(), "{action}");
            assert_eq!(posts(&seen), 1);
            assert!(answer_through(endpoint2, action, Some(shown.clone())).0.is_ok(), "{action}: extra fields");
            assert_eq!(posts(&seen2), 1);
            let mut moved = plain();
            moved["hosts"] = json!(["api.github.com", "evil.example"]);
            let (endpoint, seen) = serve(moved);
            assert!(answer_through(endpoint, action, Some(shown.clone())).0.is_err(), "{action}: another host");
            assert_eq!(posts(&seen), 0);
            let (endpoint, seen) = serve(plain());
            assert!(answer_through(endpoint, action, None).0.is_err(), "{action}: nothing shown");
            assert_eq!(posts(&seen), 0);
        }
    }

    /// cx4:t1, t14. A delegating or `use` request is denied with what the review showed: an
    /// unchanged one is posted, a changed one is not.
    #[test]
    fn a_scoped_deny_posts_when_unchanged_and_not_when_changed() {
        let shown = crate::features::approvals::request_shape(&delegating());
        let (endpoint, seen) = serve(delegating());
        assert!(answer_through(endpoint, "deny", Some(shown.clone())).0.is_ok());
        assert_eq!(posts(&seen), 1);
        let mut moved = delegating();
        moved["delegate"] = json!({"to":"b3"});
        let (endpoint, seen) = serve(moved);
        assert!(answer_through(endpoint, "deny", Some(shown)).0.is_err());
        assert_eq!(posts(&seen), 0);
    }

    /// cx5:t13. What the server sends in another key order (and nested) is the same request; a
    /// changed `reason` is not. The two sides are built differently, not both from `plain()`.
    #[test]
    fn a_reordered_nested_policy_posts_and_a_changed_reason_does_not() {
        let shown: Value = serde_json::from_str(
            r#"{"id":"r1","status":"pending","sandboxId":"b1","wellKnownId":"github","hosts":["api.github.com"],"policy":{"mode":"ask","limits":{"ttl":60,"uses":3}},"reason":"why"}"#,
        )
        .unwrap();
        let shown = crate::features::approvals::request_shape(&shown);
        let reordered: Value = serde_json::from_str(
            r#"{"reason":"why","policy":{"limits":{"uses":3,"ttl":60},"mode":"ask"},"hosts":["api.github.com"],"wellKnownId":"github","sandboxId":"b1","status":"pending","id":"r1"}"#,
        )
        .unwrap();
        assert_ne!(reordered.to_string(), serde_json::to_string(&shown).unwrap(), "the wire order differs");
        let (endpoint, seen) = serve(reordered.clone());
        assert!(answer_through(endpoint, "approve", Some(shown.clone())).0.is_ok());
        assert_eq!(posts(&seen), 1);
        let mut changed = reordered;
        changed["reason"] = json!("something else");
        let (endpoint, seen) = serve(changed);
        assert!(answer_through(endpoint, "approve", Some(shown)).0.is_err(), "another reason");
        assert_eq!(posts(&seen), 0);
    }
}
