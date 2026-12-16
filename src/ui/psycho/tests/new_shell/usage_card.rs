//! The sidebar's usage card as drawn (docs/design/act5/SPEC.md §1): one button, rest line
//! included, that opens Harnesses › Usage, named for every window it covers.

use super::*;

fn config(id: &str, name: &str) -> crate::features::harness::HarnessConfig {
    serde_json::from_value(serde_json::json!({ "id": id, "name": name, "configured": true })).unwrap()
}

type Reading<'a> = (&'a str, &'a str, Vec<(&'a str, f64, i64)>);

/// The demo with these configs and readings; demo-ui runs Codex (team).
fn with_agents(readings: Vec<Reading>) -> State {
    let mut s = home_ready();
    s.set_harness_configs_for_test("demo", readings.iter().map(|(id, name, _)| config(id, name)).collect());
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
    for (id, _, windows) in &readings {
        s.usage.set_reading_for_test("demo", id, windows);
    }
    s.tick_usage(1.0, false);
    s
}

/// Claude Code and Codex close, Codex (team) running at 30%, GitHub Copilot close on its week.
fn four_agents() -> State {
    with_agents(vec![
        ("claude-code", "Claude Code", vec![("5-hour window", 94.0, 12 * 60), ("Weekly", 41.0, 3 * 86_400)]),
        ("codex", "Codex", vec![("5-hour window", 88.0, 40 * 60)]),
        ("codex-team", "Codex (team)", vec![("5-hour window", 30.0, 3 * 3_600)]),
        ("copilot", "GitHub Copilot", vec![("Weekly", 93.0, 4 * 86_400)]),
    ])
}

fn drawn(s: State) -> Runtime<State> {
    let mut rt = runtime(s);
    rt.frame(0.0);
    rt.frame(0.25);
    rt
}

/// The elements inside the one keyed `key`.
fn inside(rt: &Runtime<State>, key: &str) -> Vec<rune::ElementInfo> {
    let all = rt.elements();
    let path = all
        .iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("{key}"))
        .path
        .clone();
    all.into_iter().filter(|e| e.path.starts_with(&path) && !e.exiting).collect()
}

fn text<'a>(els: &'a [rune::ElementInfo], words: &str) -> &'a rune::ElementInfo {
    els.iter().find(|e| e.text.as_deref() == Some(words)).unwrap_or_else(|| panic!("{words:?} is drawn"))
}

fn weight(e: &rune::ElementInfo) -> f32 {
    e.text_style.as_ref().map_or(0.0, |t| t.weight)
}

/// A row's meter: the track, and the bar in it.
fn meter(rt: &Runtime<State>, row: &str) -> (rune::ElementInfo, rune::ElementInfo) {
    let mut bars: Vec<rune::ElementInfo> =
        inside(rt, row).into_iter().filter(|e| (e.rect[3] - 4.0).abs() < 0.1 && e.text.is_none()).collect();
    bars.sort_by(|a, b| b.rect[2].total_cmp(&a.rect[2]));
    assert_eq!(bars.len(), 2, "a track and a bar in {row}");
    let bar = bars.pop().unwrap();
    (bars.pop().unwrap(), bar)
}

/// SPEC §1: a close agent's value is semibold in `text` with its reset under it, and its meter
/// is `warning`, not `accent`; a fine one is regular, with no reset line (review #105 M1).
#[test]
fn a_close_row_is_semibold_with_its_reset_and_a_warning_meter() {
    let rt = drawn(with_agents(vec![
        ("claude-code", "Claude Code", vec![("5-hour window", 94.0, 12 * 60)]),
        ("codex-team", "Codex (team)", vec![("5-hour window", 30.0, 3 * 3_600)]),
    ]));
    let close = inside(&rt, "usage-row-0");
    let fine = inside(&rt, "usage-row-1");
    assert!(weight(text(&close, "94%")) >= 600.0, "close value semibold");
    assert!(weight(text(&fine, "30%")) < 600.0, "a fine value regular");
    assert_ne!(text(&close, "94%").text_color, text(&fine, "30%").text_color, "close in text, fine in secondary");
    text(&close, "resets in 12 min");
    assert!(!fine.iter().any(|e| e.text.as_deref().is_some_and(|t| t.starts_with("resets"))), "no reset when fine");
    let (_, close_bar) = meter(&rt, "usage-row-0");
    let (_, fine_bar) = meter(&rt, "usage-row-1");
    assert_ne!(close_bar.fill, fine_bar.fill, "the close meter is not accent");
}

