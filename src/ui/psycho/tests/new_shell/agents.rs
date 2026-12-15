//! Agent icons (docs/design/act5/SPEC.md §2): every harness card, limit card, setup choice and the
//! sidebar's usage card carries the agent its config runs.

use super::*;
use crate::features::harness::AgentKind;

/// The demo's harness configs, the one with a usage reading renamed.
fn renamed(s: &mut State, name: &str) {
    let mut configs = s.harness.configs("demo").and_then(|c| c.configs().clone()).expect("demo configs");
    for c in configs.iter_mut().filter(|c| c.id == "demo-harness") {
        name.clone_into(&mut c.name);
    }
    s.set_harness_configs_for_test("demo", configs);
}

fn usage_page() -> State {
    let mut s = shell();
    for t in 0..6 {
        s.tick(5.0 + f64::from(t) * 25.0);
    }
    s.open_harnesses(crate::features::shell::HarnessTab::Usage);
    s
}

/// The kind comes from the config's id and name, never from what the reading reports: an
/// OpenCode config is `opencode` on its limit card and in the sidebar, whoever it signed in with.
#[test]
fn an_opencode_config_is_opencode_on_every_card() {
    let mut s = usage_page();
    renamed(&mut s, "OpenCode");
    let usage = super::harnesses::usage_page(&s);
    let card = usage.cards.iter().find(|c| c.name == "OpenCode").expect("a limit card");
    assert_eq!(card.agent, AgentKind::Opencode);
    s.tick_usage(1_000.0, false);
    let foot = super::shell::model(&s, false).usage.expect("the sidebar card");
    let row = foot.rows.iter().find(|r| r.name == "OpenCode").expect("its row");
    assert_eq!(row.agent, AgentKind::Opencode);
}

#[test]
fn a_harness_nobody_knows_is_other() {
    let s = usage_page();
    let page = super::harnesses::model(&s, crate::features::shell::HarnessTab::Harnesses, false, 1100.0);
    let demo = page.cards.iter().find(|c| c.id == "demo-harness").unwrap();
    assert_eq!((demo.name.as_str(), demo.agent), ("Demo agent", AgentKind::Other));
}

/// With the letter tile gone, the words beside it still say which is the default and which is
/// close: *Default for new managers* and the verdict.
#[test]
fn the_default_and_the_verdict_are_still_said_in_words() {
    let mut s = shell();
    s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
    says(&scene(s), &["Default for new managers"]);
    let a11y = scene(usage_page());
    says(&a11y, &["Demo agent"]);
    assert!(a11y.contains("Fine") || a11y.contains("Close to its"), "a verdict shows");
}
