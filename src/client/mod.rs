//! The boundary to a Discobox server. Views never talk to the server: they ask a [`Client`],
//! which is either [`ApiClient`] (the REST API over a local socket, HTTPS or iroh) or the offline
//! demo fixtures. Operations keep discobox-ui's companion names so the two stay comparable.

mod api;
pub use api::{OWN_BOX, server_error_message};
pub mod approval_contract;
pub mod attach;
pub(crate) mod candidate;
mod demo;
mod demo_files;
pub(crate) mod events;
pub mod files;
#[cfg(test)]
pub mod flaky;
#[cfg(test)]
pub(crate) mod loopback;
pub mod replay;
pub(crate) mod source;
pub mod timed;
pub mod watch;

pub use api::ApiClient;
pub use api::workspace::{AuditPage, AuditRecord, SOURCES as AUDIT_SOURCES, Tool, ToolList, valid_ref};
pub use demo::DemoClient;
#[cfg(test)]
pub(crate) use demo::scale::listing as scale_listing;

use serde::Serialize;
use std::fmt;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    CredentialRoutes,
    CredentialDetails,
    RotateToken,
    BoxLink,
    ServerPeer,
    SetDefaultHarness,
    UpdateSecretLimits,
    HarnessDetails,
    HarnessChanges,
    SaveHarnessChanges,
    DiscardHarnessChanges,
    PoolConfiguration,
    UpdatePoolProxy,
    ApprovalContext,
    PoolResources,
    ClearPoolCache,
    DeleteSecret,
    UsageHeaders,
    Usage,
    BoxAction,
    AuditBody,
    SaveAuditBody,
    Files,
    Upload,
    Download,
    Tools,
    OpenTool,
    NewAgent,
    Approvals,
    Secrets,
    SecretRejections,
    Answer,
    CreateSecret,
    DefaultProject,
    Sandboxes,
    Sandbox,
    Execs,
    Services,
    Screen,
    NewShell,
    CloseShell,
    CloseTerminal,
    CreateBox,
    DeliverSource,
    Harnesses,
    Audit,
    /// A box's hook records, a page at a time (`…/agent/harness-hooks`).
    HarnessHooks,
    /// The next hook record or program state after a point (`…/agent/execs/{id}/wait`).
    HookWait,
    /// Text and keys typed into a terminal (`…/agent/execs/{id}/input`). 409: the terminal is closed.
    ExecInput,
    /// A box's live stream of execs and hooks (`…/agent/watch`, text/event-stream). Not used yet.
    Watch,
}

/// The companion flag an operation needs. It keeps a polling read from mutating by mistake; it
/// is not a security boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Read,
    Manage,
    Shell,
}

impl Operation {
    pub fn permission(self) -> Permission {
        use Operation::*;
        match self {
            NewShell | ExecInput => Permission::Shell,
            SetDefaultHarness
            | UpdateSecretLimits
            | RotateToken
            | SaveHarnessChanges
            | DiscardHarnessChanges
            | UpdatePoolProxy
            | ClearPoolCache
            | DeleteSecret
            | BoxAction
            | SaveAuditBody
            | Upload
            | Download
            | OpenTool
            | NewAgent
            | Answer
            | CreateSecret
            | CloseShell
            | CloseTerminal
            | CreateBox
            | DeliverSource => Permission::Manage,
            _ => Permission::Read,
        }
    }

    /// Approval reads and writes run against a deadline so a dead computer can't hang a sheet.
    pub fn is_approval(self) -> bool {
        use Operation::*;
        matches!(self, ApprovalContext | Approvals | Secrets | SecretRejections | Answer | CreateSecret)
    }
}

/// One request, with the field names of discobox-ui's companion `wire.Request`.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub operation: Operation,
    #[serde(rename = "projectID", skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(rename = "sandboxID", skip_serializing_if = "Option::is_none")]
    pub sandbox_id: Option<String>,
    #[serde(rename = "execID", skip_serializing_if = "Option::is_none")]
    pub exec_id: Option<String>,
    #[serde(rename = "harnessID", skip_serializing_if = "Option::is_none")]
    pub harness_id: Option<String>,
    #[serde(rename = "poolID", skip_serializing_if = "Option::is_none")]
    pub pool_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// A public repository to start the box from when `repository` can't be read from here: a
    /// configuration repository that doesn't exist yet, or a private one this computer's Git has
    /// no sign-in for. Never sent to the server.
    #[serde(skip)]
    pub repository_fallback: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(rename = "requestID", skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(rename = "secretID", skip_serializing_if = "Option::is_none")]
    pub secret_id: Option<String>,
    #[serde(rename = "recordID", skip_serializing_if = "Option::is_none")]
    pub record_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<serde_json::Value>,
    #[serde(skip)]
    pub sensitive_value: Option<zeroize::Zeroizing<String>>,
    /// What the person was shown of the request an answer is for (`request_shape`), never sent:
    /// the answer is refused when the request read again just before it is not that.
    #[serde(skip)]
    pub shown: Option<serde_json::Value>,
    #[serde(rename = "discoboxAPI", skip_serializing_if = "Option::is_none")]
    pub discobox_api: Option<bool>,
    /// Tags for a box. The create body carries none: a connected computer's box is made first and
    /// tagged by the `meta` box action; the demo honours them on create.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<std::collections::BTreeMap<String, String>>,
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request").field("operation", &self.operation).finish_non_exhaustive()
    }
}

