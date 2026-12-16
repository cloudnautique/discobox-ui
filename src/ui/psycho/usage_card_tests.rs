//! The usage card's words (docs/design/act5/SPEC.md §1 and §6).

use super::*;
use crate::features::usage::card::{Candidate, Order, pick};

const NOW: i64 = 1_000_000;

fn w(title: &str, used: f64, reset_in: i64) -> Window {
    Window { title: title.into(), used, reset: Some(NOW + reset_in) }
}

fn a(kind: AgentKind, name: &str, windows: &[Window]) -> Agent {
    Agent::of(kind, name, windows, NOW)
}

/// Picked from running agents and ordered as the card would.
fn card(agents: Vec<Agent>) -> UsageCard {
    let picked = pick(agents.into_iter().map(|agent| Candidate { agent, running: true, default: false }).collect());
    let (ordered, _) = Order::default().arrange(picked);
    of(&ordered, NOW).expect("a card")
}

fn line(r: &UsageCardRow) -> String {
    format!("{} {} {}", r.name, r.percent, r.window).trim().to_owned()
}

#[test]
fn two_running_the_closest_first_with_its_reset() {
    let c = card(vec![
        a(AgentKind::Claude, "Claude Code", &[w(FIVE_HOUR, 38.0, 3_600)]),
        a(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 81.0, 40 * 60)]),
    ]);
    let lines: Vec<String> = c.rows.iter().map(line).collect();
    assert_eq!(lines, ["Codex 81% 5h", "Claude Code 38% 5h"]);
    assert!(c.rows[0].close && !c.rows[1].close);
    assert_eq!(c.rows[0].note.as_deref(), Some("resets in 40 min"));
    assert_eq!(c.rows[1].note, None);
    assert!(c.rest.is_none());
    assert!(c.label.starts_with("Codex: 81% of its 5-hour window, resets in 40 min."), "{}", c.label);
}

#[test]
fn the_week_shows_when_it_is_closer() {
    let c =
        card(vec![a(AgentKind::Claude, "Claude Code", &[w(FIVE_HOUR, 38.0, 3_600), w("Weekly", 91.0, 86_400 * 2)])]);
    assert_eq!(c.rows.len(), 1);
    assert_eq!(line(&c.rows[0]), "Claude Code 91% week");
    assert!(c.rows[0].close);
    assert!(c.label.contains("38% of its 5-hour window") && c.label.contains("91% of its week"), "{}", c.label);
}

#[test]
fn a_weekly_only_plan_reads_week() {
    let c = card(vec![a(AgentKind::Codex, "Codex", &[w("Weekly", 24.0, 86_400 * 3)])]);
    assert_eq!(line(&c.rows[0]), "Codex 24% week");
}

#[test]
fn a_passed_reset_reads_awaiting_update_and_is_never_close() {
    let c = card(vec![a(AgentKind::Claude, "Claude Code", &[w(FIVE_HOUR, 99.0, -60)])]);
    let r = &c.rows[0];
    assert_eq!((r.percent.as_str(), r.window.as_str(), r.close), ("\u{2014}", "", false));
    assert_eq!(r.note.as_deref(), Some("Awaiting update"));
    assert_eq!(r.used.0, 0.0, "an empty meter");
}

#[test]
fn three_agents_are_three_rows_and_no_rest_line() {
    let c = card(vec![
        a(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 81.0, 3_600)]),
        a(AgentKind::Claude, "Claude Code", &[w("Weekly", 62.0, 86_400)]),
        a(AgentKind::Codex, "Codex (team)", &[w(FIVE_HOUR, 30.0, 3_600)]),
    ]);
    assert_eq!(c.rows.len(), 3);
    assert!(c.rest.is_none());
}

#[test]
fn four_agents_the_two_lowest_fine_are_two_rows_and_all_fine() {
    let c = card(vec![
        a(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 81.0, 3_600)]),
        a(AgentKind::Claude, "Claude Code", &[w("Weekly", 62.0, 86_400)]),
        a(AgentKind::Codex, "Codex (team)", &[w(FIVE_HOUR, 30.0, 3_600)]),
        a(AgentKind::Copilot, "GitHub Copilot", &[w(FIVE_HOUR, 10.0, 3_600)]),
    ]);
    assert_eq!(c.rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Codex", "Claude Code"]);
    let rest = c.rest.expect("a rest line");
    assert_eq!((rest.text.as_str(), rest.close), ("2 more, all fine", false));
    let hidden: Vec<(AgentKind, &str)> = rest.agents.iter().map(|a| (a.agent, a.name.as_str())).collect();
    assert_eq!(hidden, [(AgentKind::Codex, "Codex (team)"), (AgentKind::Copilot, "GitHub Copilot")]);
}

#[test]
fn four_agents_three_close_say_one_hidden_is_close() {
    let c = card(vec![
        a(AgentKind::Claude, "Claude Code", &[w(FIVE_HOUR, 94.0, 720)]),
        a(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 88.0, 2_400)]),
        a(AgentKind::Gemini, "Gemini", &[w("Weekly", 92.0, 86_400)]),
        a(AgentKind::Copilot, "GitHub Copilot", &[w(FIVE_HOUR, 10.0, 3_600)]),
    ]);
    assert_eq!(c.rows.len(), 2);
    let rest = c.rest.expect("a rest line");
    assert_eq!((rest.text.as_str(), rest.close), ("2 more, 1 close to its limit", true), "semibold");
    assert_eq!(rest_words(3, 2), "3 more, 2 close to their limits");
}

#[test]
fn a_hidden_agent_awaiting_an_update_counts_as_fine() {
    let c = card(vec![
        a(AgentKind::Codex, "Codex", &[w(FIVE_HOUR, 81.0, 3_600)]),
        a(AgentKind::Claude, "Claude Code", &[w("Weekly", 62.0, 86_400)]),
        a(AgentKind::Gemini, "Gemini", &[w(FIVE_HOUR, 99.0, -1)]),
        a(AgentKind::Copilot, "GitHub Copilot", &[w(FIVE_HOUR, 10.0, 3_600)]),
    ]);
    assert_eq!(c.rest.map(|r| r.text), Some("2 more, all fine".to_owned()));
}
