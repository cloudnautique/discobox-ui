//! The Discobox REST API, called directly: the companion's request surface
//! (`Companion/internal/bridge`) without the Go process in between.

pub(super) mod workspace;

use super::{Client, ClientError, ErrorKind, Operation, Request, Result};
use crate::model::Sandbox;
use crate::net::endpoint::Endpoint;
use crate::net::iroh::IrohOptions;
use crate::net::transport::{Transport, runtime};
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
        Approvals => return Ok(get(format!("{project}/approval-requests?status=pending"))),
        _ => {}
    }
    let sandbox = valid_id(req.sandbox_id.as_deref(), "box")?;
    let base = format!("{project}/sandboxes/{sandbox}");
    // Reads answered by the box's agent: `/projects/…/agent/…`, with the old alias as fallback.
    let agent_get =
        |suffix: String| Call { legacy: Some(format!("/api{base}{suffix}")), ..get(format!("{base}/agent{suffix}")) };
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
    match serde_json::from_slice::<Wrapped>(body) {
        Ok(w) if !w.error.trim().is_empty() => w.error.trim().to_string(),
        _ => String::from_utf8_lossy(body).trim().to_string(),
    }
}

impl ApiClient {
    fn call(&self, call: Call) -> Result<Vec<u8>> {
        self.call_response(call).map(|response| response.body)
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
        Err(ClientError { message, kind, http_status: Some(res.status) })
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
        port: &'a crate::services::ReportedPort,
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
            if !info.is_running() {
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

    fn perform(&self, request: &Request) -> Result<Vec<u8>> {
        match request.operation {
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
                        && super::decode::<Sandbox>(Operation::Sandboxes, &read.body).is_ok_and(|b| {
                            Some(b.id.as_str()) == request.sandbox_id.as_deref()
                                && b.is_archived()
                                && !b.is_transitioning()
                                && !b.is_deleted()
                        });
                    if !archived {
                        return Err(ClientError::new("Only archived boxes can be purged from the desktop."));
                    }
                }
                self.call(call)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
