//! REST calls underlying the companion's audit and tool operations.

use super::{ApiClient, Call, DEFAULT_DEADLINE, get, get_with_legacy, valid_id};
use crate::client::{ClientError, Operation, Request, Result, decode};
use crate::model::{Exec, ExecList};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const SOURCES: [&str; 5] = ["HTTP", "Credentials", "Refresh", "Hooks", "Execs"];

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AuditRecord {
    pub id: String,
    pub source: String,
    pub time: String,
    pub order: f64,
    pub summary: String,
    pub detail: String,
    pub pool_id: Option<String>,
    pub record_id: Option<String>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct AuditPage {
    pub records: Vec<AuditRecord>,
    pub missing: Vec<String>,
    pub limited: Vec<String>,
    pub before: BTreeMap<String, String>,
    pub since: BTreeMap<String, String>,
    pub after: BTreeMap<String, String>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub description: String,
    pub runs: String,
    pub problem: String,
    script: bool,
    path: String,
    program: Vec<String>,
    args: Vec<String>,
    env: Vec<String>,
    files: Vec<ToolFile>,
}

impl Tool {
    pub fn available(&self) -> bool {
        !self.id.is_empty() && self.runs == "sandbox" && self.problem.is_empty()
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct ToolFile {
    home: String,
    default: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ToolList {
    pub tools: Vec<Tool>,
    pub observed_at: Option<String>,
}

/// The paging every trail shares, the Audit tool's and the conversation's (`harness-hooks`):
/// `limit`, `order` (oldest first when continuing from `since`, else newest first, unless
/// `order` says), the trail's own `filters`, then the `until` and `since` window.
pub(super) fn page_query(
    limit: u32,
    order: Option<&str>,
    since: Option<&str>,
    until: Option<&str>,
    filters: &[(&str, &str)],
) -> url::form_urlencoded::Serializer<'static, String> {
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    params.append_pair("limit", &limit.to_string());
    params.append_pair("order", order.unwrap_or(if since.is_some() { "asc" } else { "desc" }));
    for (key, value) in filters {
        params.append_pair(key, value);
    }
    if let Some(until) = until {
        params.append_pair("until", until);
    }
    if let Some(since) = since {
        params.append_pair("since", since);
    }
    params
}

fn resource_paths(request: &Request) -> Result<(String, String, String)> {
    let project = valid_id(request.project_id.as_deref(), "project")?;
    let sandbox = valid_id(request.sandbox_id.as_deref(), "box")?;
    let root = format!("/projects/{project}");
    let base = format!("{root}/sandboxes/{sandbox}");
    Ok((root, base, sandbox))
}

fn agent(base: &str, suffix: &str, method: &'static str, body: Option<Vec<u8>>) -> Call {
    Call {
        method,
        path: format!("{base}/agent{suffix}"),
        body,
        deadline: DEFAULT_DEADLINE,
        legacy: Some(format!("/api{base}{suffix}")),
    }
}

fn encode(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).expect("JSON values")
}

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn bounded(text: &str, limit: usize) -> &str {
    &text[..text.floor_char_boundary(text.len().min(limit))]
}

fn audit_record(source: &str, value: &Value) -> Option<AuditRecord> {
    let record = string(value, "id");
    if record.is_empty() {
        return None;
    }
    let pool = string(value, "poolId");
    let event = string(value, "event");
    let when = value["createdAt"].as_str().or(value["at"].as_str()).unwrap_or_default();
    let mut parts = Vec::new();
    for key in [
        "method",
        "status",
        "statusCode",
        "blockedReason",
        "url",
        "provider",
        "event",
        "type",
        "decision",
        "verdict",
        "reason",
        "execId",
    ] {
        let field = &value[key];
        if let Some(s) = field.as_str().filter(|s| !s.is_empty()) {
            parts.push(s.to_string());
        } else if field.is_number() {
            parts.push(field.to_string());
        }
    }
    let summary = if parts.is_empty() { record.into() } else { parts.join(" · ") };
    let mut detail = serde_json::to_string_pretty(value).expect("JSON value");
    if detail.len() > 16_384 {
        detail.truncate(detail.floor_char_boundary(16_384));
        detail.push_str("\n… Detail truncated at 16 KiB");
    }
    Some(AuditRecord {
        id: format!("{source}/{pool}/{record}/{event}"),
        source: source.into(),
        time: when.into(),
        order: crate::activity::parse_server_date(when).unwrap_or_default(),
        summary: bounded(&summary, 1000).into(),
        detail,
        pool_id: (!pool.is_empty()).then(|| pool.into()),
        record_id: Some(record.into()),
    })
}

fn row_number(id: &str) -> Option<u64> {
    id.strip_prefix("http_")?.parse().ok()
}

impl AuditPage {
    fn extend(&mut self, source: &str, key: &str, trails: Value) -> Result<()> {
        let records = trails[key].as_array().ok_or_else(|| ClientError::new("invalid records"))?;
        if records.len() >= 1000 {
            self.limited.push(source.into());
        }
        if let Some(pools) = trails["unavailablePools"].as_array() {
            for pool in pools {
                self.missing.push(format!("HTTP pool {}: {}", string(pool, "poolId"), string(pool, "reason")));
            }
        }
        let start = self.records.len();
        self.records.extend(records.iter().filter_map(|v| audit_record(source, v)));
        let rows = &self.records[start..];
        if let Some(record) = rows.iter().filter(|r| !r.time.is_empty()).min_by(|a, b| a.order.total_cmp(&b.order)) {
            self.before.insert(source.into(), record.time.clone());
        }
        if let Some(record) = rows.iter().filter(|r| !r.time.is_empty()).max_by(|a, b| a.order.total_cmp(&b.order)) {
            self.since.insert(source.into(), record.time.clone());
        }
        if source == "HTTP" {
            for record in rows {
                let (Some(pool), Some(id)) = (&record.pool_id, &record.record_id) else { continue };
                if row_number(id) > self.after.get(pool).and_then(|id| row_number(id)) {
                    self.after.insert(pool.clone(), id.clone());
                }
            }
        }
        Ok(())
    }
}

impl ApiClient {
    pub(super) fn audit(&self, request: &Request) -> Result<Vec<u8>> {
        let (root, base, sandbox) = resource_paths(request)?;
        let trails = [
            (SOURCES[0], format!("{root}/audit/http"), "exchanges", false),
            (SOURCES[1], format!("{root}/credential-verdicts"), "credentialVerdicts", false),
            (SOURCES[2], format!("{root}/secret-refreshes"), "secretRefreshEvents", false),
            (SOURCES[3], "/harness-hooks".into(), "hooks", true),
            (SOURCES[4], "/exec-events".into(), "events", true),
        ];
        let cursor = request.payload.as_ref().unwrap_or(&Value::Null);
        let results = std::thread::scope(|scope| {
            let reads: Vec<_> = trails
                .into_iter()
                .map(|(name, path, key, on_agent)| {
                    let box_id = &sandbox;
                    let base = &base;
                    (
                        name,
                        key,
                        scope.spawn(move || {
                            let until = cursor["before"][name].as_str();
                            let since = cursor["since"][name].as_str();
                            let after = cursor["after"].as_object();
                            let filters: &[(&str, &str)] = if on_agent { &[] } else { &[("sandboxId", box_id)] };
                            let mut params = page_query(1000, None, since, until, filters);
                            if name == "HTTP"
                                && until.is_none()
                                && let Some(after) = after
                            {
                                for (pool, id) in after {
                                    if let Some(id) = id.as_str() {
                                        params.append_pair("after", &format!("{pool}:{id}"));
                                    }
                                }
                            }
                            let path = format!("{path}?{}", params.finish());
                            let call = if on_agent { agent(base, &path, "GET", None) } else { get(path) };
                            self.call(call).and_then(|body| decode(Operation::Audit, &body))
                        }),
                    )
                })
                .collect();
            reads
                .into_iter()
                .map(|(name, key, job)| {
                    (name, key, job.join().unwrap_or_else(|_| Err(ClientError::new("audit task failed"))))
                })
                .collect::<Vec<_>>()
        });
        let mut page = AuditPage::default();
        for (name, key, result) in results {
            if let Err(e) = result.and_then(|trail| page.extend(name, key, trail)) {
                page.missing.push(format!("{name}: {}", e.message));
            }
        }
        page.records.sort_by(|a, b| b.order.total_cmp(&a.order).then(a.id.cmp(&b.id)));
        let mut bytes = 0;
        let first_over = page.records.iter().position(|r| {
            bytes += r.detail.len() + r.summary.len() + 256;
            bytes > 5 << 20
        });
        if let Some(index) = first_over {
            page.records.truncate(index);
            page.limited.push("Audit snapshot".into());
        }
        Ok(encode(&page))
    }

    pub(super) fn audit_body(&self, request: &Request) -> Result<crate::net::transport::Response> {
        let (project, _, box_id) = resource_paths(request)?;
        let id = valid_id(request.request_id.as_deref(), "audit record")?;
        let pool = valid_id(request.pool_id.as_deref(), "pool")?;
        let part = match request.action.as_deref() {
            Some("request") => "request-body",
            Some("response") => "response-body",
            Some("stream") => "stream",
            _ => return Err(ClientError::new("Invalid recording part.")),
        };
        self.call_response(get_with_legacy(format!("{project}/pools/{pool}/audit/http/{id}/{part}?sandboxId={box_id}")))
    }

    pub(super) fn tools(&self, request: &Request) -> Result<Vec<u8>> {
        let (_, base, _) = resource_paths(request)?;
        self.call(agent(&base, "/tools", "GET", None))
    }

    pub(super) fn open_workspace_session(&self, request: &Request) -> Result<Vec<u8>> {
        let (_, base, _) = resource_paths(request)?;
        let start_required = "Start this task to open a session.";
        self.read_running_box(&base, request, start_required)?;
        let mut payload = json!({"tty":true,"cols":100,"rows":30,"env":{"TERM":"xterm-256color"}});
        if request.operation == Operation::OpenTool {
            let tool_id = valid_id(request.name.as_deref(), "tool")?;
            let review = request.action.as_deref() == Some("review");
            let raw_execs = self.call(agent(&base, "/execs", "GET", None))?;
            let execs: ExecList = decode(Operation::Execs, &raw_execs)?;
            if execs.observed_at.is_some() {
                return Err(ClientError::new("Live terminal inventory unavailable."));
            }
            let reusable = execs.execs.iter().find(|e| {
                !review
                    && e.is_running()
                    && e.metadata.get("tool") == Some(&tool_id)
                    && e.metadata.get("review").is_none_or(|value| value != "true")
            });
            if let Some(exec) = reusable {
                let data: Value = decode(Operation::Execs, &raw_execs)?;
                if let Some(raw) = data["execs"].as_array().into_iter().flatten().find(|v| string(v, "id") == exec.id) {
                    return Ok(encode(raw));
                }
            }
            let catalog: ToolList = decode(Operation::Tools, &self.tools(request)?)?;
            let tool = catalog
                .tools
                .iter()
                .rev()
                .find(|tool| tool.id == tool_id && tool.available())
                .filter(|_| catalog.observed_at.is_none())
                .ok_or_else(|| ClientError::new("Tool is unavailable or requires a host launcher."))?;
            let mut command = if tool.script { vec![tool.path.clone()] } else { tool.program.clone() };
            if command.first().is_none_or(String::is_empty) {
                return Err(ClientError::new("Tool has no program."));
            }
            command.extend(tool.args.iter().cloned());
            if review {
                let refs = request.payload.as_ref().ok_or_else(|| ClientError::new("Supply base and head refs."))?;
                let [base, head] = [string(refs, "base"), string(refs, "head")];
                if !valid_ref(base) || !valid_ref(head) || tool_id != "ai.discobox.diff" {
                    return Err(ClientError::new("Supply base and head refs."));
                }
                command = ["discobox-review", "-by", "git-user", "-base", base, "-head", head]
                    .into_iter()
                    .map(str::to_string)
                    .collect();
            }
            let mut env = BTreeMap::from([("TERM", "xterm-256color")]);
            for (key, value) in
                tool.env.iter().filter_map(|pair| pair.split_once('=')).filter(|(key, _)| !key.is_empty())
            {
                env.insert(key, value);
            }
            for file in &tool.files {
                self.read_running_box(&base, request, start_required)?;
                self.prepare_tool_file(&base, file)?;
            }
            payload["command"] = json!(command);
            payload["env"] = json!(env);
            payload["metadata"] = json!({"tool": tool_id});
            if review {
                payload["metadata"]["review"] = json!("true");
            }
        }
        self.read_running_box(&base, request, start_required)?;
        let created = self.call(agent(&base, "/execs?wait=ready", "POST", Some(encode(&payload)))).map_err(|e| {
            ClientError::new(format!("Session creation may have succeeded. Refresh before retrying: {e}"))
        })?;
        let made = decode_exec(request.operation, &created)?;
        let id = valid_id(Some(&made.id), "session")?;
        if id == "primary" || made.primary {
            return Err(ClientError::new("The server returned an invalid new terminal."));
        }
        let route = format!("/execs/{id}");
        let accepted =
            |e: ClientError| ClientError::new(format!("Session {id} was created. Refresh before retrying: {e}"));
        self.read_running_box(&base, request, start_required).map_err(accepted)?;
        self.call(agent(&base, &format!("{route}/start"), "POST", None)).map_err(accepted)?;
        let body = self.call(agent(&base, &route, "GET", None)).map_err(accepted)?;
        let data: Value = decode(request.operation, &body)?;
        let exec = data.get("exec").unwrap_or(&data);
        if string(exec, "id") != id {
            return Err(accepted(ClientError::new("The server returned a different terminal.")));
        }
        Ok(encode(exec))
    }

    fn prepare_tool_file(&self, base: &str, file: &ToolFile) -> Result<()> {
        let name = &file.home;
        if name.contains('\\') || name.split('/').any(|part| part.is_empty() || matches!(part, "." | "..")) {
            return Err(ClientError::new("Tool file escapes home."));
        }
        let path = format!("~/{name}");
        let (parent, _) = path.rsplit_once('/').unwrap();
        self.call(agent(base, "/files/mkdir", "POST", Some(encode(&json!({"path":parent,"parents":true})))))?;
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("path", &path)
            .append_pair("ifExists", "fail")
            .finish();
        match self.call(agent(base, &format!("/files/content?{query}"), "PUT", Some(file.default.as_bytes().to_vec())))
        {
            Ok(_) => Ok(()),
            Err(e) if e.http_status == Some(412) => Ok(()),
            Err(e) => Err(e),
        }
    }
}

fn decode_exec(op: Operation, body: &[u8]) -> Result<Exec> {
    let data: Value = decode(op, body)?;
    serde_json::from_value(data.get("exec").unwrap_or(&data).clone())
        .map_err(|e| ClientError::new(format!("Couldn’t read the server’s terminal: {e}")))
}

pub fn valid_ref(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('-')
        && value.len() <= 1024
        && !value.chars().any(char::is_whitespace)
        && !value.chars().any(char::is_control)
}
