//! The Discobox REST API, called directly: the companion's request surface
//! (`Companion/internal/bridge`) without the Go process in between.

#[path = "approval_api.rs"]
mod approval_api;
#[path = "credential_api.rs"]
mod credential_api;
mod delivery;
mod errors;
pub(crate) mod harness;
mod route;
#[path = "usage_api.rs"]
mod usage_api;
pub(super) mod workspace;

use super::{Client, ClientError, ErrorKind, Operation, Request, Result, decode};
use crate::model::{Exec, Sandbox};
use crate::net::endpoint::Endpoint;
use crate::net::iroh::IrohOptions;
use crate::net::transport::{Transport, runtime};
pub use errors::{OWN_BOX, server_error_message};
#[cfg(test)]
pub(crate) use route::create_box_body_for_test;
pub(super) use route::valid_id;
use route::{Call, agent, box_path, create_box_call, get, get_with_legacy, route};
use serde_json::Value;
use std::time::Duration;

const DEFAULT_DEADLINE: Duration = Duration::from_secs(15);
/// Lifecycle changes wait for the box; archive only records an intent.
const LIFECYCLE_DEADLINE: Duration = Duration::from_secs(30 * 60);
const ARCHIVE_DEADLINE: Duration = Duration::from_secs(30);

pub struct ApiClient {
    transport: Transport,
}

impl ApiClient {
    pub fn new(endpoint: Endpoint, iroh: IrohOptions) -> ApiClient {
        ApiClient { transport: Transport::new(endpoint, iroh) }
    }
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum ExecRecord {
    Wrapped { exec: Exec },
    Direct(Exec),
}

impl ExecRecord {
    fn exec(self) -> Exec {
        match self {
            Self::Wrapped { exec } | Self::Direct(exec) => exec,
        }
    }
}

impl ApiClient {
    fn call(&self, call: Call) -> Result<Vec<u8>> {
        self.call_response(call).map(|response| response.body)
    }

    fn pool_inventory(&self, request: &Request) -> Result<Vec<u8>> {
        let body = self.call(route(request)?)?;
        let project = valid_id(request.project_id.as_deref(), "project")?;
        let placement = runtime().block_on(self.transport.request(
            "GET",
            &format!("/projects/{project}"),
            None,
            DEFAULT_DEADLINE,
        ))?;
        if !(200..300).contains(&placement.status) {
            return Err(ClientError::new(format!("Could not read default pool (HTTP {})", placement.status)));
        }
        let mut inventory: serde_json::Value = super::decode(request.operation, &body)?;
        let project: serde_json::Value = super::decode(request.operation, &placement.body)?;
        let fields = inventory.as_object_mut().ok_or_else(|| ClientError::new("Invalid pool inventory"))?;
        fields.insert("defaultPoolId".into(), project["defaultPoolId"].clone());
        Ok(serde_json::to_vec(&inventory).expect("JSON"))
    }

    fn call_response(&self, call: Call) -> Result<crate::net::transport::Response> {
        let mut res =
            runtime().block_on(self.transport.request(call.method, &call.path, call.body.clone(), call.deadline))?;
        if res.status == 404
            && let Some(legacy) = &call.legacy
        {
            res = runtime().block_on(self.transport.request(call.method, legacy, call.body, call.deadline))?;
        }
        if (200..300).contains(&res.status) {
            return Ok(res);
        }
        let message = server_error_message(&res.body);
        let kind = match res.status {
            401 | 403 => ErrorKind::Unauthorized,
            502..=504 => ErrorKind::Transport,
            _ => ErrorKind::Other,
        };
        let message = if message.is_empty() { format!("The server answered {}", res.status) } else { message };
        Err(ClientError { message, kind, http_status: Some(res.status), step: None })
    }
}
impl Client for ApiClient {
    fn project_events(
        self: std::sync::Arc<Self>,
        project: String,
        publish: super::events::Publish,
    ) -> Option<super::EventTask> {
        let id = valid_id(Some(&project), "project").ok()?;
        Some(Box::pin(async move {
            super::events::subscribe(&self.transport, &format!("/projects/{id}/events"), &project, publish).await;
        }))
    }

