//! Every operation as one HTTP call: its path, method, body and deadline.

use super::{ARCHIVE_DEADLINE, ClientError, DEFAULT_DEADLINE, LIFECYCLE_DEADLINE, Operation, Request, Result};
use std::time::Duration;

/// The companion's identifier rule: letters, digits, `_ - . :` and at most 256 bytes.
pub(in crate::client) fn valid_id(id: Option<&str>, what: &str) -> Result<String> {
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

pub(super) struct Call {
    pub(super) method: &'static str,
    pub(super) path: String,
    pub(super) body: Option<Vec<u8>>,
    pub(super) deadline: Duration,
    /// The frozen `/api/…` alias, tried when a server older than the `/agent/` routes answers 404.
    pub(super) legacy: Option<String>,
}

pub(super) fn get(path: String) -> Call {
    Call { method: "GET", path, body: None, deadline: DEFAULT_DEADLINE, legacy: None }
}

pub(super) fn get_with_legacy(path: String) -> Call {
    Call { legacy: Some(format!("/api{path}")), ..get(path) }
}

pub(super) fn agent(base: &str, suffix: &str, method: &'static str, body: Option<&[u8]>) -> Call {
    Call {
        method,
        path: format!("{base}/agent{suffix}"),
        body: body.map(<[u8]>::to_vec),
        deadline: DEFAULT_DEADLINE,
        legacy: Some(format!("/api{base}{suffix}")),
    }
}

pub(super) fn box_path(req: &Request) -> Result<String> {
    let project = valid_id(req.project_id.as_deref(), "project")?;
    let sandbox = valid_id(req.sandbox_id.as_deref(), "box")?;
    Ok(format!("/projects/{project}/sandboxes/{sandbox}"))
}

/// The create request. A repository is named by `source` (`config.source`), which the caller pins
/// first because that needs the network; `route` alone only builds an empty box.
pub(super) fn create_box_call(req: &Request, project: &str, source: Option<serde_json::Value>) -> Result<Call> {
    use serde_json::json;

    if source.is_none() && req.repository.as_deref().is_some_and(|repo| !repo.trim().is_empty()) {
        return Err(ClientError::new("The repository must be read before the task is created."));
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

pub(super) fn route(req: &Request) -> Result<Call> {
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
        HarnessHooks | HookWait | ExecInput | Watch => super::conversation::route(req, &base),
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
                other => Err(ClientError::new(format!("{other:?} is not a task action"))),
            }
        }
        other => Err(ClientError::new(format!("{other:?} isn’t available in this version of the app yet"))),
    }
}