/// A meter never goes under 2% of its track, so a nearly unused agent still shows one.
#[test]
fn a_meter_is_at_least_two_percent() {
    let rt = drawn(with_agents(vec![("codex-team", "Codex (team)", vec![("5-hour window", 0.2, 3 * 3_600)])]));
    let (track, bar) = meter(&rt, "usage-row-0");
    assert!(bar.rect[2] >= track.rect[2] * 0.02 - 0.1 && bar.rect[2] < track.rect[2] * 0.03, "{bar:?} in {track:?}");
}

/// The rest line's words are semibold in `text` when a hidden agent is close, regular when all
/// are fine; an agent without a glyph shows its initials (review #105 M1, L3).
#[test]
fn the_rest_line_is_semibold_when_one_is_close_and_shows_initials() {
    let rt = drawn(four_agents());
    assert!(weight(text(&inside(&rt, "usage-rest"), "2 more, 1 close to its limit")) >= 600.0);
    let mut s = with_agents(vec![
        ("claude-code", "Claude Code", vec![("5-hour window", 60.0, 3_600)]),
        ("codex", "Codex", vec![("5-hour window", 50.0, 3_600)]),
        ("codex-team", "Codex (team)", vec![("5-hour window", 30.0, 3 * 3_600)]),
        ("pi", "pi agent", vec![("5-hour window", 40.0, 3_600)]),
    ]);
    // Each runs on a box, so all four show though none is close; pi is third, so hidden.
    for (id, config) in [("demo-manager", "claude-code"), ("demo-worker-triage", "codex"), ("demo-api", "pi")] {
        let mut h = s.edit_host_inventory("demo").unwrap();
        let b = h.boxes_mut().iter_mut().find(|b| b.id == id).unwrap();
        b.config.harness_config_id = Some(config.into());
        b.runtime.runtime_state = Some("running".into());
    }
    s.tick_usage(2.0, false);
    let rt = drawn(s);
    let rest = inside(&rt, "usage-rest");
    let words = rest.iter().find(|e| e.text.as_deref().is_some_and(|t| t.contains("more"))).expect("the words");
    assert!(weight(words) < 600.0, "all fine: regular");
    let initials = rest.iter().any(|e| e.text.as_deref().is_some_and(|t| !t.is_empty() && !t.contains("more")));
    assert!(initials, "pi shows its initials");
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

fn shown(s: &State) -> Vec<String> {
    super::shell::model(s, false).usage.map(|c| c.rows.iter().map(|r| r.name.clone()).collect()).unwrap_or_default()
}

/// Only a running box makes an agent "in use": stopped, its agent at 30% has no row
/// (review #105 M2).
#[test]
fn a_stopped_box_does_not_count_as_running() {
    let readings = || {
        vec![
            ("claude-code", "Claude Code", vec![("5-hour window", 20.0, 3_600)]),
            ("codex-team", "Codex (team)", vec![("5-hour window", 30.0, 3 * 3_600)]),
        ]
    };
    assert!(shown(&with_agents(readings())).contains(&"Codex (team)".to_owned()), "demo-ui runs it");
    let mut s = with_agents(readings());
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .iter_mut()
        .find(|b| b.id == "demo-ui")
        .unwrap()
        .runtime
        .runtime_state = Some("stopped".into());
    s.tick_usage(2.0, false);
    assert!(!shown(&s).contains(&"Codex (team)".to_owned()));
}

/// With nothing running and nothing close, the computer's default harness, as the server names
/// it among the demo's own configs, has the card (review #105 M2).
#[test]
fn with_nothing_running_the_servers_default_harness_shows() {
    let card_with_default = |default: &str| {
        let mut s = home_ready();
        s.jobs.set_inline(true);
        s.make_default_harness("demo", default);
        for t in 0..4 {
            s.tick(1.0 + f64::from(t));
        }
        s.tick_usage(5.0, true);
        s.jobs.set_inline(false);
        let server = s.view().configs("demo").and_then(|h| h.default().clone());
        assert_eq!(server.as_deref(), Some(default), "the server's answer");
        // Nothing runs (a re-list would start them again, so no tick after this).
        for b in s.edit_host_inventory("demo").unwrap().boxes_mut().iter_mut() {
            b.runtime.runtime_state = Some("stopped".into());
        }
        for id in ["demo-harness", "demo-review"] {
            s.usage.set_reading_for_test("demo", id, &[("5-hour window", 20.0, 3_600)]);
        }
        s.tick_usage(6.0, false);
        shown(&s)
    };
    assert_eq!(card_with_default("demo-review"), ["Review agent"]);
    assert_eq!(card_with_default("demo-harness"), ["Demo agent"]);
}
