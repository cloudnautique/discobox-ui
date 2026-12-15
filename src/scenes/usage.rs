//! Act 5's usage card (docs/design/act5/SPEC.md §1, board 14): four agents, two of them close,
//! and the rest line saying one of the hidden two is close too.

use super::*;
use crate::app::State;
use crate::features::harness::HarnessConfig;

fn config(id: &str, name: &str) -> HarnessConfig {
    serde_json::from_value(serde_json::json!({ "id": id, "name": name, "configured": true })).expect("a config")
}

/// The demo computer runs Claude Code, Codex, Codex (team) and GitHub Copilot.
pub(super) fn four_agents(s: &mut State) {
    managers_scene(s, None);
    s.open_home();
    s.set_harness_configs_for_test(
        "demo",
        vec![
            config("claude-code", "Claude Code"),
            config("codex", "Codex"),
            config("codex-team", "Codex (team)"),
            config("copilot", "GitHub Copilot"),
        ],
    );
    // A running box on Codex (team): it isn't close, so it shows only because it runs.
    if let Some(mut h) = s.edit_host_inventory("demo")
        && let Some(b) = h.boxes_mut().iter_mut().find(|b| b.id == "demo-ui")
    {
        b.config.harness_config_id = Some("codex-team".into());
    }
    s.jobs.set_inline(true);
    s.tick_usage(1.0, true);
    s.jobs.set_inline(false);
    for (id, windows) in [
        ("claude-code", vec![("5-hour window", 94.0, 12 * 60), ("Weekly", 41.0, 3 * 86_400)]),
        ("codex", vec![("5-hour window", 88.0, 40 * 60), ("Weekly", 24.0, 2 * 86_400)]),
        ("codex-team", vec![("5-hour window", 30.0, 3 * 3_600)]),
        ("copilot", vec![("Weekly", 93.0, 4 * 86_400)]),
    ] {
        s.usage.set_reading_for_test("demo", id, &windows);
    }
    s.tick_usage(1.0, false);
}
