//! The sidebar's usage card as drawn (docs/design/act5/SPEC.md §1): one button, rest line
//! included, that opens Harnesses › Usage, named for every window it covers.

use super::*;

fn config(id: &str, name: &str) -> crate::features::harness::HarnessConfig {
    serde_json::from_value(serde_json::json!({ "id": id, "name": name, "configured": true })).unwrap()
}

/// Claude Code and Codex close, Codex (team) running at 30%, GitHub Copilot close on its week.
fn four_agents() -> State {
    let mut s = home_ready();
    s.set_harness_configs_for_test(
        "demo",
        vec![
            config("claude-code", "Claude Code"),
            config("codex", "Codex"),
            config("codex-team", "Codex (team)"),
            config("copilot", "GitHub Copilot"),
        ],
    );
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .iter_mut()
        .find(|b| b.id == "demo-ui")
        .unwrap()
        .config
        .harness_config_id = Some("codex-team".into());
    s.jobs.set_inline(true);
    s.tick_usage(1.0, true);
    s.jobs.set_inline(false);
    for (id, windows) in [
        ("claude-code", vec![("5-hour window", 94.0, 12 * 60), ("Weekly", 41.0, 3 * 86_400)]),
        ("codex", vec![("5-hour window", 88.0, 40 * 60)]),
        ("codex-team", vec![("5-hour window", 30.0, 3 * 3_600)]),
        ("copilot", vec![("Weekly", 93.0, 4 * 86_400)]),
    ] {
        s.usage.set_reading_for_test("demo", id, &windows);
    }
    s.tick_usage(1.0, false);
    s
}

#[test]
fn scene_usage_card_shows_two_rows_and_a_rest_line() {
    let s = four_agents();
    let card = super::shell::model(&s, false).usage.expect("a card");
    let rows: Vec<_> = card.rows.iter().map(|r| format!("{} {} {}", r.name, r.percent, r.window)).collect();
    assert_eq!(rows, ["Claude Code 94% 5h", "Codex 88% 5h"]);
    let rest = card.rest.as_ref().expect("a rest line");
    assert_eq!((rest.text.as_str(), rest.close), ("2 more, 1 close to its limit", true));
    // One button: its name is every window and its reset, after *Usage.*, hidden agents included.
    let a11y = scene(s);
    says(&a11y, &["Usage. Claude Code: 94% of its 5-hour window, resets in 12 min."]);
    says(&a11y, &["Codex: 88% of its 5-hour window, resets in 40 min.", "GitHub Copilot: 93% of its week"]);
}

#[test]
fn pressing_anywhere_on_the_card_opens_usage() {
    for spot in ["side-usage-card", "usage-rest", "usage-row-1"] {
        let mut rt = runtime(four_agents());
        press(&mut rt, spot);
        assert_eq!(
            rt.state.shell.page(),
            crate::features::shell::Page::Harnesses(crate::features::shell::HarnessTab::Usage),
            "pressing {spot}"
        );
    }
}