    fn retire_transport(&self) {
        runtime().block_on(self.transport.retire_iroh());
    }

    fn terminal_transport(&self) -> Option<&Transport> {
        Some(&self.transport)
    }

    fn audit_recording(&self, request: &Request) -> Result<super::AuditRecording> {
        let response = self.audit_body(request)?;
        Ok(super::AuditRecording { bytes: response.body, truncated_from: response.recording_truncated_from })
    }

    fn port_tunnel<'a>(
        &'a self,
        project: &'a str,
        sandbox: &'a str,
        port: &'a crate::features::services::ReportedPort,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<crate::net::transport::WebSocket>> + Send + 'a>>
    {
        Box::pin(async move {
            let project = valid_id(Some(project), "project")?;
            let sandbox = valid_id(Some(sandbox), "box")?;
            let base = format!("/projects/{project}/sandboxes/{sandbox}");
            // A cached inventory row can outlive a stop on another client.
            let response = self.transport.request("GET", &base, None, DEFAULT_DEADLINE).await?;
            if response.status != 200 {
                return Err(ClientError::new(format!("Couldn’t read the task: HTTP {}", response.status)));
            }
            let info: crate::model::Sandbox = super::decode(Operation::Sandbox, &response.body)?;
            if !info.runtime_confirmed_running() {
                return Err(ClientError::new("Task is not running. Start it to open its services."));
            }
            let network = if port.is_udp() { "udp" } else { "tcp" };
            let query = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("host", port.dial_host())
                .append_pair("port", &port.port.to_string())
                .finish();
            let suffix = format!("/{network}/attach?{query}");
            tokio::time::timeout(Duration::from_secs(30), async {
                let result = self.transport.websocket(&format!("{base}/agent{suffix}")).await;
                if result.as_ref().is_err_and(|e| e.http_status == Some(404)) {
                    self.transport.websocket(&format!("/api{base}{suffix}")).await
                } else {
                    result
                }
            })
            .await
            .map_err(|_| ClientError::new("Opening the port tunnel timed out"))?
        })
    }

    fn files<'a>(
        &'a self,
        project: &'a str,
        sandbox: &'a str,
        path: &'a str,
        operation: super::files::FileOp,
        progress: super::files::Progress,
    ) -> super::files::FileFuture<'a> {
        Box::pin(async move {
            let project = valid_id(Some(project), "project")?;
            let sandbox = valid_id(Some(sandbox), "box")?;
            let base = format!("/projects/{project}/sandboxes/{sandbox}");
            let res = self.transport.request("GET", &base, None, DEFAULT_DEADLINE).await?;
            if res.status != 200 {
                let mut error = ClientError::new(server_error_message(&res.body));
                error.http_status = Some(res.status);
                if matches!(res.status, 401 | 403) {
                    error.kind = ErrorKind::Unauthorized;
                }
                return Err(error);
            }
            let b: crate::model::Sandbox = serde_json::from_slice(&res.body).map_err(super::files::file_error)?;
            if !b.runtime_confirmed_running() {
                return Err(ClientError::new("Start this task to open its files."));
            }
            super::files::request(&self.transport, &base, path, operation, progress).await
        })
    }

    fn perform(&self, request: &Request) -> Result<Vec<u8>> {
        if matches!(
            request.operation,
            Operation::HarnessDetails
                | Operation::HarnessChanges
                | Operation::SaveHarnessChanges
                | Operation::DiscardHarnessChanges
        ) {
            return self.harness(request);
        }
        if matches!(
            request.operation,
            Operation::CredentialDetails
                | Operation::UpdateSecretLimits
                | Operation::RotateToken
                | Operation::DeleteSecret
        ) {
            return runtime().block_on(self.credential(request));
        }
        if request.operation.is_approval() {
            return runtime().block_on(self.approval(request));
        }
        if matches!(request.operation, Operation::Usage | Operation::UsageHeaders)
            || request.operation == Operation::AuditBody && request.kind.as_deref() == Some("quota")
        {
            return runtime().block_on(self.quota(request));
        }
        match request.operation {
            Operation::Services | Operation::Files => {
                let message = if request.operation == Operation::Services {
                    "Start this task to open its services and ports."
                } else {
                    "Start this task to open its files."
                };
                self.read_running_box(&box_path(request)?, request, message)?;
                self.call(route(request)?)
            }
            Operation::NewShell => self.new_shell(request),
            Operation::CloseShell => self.close_shell(request),
            Operation::PoolResources => self.pool_inventory(request),
            Operation::CreateBox => self.create_box(request),
            Operation::DeliverSource => self.deliver_source(request),
            Operation::Audit => self.audit(request),
            Operation::AuditBody | Operation::SaveAuditBody => self.audit_body(request).map(|response| response.body),
            Operation::Tools => self.tools(request),
            Operation::OpenTool | Operation::NewAgent => self.open_workspace_session(request),
            _ => {
                let call = route(request)?;
                if request.operation == Operation::BoxAction && request.action.as_deref() == Some("purge") {
                    let base = call.path.strip_suffix("/purge").expect("purge path");
                    let read = runtime().block_on(self.transport.request("GET", base, None, DEFAULT_DEADLINE))?;
                    let archived = read.status == 200
                        && super::decode::<Sandbox>(Operation::Sandboxes, &read.body)
                            .is_ok_and(|b| Some(b.id.as_str()) == request.sandbox_id.as_deref() && b.can_purge());
                    if !archived {
                        return Err(ClientError::new("Only archived tasks can be purged from the desktop."));
                    }
                }
                self.call(call)
            }
        }
    }
}

