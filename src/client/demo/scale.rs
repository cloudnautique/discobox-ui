//! A computer with many boxes, for measuring the app at the size people run it
//! (`--demo --demo-boxes N`, `tests/scale` and `cargo test scale_bench`). Its boxes are made the
//! same way each time: managers that each lead tasks, some of which started workers of their own,
//! a few boxes without a manager, and some stopped or archived. A few tasks wait on an approval.

use super::DemoClient;
use serde_json::{Value, json};

/// How many boxes each manager leads (itself included).
const PER_MANAGER: usize = 25;

/// An RFC 3339 time this many seconds before now.
fn ago(seconds: i64) -> String {
    (chrono::Utc::now() - chrono::Duration::seconds(seconds)).to_rfc3339()
}

fn runtime(state: &str, doing: &str, changed: i64) -> Value {
    match state {
        "running" => json!({"state":"ready","runtimeState":"running","stateChangedAt":ago(changed),
            "agentStatus":{"sessions":[{"primary":true,"execStatus":"running",
                "programStatus":{"state": if doing.is_empty() { "idle" } else { "working" },"msg":doing}}]}}),
        "archived" => json!({"state":"archived","displayState":"archived","stateChangedAt":ago(changed)}),
        _ => json!({"state":"ready","runtimeState":"stopped","stateChangedAt":ago(changed)}),
    }
}

/// `count` processes as a box reports them: a command line each, ~`each` bytes long.
fn processes(count: usize, each: usize) -> Value {
    (0..count)
        .map(|i| {
            json!({"pid": 100 + i, "name": format!("worker-{i}"), "rssBytes": 1_000_000 * i,
                "command": format!("/usr/bin/node --max-old-space-size=4096 {}", "--flag=value ".repeat(each / 13))})
        })
        .collect()
}

/// The bulk a real server's listing carries for each box, measured on one (median ~30 KB): the
/// harness configuration it embeds, and resource reports, the agent's with every process.
fn bulk(b: &mut Value) {
    let running = b["runtime"]["runtimeState"] == "running";
    b["harnessConfig"] = json!({"id":"demo-harness","name":"Demo agent",
        "spec": {"image": "registry.acme.dev/agents/claude:latest", "notes": "x".repeat(11_000)}});
    b["runtime"]["resources"] = json!({"cpu":{"usageUsec":0,"vcpus":0.4},"memory":{"currentBytes":900_000_000},
        "storage":{"totalBytes":2_000_000_000,"dataBytes":1_000_000},"processes":processes(4, 600),
        "observedAt":ago(0)});
    if running {
        let status = &mut b["runtime"]["agentStatus"];
        status["observedAt"] = json!(ago(0));
        status["autostop"] = json!({"idle":false,"idleTimeoutSeconds":3600,"lastActivityAt":ago(30)});
        status["resources"] = json!({"cpu":{"usageUsec":0},"processes":processes(12, 700),"observedAt":ago(0)});
        status["installedSkillNames"] = json!(["review", "tests", "release", "docs"]);
    }
}

/// What changes between two reads of a box though nothing happened to it: its reports' times and
/// counters, as on a real server.
pub(super) fn observed(b: &mut Value) {
    let now = chrono::Utc::now();
    let micros = now.timestamp_micros();
    if b["runtime"]["resources"].is_object() {
        b["runtime"]["resources"]["observedAt"] = json!(now.to_rfc3339());
        b["runtime"]["resources"]["cpu"]["usageUsec"] = json!(micros);
    }
    if b["runtime"]["agentStatus"]["resources"].is_object() {
        b["runtime"]["agentStatus"]["observedAt"] = json!(now.to_rfc3339());
        b["runtime"]["agentStatus"]["resources"]["cpu"]["usageUsec"] = json!(micros);
    }
}

fn sandbox(id: &str, name: &str, parent: Option<&str>, state: &str, doing: &str, changed: i64) -> Value {
    let mut b = json!({"id":id,"projectId":"demo","displayName":name,
        "config":{"name":"scale","model":"claude-sonnet","harnessConfigId":"demo-harness"},
        "runtime":runtime(state, doing, changed),"meta":{"tags":{"repo":"acme/scale"}},
        "poolId":"local","platform":"linux/arm64"});
    bulk(&mut b);
    if let Some(parent) = parent {
        b["parentSandboxId"] = json!(parent);
    }
    b
}