impl Request {
    pub fn new(operation: Operation) -> Request {
        Request {
            operation,
            project_id: None,
            sandbox_id: None,
            exec_id: None,
            harness_id: None,
            pool_id: None,
            name: None,
            action: None,
            repository: None,
            repository_fallback: None,
            remote_path: None,
            prompt: None,
            request_id: None,
            secret_id: None,
            record_id: None,
            kind: None,
            payload: None,
            sensitive_value: None,
            shown: None,
            discobox_api: None,
            tags: None,
        }
    }

    pub fn project(mut self, id: impl Into<String>) -> Self {
        self.project_id = Some(id.into());
        self
    }

    pub fn sandbox(mut self, id: impl Into<String>) -> Self {
        self.sandbox_id = Some(id.into());
        self
    }

    pub fn exec(mut self, id: impl Into<String>) -> Self {
        self.exec_id = Some(id.into());
        self
    }

    pub fn action(mut self, action: impl Into<String>) -> Self {
        self.action = Some(action.into());
        self
    }

    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
}

/// Why a request failed, kept apart so recovery can retry what is worth retrying.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// The computer couldn't be reached; recovery retries with backoff.
    Transport,
    /// TLS trust failed; never retried silently.
    Certificate,
    Unauthorized,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientError {
    pub message: String,
    pub kind: ErrorKind,
    pub http_status: Option<u16>,
    /// The step of connecting that failed, when the error knows (the key store, enrollment).
    pub step: Option<crate::net::diagnosis::Step>,
}

impl ClientError {
    pub fn new(message: impl Into<String>) -> ClientError {
        ClientError { message: message.into(), kind: ErrorKind::Other, http_status: None, step: None }
    }

    /// The one reading of an error status, for every transport: 401 and 403 are a refused
    /// sign-in, 502 to 504 a hop that couldn't reach the server (recovery retries), and anything
    /// else the server's own answer.
    pub fn from_status(status: u16, message: impl Into<String>) -> ClientError {
        let kind = match status {
            401 | 403 => ErrorKind::Unauthorized,
            502..=504 => ErrorKind::Transport,
            _ => ErrorKind::Other,
        };
        ClientError { message: message.into(), kind, http_status: Some(status), step: None }
    }

    /// An error status answered with `body`: the server's reason, or `fallback` when it gave none.
    pub fn answered(status: u16, body: &[u8], fallback: impl FnOnce() -> String) -> ClientError {
        let message = server_error_message(body);
        ClientError::from_status(status, if message.is_empty() { fallback() } else { message })
    }

    /// A terminal connection is tried again after any server error (5xx), not only a gateway's:
    /// a terminal that couldn't open is worth another try, where a request may have been done.
    pub fn retry_server_errors(mut self) -> ClientError {
        if self.http_status.is_some_and(|status| (500..600).contains(&status)) {
            self.kind = ErrorKind::Transport;
        }
        self
    }

    /// The server said this sign-in may not do that: asking again won't change the answer for a
    /// while, so callers wait minutes, not seconds.
    pub fn refused(&self) -> bool {
        self.kind == ErrorKind::Unauthorized || matches!(self.http_status, Some(401 | 403))
    }

    pub fn step(mut self, step: crate::net::diagnosis::Step) -> ClientError {
        self.step = Some(step);
        self
    }

    pub fn kind(mut self, kind: ErrorKind) -> ClientError {
        self.kind = kind;
        self
    }
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ClientError {}

pub type Result<T> = std::result::Result<T, ClientError>;

pub struct AuditRecording {
    pub bytes: Vec<u8>,
    pub truncated_from: Option<u64>,
}

/// Blocking: every call runs on a worker thread, never the UI thread.
pub trait Client: Send + Sync {
    fn perform(&self, request: &Request) -> Result<Vec<u8>>;

    fn audit_recording(&self, request: &Request) -> Result<AuditRecording> {
        self.perform(request).map(|bytes| AuditRecording { bytes, truncated_from: None })
    }

    fn project_events(self: Arc<Self>, _project: String, _publish: events::Publish) -> Option<EventTask> {
        None
    }