/// The box's source, resolved from this computer's Git. When the named repository can't be read
/// here and the request offers a public one to start from, that is used instead; the error is the
/// named repository's own when neither reads.
fn resolve_source(
    request: &Request,
    resolve: &dyn Fn(&str) -> std::result::Result<Value, String>,
) -> Result<Option<Value>> {
    let named = |r: &Option<String>| r.as_deref().map(str::trim).filter(|repo| !repo.is_empty()).map(str::to_owned);
    let Some(repository) = named(&request.repository) else { return Ok(None) };
    match resolve(&repository) {
        Ok(source) => Ok(Some(source)),
        Err(error) => match named(&request.repository_fallback).filter(|f| *f != repository) {
            Some(fallback) => resolve(&fallback).map(Some).map_err(|_| ClientError::new(error)),
            None => Err(ClientError::new(error)),
        },
    }
}

impl ApiClient {
    fn create_box(&self, request: &Request) -> Result<Vec<u8>> {
        let project = format!("/projects/{}", valid_id(request.project_id.as_deref(), "project")?);
        let source = resolve_source(request, &|repository| {
            let repository = super::source::parse(repository)?;
            let pinned = super::source::resolve(&repository)?;
            Ok(super::source::source_json(&repository, &pinned))
        })?;
        let call = create_box_call(request, &project, source)?;
        let uncertain =
            || ClientError::new("The server may have created the task. Refresh the task list before retrying.");
        let body = self.call(call).map_err(|mut error| {
            if error.http_status.is_none() || error.kind == ErrorKind::Transport {
                return uncertain();
            }
            if let Some(secrets) = request.payload.as_ref().and_then(|payload| payload["secrets"].as_array()) {
                for value in secrets.iter().filter_map(|secret| secret["value"].as_str()).filter(|v| !v.is_empty()) {
                    let escaped = serde_json::to_string(value).expect("JSON string");
                    error.message = error.message.replace(&escaped[1..escaped.len() - 1], "<redacted>");
                    error.message = error.message.replace(value, "<redacted>");
                }
            }
            error
        })?;
        let created: Sandbox = decode(Operation::CreateBox, &body).map_err(|_| uncertain())?;
        if Some(created.project_id.as_str()) != request.project_id.as_deref()
            || valid_id(Some(&created.id), "box").is_err()
        {
            return Err(uncertain());
        }
        Ok(body)
    }