/// `n` boxes, the same ones each time: one manager per 25 boxes, each leading tasks of which
/// every fifth started a worker; every tenth box has no manager; one in seven is stopped and one in
/// twelve archived.
pub(super) fn boxes(n: usize) -> Vec<Value> {
    let managers = n.div_ceil(PER_MANAGER).max(1);
    let mut out = Vec::with_capacity(n);
    for m in 0..managers.min(n) {
        let id = format!("lab-m{m:02}");
        let mut b = sandbox(&id, &format!("lab-manager-{m:02}"), None, "running", "", 3_600);
        b["meta"]["tags"] = json!({"manager":"","repo":format!("acme/svc-{m:02}")});
        out.push(b);
    }
    let mut last_task: Option<String> = None;
    let mut i = 0;
    while out.len() < n {
        let id = format!("lab-t{i:03}");
        let state = if i % 12 == 11 {
            "archived"
        } else if i % 7 == 6 {
            "stopped"
        } else {
            "running"
        };
        let doing = if i % 3 == 0 { "" } else { "Running the tests" };
        let parent = if i % 10 == 9 {
            None
        } else if i % 5 == 4 {
            last_task.clone()
        } else {
            Some(format!("lab-m{:02}", i % managers))
        };
        let changed = 60 * (i as i64 % 240 + 1);
        out.push(sandbox(
            &id,
            &format!("Task {i}: fix issue #{}", 1_000 + i),
            parent.as_deref(),
            state,
            doing,
            changed,
        ));
        if parent.as_deref().is_some_and(|p| p.starts_with("lab-m")) {
            last_task = Some(id);
        }
        i += 1;
    }
    out
}

/// A few of those boxes wait on an approval: one request per 60 boxes, at least one.
pub(super) fn requests(n: usize) -> Vec<Value> {
    let boxes = boxes(n);
    let running: Vec<&Value> = boxes
        .iter()
        .filter(|b| b["runtime"]["runtimeState"] == "running" && b.get("parentSandboxId").is_some())
        .collect();
    (0..(n / 60).max(1))
        .filter_map(|k| running.get(k * 7 % running.len().max(1)))
        .enumerate()
        .map(|(k, b)| {
            json!({"kind":"trust","trust":{"id":format!("lab-trust-{k}"),"sandboxId":b["id"],"status":"pending",
                "grantTTLSeconds":7200,"host":"registry.acme.dev","justification":"Install packages from the company registry.",
                "certificates":[{"subject":"registry.acme.dev","spkiSha256":"9c3e1f0a7b2d4e6f8a0b1c2d3e4f5a6b","isCA":false}]}})
        })
        .collect()
}

impl DemoClient {
    /// A computer that lists only [`boxes`]`(n)` and their [`requests`].
    pub fn scale(n: usize) -> DemoClient {
        let client = DemoClient::new(false);
        {
            let mut inner = client.inner.lock().expect("demo fixture");
            inner.scale = boxes(n);
            inner.scale_requests = requests(n);
            inner.scale_only = true;
        }
        client
    }
}

/// What a scale computer answers a listing with, as the server would send it (benches).
#[cfg(test)]
pub fn listing(client: &DemoClient) -> Vec<u8> {
    use crate::client::{Client, Operation, Request};
    client.perform(&Request::new(Operation::Sandboxes).project("demo")).expect("a listing")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scale_computer_lists_the_boxes_it_was_asked_for() {
        for n in [2, 50, 250] {
            let list = boxes(n);
            assert_eq!(list.len(), n);
            let ids: std::collections::HashSet<_> = list.iter().map(|b| b["id"].as_str().unwrap()).collect();
            assert_eq!(ids.len(), n, "ids are unique");
            // Every parent is listed.
            for b in &list {
                if let Some(p) = b["parentSandboxId"].as_str() {
                    assert!(ids.contains(p), "{p}");
                }
            }
        }
        let big = boxes(250);
        let count = |f: &dyn Fn(&Value) -> bool| big.iter().filter(|b| f(b)).count();
        assert_eq!(count(&|b| b["meta"]["tags"].get("manager").is_some()), 10);
        assert!(count(&|b| b["runtime"]["state"] == "archived") > 10);
        assert!(count(&|b| b["runtime"]["runtimeState"] == "stopped") > 20);
        assert_eq!(requests(250).len(), 4);
        // As large as a real server's boxes: ~30 KB at the median.
        let mut sizes: Vec<usize> = big.iter().map(|b| b.to_string().len()).collect();
        sizes.sort();
        assert!((20_000..40_000).contains(&sizes[sizes.len() / 2]), "{}", sizes[sizes.len() / 2]);
    }
}
