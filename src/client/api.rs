//! The Discobox REST API, called directly: the companion's request surface
//! (`Companion/internal/bridge`) without the Go process in between.

#[path = "approval_api.rs"]
mod approval_api;
#[path = "credential_api.rs"]
mod credential_api;
mod delivery;
pub(crate) mod harness;
#[path = "usage_api.rs"]
mod usage_api;
pub(super) mod workspace;

use super::{Client, ClientError, ErrorKind, Operation, Request, Result, decode};
use crate::model::{Exec, Sandbox};
use crate::net::endpoint::Endpoint;
use crate::net::iroh::IrohOptions;
use crate::net::transport::{Transport, runtime};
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

/// The companion's identifier rule: letters, digits, `_ - . :` and at most 256 bytes.
pub(super) fn valid_id(id: Option<&str>, what: &str) -> Result<String> {
    let id = id.unwrap_or("");
    if id.is_empty()
        || matches!(id, "." | "..")
        || id.len() > 256
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
    {
        return Err(ClientError::new(format!("invalid {what} identifier")));
    }
    Ok(id.to_string())
}

struct Call {
    method: &'static str,
    path: String,
    body: Option<Vec<u8>>,
    deadline: Duration,
    /// The frozen `/api/…` alias, tried when a server older than the `/agent/` routes answers 404.
    legacy: Option<String>,
}

fn get(path: String) -> Call {
    Call { method: "GET", path, body: None, deadline: DEFAULT_DEADLINE, legacy: None }
}

fn get_with_legacy(path: String) -> Call {
    Call { legacy: Some(format!("/api{path}")), ..get(path) }
}

fn agent(base: &str, suffix: &str, method: &'static str, body: Option<&[u8]>) -> Call {
    Call {
        method,
        path: format!("{base}/agent{suffix}"),
        body: body.map(<[u8]>::to_vec),
        deadline: DEFAULT_DEADLINE,
        legacy: Some(format!("/api{base}{suffix}")),
    }
}

fn box_path(req: &Request) -> Result<String> {
    let project = valid_id(req.project_id.as_deref(), "project")?;
    let sandbox = valid_id(req.sandbox_id.as_deref(), "box")?;
    Ok(format!("/projects/{project}/sandboxes/{sandbox}"))
}

/// The create request. A repository is named by `source` (`config.source`), which the caller pins
/// first because that needs the network; `route` alone only builds an empty box.
fn create_box_call(req: &Request, project: &str, source: Option<serde_json::Value>) -> Result<Call> {
    use serde_json::json;

    if source.is_none() && req.repository.as_deref().is_some_and(|repo| !repo.trim().is_empty()) {
        return Err(ClientError::new("The repository must be read before the box is created."));
    }
    // `name` and `tags` aren't in the create body: the box is made under a handle, then named and
    // tagged with `PATCH …/meta` (the box action `meta`), as `discobox rename` and `discobox tag` do.
    let harness = valid_id(req.harness_id.as_deref(), "harness")?;
    let name = format!("box-{:016x}", rand::random::<u64>());
    let mut body = json!({ "config": { "name": name, "harnessConfigId": harness } });
    if let Some(source) = source {
        body["config"]["source"] = source;
    }
    if let Some(prompt) = req.prompt.as_deref().filter(|prompt| !prompt.trim().is_empty()) {
        body["config"]["prompt"] = json!([prompt]);
    }
    if let Some(secrets) = req.payload.as_ref().and_then(|payload| payload.get("secrets")) {
        body["config"]["secrets"] = secrets.clone();
    }
    // `CreateSandboxBody.bindings`: secrets bound in the transaction that makes the box.
    if let Some(bindings) = req.payload.as_ref().and_then(|payload| payload.get("bindings")) {
        body["bindings"] = bindings.clone();
    }
    if let Some(pool) = req.pool_id.as_deref() {
        body["poolId"] = json!(valid_id(Some(pool), "pool")?);
    }
    if req.discobox_api == Some(true) {
        body["discoboxApi"] = json!(true);
    }
    Ok(Call {
        method: "POST",
        path: format!("{project}/sandboxes"),
        body: Some(serde_json::to_vec(&body).expect("JSON")),
        deadline: DEFAULT_DEADLINE,
        legacy: None,
    })
}

