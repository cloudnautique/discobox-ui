//! Crowded pools for scenes and tests.

use serde_json::{Value, json};

/// A busy pool for scenes and tests: the pool and ten non-archived boxes on it, in the shape of
/// a real project. Running and stopped boxes, leads and children, three harness families, and
/// boxes whose resources were never reported.
pub fn crowded_pool() -> (Value, Value) {
    let gib = crate::resources::GIB;
    let usage = |disk: f64| json!({"cpu": {"vcpus": 0.4}, "memory": {"currentBytes": gib}, "storage": {"totalBytes": disk * gib}});
    let boxed = |id: &str, name: &str, family: &str, parent: Option<&str>, state: &str, disk: Option<f64>| {
        let mut runtime = json!({"state": "ready", "runtimeState": state});
        if let Some(disk) = disk {
            runtime["resources"] = usage(disk);
        }
        json!({"id": id, "displayName": name, "poolId": "pool_bzrtb3x2b6f5fz10", "platform": "linux/arm64",
            "parentSandboxId": parent, "config": {"name": family}, "runtime": runtime})
    };
    let pools = json!([{"id": "pool_bzrtb3x2b6f5fz10", "name": "Default", "platform": "linux/arm64"}]);
    let boxes = json!([
        boxed("onboarding", "Discobox onboarding wireframes", "claude", Some("lead"), "running", Some(11.9)),
        boxed("foundation", "PsychoScript UI foundation", "codex", Some("lead"), "stopped", Some(10.6)),
        boxed("lead", "Discobox-ui Rune framework migration", "claude", None, "running", Some(10.4)),
        boxed("new-box", "TSX port: New task sheet", "claude", Some("lead"), "running", Some(6.2)),
        boxed("manager", "obot-platform manager", "discobox", None, "running", Some(4.1)),
        boxed("keycloak", "Set up Obot with Keycloak", "codex", None, "stopped", Some(3.3)),
        boxed("mcp", "Check optional component MCP servers", "discobox", None, "stopped", Some(2.0)),
        boxed("roadmap", "Obot roadmap ideas", "codex", None, "stopped", None),
        boxed("llms", "Obot llms.txt draft", "discobox", Some("discoverability"), "stopped", None),
        boxed("discoverability", "Improve obot.ai AI discoverability", "claude", None, "stopped", Some(0.5)),
    ]);
    (pools, boxes)
}

/// [`crowded_pool`] on a pool that reports three warnings and a storage walk, in a project with
/// a second pool and one box that reported no pool: the tallest the sheet's header gets short of
/// an error.
pub fn crowded_pool_with_warnings() -> (Value, Value) {
    let gib = crate::resources::GIB;
    let reported = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()).to_rfc3339();
    let (mut pools, mut boxes) = crowded_pool();
    pools[0]["resources"] = json!({"reportedAt": reported,
        "total": {"cpuVcpus": 8, "capacityVcpus": 8, "memoryBytes": 15.0 * gib, "capacityBytes": 16.0 * gib},
        "memory": {"availableBytes": 0.1 * gib, "capacityBytes": 16.0 * gib},
        "storage": {"filesystem": {"totalBytes": 100.0 * gib, "freeBytes": gib},
            "walk": {"cacheBytes": 9.0 * gib, "dataBytes": 57.4 * gib, "buildBytes": 3.0 * gib, "observedAt": reported}}});
    pools.as_array_mut().unwrap().push(json!({"id": "other", "name": "Experiments"}));
    boxes.as_array_mut().unwrap().push(json!({"id": "stray", "displayName": "No pool reported",
        "runtime": {"state": "ready", "runtimeState": "stopped"}}));
    (pools, boxes)
}
