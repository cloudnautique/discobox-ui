//! Home on a busy day (docs/design/act5/SPEC.md §3, rules 1 and 2): cards end where their content
//! ends, and the feed folds to one row per box.

use super::*;

/// `n` raw entries over `boxes` boxes that the listing doesn't hold, cycling through states. Every
/// fourth box only starts and stops, so it has nothing to report.
fn busy_feed(s: &mut State, n: usize, boxes: usize) {
    let now = crate::activity::now();
    let states = ["created", "starting", "working", "idle", "done", "stopping", "stopped", "failed", "waiting"];
    let quiet = ["created", "starting", "idle", "stopping", "stopped"];
    for i in 0..n {
        let b = i % boxes;
        let cycle: &[&str] = if b.is_multiple_of(4) { &quiet } else { &states };
        let state = cycle[(i / boxes + b) % cycle.len()];
        let text = if state == "created" { format!("Task {b} created") } else { format!("Task {b} went to {state}") };
        s.push_home_feed_box_for_test("demo", &format!("busy-{b}"), &text, now - (n - i) as f64 * 30.0);
    }
}

fn with_managers(mut s: State, count: usize) -> State {
    if let Some(mut h) = s.edit_host_inventory("demo") {
        let template = h.boxes().iter().find(|b| crate::features::managers::is_manager(b)).cloned().unwrap();
        for i in 1..count {
            let mut m = template.clone();
            m.id = format!("extra-manager-{i}");
            m.display_name = format!("extra-manager-{i}");
            h.boxes_mut().push(m);
        }
    }
    s
}