/// The create body as it goes on the wire, for the spec pins.
#[cfg(test)]
pub(crate) fn create_box_body_for_test(req: &Request) -> serde_json::Value {
    let call = create_box_call(req, "/projects/p", None).expect("a create");
    serde_json::from_slice(&call.body.expect("a body")).expect("JSON")
}

fn route(req: &Request) -> Result<Call> {
    use Operation::*;
    match req.operation {
        ServerPeer => return Ok(get("/server/peer".into())),
        DefaultProject => return Ok(get("/projects/default".into())),
        _ => {}
    }
    let project = format!("/projects/{}", valid_id(req.project_id.as_deref(), "project")?);
    match req.operation {
        PoolResources => return Ok(get(format!("{project}/pools"))),
        Secrets => return Ok(get(format!("{project}/secrets"))),
        SetDefaultHarness => {
            let harness = valid_id(req.harness_id.as_deref(), "harness")?;
            return Ok(Call { method: "PUT", ..get(format!("{project}/harness-configs/{harness}/default")) });
        }
        Harnesses => return Ok(get(format!("{project}/harness-configs"))),
        Sandboxes => return Ok(get(format!("{project}/sandboxes"))),
        CreateBox => return create_box_call(req, &project, None),
        Approvals => return Ok(get(format!("{project}/approval-requests?status=pending"))),
        PoolConfiguration => {
            let pool = valid_id(req.pool_id.as_deref(), "pool")?;
            return Ok(get(format!("{project}/pools/{pool}")));
        }
        _ if matches!(req.operation, UpdatePoolProxy | ClearPoolCache) => {
            return Err(ClientError::new("Pool changes are available in the demo."));
        }
        _ => {}
    }
    let sandbox = valid_id(req.sandbox_id.as_deref(), "box")?;
    let base = format!("{project}/sandboxes/{sandbox}");
    // Reads answered by the box's agent: `/projects/…/agent/…`, with the old alias as fallback.
    let agent_get = |suffix: String| agent(&base, &suffix, "GET", None);
    match req.operation {
        Sandbox => Ok(get(base)),
        Execs => Ok(agent_get("/execs".into())),
        Services => Ok(agent_get("/services".into())),
        Files => {
            let path = req.remote_path.as_deref().unwrap_or_default();
            let query = url::form_urlencoded::Serializer::new(String::new()).append_pair("path", path).finish();
            Ok(agent_get(format!("/files/list?{query}")))
        }
        Screen => {
            let exec = valid_id(req.exec_id.as_deref(), "terminal")?;
            if exec == "primary" {
                return Err(ClientError::new("select a concrete exec; virtual primary is not supported"));
            }
            Ok(agent_get(format!("/execs/{exec}/screen?scrollback=250")))
        }
        NewShell => Ok(agent(
            &base,
            "/execs?wait=ready",
            "POST",
            Some(br#"{"shell":true,"tty":true,"cols":100,"rows":30,"env":{"TERM":"xterm-256color"}}"#),
        )),
        CloseShell => {
            let id = valid_id(req.exec_id.as_deref(), "shell")?;
            if id == "primary" {
                return Err(ClientError::new("Only a live shell terminal can be closed."));
            }
            Ok(agent(&base, &format!("/execs/{id}"), "DELETE", None))
        }
        BoxAction => {
            let action = req.action.as_deref().unwrap_or("");
            let lifecycle = |path: String, body: Option<&str>| Call {
                method: "POST",
                path,
                body: body.map(|b| b.as_bytes().to_vec()),
                deadline: LIFECYCLE_DEADLINE,
                legacy: None,
            };
            match action {
                "start" | "stop" | "upgrade" => Ok(lifecycle(format!("{base}/{action}"), Some("{}"))),
                "restart" | "repair" | "unarchive" | "purge" => Ok(lifecycle(format!("{base}/{action}"), None)),
                "archive" => {
                    Ok(Call { method: "DELETE", path: base, body: None, deadline: ARCHIVE_DEADLINE, legacy: None })
                }
                "meta" => {
                    let mut body = serde_json::Map::new();
                    if let Some(name) = req.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                        if name.len() > 128 || name.chars().any(char::is_control) {
                            return Err(ClientError::new("name must be one printable line of 1–128 bytes"));
                        }
                        body.insert("name".into(), serde_json::json!(name));
                    }
                    if let Some(tags) = &req.tags {
                        // UpdateSandboxMetaBody: name, description, setTags, removeTags, and nothing else.
                        body.insert("setTags".into(), serde_json::json!(tags));
                    }
                    if body.is_empty() {
                        return Err(ClientError::new("There is nothing to name or tag."));
                    }
                    Ok(Call {
                        method: "PATCH",
                        path: format!("{base}/meta"),
                        body: Some(serde_json::to_vec(&body).unwrap()),
                        deadline: DEFAULT_DEADLINE,
                        legacy: None,
                    })
                }
                "rename" => {
                    let name = req.name.as_deref().unwrap_or("").trim();
                    if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
                        return Err(ClientError::new("name must be one printable line of 1–128 bytes"));
                    }
                    let body = serde_json::to_vec(&serde_json::json!({ "name": name })).unwrap();
                    Ok(Call {
                        method: "PATCH",
                        path: format!("{base}/meta"),
                        body: Some(body),
                        deadline: DEFAULT_DEADLINE,
                        legacy: None,
                    })
                }
                other => Err(ClientError::new(format!("{other:?} is not a box action"))),
            }
        }
        other => Err(ClientError::new(format!("{other:?} isn’t available in this version of the app yet"))),
    }
}

