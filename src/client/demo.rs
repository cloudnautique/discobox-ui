//! Self-contained fixture data, ported from discobox-ui's `DemoClient`. Demo never opens a socket
//! or starts a process, so screenshots, previews and headless tests need no server.

use super::{Client, ClientError, Operation, Request, Result};
use crate::resources::GIB;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

#[derive(Default)]
pub struct DemoClient {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    overrides: HashMap<String, Value>,
    default_harness: Option<String>,
    harness_candidates: HashMap<String, String>,
    harness_saved: bool,
    /// Harnesses whose sign-in was saved from a box, so they read as signed in.
    signed_in: HashSet<String>,
    /// How many times a new box's pending change was read: its sign-in takes a moment.
    change_reads: HashMap<String, u32>,
    /// How many times an archiving box was read: the server takes a moment to finish archiving.
    archiving_reads: HashMap<String, u32>,
    /// Secrets made with CreateSecret, and the bindings boxes were created with.
    made_secrets: Vec<Value>,
    bindings: Vec<Value>,
    pool_proxies: HashMap<String, Value>,
    cleared_pools: HashSet<String>,
    purged: HashSet<String>,
    closed_shells: HashSet<(String, String)>,
    shells: HashMap<String, Vec<String>>,
    shell_counter: u64,
    workspace_sessions: HashMap<(String, String), Value>,
    session_counter: u64,
    new_boxes: Vec<Value>,
    pending_requests: bool,
    worker_approval_pending: bool,
    answered_requests: HashSet<String>,
    created: u32,
    deleted_demo_secret: bool,
    /// The fixture secrets (`demo-login-*`, `demo-registry`) the person removed.
    deleted_fixtures: HashSet<String>,
    demo_secret: Option<Value>,
    box_files: HashMap<String, super::demo_files::DemoFiles>,
    /// The shape of a sign-in that leads no box: harnesses, requests and files are refused.
    refused: bool,
}