    /// Retire an interrupted transport so the next request can establish a new path.
    fn retire_transport(&self) {}
    fn port_tunnel<'a>(
        &'a self,
        project: &'a str,
        sandbox: &'a str,
        port: &'a crate::features::services::ReportedPort,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<crate::net::transport::WebSocket>> + Send + 'a>>
    {
        let _ = (project, sandbox, port);
        Box::pin(async { Err(ClientError::new("Port forwarding is unavailable on this computer")) })
    }

    fn files<'a>(
        &'a self,
        _project: &'a str,
        _sandbox: &'a str,
        _path: &'a str,
        _operation: files::FileOp,
        _progress: files::Progress,
    ) -> files::FileFuture<'a> {
        Box::pin(async { Err(ClientError::new("Files unavailable")) })
    }

    fn terminal_transport(&self) -> Option<&crate::net::transport::Transport> {
        None
    }

    fn is_demo(&self) -> bool {
        false
    }
}

pub(crate) type EventTask = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;

pub type SharedClient = Arc<dyn Client>;

/// `value` as JSON bytes with every object's keys sorted, so a hash of it doesn't depend on the
/// order the server sent fields in (serde_json keeps insertion order in this app).
pub fn canonical_json(value: &serde_json::Value) -> Vec<u8> {
    fn sorted(value: &serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::Object(map) => {
                let mut entries: Vec<_> = map.iter().collect();
                entries.sort_unstable_by(|a, b| a.0.cmp(b.0));
                serde_json::Value::Object(entries.into_iter().map(|(k, v)| (k.clone(), sorted(v))).collect())
            }
            serde_json::Value::Array(items) => serde_json::Value::Array(items.iter().map(sorted).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_vec(&sorted(value)).expect("JSON")
}

/// Decode a body into `T`, naming the operation when the server's answer can't be read.
pub fn decode<T: serde::de::DeserializeOwned>(op: Operation, body: &[u8]) -> Result<T> {
    serde_json::from_slice(body)
        .map_err(|e| ClientError::new(format!("Couldn’t read the server’s answer to {op:?}: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_json_ignores_key_order() {
        // serde_json keeps insertion order here, so these two serialize differently ...
        let a: serde_json::Value = serde_json::from_str(r#"{"b":1,"a":{"y":[{"q":1,"p":2}],"x":null}}"#).unwrap();
        let b: serde_json::Value = serde_json::from_str(r#"{"a":{"x":null,"y":[{"p":2,"q":1}]},"b":1}"#).unwrap();
        assert_ne!(serde_json::to_vec(&a).unwrap(), serde_json::to_vec(&b).unwrap());
        // ... and canonically the same, nested objects included; arrays keep their order.
        assert_eq!(canonical_json(&a), canonical_json(&b));
        assert_eq!(canonical_json(&a), br#"{"a":{"x":null,"y":[{"p":2,"q":1}]},"b":1}"#);
        let c: serde_json::Value = serde_json::from_str(r#"[2,1]"#).unwrap();
        assert_ne!(canonical_json(&c), canonical_json(&serde_json::json!([1, 2])));
    }

    #[test]
    fn debug_and_request_serialization_keep_replacement_tokens_private() {
        let mut req = Request::new(Operation::RotateToken);
        req.payload = Some(serde_json::json!({"detail": "redact-this-payload"}));
        req.sensitive_value = Some(zeroize::Zeroizing::new("fixture-token".to_owned()));
        let debug = format!("{req:?}");
        assert!(!debug.contains("redact-this-payload"));
        assert!(!debug.contains("fixture-token"));
        assert!(!serde_json::to_string(&req).unwrap().contains("fixture-token"));
    }

    #[test]
    fn requests_encode_with_the_companions_field_names() {
        let req = Request::new(Operation::BoxAction).project("p").sandbox("s").action("stop");
        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json, serde_json::json!({"operation":"boxAction","projectID":"p","sandboxID":"s","action":"stop"}));
    }

    #[test]
    fn writes_need_a_flag() {
        assert_eq!(Operation::Sandboxes.permission(), Permission::Read);
        assert_eq!(Operation::BoxAction.permission(), Permission::Manage);
        assert_eq!(Operation::NewShell.permission(), Permission::Shell);
        for read in [Operation::HarnessHooks, Operation::HookWait, Operation::Watch] {
            assert_eq!(read.permission(), Permission::Read, "{read:?} only observes");
        }
        assert_eq!(Operation::ExecInput.permission(), Permission::Shell, "typing into a terminal");
    }
}

/// Tests: what the typed API puts on the wire, for the spec pins.
#[cfg(test)]
pub(crate) mod wire_for_test {
    pub(crate) use super::api::create_box_body_for_test;
    pub(crate) use super::api::harness::rejection_records;
}