fn drawn(s: State, size: (f32, f32)) -> Runtime<State> {
    let mut rt = Runtime::new(s, crate::ui::view, size, Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    if let Some(error) = rt.state.psycho.script.error() {
        panic!("script error: {error}");
    }
    rt
}

fn has(rt: &Runtime<State>, key: &str) -> bool {
    rt.elements().into_iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

/// 500 entries over 40 boxes: six rows and *Show N more*, and *Your computers* starts within
/// 560 px of the top of the right column.
#[test]
fn a_busy_feed_shows_six_rows_and_keeps_the_computers_in_reach() {
    let mut s = home_ready();
    busy_feed(&mut s, 500, 40);
    let rows = super::home::model(&s, 1100.0, false).feed;
    assert!(rows.len() > 6, "{} rows", rows.len());
    assert!(rows.len() <= 41, "one row per task and a roll-up: {} rows", rows.len());
    let mut rt = drawn(s, (1500.0, 1100.0));
    let key = |i: usize| format!("home-feed-{}", rows[i].key);
    for i in 0..5 {
        assert!(has(&rt, &key(i)), "row {i}");
    }
    assert!(!has(&rt, &key(5)), "the sixth shown row is the roll-up");
    assert!(has(&rt, "home-feed-rollup"));
    let hidden = rows.len() - 6;
    says(&rt.a11y_json(), &[&format!("Show {hidden} more")]);
    let side = rect_of(&rt, "home-side");
    let computers = rect_of(&rt, "home-computers");
    assert!(computers[1] - side[1] <= 560.0, "Your computers starts {} px down", computers[1] - side[1]);
    // Show N more opens every row in place.
    press(&mut rt, "home-feed-more");
    rt.frame(rt.state.now + 0.5);
    assert!(has(&rt, &key(rows.len() - 2)), "the last task row");
    assert!(!has(&rt, "home-feed-more"));
}

/// In one column the feed shows three rows, the roll-up last when there is one.
#[test]
fn one_column_shows_three_rows_and_keeps_the_roll_up() {
    let mut s = home_ready();
    busy_feed(&mut s, 500, 40);
    let m = super::home::model(&s, 700.0, false);
    assert_eq!(m.feed_shown, 3);
    assert_eq!(m.feed.last().map(|r| r.icon.as_str()), Some("services"), "the roll-up is last");
    let rt = drawn(s, (900.0, 1100.0));
    let shown = m.feed.iter().filter(|r| has(&rt, &format!("home-feed-{}", r.key))).count();
    assert_eq!(shown, 3);
    assert!(has(&rt, "home-feed-rollup"));
    says(&rt.a11y_json(), &["other tasks started or stopped"]);
}

/// Two managers and a long feed: the second manager card is as tall as its content.
#[test]
fn a_long_feed_does_not_stretch_the_last_manager_card() {
    let key = "home-manager-demo-extra-manager-1";
    let short = rect_of(&drawn(with_managers(home_ready(), 2), (1500.0, 1100.0)), key);
    let mut s = with_managers(home_ready(), 2);
    busy_feed(&mut s, 500, 40);
    s.home.open_feed();
    let long = drawn(s, (1500.0, 1100.0));
    let side = rect_of(&long, "home-side");
    let card = rect_of(&long, key);
    assert!(side[1] + side[3] > card[1] + card[3] + 100.0, "the feed is the longer column: {side:?} {card:?}");
    assert!((card[3] - short[3]).abs() < 1.0, "{} tall with a long feed, {} without", card[3], short[3]);
}

/// A report row opens the manager's Reports; a row for a box that is gone, and the roll-up,
/// aren't buttons.
#[test]
fn a_report_row_opens_the_managers_reports() {
    let mut s = home_ready();
    let now = crate::activity::now();
    s.push_home_feed_box_for_test("demo", "demo-manager", "Report: Hourly, 20:27", now - 300.0);
    s.push_home_feed_box_for_test("demo", "gone-box", "Gone task went to done", now - 200.0);
    let m = super::home::model(&s, 1100.0, false);
    let report = m.feed.iter().find(|r| r.icon == "doc").unwrap();
    assert_eq!(report.lead.as_deref(), Some("terraform-manager wrote "));
    assert_eq!(report.strong.as_deref(), Some("Hourly, 20:27"));
    assert!(m.feed.iter().find(|r| r.strong.as_deref() == Some("Gone task")).unwrap().go.is_none());
    let mut rt = drawn(s, (1320.0, 850.0));
    press(&mut rt, "home-feed-demo-demo-manager-report");
    assert_eq!(rt.state.selection.selected().map(|b| b.id.as_str()), Some("demo-manager"));
    assert_eq!(rt.state.manager_tab(), crate::features::shell::ManagerTab::Reports);
}

/// What the accessibility tree calls the element labelled `label`: `button`, `group`, ….
fn kind_of(a11y: &str, label: &str) -> String {
    let at = a11y.find(&format!("\"t\":\"{label}")).unwrap_or_else(|| panic!("{label} in {a11y}"));
    let k = a11y[..at].rsplit("{\"k\":\"").next().unwrap();
    k[..k.find('"').unwrap()].to_owned()
}

/// The roll-up and a row for a box that is gone are read, not pressed; a box's row is a button.
#[test]
fn the_roll_up_and_a_gone_box_are_not_buttons() {
    let mut s = home_ready();
    let now = crate::activity::now();
    s.push_home_feed_box_for_test("demo", "gone-box", "Gone task went to done", now - 200.0);
    s.push_home_feed_box_for_test("demo", "quiet-box", "Quiet task went to stopped", now - 100.0);
    s.push_home_feed_box_for_test("demo", "demo-worker-triage", "Triage 4 new issues went to done", now - 50.0);
    let a11y = drawn(s, (1320.0, 850.0)).a11y_json();
    assert_eq!(kind_of(&a11y, "1 other task started or stopped"), "group");
    assert_eq!(kind_of(&a11y, "Gone task finished"), "group");
    assert_eq!(kind_of(&a11y, "Triage 4 new issues finished"), "button");
}

/// *by {agent}* comes from the box's harness, and the second line is drawn: *by Codex, then
/// archived*. A row newer than the last visit is new; an older one is seen.
#[test]
fn a_finished_row_says_by_whom_and_then_archived_and_new_rows_are_marked() {
    let mut s = home_ready();
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .iter_mut()
        .find(|b| b.id == "demo-worker-triage")
        .unwrap()
        .harness_config = Some(serde_json::json!({"name": "Codex"}));
    let now = crate::activity::now();
    s.push_home_feed_box_for_test("demo", "demo-worker-triage", "Triage 4 new issues went to done", now - 120.0);
    s.push_home_feed_box_for_test("demo", "demo-worker-triage", "Triage 4 new issues archived", now - 100.0);
    s.push_home_feed_box_for_test("demo", "demo-api", "Review API pagination went to failed", now - 4_000.0);
    s.home.set_since(Some(now - 3_600.0));
    let m = super::home::model(&s, 1100.0, false);
    let done = m.feed.iter().find(|r| r.key == "demo-demo-worker-triage").unwrap();
    assert_eq!(done.sub.as_deref(), Some("by Codex, then archived"));
    assert!(done.new, "newer than the last visit");
    assert!(!m.feed.iter().find(|r| r.key == "demo-demo-api").unwrap().new, "older than the last visit");
    says(&drawn(s, (1320.0, 850.0)).a11y_json(), &["Triage 4 new issues finished, by Codex, then archived, 2 min"]);
}

/// The centre of the element whose accessible name starts with `label`.
fn centre_of(rt: &Runtime<State>, label: &str) -> Option<(f32, f32)> {
    let a11y: serde_json::Value = serde_json::from_str(&rt.a11y_json()).ok()?;
    let e = a11y.as_array()?.iter().find(|e| e["t"].as_str().is_some_and(|t| t.starts_with(label)))?;
    let r: Vec<f32> = e["r"].as_array()?.iter().filter_map(|v| v.as_f64()).map(|v| v as f32).collect();
    Some((r[0] + r[2] / 2.0, r[1] + r[3] / 2.0))
}

/// A press held on a row stays on that row's box when a newer outcome lands above it.
#[test]
fn a_held_press_opens_the_row_it_began_on() {
    let mut s = home_ready();
    let now = crate::activity::now();
    s.push_home_feed_box_for_test("demo", "demo-worker-triage", "Triage 4 new issues went to done", now - 100.0);
    let mut rt = drawn(s, (1320.0, 850.0));
    let (x, y) = centre_of(&rt, "Triage 4 new issues finished").unwrap();
    rt.pointer_down(x, y);
    rt.state.push_home_feed_box_for_test("demo", "demo-api", "Review API pagination went to failed", now - 10.0);
    rt.invalidate();
    rt.frame(rt.state.now + 0.3);
    assert_eq!(
        centre_of(&rt, "Review API pagination failed").map(|p| p.1),
        Some(y),
        "the new row is where the press began"
    );
    rt.pointer_up(x, y);
    rt.frame(rt.state.now + 0.3);
    assert_ne!(rt.state.selection.selected().map(|b| b.id.as_str()), Some("demo-api"), "never the row that moved in");
}

/// The computers card is as tall as its content, however tall the managers' column is: in two
/// columns (the sidebar showing) and in the wide layout (the sidebar hidden).
#[test]
fn a_long_managers_column_does_not_stretch_the_computer_cards() {
    // The card itself: a row inside it keeps its height however tall the card grows.
    let key = "home-computers-card";
    for sidebar in [true, false] {
        let base = || {
            let mut s = home_ready();
            s.prefs.sidebar_visible = sidebar;
            s
        };
        let short = rect_of(&drawn(base(), (1500.0, 1100.0)), key);
        let long = drawn(with_managers(base(), 4), (1500.0, 1100.0));
        let managers = rect_of(&long, "home-managers");
        let card = rect_of(&long, key);
        assert!(managers[1] + managers[3] > card[1] + card[3] + 100.0, "the managers are the longer column");
        assert!(
            (card[3] - short[3]).abs() < 1.0,
            "sidebar {sidebar}: {} tall beside many managers, {} beside one",
            card[3],
            short[3]
        );
    }
}