const BOXES: &str = r#"{"sandboxes":[
  {"id":"demo-ui","projectId":"demo","displayName":"Native macOS workspace","config":{"name":"discobox-ui","model":"claude-sonnet","harnessConfigId":"demo-harness","source":{"url":"https://github.com/acme/discobox-ui.git"}},"runtime":{"state":"ready","runtimeState":"running","agentStatus":{"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"working","msg":"Reviewing the pagination change"}}]}},"meta":{"description":"A focused desktop experience for your coding agents.","tags":{"repository":"discobox-ui","branch":"feature/native-workspace"}},"poolId":"local","platform":"linux/arm64"},
  {"id":"demo-api","projectId":"demo","parentSandboxId":"demo-ui","displayName":"Review API pagination","config":{"name":"discobox"},"runtime":{"state":"ready","runtimeState":"stopped"},"meta":{"description":"Inspect the last terminal screen without waking the box.","tags":{"repository":"discobox","repo":"acme/discobox","issue":"12","job":"review"}},"poolId":"local","platform":"linux/arm64"},
  {"id":"demo-tests","projectId":"demo","displayName":"Investigate integration tests","config":{"name":"discobox"},"runtime":{"state":"failed","errorMessage":"Source delivery needs attention."},"meta":{"tags":{"repository":"discobox"}},"poolId":"remote"},
  {"id":"demo-manager","projectId":"demo","displayName":"terraform-manager","config":{"name":"terraform-manager","model":"claude-sonnet","harnessConfigId":"demo-harness","source":{"url":"https://github.com/acme/terraform-provider-acme.git"}},"runtime":{"state":"ready","runtimeState":"running"},"meta":{"description":"Follows the factory repo and runs its jobs on acme/terraform-provider-acme.","tags":{"manager":"","factory":"discobox-ai/factory-demo","repo":"acme/terraform-provider-acme"}},"poolId":"remote","platform":"linux/arm64"},
  {"id":"demo-worker-triage","projectId":"demo","parentSandboxId":"demo-manager","displayName":"Triage 4 new issues","config":{"name":"terraform-provider-acme","model":"claude-sonnet","harnessConfigId":"demo-harness","source":{"url":"https://github.com/acme/terraform-provider-acme.git"}},"runtime":{"state":"ready","runtimeState":"running","agentStatus":{"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"working","msg":"Labelling issue #214"}}]}},"meta":{"tags":{"job":"triage"}},"poolId":"remote","platform":"linux/arm64"},
  {"id":"demo-worker-reviews","projectId":"demo","parentSandboxId":"demo-manager","displayName":"Nudge reviews over 7 days","config":{"name":"terraform-provider-acme","model":"claude-sonnet","harnessConfigId":"demo-review"},"runtime":{"state":"ready","runtimeState":"stopped"},"meta":{"tags":{"job":"reviews"}},"poolId":"remote","platform":"linux/arm64"}
]}"#;

fn box_usage(box_: &Value) -> (f64, f64, f64) {
    match box_["id"].as_str() {
        Some("demo-api") => (0.6, GIB, 4.0 * GIB),
        // A stopped worker that holds a lot of disk, for Home's *Your computers*.
        Some("demo-worker-reviews") => (0.6, GIB, 11.0 * GIB),
        _ => (1.2, 2.0 * GIB, 2.0 * GIB),
    }
}

impl DemoClient {
    /// The secrets made and the bindings given so far, for tests.
    #[cfg(test)]
    pub fn secrets_and_bindings(&self) -> (Vec<Value>, Vec<Value>) {
        let inner = self.inner.lock().unwrap();
        (inner.made_secrets.clone(), inner.bindings.clone())
    }

    pub fn new(pending_requests: bool) -> DemoClient {
        DemoClient { inner: Mutex::new(Inner { pending_requests, ..Inner::default() }) }
    }

    /// The demo as a first run: no manager yet, and none of its workers.
    pub fn without_managers(self) -> DemoClient {
        {
            let mut inner = self.inner.lock().expect("demo fixture");
            for id in ["demo-manager", "demo-worker-triage", "demo-worker-reviews"] {
                inner.purged.insert(id.to_owned());
            }
        }
        self
    }

    /// The demo as seen by a sign-in that leads nothing (a box's own identity, say): the server
    /// answers 403 to listing harnesses and requests, and to every box's files, with the sentences
    /// it really uses. Shapes copied from a real server, with the ids scrubbed.
    pub fn refused(self) -> DemoClient {
        self.inner.lock().expect("demo fixture").refused = true;
        self
    }

    pub fn set_worker_approval_pending(&self, pending: bool) {
        self.inner.lock().expect("demo fixture").worker_approval_pending = pending;
    }

    /// Each read of an archiving box brings it closer to archived: the second one finds it done.
    fn settle_archiving(inner: &mut Inner) {
        let archiving: Vec<String> = inner
            .overrides
            .iter()
            .filter(|(_, b)| b["runtime"]["displayState"] == "archiving")
            .map(|(id, _)| id.clone())
            .collect();
        for id in archiving {
            let reads = inner.archiving_reads.entry(id.clone()).or_default();
            *reads += 1;
            if *reads >= 2
                && let Some(b) = inner.overrides.get_mut(&id)
            {
                b["runtime"] = json!({"state":"archived","displayState":"archived",
                    "stateChangedAt": chrono::Utc::now().to_rfc3339()});
            }
        }
    }

    fn all_boxes(inner: &Inner) -> Vec<Value> {
        let list: Value = serde_json::from_str(BOXES).expect("fixture");
        let mut boxes = list["sandboxes"].as_array().cloned().unwrap_or_default();
        boxes.extend(inner.new_boxes.iter().cloned());
        boxes
            .into_iter()
            .filter(|b| !inner.purged.contains(b["id"].as_str().unwrap_or_default()))
            .map(|b| inner.overrides.get(b["id"].as_str().unwrap_or_default()).cloned().unwrap_or(b))
            .collect()
    }
}

fn demo_workdir(sandbox: &str) -> &'static str {
    if sandbox == "demo-api" { "/workspace/pagination" } else { "/workspace/discobox" }
}

fn demo_shell(id: &str, status: &str, workdir: &str) -> Value {
    json!({"id":id,"status":status,"command":["bash"],"workdir":workdir,"tty":true})
}

fn demo_secret() -> Value {
    json!({"id":"demo-token","type":"token","name":"GitHub token","host":"api.github.com","wellKnownId":"github","allowRaw":true,"maxGrantTTLSeconds":28800,"maxBindingTTLSeconds":28800,
        "routes":[{"hosts":["api.github.com"],"methods":["GET"],"paths":["/repos/example/project/**"]}]})
}

/// Two GitHub sign-ins the server keeps for the demo: a person's and a bot's.
fn demo_github_logins() -> Vec<Value> {
    let routes = |owners: &[&str]| -> Vec<Value> {
        owners
            .iter()
            .flat_map(|o| {
                [
                    json!({"hosts":["github.com"],"paths":[format!("/{o}/**")]}),
                    json!({"hosts":["api.github.com"],"paths":[format!("/repos/{o}/**"), format!("/orgs/{o}/**")]}),
                ]
            })
            .collect()
    };
    vec![
        json!({"id":"demo-login-user","type":"oauth","name":"github-you","routes":routes(&["acme","discobox-ai"]),
            "oauth":{"refreshable":true,"clientId":"Iv23demo","tokenUrl":"https://github.com/login/oauth/access_token"}}),
        json!({"id":"demo-login-bot","type":"oauth","name":"github-bot-acme-bot","routes":routes(&["acme"]),
            "oauth":{"refreshable":true,"clientId":"Iv23demo","tokenUrl":"https://github.com/login/oauth/access_token"}}),
    ]
}

fn approval_fixtures(inner: &Inner) -> Vec<Value> {
    let mut rows = if inner.pending_requests {
        vec![
            json!({"kind":"credential","credential":{"id":"demo-request","sandboxId":"demo-ui","status":"pending","name":"GitHub","wellKnownId":"github","hosts":["api.github.com"],"grantTTLSeconds":3600,"justification":"Read repository issues to investigate a reported bug.","policy":{"statements":[{"effect":"allow","actions":["read"],"resource":{"type":"issue"}}],"resolved":{"primary.repo":"example/project"}}}}),
            json!({"kind":"credential","credential":{"id":"demo-scoped","sandboxId":"demo-ui","status":"pending","name":"GitHub","envName":"GH_TOKEN","justification":"Open a pull request and share access with a review box.","use":{"routes":["GET api.github.com/repos/example/project/**"]},"delegate":{"routes":["GET api.github.com/repos/example/project/pulls/**"]}}}),
            json!({"kind":"trust","trust":{"id":"demo-trust","sandboxId":"demo-ui","status":"pending","grantTTLSeconds":7200,"host":"preview.example.test:443","justification":"Read the development service’s certificate.","certificates":[{"subject":"preview.example.test","spkiSha256":"4a00611bde40495298203be4edf10c55","isCA":false}]}}),
            json!({"kind":"apiAccess","apiAccess":{"id":"demo-consent","sandboxId":"demo-ui","status":"pending","reason":"Read project state from the command line.","justification":"Check whether the required test pool has available capacity."}}),
        ]
    } else {
        Vec::new()
    };
    // An onboarding box's agent asks to read the repository it was pointed at, until it is answered.
    // One that may create boxes has no GitHub access at all, so it asks for nothing.
    for b in inner
        .new_boxes
        .iter()
        .filter(|b| b["meta"]["tags"].get("onboarding").is_some() && b["discoboxApi"] != json!(true))
    {
        rows.push(json!({"kind":"credential","credential":{
            "id":"demo-onboarding-read","sandboxId":b["id"],"status":"pending","name":"GitHub","wellKnownId":"github",
            "hosts":["api.github.com"],"grantTTLSeconds":3600,
            "justification":"Read the repository’s issues, pull requests and CI runs to report on them.",
            "policy":{"statements":[{"effect":"allow","actions":["read"],"resource":{"type":"issue"}}],
                      "resolved":{"primary.repo":"acme/terraform-provider-acme"}}}}));
    }
    if inner.worker_approval_pending {
        rows.push(json!({"kind":"apiAccess","apiAccess":{
            "id":"demo-worker-consent","requesterSandboxId":"demo-api","sandboxId":"demo-ui","status":"pending",
            "reason":"Read project state from the command line.","justification":"Check the review box’s project status."
        }}));
    }
    rows
}

/// A 403 as the server words it, through the same reading the real client does.
fn refusal(body: &str) -> ClientError {
    let mut error = ClientError::new(super::server_error_message(body.as_bytes()));
    error.kind = super::ErrorKind::Unauthorized;
    error.http_status = Some(403);
    error
}

const NOT_LED: &str = r#"{"error":"direct parent permission required: discobox sbx_0000000000000000 is not currently led by the caller, and creating it does not retain authority after release; to lead it, run `discobox adopt sbx_0000000000000000 --reason '<why>'` from the calling discobox and have a person approve the request in the console's inbox"}"#;
const NO_ROLE: &str = r#"{"error":"sandbox role permission required for GET /projects/default/harness-configs"}"#;

fn ok(v: Value) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&v).expect("json"))
}

