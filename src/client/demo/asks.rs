//! The asks lane's demo (Act 6): two managers whose tasks ask for things, for the Needs you page
//! (board 26). terraform-manager's tasks ask twice and web-manager's once, at fixed ages, so the
//! page's order and the waits it shows are the same in every run.

use serde_json::{Value, json};

impl super::DemoClient {
    /// The demo with web-manager beside terraform-manager, and requests from both managers' tasks
    /// instead of the usual ones.
    pub fn with_asks(self) -> super::DemoClient {
        {
            let mut inner = self.inner.lock().expect("demo fixture");
            // Read again, a request is the same request: its times are fixed when it is made.
            inner.asks = Some(chrono::Utc::now());
            inner.pending_requests = false;
        }
        self
    }
}

/// web-manager, its task, and a task of terraform-manager's.
pub(super) fn boxes() -> Vec<Value> {
    let running = json!({"state":"ready","runtimeState":"running"});
    vec![
        json!({"id":"demo-web-manager","projectId":"demo","displayName":"web-manager",
            "config":{"name":"web-manager","model":"claude-sonnet","harnessConfigId":"demo-harness"},
            "runtime":running,"meta":{"tags":{"manager":"","hue":"orchid","repo":"acme/web"}},"poolId":"remote"}),
        json!({"id":"demo-task-bump","projectId":"demo","parentSandboxId":"demo-web-manager","displayName":"Framework bump",
            "config":{"name":"web"},"runtime":running,"meta":{"tags":{"repo":"acme/web"}},"poolId":"remote"}),
        json!({"id":"demo-task-repro","projectId":"demo","parentSandboxId":"demo-manager","displayName":"Reproduce #409",
            "config":{"name":"terraform-provider-acme"},"runtime":running,
            "meta":{"tags":{"repo":"acme/terraform-provider-acme","branch":"fix/empty-tags"}},"poolId":"remote"}),
    ]
}

/// Three requests from managers' tasks and one from a task without a manager, each asked some
/// minutes before `now`.
pub(super) fn requests(now: chrono::DateTime<chrono::Utc>) -> Vec<Value> {
    let at = |minutes: i64| (now - chrono::Duration::minutes(minutes)).to_rfc3339();
    vec![
        json!({"kind":"credential","credential":{"id":"demo-ask-push","sandboxId":"demo-task-repro","status":"pending",
            "name":"GitHub","envName":"GH_TOKEN","createdAt":at(22),
            "justification":"The fix for #409 is ready. I want to push it so a pull request can be opened.",
            "use":{"routes":["github.com/acme/terraform-provider-acme.git/**,/acme/terraform-provider-acme/**"]}}}),
        json!({"kind":"trust","trust":{"id":"demo-ask-trust","sandboxId":"demo-task-bump","status":"pending",
            "grantTTLSeconds":7200,"host":"registry.acme.dev:443","createdAt":at(14),
            "justification":"The framework's packages come from the company registry.",
            "certificates":[{"subject":"registry.acme.dev","spkiSha256":"7c11a2e0b9f4d3a85e6f2c10d4b7a9e3","isCA":false}]}}),
        json!({"kind":"credential","credential":{"id":"demo-ask-read","sandboxId":"demo-worker-triage","status":"pending",
            "name":"GitHub","wellKnownId":"github","hosts":["api.github.com"],"grantTTLSeconds":3600,"createdAt":at(6),
            "justification":"Read the new issues to label them.",
            "policy":{"statements":[{"effect":"allow","actions":["read"],"resource":{"type":"issue"}}],
                      "resolved":{"primary.repo":"acme/terraform-provider-acme"}}}}),
        json!({"kind":"apiAccess","apiAccess":{"id":"demo-ask-api","sandboxId":"demo-ui","status":"pending","createdAt":at(3),
            "reason":"Read project state from the command line.","justification":"Check whether the test pool has room."}}),
    ]
}
