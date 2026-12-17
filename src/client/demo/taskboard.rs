//! The tasks lane's demo (Act 6): a second manager, more tasks under both, two of their own, one
//! that another task started, and two archived, so the Tasks page (board 32) has something to
//! open, restore and purge. Only a demo asked for with tasks (`DemoClient::with_tasks`, which a
//! `--demo` launch is) lists them; the tests' and scenes' demo stays as it was.

use super::{DemoClient, Inner};
use serde_json::{Value, json};

impl DemoClient {
    /// The demo with the Tasks page's boxes and the request one of them waits on.
    pub fn with_tasks(self) -> DemoClient {
        self.inner.lock().expect("demo fixture").tasks = true;
        self
    }
}

/// An RFC 3339 time this many seconds ago.
fn ago(seconds: i64) -> String {
    (chrono::Utc::now() - chrono::Duration::seconds(seconds)).to_rfc3339()
}

const CLAUDE: &str = "claude-sonnet";
const CODEX: &str = "gpt-codex";

/// One box: `parent` is who started it, `model` says its agent, `doing` what it reports while it
/// runs; `state` is `running`, `stopped` or `archived`, since `changed` seconds ago.
fn task(id: &str, name: &str, parent: Option<&str>, model: &str, state: &str, doing: &str, changed: i64) -> Value {
    let runtime = match state {
        "running" => json!({"state":"ready","runtimeState":"running","stateChangedAt":ago(changed),
            "agentStatus":{"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"working","msg":doing}}]}}),
        "archived" => json!({"state":"archived","displayState":"archived","stateChangedAt":ago(changed)}),
        _ => json!({"state":"ready","runtimeState":"stopped","stateChangedAt":ago(changed)}),
    };
    let mut b = json!({"id":id,"projectId":"demo","displayName":name,
        "config":{"name":"discobox-ui","model":model,"harnessConfigId":"demo-harness"},
        "runtime":runtime,"meta":{"tags":{}},"poolId":"local","platform":"linux/arm64"});
    if let Some(parent) = parent {
        b["parentSandboxId"] = json!(parent);
    }
    b
}

/// The boxes the Tasks page adds to the demo: web-manager and three tasks of its own,
/// terraform-manager's two more (one with a task it started), two without a manager, and two
/// archived.
pub(super) fn boxes() -> Vec<Value> {
    let mut manager = task("demo-web-manager", "web-manager", None, CLAUDE, "running", "", 14 * 60);
    manager["meta"]["tags"] = json!({"manager":"","hue":"orchid","repo":"acme/web"});
    manager["meta"]["description"] = json!("Follows the factory repo and runs tasks for acme/web.");
    vec![
        manager,
        task(
            "demo-web-bump",
            "Framework bump",
            Some("demo-web-manager"),
            CODEX,
            "running",
            "Updating the lock file",
            14 * 60,
        ),
        task(
            "demo-web-shell",
            "Build the new shell",
            Some("demo-web-manager"),
            CLAUDE,
            "running",
            "Running tests",
            22 * 60,
        ),
        task(
            "demo-web-classic",
            "Remove the classic window",
            Some("demo-web-manager"),
            CLAUDE,
            "running",
            "Editing 6 files",
            31 * 60,
        ),
        task(
            "demo-tf-bisect",
            "Bisect the flaky test",
            Some("demo-manager"),
            CLAUDE,
            "running",
            "5 commits left",
            8 * 60,
        ),
        task("demo-tf-bisect-ci", "Rerun CI at each commit", Some("demo-tf-bisect"), CLAUDE, "stopped", "", 2 * 3_600),
        task(
            "demo-tf-409",
            "Reproduce #409",
            Some("demo-manager"),
            CODEX,
            "running",
            "Running the acceptance tests",
            9 * 60,
        ),
        task("demo-getting-started", "Getting started", None, CLAUDE, "stopped", "", 8 * 86_400),
        task("demo-rune", "Try the new Rune build", None, CODEX, "stopped", "", 5 * 86_400),
        task("demo-docs-site", "Update the docs site", Some("demo-web-manager"), CLAUDE, "archived", "", 3 * 3_600),
        task("demo-spike", "Spike: terminal renderer", None, CODEX, "archived", "", 20 * 3_600),
    ]
}

/// What waits on the Tasks page's boxes: *Framework bump* asks to trust a registry.
pub(super) fn requests(inner: &Inner) -> Vec<Value> {
    if !inner.tasks {
        return Vec::new();
    }
    vec![json!({"kind":"trust","trust":{"id":"demo-trust-registry","sandboxId":"demo-web-bump","status":"pending",
        "grantTTLSeconds":7200,"host":"registry.acme.dev","justification":"Install packages from the company registry.",
        "certificates":[{"subject":"registry.acme.dev","spkiSha256":"9c3e1f0a7b2d4e6f8a0b1c2d3e4f5a6b","isCA":false}]}})]
}