impl Client for DemoClient {
    fn files<'a>(
        &'a self,
        _: &'a str,
        sandbox: &'a str,
        path: &'a str,
        operation: super::files::FileOp,
        progress: super::files::Progress,
    ) -> super::files::FileFuture<'a> {
        Box::pin(async move {
            let mut inner = self.inner.lock().expect("demo lock");
            if inner.refused {
                return Err(refusal(NOT_LED));
            }
            let running =
                Self::all_boxes(&inner).iter().any(|b| b["id"] == sandbox && b["runtime"]["runtimeState"] == "running");
            if !running {
                return Err(ClientError::new("Start this box to open its files."));
            }
            // The onboarding agent writes its proposal once the person has let it read the repository.
            let proposes = inner.new_boxes.iter().any(|b| {
                b["id"] == sandbox
                    && b["meta"]["tags"].get("onboarding").is_some()
                    && (b["discoboxApi"] == json!(true) || inner.answered_requests.contains("demo-onboarding-read"))
            });
            let files = inner
                .box_files
                .entry(sandbox.into())
                .or_insert_with(|| super::demo_files::DemoFiles::new(demo_workdir(sandbox), sandbox));
            if proposes {
                files.ensure_proposal();
            }
            files.request(path, operation, progress)
        })
    }

    fn is_demo(&self) -> bool {
        true
    }

    fn perform(&self, request: &Request) -> Result<Vec<u8>> {
        let mut inner = self.inner.lock().expect("demo lock");
        let sandbox = request.sandbox_id.clone().unwrap_or_default();
        if inner.refused && matches!(request.operation, Operation::Harnesses | Operation::Approvals) {
            return Err(refusal(NO_ROLE));
        }
        if inner.refused && matches!(request.operation, Operation::Execs | Operation::Services | Operation::Screen) {
            return Err(refusal(NOT_LED));
        }
        match request.operation {
            Operation::DefaultProject => ok(
                json!({"id":"demo","name":"Personal workspace","default":true,"defaultPoolId":"local","defaultHarnessConfigId":"demo-harness"}),
            ),
            Operation::Sandboxes => {
                Self::settle_archiving(&mut inner);
                let boxes: Vec<Value> = Self::all_boxes(&inner)
                    .into_iter()
                    .map(|mut b| {
                        let (cpu, memory, data) = box_usage(&b);
                        b["runtime"]["resources"] = json!({"cpu":{"vcpus":cpu},"memory":{"currentBytes":memory,"residentBytes":0.75*memory},"storage":{"totalBytes":GIB+data,"sourcesBytes":GIB,"dataBytes":data},"processCount":12});
                        b
                    })
                    .collect();
                ok(json!({ "sandboxes": boxes }))
            }
            Operation::Sandbox => {
                Self::settle_archiving(&mut inner);
                let mut b = Self::all_boxes(&inner)
                    .into_iter()
                    .find(|b| b["id"] == sandbox.as_str())
                    .ok_or_else(|| ClientError::new("Box not found"))?;
                if b["runtime"]["runtimeState"] == "running" {
                    b["runtime"]["agentStatus"]["ports"] = json!([
                        {"port":6900,"protocol":"http","serviceId":"ai.discobox.desktop","serviceName":"Desktop"},
                        {"port":5173,"protocol":"http","serviceId":"web","serviceName":"Development server"},
                        {"port":5432,"protocol":"tcp"}
                    ]);
                }
                ok(b)
            }
            Operation::BoxAction => {
                let mut b = Self::all_boxes(&inner)
                    .into_iter()
                    .find(|b| b["id"] == sandbox.as_str())
                    .ok_or_else(|| ClientError::new("Box not found"))?;
                match request.action.as_deref() {
                    Some("purge") => {
                        if b["runtime"]["displayState"] != "archived" {
                            return Err(ClientError::new("Only archived boxes can be purged from the desktop."));
                        }
                        inner.purged.insert(sandbox.clone());
                    }
                    Some("meta") => {
                        if let Some(name) = &request.name {
                            b["displayName"] = json!(name);
                            b["meta"]["name"] = json!(name);
                        }
                        if let Some(tags) = &request.tags {
                            b["meta"]["tags"] = json!(tags);
                        }
                    }
                    Some("rename") => b["displayName"] = json!(request.name.clone().unwrap_or_default()),
                    // A real server archives for a moment before it is archived, and refuses a
                    // purge in between; the desktop used to ask in that moment.
                    Some("archive") => {
                        inner.archiving_reads.remove(&sandbox);
                        b["runtime"] = json!({"state":"archiving","displayState":"archiving",
                            "stateChangedAt": chrono::Utc::now().to_rfc3339()})
                    }
                    Some("stop") | Some("unarchive") => {
                        b["runtime"] = json!({"state":"ready","runtimeState":"stopped"})
                    }
                    _ => b["runtime"] = json!({"state":"ready","runtimeState":"running"}),
                }
                inner.overrides.insert(sandbox, b);
                ok(json!({}))
            }
            // The demo's boxes have their source from the start.
            Operation::DeliverSource => ok(json!({})),
            Operation::CreateBox => {
                // `CreateSandboxBody.bindings`: a secret that doesn't exist fails the whole create.
                let bindings =
                    request.payload.as_ref().and_then(|p| p["bindings"].as_array()).cloned().unwrap_or_default();
                for binding in &bindings {
                    let known = inner
                        .made_secrets
                        .iter()
                        .any(|s| s["id"] == binding["secret"] || s["name"] == binding["secret"])
                        || binding["secret"] == "demo-github";
                    if !known {
                        return Err(ClientError::new("HTTP 404: no such secret."));
                    }
                }
                inner.created += 1;
                let mut b: Value = serde_json::from_str::<Value>(BOXES).expect("fixture")["sandboxes"][0].clone();
                b["id"] = json!(format!("demo-new-{}", inner.created));
                b["displayName"] = json!(request.name.clone().unwrap_or_else(|| "New demo box".into()));
                b["meta"] = json!({});
                if let Some(tags) = &request.tags {
                    b["meta"]["tags"] = json!(tags);
                }
                b["config"] = json!({"harnessConfigId": request.harness_id, "initialPrompt": request.prompt});
                if let Some(repository) = request.repository.as_deref().filter(|r| !r.is_empty()) {
                    b["config"]["source"] = json!({"url": repository});
                }
                b["discoboxApi"] = json!(request.discobox_api.unwrap_or(false));
                b["poolId"] = json!(request.pool_id.clone().unwrap_or_else(|| "local".into()));
                for mut binding in bindings {
                    binding["target"] = b["id"].clone();
                    inner.bindings.push(binding);
                }
                inner.new_boxes.push(b.clone());
                ok(b)
            }
            Operation::Execs => {
                let stopped = inner
                    .overrides
                    .get(&sandbox)
                    .map(|b| b["runtime"]["runtimeState"] != "running")
                    .unwrap_or(sandbox == "demo-api");
                let status = if stopped { "exited" } else { "running" };
                let workdir = demo_workdir(&sandbox);
                let mut rows = vec![
                    json!({"id":"agent-1","status":status,"command":["bash"],"startupCommand":["claude"],"workdir":workdir,"tty":true,"primary":true}),
                ];
                rows.extend(
                    std::iter::once("shell-1")
                        .chain(inner.shells.get(&sandbox).into_iter().flatten().map(String::as_str))
                        .filter(|id| !inner.closed_shells.contains(&(sandbox.clone(), (*id).to_string())))
                        .map(|id| demo_shell(id, status, workdir)),
                );
                rows.extend(inner.workspace_sessions.iter().filter_map(|((box_id, _), exec)| {
                    if box_id != &sandbox {
                        return None;
                    }
                    let mut exec = exec.clone();
                    exec["status"] = json!(status);
                    Some(exec)
                }));
                ok(json!({ "execs": rows }))
            }
            Operation::Services => ok(json!({"services":[
                {"id":"web","name":"Development server","description":"Vite preview","status":"running","ports":[5173]},
                {"id":"api","name":"API","description":"Local application API","status":"running","ports":[8080]}]})),
            Operation::Screen => {
                if let Some(session) =
                    request.exec_id.as_ref().and_then(|id| inner.workspace_sessions.get(&(sandbox.clone(), id.clone())))
                {
                    let lines = if session["metadata"]["tool"] == "ai.discobox.diff" {
                        vec![
                            "Changes",
                            "",
                            "diff --git a/README.md b/README.md",
                            if sandbox == "demo-api" {
                                "+ Verify API pagination."
                            } else {
                                "+ Add a demo workspace preview."
                            },
                        ]
                    } else {
                        vec!["Additional session", "", "Ready for your next message."]
                    };
                    let stopped = inner
                        .overrides
                        .get(&sandbox)
                        .map_or(sandbox == "demo-api", |b| b["runtime"]["runtimeState"] != "running");
                    return ok(json!({"rows":24,"cols":100,"lines":lines,"scrollback":[],"exited":stopped}));
                }
                let shell = request.exec_id.as_deref().is_some_and(|e| e.starts_with("shell-"));
                let created = inner.new_boxes.iter().find(|b| b["id"] == sandbox);
                let prompt = created.and_then(|b| b["config"]["initialPrompt"].as_str()).unwrap_or_default();
                let demo_prompt = format!("❯ {prompt}");
                let lines: Vec<&str> = if created.is_some() && !shell {
                    if prompt.trim().is_empty() {
                        vec!["Ready for your next message."]
                    } else {
                        // What Claude Code shows after a prompt: the answer, then its input box and
                        // a status line that is not an answer.
                        vec![
                            demo_prompt.as_str(),
                            "",
                            "● Hello! Ready for your next message.",
                            "",
                            "╭──────────────────────────────────────────╮",
                            "│ >                                        │",
                            "╰──────────────────────────────────────────╯",
                            "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt",
                        ]
                    }
                } else if shell {
                    vec![
                        "discobox /workspace/discobox",
                        "",
                        "$ git status",
                        "On branch feature/native-workspace",
                        "nothing to commit, working tree clean",
                        "",
                        "$ ",
                    ]
                } else {
                    vec![
                        "╭─ Claude Code ───────────────────────────────────────╮",
                        "│ /workspace/discobox                                │",
                        "╰────────────────────────────────────────────────────╯",
                        "",
                        "❯ Build a native workspace for our existing boxes.",
                        "",
                        "● I’ve reviewed the API and the client boundaries.",
                        "  Existing boxes remain available from every client.",
                        "",
                        "  ✓ Project and box navigation",
                        "  ✓ Services and terminal inspection",
                        "  ✓ Read-only by default",
                        "  Local: http://localhost:5173",
                        "",
                        "Ready for your next message.",
                        "",
                    ]
                };
                ok(
                    json!({"rows":24,"cols":100,"lines":lines,"scrollback":[],"title":"Native workspace","exited": inner.overrides.get(&sandbox).map_or(sandbox == "demo-api", |b| b["runtime"]["runtimeState"] != "running")}),
                )
            }
            Operation::NewShell => {
                let running = Self::all_boxes(&inner)
                    .iter()
                    .any(|b| b["id"] == sandbox && b["runtime"]["runtimeState"] == "running");
                if !running {
                    return Err(ClientError::new("Choose a running box to open a shell."));
                }
                inner.shell_counter += 1;
                let id = format!("shell-{}", inner.shell_counter + 1);
                let workdir = demo_workdir(&sandbox);
                inner.shells.entry(sandbox).or_default().push(id.clone());
                ok(demo_shell(&id, "running", workdir))
            }
            Operation::CloseShell | Operation::CloseTerminal => {
                let Some(id) = request.exec_id.as_deref().filter(|id| id.starts_with("shell-")) else {
                    return Err(ClientError::new("Only a live shell terminal can be closed."));
                };
                inner.closed_shells.insert((sandbox, id.to_string()));
                ok(json!({}))
            }
            Operation::Approvals => {
                let mut rows = approval_fixtures(&inner);
                rows.retain(|row| {
                    let kind = row["kind"].as_str().unwrap();
                    !inner.answered_requests.contains(row[kind]["id"].as_str().unwrap())
                });
                ok(json!({"approvalRequests":rows}))
            }
            Operation::Answer => {
                let id = request.request_id.as_deref().unwrap_or_default();
                let exists = approval_fixtures(&inner).iter().any(|row| row[row["kind"].as_str().unwrap()]["id"] == id);
                if !exists || !inner.answered_requests.insert(id.to_string()) {
                    return Err(ClientError::new("This request has already been answered; refresh the inbox."));
                }
                ok(json!({}))
            }
            Operation::ApprovalContext => {
                let row = approval_fixtures(&inner)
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
            Operation::Secrets => {
                let mut all = if inner.deleted_demo_secret {
                    Vec::new()
                } else {
                    vec![inner.demo_secret.clone().unwrap_or_else(demo_secret)]
                };
                all.extend(demo_github_logins());
                all.push(
                    json!({"id":"demo-registry","type":"token","name":"Registry token","host":"registry.example.test",
                    "routes":[{"hosts":["registry.example.test"]}]}),
                );
                all.retain(|s| s["id"].as_str().is_none_or(|id| !inner.deleted_fixtures.contains(id)));
                all.extend(inner.made_secrets.iter().cloned());
                ok(json!({ "secrets": all }))
            }
            Operation::CredentialDetails => {
                if inner.deleted_demo_secret {
                    return Err(ClientError::new("Credential not found"));
                }
                ok(inner.demo_secret.clone().unwrap_or_else(demo_secret))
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
            Operation::ServerPeer => ok(json!({})),
            Operation::Harnesses => {
                // Each harness declares the variable it takes (`HarnessConfig.secrets`), which is what says it
                // needs a sign-in.
                let key = json!([{"name":"AGENT_TOKEN","required":true}]);
                let mut unavailable =
                    json!({"id":"demo-unconfigured","name":"Unavailable agent","configured":false,"secrets":key});
                if inner.signed_in.contains("demo-unconfigured") {
                    unavailable = json!({"id":"demo-unconfigured","name":"Unavailable agent","secrets":key});
                }
                ok(json!({"harnessConfigs":[
                    {"id":"demo-harness","name":"Demo agent","secrets":key},
                    {"id":"demo-review","name":"Review agent","secrets":key},
                    {"id":"demo-legacy","name":"Legacy agent","configured":true,"secrets":key},
                    unavailable
                ]}))
            }
            Operation::HarnessDetails => {
                let main = request.harness_id.as_deref() == Some("demo-harness");
                let saved = main && inner.harness_saved;
                let revision = if saved { 3 } else { 2 };
                let configured_files = if main {
                    json!([{"path":"~/.config/agent/settings.json","content":if saved { "{\"theme\":\"dark\"}" } else { "{}" }}])
                } else {
                    json!([])
                };
                let configured = match request.harness_id.as_deref() {
                    Some("demo-legacy") => Some(true),
                    Some("demo-unconfigured") if !inner.signed_in.contains("demo-unconfigured") => Some(false),
                    _ => None,
                };
                let name = match request.harness_id.as_deref() {
                    Some("demo-review") => "Review agent",
                    Some("demo-legacy") => "Legacy agent",
                    Some("demo-unconfigured") => "Unavailable agent",
                    _ => "Demo agent",
                };
                let bindings = match request.harness_id.as_deref() {
                    Some("demo-harness") => {
                        json!([{"bindingId":"login","secretId":"demo-login","secretName":"Agent subscription","envVar":"AGENT_TOKEN","use":true,"from":"harnessConfig"}])
                    }
                    Some(id) if inner.signed_in.contains(id) => {
                        json!([{"bindingId":"login","secretId":"demo-login","secretName":"Agent subscription","envVar":"AGENT_TOKEN","use":true,"from":"harnessConfig"}])
                    }
                    // Until it is signed in again, a saved login whose access token ran out: a secret existing isn't a sign-in.
                    Some("demo-review") => {
                        json!([{"bindingId":"login","secretId":"demo-login-expired","secretName":"Old subscription","envVar":"AGENT_TOKEN","use":true,"from":"harnessConfig"}])
                    }
                    Some("demo-legacy") => {
                        json!([{"bindingId":"key","secretId":"demo-key","secretName":"API key","envVar":"AGENT_API_KEY","use":true,"from":"harnessConfig"}])
                    }
                    _ => json!([]),
                };
                ok(
                    json!({"harness":{"id":request.harness_id,"name":name,"configured":configured,"revision":revision,"saveBack":{"version":1},"configuredFiles":configured_files},
                    "bindings":bindings,"secrets":[{"id":"demo-login","type":"oauth","name":"Agent subscription","oauth":{"accessTokenExpiresAt":(chrono::Utc::now().timestamp() + 3600) * 1000,"refreshable":true}},
                    {"id":"demo-login-expired","type":"oauth","name":"Old subscription","oauth":{"accessTokenExpiresAt":(chrono::Utc::now().timestamp() - 86400) * 1000,"refreshable":false}},
                    {"id":"demo-key","type":"token","name":"API key"}],"rejections":[]}),
                )
            }
            Operation::HarnessChanges | Operation::SaveHarnessChanges | Operation::DiscardHarnessChanges => {
                let owner = Self::all_boxes(&inner).into_iter().any(|b| {
                    b["id"] == sandbox
                        && b["runtime"]["runtimeState"] == "running"
                        && b["config"]["harnessConfigId"].as_str() == request.harness_id.as_deref()
                });
                if !owner {
                    return Err(ClientError::new("Choose a running box using this harness."));
                }
                let mut state = inner.harness_candidates.get(&sandbox).cloned().unwrap_or_else(|| "pending".into());
                if sandbox.starts_with("demo-new-")
                    && request.operation == Operation::HarnessChanges
                    && state == "pending"
                {
                    // A box made for a sign-in has nothing to save until the person has signed in.
                    let reads = inner.change_reads.entry(sandbox.clone()).or_default();
                    *reads += 1;
                    if *reads < 3 {
                        state = "idle".into();
                    }
                }
                let preview = if state == "pending" {
                    json!({"candidateId":"demo-candidate","harnessConfigId":request.harness_id,"state":"pending",
                        "configRevision":if inner.harness_saved { 3 } else { 2 },
                        "files":[{"path":"~/.config/agent/settings.json","previous":{"content":"{}"},"file":{"content":"{\"theme\":\"dark\"}"}}],
                        "credentials":[{"provider":"claude-code","envName":"AGENT_TOKEN","type":"oauth","account":"Demo subscription","hosts":["api.agent.example"]}],"diagnostics":[]})
                } else {
                    json!({"state":"idle","harnessConfigId":request.harness_id})
                };
                if request.operation == Operation::HarnessChanges {
                    return ok(
                        json!({"changes":preview,"fingerprint":crate::harness_management::fingerprint(&preview)}),
                    );
                }
                let (action, candidate) = crate::harness_management::candidate_action(request, &preview)?;
                let state = if action == "save" { "saved" } else { "discarded" };
                inner.harness_candidates.insert(sandbox, state.into());
                inner.harness_saved |= action == "save";
                if action == "save"
                    && let Some(id) = request.harness_id.clone()
                {
                    inner.signed_in.insert(id);
                }
                ok(
                    json!({"candidateId":candidate,"harnessConfigId":request.harness_id,"configRevision":if inner.harness_saved { 3 } else { 2 },"state":state}),
                )
            }
            Operation::PoolConfiguration | Operation::UpdatePoolProxy => {
                let pool = request.pool_id.as_deref().unwrap_or_default();
                let current = inner.pool_proxies.entry(pool.into()).or_insert(Value::Null);
                if request.operation == Operation::UpdatePoolProxy {
                    let body = request.payload.as_ref().ok_or_else(|| ClientError::new("Missing pool settings"))?;
                    if current != &body["expectedProxy"] {
                        return Err(ClientError::new("The pool changed. Reload before saving."));
                    }
                    let mut proxy = body["proxy"].clone();
                    if let Some(fields) = proxy.as_object_mut() {
                        fields.remove("clearHttpCredentials");
                        fields.remove("clearHttpsCredentials");
                        for key in ["http", "https"] {
                            if let Some(mut url) =
                                fields.get(key).and_then(Value::as_str).and_then(|v| url::Url::parse(v).ok())
                            {
                                let _ = url.set_password(None);
                                let _ = url.set_username("");
                                fields.insert(key.into(), json!(url.as_str()));
                            }
                        }
                    }
                    *current = proxy;
                }
                let changed = !current.is_null();
                ok(json!({"id":pool,"proxy":current,"outbound":{
                    "mode":"direct","source":if changed {"override"} else {"defaults"},
                    "desiredRevision":if changed {"demo-2"} else {"demo-1"},
                    "appliedRevision":"demo-1","restartRequired":changed
                }}))
            }
            Operation::PoolResources => {
                let gib = GIB;
                let reported = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()).to_rfc3339();
                let cache = if inner.cleared_pools.contains("local") { 0.0 } else { 4.0 * gib };
                let build = if inner.cleared_pools.contains("local") { 0.0 } else { 12.0 * gib };
                let (mut cpu, mut memory) = (0.2, gib);
                for b in Self::all_boxes(&inner)
                    .iter()
                    .filter(|b| b["poolId"] == "local" && b["runtime"]["runtimeState"] == "running")
                {
                    let (box_cpu, box_memory, _) = box_usage(b);
                    cpu += box_cpu;
                    memory += box_memory;
                }
                ok(json!({"defaultPoolId":"local","pools":[
                    {"id":"local","name":"Development","platform":"linux/arm64","ready":true,"schedulable":true,"resources":{"reportedAt":reported,
                        "cpu":{"vcpus":0.2,"capacityVcpus":8},
                        "memory":{"currentBytes":gib,"capacityBytes":16.0*gib,"availableBytes":10.0*gib},
                        "total":{"cpuVcpus":cpu,"capacityVcpus":8,"memoryBytes":memory,"capacityBytes":16.0*gib},
                        "storage":{"filesystem":{"totalBytes":100.0*gib,"usedBytes":40.0*gib,"freeBytes":55.0*gib},"walk":{"cacheBytes":cache,"dataBytes":24.0*gib,"buildBytes":build,"observedAt":reported}}}},
                    {"id":"remote","name":"Experiments","platform":"linux/arm64","ready":false,"schedulable":false}]}))
            }
            Operation::ClearPoolCache => {
                if let Some(pool) = &request.pool_id {
                    inner.cleared_pools.insert(pool.clone());
                }
                let mut stopped = Vec::new();
                for mut b in Self::all_boxes(&inner) {
                    if b["poolId"].as_str() != request.pool_id.as_deref() || b["runtime"]["runtimeState"] != "running" {
                        continue;
                    }
                    let id = b["id"].as_str().unwrap_or_default().to_string();
                    b["runtime"] = json!({"state":"ready","runtimeState":"stopped"});
                    inner.overrides.insert(id.clone(), b);
                    stopped.push(id);
                }
                ok(json!({"stoppedSandboxIds":stopped}))
            }
            Operation::UsageHeaders => ok(json!({"headers":{}})),
            Operation::Usage => {
                let query = request.payload.as_ref().unwrap_or(&Value::Null);
                let local = query["after"] == "" && request.pool_id.as_deref() == Some("local");
                // Two harnesses report: a ChatGPT sign-in (Demo agent) and a Claude one (Review
                // agent, close to its 5-hour limit), a few minutes old.
                let recent = |minutes: i64| {
                    (chrono::Utc::now() - chrono::Duration::minutes(minutes))
                        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
                };
                let rows = if local && query["host"] == "chatgpt.com" {
                    vec![
                        json!({"id":"http_1","poolId":"local","sandboxId":"demo-ui","createdAt":recent(3),"provider":"codex"}),
                    ]
                } else if local && query["host"] == "api.anthropic.com" {
                    vec![
                        json!({"id":"http_3","poolId":"local","sandboxId":"demo-worker-reviews","createdAt":recent(5),"provider":"claude"}),
                    ]
                } else {
                    Vec::new()
                };
                ok(json!({"records":rows,"through":"http_3","full":false}))
            }
            Operation::Audit => ok(json!({"records":[
                {"id":"demo-hook","source":"Hooks","order":1,"time":"2026-10-26T14:00:00Z","summary":"Agent started a task","detail":"{\"event\": \"task.started\"}"},
                {"id":"demo-http","source":"HTTP","poolId":"local","recordId":"http_2","order":2,"time":"2026-10-26T14:00:01Z","summary":"GET 200 api.example.test","detail":"{\"method\": \"GET\", \"statusCode\": 200}"}],"missing":[],"limited":[],"before":{"HTTP":"2026-10-26T14:00:01Z"},"since":{"HTTP":"2026-10-26T14:00:01Z"},"after":{"local":"http_2"}})),
            Operation::AuditBody if request.kind.as_deref() == Some("quota") => {
                let at = |seconds: i64| chrono::Utc::now().timestamp() + seconds;
                let quota = if request.name.as_deref() == Some("claude") {
                    let when = |seconds: i64| {
                        chrono::DateTime::from_timestamp(at(seconds), 0)
                            .expect("time")
                            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
                    };
                    json!({"five_hour":{"utilization":82,"resets_at":when(5400)},"seven_day":{"utilization":47,"resets_at":when(3 * 86400)}})
                } else {
                    json!({"rate_limit":{"primary_window":{"used_percent":38,"limit_window_seconds":18000,"reset_at":at(2 * 3600)},"secondary_window":{"used_percent":62,"limit_window_seconds":604800,"reset_at":at(4 * 86400)}}})
                };
                ok(json!({"text":quota.to_string(),"truncated":false}))
            }
            Operation::AuditBody | Operation::SaveAuditBody => Ok(br#"{"message":"Offline recording"}"#.to_vec()),
            Operation::Files => {
                let path = request.remote_path.as_deref().unwrap_or_else(|| demo_workdir(&sandbox));
                let entries = if path.ends_with("/src") {
                    vec![json!({"path":format!("{path}/lib.rs"),"name":"lib.rs","type":"file"})]
                } else {
                    vec![
                        json!({"path":format!("{path}/src"),"name":"src","type":"directory"}),
                        json!({"path":format!("{path}/README.md"),"name":"README.md","type":"file"}),
                    ]
                };
                ok(json!({"path":path,"entries":entries}))
            }
            Operation::Tools => ok(json!({"tools":[
                {"id":"ai.discobox.diff","name":"Changes","description":"Inspect your working tree and review changes.","runs":"sandbox"},
                {"id":"fresh","name":"Fresh","description":"Open a review terminal.","runs":"sandbox"},
                {"id":"desktop","name":"Desktop launcher","description":"Open the desktop viewer.","runs":"host"}
            ]})),
            Operation::Upload | Operation::Download => {
                Err(ClientError::new("File transfer is unavailable in the offline demo."))
            }
            Operation::OpenTool | Operation::NewAgent => {
                let running = Self::all_boxes(&inner)
                    .iter()
                    .any(|b| b["id"] == sandbox && b["runtime"]["runtimeState"] == "running");
                if !running {
                    return Err(ClientError::new("Start this box to open a session."));
                }
                if request.operation == Operation::OpenTool
                    && !matches!(request.name.as_deref(), Some("ai.discobox.diff" | "fresh"))
                {
                    return Err(ClientError::new("Tool is unavailable or requires a host launcher."));
                }
                if request.action.as_deref() != Some("review")
                    && let Some(tool) = request.name.as_deref()
                    && let Some((_, session)) = inner.workspace_sessions.iter().find(|((box_id, _), s)| {
                        box_id == &sandbox && s["metadata"]["tool"] == tool && s["metadata"]["review"] != "true"
                    })
                {
                    return ok(session.clone());
                }
                inner.session_counter += 1;
                let id = format!("demo-session-{}", inner.session_counter);
                let mut session = json!({"id":id,"status":"running","command":["bash"],"tty":true});
                if let Some(tool) = &request.name {
                    session["metadata"] = json!({"tool":tool});
                    if request.action.as_deref() == Some("review") {
                        session["metadata"]["review"] = json!("true");
                    }
                } else {
                    session["currentHarnessId"] = json!("demo-harness");
                }
                inner.workspace_sessions.insert((sandbox, id), session.clone());
                ok(session)
            }
            Operation::SetDefaultHarness => {
                let harness = request
                    .harness_id
                    .as_deref()
                    .filter(|id| matches!(*id, "demo-harness" | "demo-review"))
                    .ok_or_else(|| ClientError::new("Harness not found"))?;
                inner.default_harness = Some(harness.to_owned());
                ok(json!({"id":"demo","defaultHarnessConfigId":harness}))
            }
            Operation::CredentialRoutes => Err(ClientError::new("Editing routes requires a connected computer.")),
            Operation::BoxLink => Err(ClientError::new("No box link parser in the demo fixture")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SandboxList;

    #[test]
    fn the_fixture_lists_its_boxes_and_archive_changes_one() {
        let demo = DemoClient::new(false);
        let list: SandboxList =
            serde_json::from_slice(&demo.perform(&Request::new(Operation::Sandboxes)).unwrap()).unwrap();
        assert_eq!(list.sandboxes.len(), 6, "three boxes, and a manager with two workers");
        demo.perform(&Request::new(Operation::BoxAction).sandbox("demo-ui").action("archive")).unwrap();
        let list: SandboxList =
            serde_json::from_slice(&demo.perform(&Request::new(Operation::Sandboxes)).unwrap()).unwrap();
        assert!(list.sandboxes.iter().find(|b| b.id == "demo-ui").unwrap().is_archived());
    }
}
