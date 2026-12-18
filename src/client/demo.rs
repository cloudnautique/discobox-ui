//! Self-contained fixture data, ported from discobox-ui's `DemoClient`. Demo never opens a socket
//! or starts a process, so screenshots, previews and headless tests need no server.

mod asks;
mod boxes;
mod chat;
mod credentials;
mod harnesses;
mod pool;
pub(crate) mod scale;
mod taskboard;

use super::{Client, ClientError, Operation, Request, Result};
use crate::resources::GIB;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

#[derive(Default)]
pub struct DemoClient {
    inner: Mutex<Inner>,
    /// Says it isn't the demo ([`DemoClient::posing_as_computer`]).
    computer: bool,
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
    /// The Tasks page's boxes and request are listed too (`taskboard`).
    tasks: bool,
    /// Two managers' tasks ask instead of the usual requests (`asks`), timed from this moment.
    asks: Option<chrono::DateTime<chrono::Utc>>,
    /// web-manager asks for GitHub too, and its review chooses among board 28's logins and token.
    credential_choice: bool,
    /// The manager's conversation, played from a recording, and its answers to what you send
    /// (`chat`).
    chat: Option<chat::DemoChat>,
    /// A computer at scale lists these boxes and requests (`scale`).
    scale: Vec<Value>,
    scale_requests: Vec<Value>,
    /// ... and none of the stock demo's.
    scale_only: bool,
}

const BOXES: &str = r#"{"sandboxes":[
  {"id":"demo-ui","projectId":"demo","displayName":"Native macOS workspace","config":{"name":"discobox-ui","model":"claude-sonnet","harnessConfigId":"demo-harness","source":{"url":"https://github.com/acme/discobox-ui.git"}},"runtime":{"state":"ready","runtimeState":"running","agentStatus":{"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"working","msg":"Reviewing the pagination change"}}]}},"meta":{"description":"A focused desktop experience for your coding agents.","tags":{"repository":"discobox-ui","branch":"feature/native-workspace"}},"poolId":"local","platform":"linux/arm64"},
  {"id":"demo-api","projectId":"demo","parentSandboxId":"demo-ui","displayName":"Review API pagination","config":{"name":"discobox"},"runtime":{"state":"ready","runtimeState":"stopped"},"meta":{"description":"Inspect the last terminal screen without waking the task.","tags":{"repository":"discobox","repo":"acme/discobox","issue":"12","job":"review"}},"poolId":"local","platform":"linux/arm64"},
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
        DemoClient { inner: Mutex::new(Inner { pending_requests, ..Inner::default() }), computer: false }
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

    /// The demo's answers from a client that says it isn't the demo, for scenes of what the demo
    /// turns off (*Open in editor*). Still in process: it reaches no server.
    pub fn posing_as_computer(self) -> DemoClient {
        DemoClient { computer: true, ..self }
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
        let mut boxes =
            if inner.scale_only { Vec::new() } else { list["sandboxes"].as_array().cloned().unwrap_or_default() };
        boxes.extend(inner.scale.iter().cloned().map(|mut b| {
            scale::observed(&mut b);
            b
        }));
        if inner.tasks {
            boxes.extend(taskboard::boxes());
        }
        if inner.asks.is_some() {
            boxes.extend(asks::boxes());
        }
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
            json!({"kind":"credential","credential":{"id":"demo-scoped","sandboxId":"demo-ui","status":"pending","name":"GitHub","envName":"GH_TOKEN","justification":"Open a pull request and share access with a review task.","use":{"routes":["GET api.github.com/repos/example/project/**"]},"delegate":{"routes":["GET api.github.com/repos/example/project/pulls/**"]}}}),
            json!({"kind":"trust","trust":{"id":"demo-trust","sandboxId":"demo-ui","status":"pending","grantTTLSeconds":7200,"host":"preview.example.test:443","justification":"Read the development service’s certificate.","certificates":[{"subject":"preview.example.test","spkiSha256":"4a00611bde40495298203be4edf10c55","isCA":false}]}}),
            json!({"kind":"apiAccess","apiAccess":{"id":"demo-consent","sandboxId":"demo-ui","status":"pending","reason":"Read project state from the command line.","justification":"Check whether the required test pool has available capacity."}}),
        ]
    } else if let Some(at) = inner.asks {
        let mut rows = asks::requests(at);
        if inner.credential_choice {
            rows.insert(0, asks::github_request(at));
        }
        rows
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
    rows.extend(taskboard::requests(inner));
    rows.extend(inner.scale_requests.iter().cloned());
    if inner.worker_approval_pending {
        rows.push(json!({"kind":"apiAccess","apiAccess":{
            "id":"demo-worker-consent","requesterSandboxId":"demo-api","sandboxId":"demo-ui","status":"pending",
            "reason":"Read project state from the command line.","justification":"Check the review task’s project status."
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
            // The managers a snap scene adds are only in the app's list; their folders read as running.
            let running = super::demo_files::scene_manager(sandbox)
                || Self::all_boxes(&inner)
                    .iter()
                    .any(|b| b["id"] == sandbox && b["runtime"]["runtimeState"] == "running");
            if !running {
                return Err(ClientError::new("Start this task to open its files."));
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
        !self.computer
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
            Operation::HarnessHooks | Operation::HookWait | Operation::ExecInput | Operation::Watch => {
                Self::chat(&mut inner, request)
            }
            Operation::BoxAction
            | Operation::CloseShell
            | Operation::CloseTerminal
            | Operation::CreateBox
            | Operation::DefaultProject
            | Operation::DeliverSource
            | Operation::Download
            | Operation::Execs
            | Operation::Files
            | Operation::NewAgent
            | Operation::NewShell
            | Operation::OpenTool
            | Operation::Sandbox
            | Operation::Sandboxes
            | Operation::Screen
            | Operation::Services
            | Operation::Tools
            | Operation::Upload => Self::boxes(&mut inner, request, sandbox),
            Operation::Answer
            | Operation::ApprovalContext
            | Operation::Approvals
            | Operation::CreateSecret
            | Operation::CredentialDetails
            | Operation::CredentialRoutes
            | Operation::DeleteSecret
            | Operation::RotateToken
            | Operation::SecretRejections
            | Operation::Secrets
            | Operation::UpdateSecretLimits => Self::credentials(&mut inner, request),
            Operation::DiscardHarnessChanges
            | Operation::HarnessChanges
            | Operation::HarnessDetails
            | Operation::Harnesses
            | Operation::SaveHarnessChanges
            | Operation::SetDefaultHarness => Self::harnesses(&mut inner, request, sandbox),
            Operation::Audit
            | Operation::AuditBody
            | Operation::BoxLink
            | Operation::ClearPoolCache
            | Operation::PoolConfiguration
            | Operation::PoolResources
            | Operation::SaveAuditBody
            | Operation::ServerPeer
            | Operation::UpdatePoolProxy
            | Operation::Usage
            | Operation::UsageHeaders => Self::pool(&mut inner, request),
        }
    }
}

#[cfg(test)]
mod approval_tests;
#[cfg(test)]
mod tests;
