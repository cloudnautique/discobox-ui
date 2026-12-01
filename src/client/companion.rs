//! `discobox-desktop-bridge`: one process per request. The request goes in on stdin as JSON; one
//! JSON response (`{version, status, body(base64), error, errorKind}`) comes back on stdout.

use super::{BridgeRequest, Client, ClientError, ErrorKind, PROTOCOL_VERSION, Permission, Result};
use base64::Engine;
use serde::Deserialize;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

pub struct CompanionClient {
    executable: PathBuf,
    endpoint: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeResponse {
    version: u32,
    #[serde(default)]
    status: u16,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_kind: Option<String>,
}

#[derive(Deserialize, Default)]
struct ApiProblem {
    detail: Option<String>,
    error: Option<String>,
    message: Option<String>,
}

impl CompanionClient {
    pub fn new(executable: PathBuf, endpoint: impl Into<String>) -> CompanionClient {
        CompanionClient { executable, endpoint: endpoint.into() }
    }

    /// `DISCOBOX_DESKTOP_BRIDGE`, else the companion shipped beside the app's executable.
    pub fn locate() -> PathBuf {
        if let Some(path) = std::env::var_os("DISCOBOX_DESKTOP_BRIDGE") {
            return PathBuf::from(path);
        }
        let name = if cfg!(windows) { "discobox-desktop-bridge.exe" } else { "discobox-desktop-bridge" };
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join(name)))
            .unwrap_or_else(|| PathBuf::from(name))
    }

    /// The local computer's endpoint: a Unix socket on macOS and Linux, the named pipe on Windows.
    pub fn local_endpoint() -> &'static str {
        if cfg!(windows) { "npipe://" } else { "unix://" }
    }
}

impl Client for CompanionClient {
    fn perform(&self, request: &BridgeRequest) -> Result<Vec<u8>> {
        let payload = serde_json::to_vec(request).map_err(|e| ClientError::new(e.to_string()))?;
        let mut cmd = Command::new(&self.executable);
        cmd.arg("--endpoint").arg(&self.endpoint);
        match request.operation.permission() {
            Permission::Read => {}
            Permission::Manage => {
                cmd.arg("--allow-manage");
            }
            Permission::Shell => {
                cmd.arg("--allow-shell");
            }
        }
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| {
            ClientError::new(format!(
                "Couldn’t start the Discobox companion at {}: {e}",
                self.executable.display()
            ))
        })?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&payload).map_err(|e| ClientError::new(e.to_string()))?;
        }
        let mut stdout = child.stdout.take().expect("piped stdout");
        let deadline = if request.operation.is_approval() { Some(Duration::from_secs(25)) } else { None };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = stdout.read_to_end(&mut out);
            let _ = tx.send(out);
        });
        let out = match deadline {
            Some(d) => match rx.recv_timeout(d) {
                Ok(out) => out,
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ClientError::new(
                        "Checking approvals timed out. The computer may be unreachable. Reload to try again; no decision was sent.",
                    )
                    .kind(ErrorKind::Transport));
                }
            },
            None => rx.recv().unwrap_or_default(),
        };
        let _ = child.wait();
        parse_response(&out)
    }
}

fn parse_response(out: &[u8]) -> Result<Vec<u8>> {
    let response: BridgeResponse = serde_json::from_slice(out).map_err(|_| {
        ClientError::new("The companion returned an invalid response. Rebuild the app and companion together.")
    })?;
    if response.version != PROTOCOL_VERSION {
        return Err(ClientError::new(
            "Unsupported companion protocol version. Rebuild the app and companion together.",
        ));
    }
    if let Some(error) = response.error.filter(|e| !e.is_empty()) {
        let kind = match response.error_kind.as_deref() {
            Some("transport") => ErrorKind::Transport,
            Some("certificate") => ErrorKind::Certificate,
            _ => ErrorKind::Other,
        };
        return Err(ClientError::new(error).kind(kind));
    }
    let body = match response.body {
        Some(b) => base64::engine::general_purpose::STANDARD
            .decode(b)
            .map_err(|_| ClientError::new("The companion’s response body wasn’t valid."))?,
        None => Vec::new(),
    };
    let status = response.status;
    if (200..300).contains(&status) {
        return Ok(body);
    }
    if status == 401 || status == 403 {
        return Err(ClientError {
            message: format!(
                "Access refused ({status}). For Iroh, enroll this app’s peer ID on the remote server or check whether it was revoked."
            ),
            kind: ErrorKind::Unauthorized,
            http_status: Some(status),
        });
    }
    let problem: ApiProblem = serde_json::from_slice(&body).unwrap_or_default();
    let detail = problem.detail.or(problem.error).or(problem.message).unwrap_or_else(|| "The request was refused.".into());
    let kind = if [408, 425, 429, 500, 502, 503, 504].contains(&status) { ErrorKind::Transport } else { ErrorKind::Other };
    Err(ClientError { message: format!("HTTP {status}: {detail}"), kind, http_status: Some(status) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_successful_body_is_base64() {
        let out = br#"{"version":2,"status":200,"body":"eyJvayI6dHJ1ZX0="}"#;
        assert_eq!(parse_response(out).unwrap(), br#"{"ok":true}"#);
    }

    #[test]
    fn transport_errors_are_retryable() {
        let out = br#"{"version":2,"status":0,"error":"dial unix: no such file","errorKind":"transport"}"#;
        assert_eq!(parse_response(out).unwrap_err().kind, ErrorKind::Transport);
    }

    #[test]
    fn a_problem_body_names_the_refusal() {
        let body = base64::engine::general_purpose::STANDARD.encode(br#"{"detail":"box is archived"}"#);
        let out = format!(r#"{{"version":2,"status":409,"body":"{body}"}}"#);
        let err = parse_response(out.as_bytes()).unwrap_err();
        assert_eq!(err.message, "HTTP 409: box is archived");
        assert_eq!(err.kind, ErrorKind::Other);
    }

    #[test]
    fn a_version_mismatch_is_refused() {
        assert!(parse_response(br#"{"version":1,"status":200}"#).is_err());
    }
}