/// The reason inside the `{"error": "..."}` envelope every hop answers with.
pub fn server_error_message(body: &[u8]) -> String {
    #[derive(serde::Deserialize)]
    struct Wrapped {
        error: String,
    }
    let message = match serde_json::from_slice::<Wrapped>(body) {
        Ok(w) if !w.error.trim().is_empty() => w.error.trim().to_string(),
        _ => String::from_utf8_lossy(body).trim().to_string(),
    };
    calm_refusal(message)
}

/// What the server says when the caller's own identity isn't allowed to do something, as a
/// sentence a person can read. A box (or a manager) that this sign-in doesn't lead answers
/// `direct parent permission required: … run \`discobox adopt …\``, and a sign-in that lacks a role
/// answers `sandbox role permission required for GET /projects/…`. Both are about who is asking, so
/// the page that shows them says so calmly instead of printing a CLI hint nobody here can run.
fn calm_refusal(message: String) -> String {
    calm_refusal_in(message, crate::hosts::own_box_id())
}

/// What a box is told when it asks the server to open itself.
pub const OWN_BOX: &str = "A box can\u{2019}t open itself through the server.";

fn calm_refusal_in(message: String, own: Option<&str>) -> String {
    if message.contains("direct parent permission required") && own.is_some_and(|own| message.contains(own)) {
        OWN_BOX.to_owned()
    } else if message.contains("direct parent permission required") {
        "This sign-in doesn\u{2019}t lead this box, so Discobox can\u{2019}t open it from here.".to_owned()
    } else if message.contains("role permission required") {
        "This sign-in isn\u{2019}t allowed to read that here.".to_owned()
    } else {
        message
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
                return Err(ClientError::new(format!("Couldn’t read the box: HTTP {}", response.status)));
            }
            let info: crate::model::Sandbox = super::decode(Operation::Sandbox, &response.body)?;
            if !info.has_running_runtime() {
                return Err(ClientError::new("Box is not running. Start it to open its services."));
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
            if !b.has_running_runtime() {
                return Err(ClientError::new("Start this box to open its files."));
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
                    "Start this box to open its services and ports."
                } else {
                    "Start this box to open its files."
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
                        return Err(ClientError::new("Only archived boxes can be purged from the desktop."));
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
            || ClientError::new("The server may have created the box. Refresh the box list before retrying.");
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
        if Some(b.id.as_str()) != request.sandbox_id.as_deref() || !b.has_running_runtime() {
            return Err(ClientError::new(message));
        }
        Ok(())
    }

    fn new_shell(&self, request: &Request) -> Result<Vec<u8>> {
        let base = box_path(request)?;
        let start_required = "Start this box to open a shell.";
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
mod tests {
    use super::*;

    use serde_json::json;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    fn create_request(repository: &str, fallback: Option<&str>) -> Request {
        let mut request = Request::new(Operation::CreateBox).project("p");
        request.repository = Some(repository.into());
        request.repository_fallback = fallback.map(str::to_owned);
        request
    }

    /// A new or private configuration repository can't be read by this computer's Git: the public
    /// seed starts the box instead of the whole create failing before it is sent.
    #[test]
    fn an_unreadable_source_falls_back_to_the_public_seed() {
        let reads = |r: &str| match r {
            "acme/seed" => Ok(json!({ "url": "seed" })),
            other => Err(format!("{other} doesn’t exist")),
        };
        let pick = |request: &Request| resolve_source(request, &reads);
        let got = pick(&create_request("acme/manager-new", Some("acme/seed"))).unwrap();
        assert_eq!(got, Some(json!({ "url": "seed" })), "the seed starts the box");
        // Without a seed, or when the seed doesn't read either, the named repository's own error.
        let e = pick(&create_request("acme/manager-new", None)).unwrap_err();
        assert_eq!(e.message, "acme/manager-new doesn’t exist");
        let e = pick(&create_request("acme/manager-new", Some("acme/other"))).unwrap_err();
        assert_eq!(e.message, "acme/manager-new doesn’t exist");
        // A source that reads is used as it is, whatever the seed.
        assert_eq!(pick(&create_request("acme/seed", Some("acme/other"))).unwrap(), Some(json!({ "url": "seed" })));
        assert_eq!(pick(&Request::new(Operation::CreateBox)).unwrap(), None);
    }

    struct Exchange {
        method: &'static str,
        path: String,
        status: u16,
        response: &'static str,
    }

    fn get_reply(path: impl Into<String>, status: u16, response: &'static str) -> Exchange {
        Exchange { method: "GET", path: path.into(), status, response }
    }

    fn with_http_script(script: Vec<Exchange>, test: impl FnOnce(ApiClient)) {
        let rt = runtime();
        let listener = rt.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let endpoint = Endpoint::Http(format!("http://{}", listener.local_addr().unwrap()));
        let server = rt.spawn(async move {
            for Exchange { method, path, status, response } in script {
                let (socket, _) = listener.accept().await.unwrap();
                let mut socket = BufReader::new(socket);
                let mut line = String::new();
                socket.read_line(&mut line).await.unwrap();
                assert_eq!(line, format!("{method} {path} HTTP/1.1\r\n"));
                let mut length = 0;
                loop {
                    line.clear();
                    assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                if method == "POST" {
                    let mut body = vec![0; length];
                    socket.read_exact(&mut body).await.unwrap();
                    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"candidateId":"candidate"}));
                }
                let reply = format!(
                    "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                    response.len()
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        test(ApiClient::new(endpoint, IrohOptions::default()));
        rt.block_on(async { tokio::time::timeout(Duration::from_secs(5), server).await.unwrap().unwrap() });
    }

    #[test]
    fn harness_changes_use_canonical_reads_and_fall_back_for_legacy_writes() {
        const BOX: &str = "/projects/p/sandboxes/b";
        const OWNER: &str =
            r#"{"id":"b","config":{"harnessConfigId":"h"},"runtime":{"state":"ready","runtimeState":"running"}}"#;
        const PREVIEW: &str =
            r#"{"candidateId":"candidate","harnessConfigId":"h","state":"pending","files":[{"path":"config"}]}"#;
        let path = format!("{BOX}/harness-config-changes");
        let mut request = Request::new(Operation::SaveHarnessChanges).project("p").sandbox("b");
        request.harness_id = Some("h".into());
        let preview: Value = serde_json::from_str(PREVIEW).unwrap();
        request.payload = Some(json!({
            "candidateId":"candidate",
            "fingerprint":crate::harness_management::fingerprint(&preview)
        }));
        for legacy in [false, true] {
            let mut script = vec![get_reply(BOX, 200, OWNER)];
            let action = format!("{path}/save");
            if legacy {
                script.extend([
                    get_reply(&path, 404, ""),
                    get_reply(format!("/api{path}"), 200, PREVIEW),
                    Exchange { method: "POST", path: action.clone(), status: 404, response: "" },
                    Exchange { method: "POST", path: format!("/api{action}"), status: 200, response: "{}" },
                ]);
            } else {
                script.extend([
                    get_reply(&path, 200, PREVIEW),
                    Exchange { method: "POST", path: action, status: 200, response: "{}" },
                ]);
            }
            with_http_script(script, |client| assert_eq!(client.perform(&request).unwrap(), b"{}"));
        }

        request.operation = Operation::HarnessChanges;
        with_http_script(
            vec![get_reply(BOX, 200, OWNER), get_reply(&path, 404, ""), get_reply(format!("/api{path}"), 404, "")],
            |client| {
                let body = client.perform(&request).unwrap();
                assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["changes"]["state"], "unsupported");
            },
        );
    }

    fn audit_request() -> Request {
        let mut request = Request::new(Operation::AuditBody).project("p").sandbox("b").action("response");
        request.pool_id = Some("pool".into());
        request
    }

    #[test]
    fn audit_recording_tries_legacy_only_after_a_canonical_404() {
        let mut request = audit_request();
        request.request_id = Some("http_1".into());
        let path = "/projects/p/pools/pool/audit/http/http_1/response-body?sandboxId=b";
        with_http_script(vec![get_reply(path, 200, "canonical")], |client| {
            assert_eq!(client.audit_recording(&request).unwrap().bytes, b"canonical");
        });
        with_http_script(vec![get_reply(path, 404, ""), get_reply(format!("/api{path}"), 200, "legacy")], |client| {
            assert_eq!(client.audit_recording(&request).unwrap().bytes, b"legacy");
        });
        with_http_script(vec![get_reply(path, 403, "")], |client| {
            assert_eq!(client.audit_recording(&request).err().unwrap().http_status, Some(403));
        });
    }

    #[test]
    fn quota_recording_tries_legacy_only_after_a_canonical_404() {
        let mut request = audit_request().named("codex");
        request.record_id = Some("http_1".into());
        request.kind = Some("quota".into());
        let base = "/projects/p/pools/pool/audit/http/http_1";
        let path = format!("{base}/response-body?sandboxId=b");
        let detail =
            || get_reply(format!("{base}?sandboxId=b"), 200, r#"{"url":"https://chatgpt.com/backend-api/wham/usage"}"#);
        for (replies, expected) in [
            (vec![get_reply(&path, 200, "canonical")], json!("canonical")),
            (vec![get_reply(&path, 404, ""), get_reply(format!("/api{path}"), 200, "legacy")], json!("legacy")),
            (vec![get_reply(&path, 403, "")], Value::Null),
        ] {
            let mut script = vec![detail()];
            script.extend(replies);
            with_http_script(script, |client| {
                let body = client.perform(&request).unwrap();
                assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["text"], expected);
            });
        }
    }

    #[test]
    fn shell_routes_use_agent_and_support_a_legacy_alias() {
        let new = route(&Request::new(Operation::NewShell).project("p").sandbox("b")).unwrap();
        assert_eq!((new.method, new.path.as_str()), ("POST", "/projects/p/sandboxes/b/agent/execs?wait=ready"));
        assert_eq!(new.legacy.as_deref(), Some("/api/projects/p/sandboxes/b/execs?wait=ready"));
        let body: serde_json::Value = serde_json::from_slice(&new.body.unwrap()).unwrap();
        assert_eq!(body["shell"], true);
        assert_eq!(body["tty"], true);

        let request = Request::new(Operation::CloseShell).project("p").sandbox("b");
        let close = route(&request.clone().exec("shell-1")).unwrap();
        assert_eq!((close.method, close.path.as_str()), ("DELETE", "/projects/p/sandboxes/b/agent/execs/shell-1"));
        assert_eq!(close.legacy.as_deref(), Some("/api/projects/p/sandboxes/b/execs/shell-1"));
        assert!(route(&request.clone().exec("primary")).is_err());
        assert!(route(&request.exec("..")).is_err());
    }

    #[test]
    fn create_box_posts_without_a_local_source_or_a_legacy_retry() {
        let mut request = Request::new(Operation::CreateBox).project("p");
        request.harness_id = Some("h".into());
        let empty = route(&request).unwrap();
        assert_eq!((empty.method, empty.path.as_str()), ("POST", "/projects/p/sandboxes"));
        assert!(empty.legacy.is_none());
        let body: Value = serde_json::from_slice(&empty.body.unwrap()).unwrap();
        let name = body["config"]["name"].as_str().unwrap();
        assert!(name.starts_with("box-"));
        assert_eq!(body, json!({"config": {"name": name, "harnessConfigId": "h"}}));

        let secrets = json!([{"env": "TOKEN", "host": "mcp.example.com", "value": "fixture-token"}]);
        request.repository = Some(" ".into());
        request.prompt = Some("Set up a workspace.".into());
        request.pool_id = Some("pool".into());
        request.discobox_api = Some(true);
        request.payload = Some(json!({"secrets": secrets}));
        let body: Value = serde_json::from_slice(&route(&request).unwrap().body.unwrap()).unwrap();
        assert_eq!(
            body,
            json!({
                "poolId": "pool",
                "discoboxApi": true,
                "config": {
                    "name": body["config"]["name"],
                    "harnessConfigId": "h",
                    "prompt": ["Set up a workspace."],
                    "secrets": secrets
                }
            })
        );
        // A repository is pinned first (`create_box`), so `route` alone refuses to guess it.
        request.repository = Some("example/project".into());
        assert!(route(&request).is_err());
    }

    /// The onboarding box's create: the harness and the prompt. Its name and tags go with
    /// `PATCH …/meta`, not in this body.
    #[test]
    fn creating_the_onboarding_box_sends_the_harness_and_prompt_and_leaves_name_and_tags_to_meta() {
        let mut request = Request::new(Operation::CreateBox).project("p");
        request.harness_id = Some("claude".into());
        request.prompt = Some("Ask which repository.".into());
        request.name = Some("Getting started".into());
        request.tags = Some([("onboarding".to_owned(), String::new())].into());
        let call = route(&request).expect("tags no longer refuse a create");
        assert_eq!((call.method, call.path.as_str()), ("POST", "/projects/p/sandboxes"));
        let body: Value = serde_json::from_slice(&call.body.unwrap()).unwrap();
        let name = body["config"]["name"].as_str().unwrap().to_owned();
        assert!(name.starts_with("box-"), "a handle, not the display name");
        assert_eq!(
            body,
            json!({"config": {"name": name, "harnessConfigId": "claude", "prompt": ["Ask which repository."]}})
        );
    }

    /// Create it: a manager is a box with the Discobox API, which is what lets it start workers.
    /// The `manager` tag alone would not.
    #[test]
    fn a_managers_create_body_turns_the_discobox_api_on_and_carries_its_source_and_job() {
        let mut request = Request::new(Operation::CreateBox).project("p");
        request.harness_id = Some("claude".into());
        request.prompt = Some("You are m. Your standing job: triage.".into());
        request.discobox_api = Some(true);
        request.tags = Some([("manager".to_owned(), String::new())].into());
        let source = json!({"url": "https://github.com/acme/factory.git"});
        let call = create_box_call(&request, "/projects/p", Some(source.clone())).unwrap();
        let body: Value = serde_json::from_slice(&call.body.unwrap()).unwrap();
        assert_eq!(
            body,
            json!({
                "discoboxApi": true,
                "config": {
                    "name": body["config"]["name"],
                    "harnessConfigId": "claude",
                    "source": source,
                    "prompt": ["You are m. Your standing job: triage."]
                }
            })
        );
        assert!(body.get("delegate").is_none() && body["config"].get("secrets").is_none(), "no secret is shared");
    }

    /// `PATCH …/meta` takes UpdateSandboxMetaBody: name, description, setTags, removeTags and
    /// nothing else (`additionalProperties: false`), so a stray key is a refusal.
    #[test]
    fn naming_and_tagging_a_box_patches_its_meta_with_the_keys_the_server_accepts() {
        let mut request = Request::new(Operation::BoxAction).project("p").sandbox("s").action("meta");
        request.name = Some(" terraform-manager ".into());
        request.tags = Some([("manager".to_owned(), String::new()), ("repo".to_owned(), "acme/x".to_owned())].into());
        let call = route(&request).unwrap();
        assert_eq!((call.method, call.path.as_str()), ("PATCH", "/projects/p/sandboxes/s/meta"));
        let body: Value = serde_json::from_slice(&call.body.unwrap()).unwrap();
        assert_eq!(body, json!({"name": "terraform-manager", "setTags": {"manager": "", "repo": "acme/x"}}));
        let mut keys: Vec<_> = body.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["name", "setTags"]);
        let mut empty = request.clone();
        empty.name = None;
        empty.tags = None;
        assert!(route(&empty).is_err(), "nothing to patch is refused, not sent");
    }

    #[test]
    fn create_box_with_a_repository_files_the_source_the_cli_files() {
        let mut request = Request::new(Operation::CreateBox).project("p");
        request.harness_id = Some("h".into());
        request.repository = Some("example/project@main".into());
        let repository = super::super::source::parse("example/project@main").unwrap();
        let pinned = super::super::source::Pinned {
            commit: "a".repeat(40),
            name: Some("main".into()),
            kind: "branch",
            default_branch: Some("main".into()),
        };
        let source = super::super::source::source_json(&repository, &pinned);
        let call = create_box_call(&request, "/projects/p", Some(source.clone())).unwrap();
        assert_eq!((call.method, call.path.as_str()), ("POST", "/projects/p/sandboxes"));
        let body: Value = serde_json::from_slice(&call.body.unwrap()).unwrap();
        let name = body["config"]["name"].clone();
        assert_eq!(body, json!({"config": {"name": name, "harnessConfigId": "h", "source": source}}));
        assert_eq!(body["config"]["source"]["url"], "https://github.com/example/project.git");
        assert_eq!(body["config"]["source"]["checkout"]["commit"], "a".repeat(40));
    }

    #[test]
    fn routes_match_the_companion() {
        let r = route(&Request::new(Operation::Sandboxes).project("default")).unwrap();
        assert_eq!((r.method, r.path.as_str()), ("GET", "/projects/default/sandboxes"));
        let r = route(&Request::new(Operation::BoxAction).project("p").sandbox("s").action("archive")).unwrap();
        assert_eq!((r.method, r.path.as_str()), ("DELETE", "/projects/p/sandboxes/s"));
        let r = route(&Request::new(Operation::BoxAction).project("p").sandbox("s").action("start")).unwrap();
        assert_eq!(
            (r.method, r.path.as_str(), r.body.as_deref()),
            ("POST", "/projects/p/sandboxes/s/start", Some(&b"{}"[..]))
        );
        let r = route(&Request::new(Operation::Screen).project("p").sandbox("s").exec("ex_1")).unwrap();
        assert_eq!(r.path, "/projects/p/sandboxes/s/agent/execs/ex_1/screen?scrollback=250");
        assert_eq!(r.legacy.as_deref(), Some("/api/projects/p/sandboxes/s/execs/ex_1/screen?scrollback=250"));
        assert!(route(&Request::new(Operation::Sandboxes).project("../x")).is_err());
        assert!(route(&Request::new(Operation::Screen).project("p").sandbox("s").exec("primary")).is_err());
    }

    #[test]
    fn unwraps_server_errors() {
        assert_eq!(server_error_message(br#"{"error":" box not found "}"#), "box not found");
        assert_eq!(server_error_message(b"plain text\n"), "plain text");
        // The two refusals a sign-in that doesn't lead a box gets, with their CLI hints.
        let not_led = br#"{"error":"direct parent permission required: discobox sbx_x is not currently led by the caller, and creating it does not retain authority after release; to lead it, run `discobox adopt sbx_x --reason '<why>'` from the calling discobox and have a person approve the request in the console's inbox"}"#;
        assert_eq!(
            server_error_message(not_led),
            "This sign-in doesn\u{2019}t lead this box, so Discobox can\u{2019}t open it from here."
        );
        let role = br#"{"error":"sandbox role permission required for GET /projects/default/harness-configs"}"#;
        assert_eq!(server_error_message(role), "This sign-in isn\u{2019}t allowed to read that here.");
    }

    #[test]
    fn a_box_asking_for_itself_is_told_it_cant_open_itself() {
        let not_led = "direct parent permission required: discobox sbx_me is not currently led by the caller; run `discobox adopt sbx_me`";
        assert_eq!(calm_refusal_in(not_led.into(), Some("sbx_me")), OWN_BOX);
        assert!(calm_refusal_in(not_led.into(), Some("sbx_other")).contains("doesn\u{2019}t lead this box"));
        assert!(calm_refusal_in(not_led.into(), None).contains("doesn\u{2019}t lead this box"));
    }
}
