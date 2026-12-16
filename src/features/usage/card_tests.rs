//! SPEC §1 of docs/design/act5: which agents the usage card shows, which window, and in what order.

use super::*;

const NOW: i64 = 1_000_000;

pub(crate) fn w(title: &str, used: f64, reset_in: i64) -> Window {
    Window { title: title.into(), used, reset: Some(NOW + reset_in) }
}

fn agent(kind: AgentKind, name: &str, windows: &[Window]) -> Agent {
    Agent::of(kind, name, windows, NOW)
}

fn c(a: Agent, running: bool) -> Candidate {
    Candidate { agent: a, running, default: false }
}

fn names(agents: &[Agent]) -> Vec<&str> {
    agents.iter().map(|a| a.name.as_str()).collect()
}

#[test]
fn an_idle_agent_shows_only_when_close() {
    // An agent with no running box at 30%: no row. At 80% of its 5-hour window: a row.
    let quiet = agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 30.0, 3_600)]);
    let busy = agent(AgentKind::Claude, "Claude Code", &[w(FIVE_HOUR, 10.0, 3_600)]);
    assert_eq!(names(&pick(vec![c(quiet, false), c(busy.clone(), true)])), ["Claude Code"]);
    let close = agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 80.0, 3_600)]);
    assert!(close.close);
    let mut shown =
        names(&pick(vec![c(close, false), c(busy, true)])).into_iter().map(str::to_owned).collect::<Vec<_>>();
    shown.sort();
    assert_eq!(shown, ["Claude Code", "Codex"]);
}

#[test]
fn with_nothing_running_the_default_harness_shows() {
    let a = agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 30.0, 3_600)]);
    let b = agent(AgentKind::Claude, "Claude Code", &[w(FIVE_HOUR, 20.0, 3_600)]);
    let picked = pick(vec![c(a, false), Candidate { agent: b, running: false, default: true }]);
    assert_eq!(names(&picked), ["Claude Code"]);
    assert!(pick(vec![c(agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 30.0, 3_600)]), false)]).is_empty(), "no card");
}

#[test]
fn a_weekly_only_reading_gets_a_row() {
    let a = agent(AgentKind::Codex, "Codex", &[w("Weekly", 40.0, 86_400)]);
    assert_eq!(a.shown, Some(0));
    assert_eq!(pick(vec![c(a, true)]).len(), 1);
}

#[test]
fn the_window_closest_to_its_own_limit_shows() {
    // 38% of 5 hours (0.51) against 91% of the week (1.01): the week.
    let a = agent(AgentKind::Claude, "Claude Code", &[w(FIVE_HOUR, 38.0, 3_600), w("Weekly", 91.0, 86_400)]);
    assert_eq!((a.shown, a.close), (Some(1), true));
    // A tie goes to the 5-hour window: 75/75 against 90/90.
    let tie = agent(AgentKind::Claude, "Claude Code", &[w("Weekly", 90.0, 86_400), w(FIVE_HOUR, 75.0, 3_600)]);
    assert_eq!(tie.shown, Some(1));
}

#[test]
fn a_passed_reset_has_no_pressure_and_is_never_close() {
    let a = agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 99.0, -60)]);
    assert_eq!((a.shown, a.pressure, a.close), (None, 0.0, false));
    let partly = agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 99.0, -60), w("Weekly", 20.0, 86_400)]);
    assert_eq!((partly.shown, partly.close), (Some(1), false));
}

#[test]
fn the_same_config_on_two_computers_is_one_row_with_the_higher_pressure() {
    let here = agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 30.0, 3_600)]);
    let there = agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 60.0, 3_600)]);
    let picked = pick(vec![c(here, true), c(there, true)]);
    assert_eq!(picked.len(), 1);
    assert_eq!(picked[0].windows[0].used, 60.0);
}

#[test]
fn rows_reorder_only_when_the_set_changes_or_one_crosses_its_limit() {
    let mut order = Order::default();
    let a = |used: f64| agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, used, 3_600)]);
    let b = |used: f64| agent(AgentKind::Claude, "Claude Code", &[w(FIVE_HOUR, used, 3_600)]);
    let (rows, changed) = order.arrange(vec![b(30.0), a(50.0)]);
    assert_eq!((names(&rows), changed), (vec!["Codex", "Claude Code"], true), "highest pressure first");
    // Claude passes Codex without crossing its limit: the rows stay put.
    let (rows, _) = order.arrange(vec![b(60.0), a(50.0)]);
    assert_eq!(names(&rows), ["Codex", "Claude Code"]);
    // Claude crosses its limit: now they swap.
    let (rows, changed) = order.arrange(vec![b(80.0), a(50.0)]);
    assert_eq!((names(&rows), changed), (vec!["Claude Code", "Codex"], true));
    // A third agent joins: sorted again.
    let g = agent(AgentKind::Gemini, "Gemini", &[w(FIVE_HOUR, 70.0, 3_600)]);
    let (rows, _) = order.arrange(vec![b(80.0), a(50.0), g]);
    assert_eq!(names(&rows), ["Claude Code", "Gemini", "Codex"]);
}

#[test]
fn an_agent_awaiting_an_update_keeps_its_place() {
    let mut order = Order::default();
    let a = |used: f64, reset: i64| agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, used, reset)]);
    let b = agent(AgentKind::Claude, "Claude Code", &[w(FIVE_HOUR, 30.0, 3_600)]);
    let g = |used: f64| agent(AgentKind::Gemini, "Gemini", &[w(FIVE_HOUR, used, 3_600)]);
    order.arrange(vec![a(60.0, 3_600), b.clone()]);
    // Codex's window resets and a new agent joins: Codex stays first.
    let (rows, _) = order.arrange(vec![a(60.0, -1), b, g(40.0)]);
    assert_eq!(names(&rows), ["Codex", "Gemini", "Claude Code"]);
}

/// The 5-hour window is close at 75% exactly; every other window only at 90% (review #105 M2).
#[test]
fn close_is_at_75_for_five_hours_and_90_for_any_other_window() {
    let five = |used: f64| agent(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, used, 3_600)]).close;
    assert!(five(75.0), "at 75%");
    assert!(!five(74.9), "under 75%");
    let week = |used: f64| agent(AgentKind::Codex, "Codex", &[w("Weekly", used, 86_400)]).close;
    assert!(!week(80.0) && !week(89.9), "a week isn't close under 90%");
    assert!(week(90.0));
    let opus = agent(AgentKind::Claude, "Claude Code", &[w("Weekly · Opus", 80.0, 86_400)]);
    assert!(!opus.close, "any other window: 90%");
}

/// The side panel and the Harnesses page ask the same rule (SPEC: 5h at 75%, others at 90%).
#[test]
fn is_close_is_the_one_rule_for_every_window() {
    assert!(is_close(FIVE_HOUR, 75.0) && !is_close(FIVE_HOUR, 74.9));
    assert!(!is_close("Weekly", 75.0) && !is_close("Weekly", 89.9) && is_close("Weekly", 90.0));
    assert!(!is_close("Weekly · Opus", 80.0));
}

/// Two different agents that happen to share a name are two rows (review #105 M2).
#[test]
fn two_agents_with_the_same_name_are_not_merged() {
    let a = agent(AgentKind::Codex, "Assistant", &[w(FIVE_HOUR, 30.0, 3_600)]);
    let b = agent(AgentKind::Claude, "Assistant", &[w(FIVE_HOUR, 60.0, 3_600)]);
    assert_eq!(pick(vec![c(a, true), c(b, true)]).len(), 2);
}