    /// Wait for the server to take a new box's repository, then report it delivered. It blocks until
    /// then, so it runs on its own worker, after the box exists.
    fn deliver_source(&self, request: &Request) -> Result<Vec<u8>> {
        struct Box<'a> {
            client: &'a ApiClient,
            base: String,
        }
        impl delivery::Server for Box<'_> {
            fn sandbox(&mut self) -> Result<serde_json::Value> {
                decode(Operation::Sandbox, &self.client.call(get(self.base.clone()))?)
            }

            fn complete(&mut self, sources: serde_json::Value) -> Result<()> {
                self.client
                    .call(Call {
                        method: "POST",
                        path: format!("{}/complete-source-push", self.base),
                        body: Some(serde_json::to_vec(&sources).expect("JSON")),
                        deadline: DEFAULT_DEADLINE,
                        legacy: None,
                    })
                    .map(drop)
            }

            fn wait(&mut self, pause: Duration) {
                std::thread::sleep(pause);
            }
        }
        delivery::deliver(&mut Box { client: self, base: box_path(request)? })?;
        Ok(b"{}".to_vec())
    }

    fn read_running_box(&self, base: &str, request: &Request, message: &str) -> Result<()> {
        let b: Sandbox = decode(request.operation, &self.call(get(base.into()))?)?;
        if Some(b.id.as_str()) != request.sandbox_id.as_deref() || !b.runtime_confirmed_running() {
            return Err(ClientError::new(message));
        }
        Ok(())
    }

    fn new_shell(&self, request: &Request) -> Result<Vec<u8>> {
        let base = box_path(request)?;
        let start_required = "Start this task to open a shell.";
        self.read_running_box(&base, request, start_required)?;
        let uncertain = |e: ClientError| {
            if e.http_status.is_none() || e.kind == ErrorKind::Transport {
                ClientError::new(format!("Shell creation may have succeeded. Refresh terminals before retrying: {e}"))
            } else {
                e
            }
        };
        let data = self.call(route(request)?).map_err(uncertain)?;
        let created = decode::<ExecRecord>(Operation::NewShell, &data).map_err(uncertain)?.exec();
        let id = valid_id(Some(&created.id), "shell").map_err(uncertain)?;
        if id == "primary" || created.is_harness() || created.metadata.contains_key("tool") {
            return Err(ClientError::new("The server returned an invalid new shell identity."));
        }
        let route = format!("/execs/{id}");
        let accepted =
            |e: ClientError| ClientError::new(format!("Shell {id} was created. Refresh before retrying: {e}"));
        self.read_running_box(&base, request, start_required).map_err(accepted)?;
        self.call(agent(&base, &format!("{route}/start"), "POST", None)).map_err(accepted)?;
        let fetched = self.call(agent(&base, &route, "GET", None)).map_err(accepted)?;
        let confirmed = decode::<ExecRecord>(Operation::NewShell, &fetched).map_err(accepted)?.exec();
        if confirmed.id != id || !confirmed.is_shell() {
            return Err(accepted(ClientError::new("The server returned an invalid shell.")));
        }
        Ok(match serde_json::from_slice::<serde_json::Value>(&fetched) {
            Ok(body) if body.get("exec").is_some() => serde_json::to_vec(&body["exec"]).expect("JSON value"),
            _ => fetched,
        })
    }

    fn close_shell(&self, request: &Request) -> Result<Vec<u8>> {
        let base = box_path(request)?;
        let id = valid_id(request.exec_id.as_deref(), "shell")?;
        if id == "primary" {
            return Err(ClientError::new("Only a live shell terminal can be closed."));
        }
        let route = format!("/execs/{id}");
        let body = self.call(agent(&base, &route, "GET", None))?;
        let current = decode::<ExecRecord>(Operation::CloseShell, &body)?.exec();
        if current.id != id || !current.is_shell() || current.observed_at.is_some() {
            return Err(ClientError::new("Only a live shell terminal can be closed."));
        }
        self.call(self::route(request)?)
    }
}

#[cfg(test)]
mod tests;
