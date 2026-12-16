//! Home's managers, computers and widths (docs/design/act5/SPEC.md §3, rules 4 to 6).

use super::*;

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

/// Home with the sidebar hidden, so the window's width is Home's own.
fn alone(mut s: State) -> State {
    s.prefs.sidebar_visible = false;
    s
}

/// The demo's terraform-manager (a worker working) and web-manager (a worker working) are active;
/// docs, ops, qa and release (stopped) are quiet.
fn six_managers() -> State {
    let mut s = home_ready();
    if let Some(mut h) = s.edit_host_inventory("demo") {
        let manager = h.boxes().iter().find(|b| b.id == "demo-manager").cloned().unwrap();
        let worker = h.boxes().iter().find(|b| b.id == "demo-worker-triage").cloned().unwrap();
        for name in ["web", "docs", "ops", "qa", "release"] {
            let mut m = manager.clone();
            m.id = format!("{name}-manager");
            m.display_name = format!("{name}-manager");
            if name == "release" {
                m.runtime.runtime_state = Some("stopped".into());
            }
            h.boxes_mut().push(m);
        }
        let mut w = worker;
        w.id = "web-worker".into();
        w.display_name = "Build the new shell".into();
        w.parent_sandbox_id = Some("web-manager".into());
        h.boxes_mut().push(w);
    }
    s
}

/// Six managers, two active, at 1500 wide: two cards side by side, four lines.
#[test]
fn six_managers_two_active_at_1500_are_two_cards_side_by_side_and_four_lines() {
    let s = alone(six_managers());
    let m = super::home::model(&s, 1500.0, false);
    assert_eq!(m.columns, "wide");
    let cards: Vec<&str> = m.managers.iter().filter(|g| !g.quiet).map(|g| g.name.as_str()).collect();
    let lines: Vec<&str> = m.managers.iter().filter(|g| g.quiet).map(|g| g.name.as_str()).collect();
    assert_eq!(cards, ["terraform-manager", "web-manager"], "working first, by name");
    assert_eq!(lines, ["docs-manager", "ops-manager", "qa-manager", "release-manager"]);
    let rt = drawn(s, (1500.0, 1100.0));
    let a = rect_of(&rt, "home-manager-demo-demo-manager");
    let b = rect_of(&rt, "home-manager-demo-web-manager");
    assert!((a[1] - b[1]).abs() < 0.5, "tops aligned: {a:?} {b:?}");
    assert!(b[0] >= a[0] + a[2] + 13.5 && b[0] <= a[0] + a[2] + 14.5, "two across, 14 apart: {a:?} {b:?}");
    for name in ["docs", "ops", "qa", "release"] {
        let line = rect_of(&rt, &format!("home-manager-demo-{name}-manager"));
        assert!((line[3] - 44.0).abs() < 0.5, "{name} is a 44 px line: {line:?}");
        assert!(line[1] > a[1] + a[3], "{name} is under the cards");
        assert!(line[0] <= a[0] + 10.0 && line[0] + line[2] >= b[0] + b[2] - 10.0, "{name} spans both: {line:?}");
    }
    // The right column is 400 and 24 from the managers.
    let side = rect_of(&rt, "home-side");
    assert!((side[2] - 400.0).abs() < 0.5, "{side:?}");
    assert!((side[0] - (b[0] + b[2]) - 24.0).abs() < 0.5, "{side:?} {b:?}");
}

/// A quiet line: the manager's name, its status and its last report, and it opens the manager.
#[test]
fn a_quiet_line_says_its_status_and_last_report_and_opens_the_manager() {
    let a11y = scene(alone(six_managers()));
    says(&a11y, &["release-manager, Stopped, No reports yet", "docs-manager, Running"]);
    let mut rt = drawn(alone(six_managers()), (1500.0, 1100.0));
    press(&mut rt, "home-manager-demo-qa-manager");
    assert_eq!(rt.state.selection.selected().map(|b| b.id.as_str()), Some("qa-manager"));
}

/// With up to three managers each is a card, even a quiet one.
#[test]
fn up_to_three_managers_are_all_cards() {
    let mut s = six_managers();
    if let Some(mut h) = s.edit_host_inventory("demo") {
        h.boxes_mut().retain(|b| !["docs-manager", "ops-manager", "qa-manager"].contains(&b.id.as_str()));
    }
    let m = super::home::model(&s, 1500.0, false);
    assert_eq!(m.managers.len(), 3);
    assert!(m.managers.iter().all(|g| !g.quiet));
}

/// One manager card on a wide window stays one across, at most 720.
#[test]
fn one_card_on_a_wide_window_stays_at_most_720() {
    let rt = drawn(alone(home_ready()), (1500.0, 1100.0));
    let card = rect_of(&rt, "home-manager-demo-demo-manager");
    assert!(card[2] <= 720.5 && card[2] > 600.0, "{card:?}");
}

/// A card lists four workers, waiting, failed, working, done, then stopped; *N more workers*
/// opens the manager.
#[test]
fn a_card_lists_four_workers_then_n_more_which_opens_the_manager() {
    let mut s = home_ready();
    if let Some(mut h) = s.edit_host_inventory("demo") {
        let worker = h.boxes().iter().find(|b| b.id == "demo-worker-reviews").cloned().unwrap();
        for i in 0..4 {
            let mut w = worker.clone();
            w.id = format!("more-worker-{i}");
            w.display_name = format!("Stopped worker {i}");
            h.boxes_mut().push(w);
        }
    }
    let m = super::home::model(&s, 1100.0, false);
    let g = &m.managers[0];
    let states: Vec<&str> = g.workers.iter().map(|w| w.state.as_str()).collect();
    assert_eq!(states, ["working", "stopped", "stopped", "stopped"], "working before stopped");
    assert_eq!(g.more_workers, 2);
    let mut rt = drawn(s, (1320.0, 900.0));
    says(&rt.a11y_json(), &["2 more workers"]);
    press(&mut rt, "home-manager-demo-demo-manager-more-workers");
    assert_eq!(rt.state.selection.selected().map(|b| b.id.as_str()), Some("demo-manager"));
}

/// Six computers: four rows, the one with *Review* first, then *2 more*, which shows them all.
#[test]
fn past_four_computers_show_four_review_first_then_n_more() {
    let mut s = home_ready();
    for i in 0..5 {
        let client = std::sync::Arc::new(crate::client::DemoClient::new(false).without_managers());
        s.hosts.add(crate::app::Host::new(
            format!("lab{i}"),
            format!("A lab {i}"),
            format!("demo://lab{i}"),
            true,
            client,
        ));
    }
    s.connect_all();
    for t in 0..8 {
        s.tick(f64::from(t));
    }
    for i in 0..5 {
        s.edit_host_inventory(&format!("lab{i}")).unwrap().boxes_mut().clear();
    }
    s.open_home();
    let m = super::home::model(&s, 1100.0, false);
    assert_eq!(m.computers.len(), 6);
    assert_eq!(m.computers[0].name, "Demo computer");
    assert!(m.computers[0].review && m.computers[1..].iter().all(|c| !c.review));
    assert_eq!(m.computers[1].line, "No boxes");
    let mut rt = drawn(s, (1320.0, 1600.0));
    assert!(has(&rt, "home-review-demo"), "Review sits on its row");
    let shown = |rt: &Runtime<State>| (0..5).filter(|i| has(rt, &format!("home-pool-lab{i}"))).count();
    assert_eq!(shown(&rt), 3);
    says(&rt.a11y_json(), &["2 more"]);
    press(&mut rt, "home-computers-more");
    rt.frame(0.5);
    assert_eq!(shown(&rt), 5);
}

/// Under 860: one column, needs you, managers, feed, then computers, 28 from the sides.
#[test]
fn one_column_is_managers_then_feed_then_computers() {
    let rt = drawn(alone(home_ready()), (760.0, 2000.0));
    let managers = rect_of(&rt, "home-managers");
    let feed = rect_of(&rt, "home-feed");
    let computers = rect_of(&rt, "home-computers");
    assert!(managers[1] < feed[1] && feed[1] < computers[1], "{managers:?} {feed:?} {computers:?}");
    assert!((managers[0] - 28.0).abs() < 0.5, "{managers:?}");
    assert!(!has(&rt, "home-side"));
}

/// 860 to 1279: two columns, 1.25 : 1, 20 apart.
#[test]
fn two_columns_are_one_and_a_quarter_to_one() {
    let rt = drawn(alone(home_ready()), (1100.0, 1100.0));
    let managers = rect_of(&rt, "home-managers");
    let side = rect_of(&rt, "home-side");
    assert!((managers[2] / side[2] - 1.25).abs() < 0.01, "{managers:?} {side:?}");
    assert!((side[0] - managers[0] - managers[2] - 20.0).abs() < 0.5);
}

/// The order and which managers are cards are decided once a visit, and decided afresh on the next.
#[test]
fn the_arrangement_is_kept_for_the_visit() {
    let mut s = six_managers();
    s.tick(1.0);
    let first = s.home.managers().cloned().expect("decided when Home showed");
    s.tick(2.0);
    assert_eq!(s.home.managers(), Some(&first));
    s.select(BoxRef::new("demo", "qa-manager"));
    s.tick(3.0);
    assert!(s.home.managers().is_none(), "forgotten when Home is left");
}

/// A quiet manager whose folder is read after Home opened, with a report written since the last
/// visit, becomes a card where it stands (review #106 H1).
#[test]
fn a_report_read_after_the_first_tick_gives_its_manager_a_card() {
    let mut s = six_managers();
    let now = s.now;
    s.tick(now);
    s.home.set_since(Some(now - 3_600.0));
    s.tick(now + 1.0);
    let quiet = |s: &State| {
        let m = super::home::model(s, 1500.0, false);
        m.managers.iter().find(|g| g.name == "docs-manager").map(|g| g.quiet)
    };
    assert_eq!(quiet(&s), Some(true), "no report read yet");
    let before: Vec<String> = super::home::model(&s, 1500.0, false).managers.iter().map(|g| g.name.clone()).collect();
    let target = BoxRef::new("demo", "docs-manager");
    let generation = s.host("demo").unwrap().generation();
    let reply = crate::features::managers::Managers::reply_at_for_test(&target, generation, "r.md", Some(now - 60.0));
    s.apply(crate::app::Msg::Managers(Box::new(reply)), now + 2.0);
    s.tick(now + 3.0);
    assert_eq!(quiet(&s), Some(false), "the report gives it a card");
    let after: Vec<String> = super::home::model(&s, 1500.0, false).managers.iter().map(|g| g.name.clone()).collect();
    assert_eq!(after, before, "in the same order");
}

/// Home with terraform-manager's worker stopped and the manager itself reporting `state` (and
/// `kind`) as its program's (review #106 H2).
fn manager_itself(state: &str, kind: Option<&str>) -> State {
    let mut s = home_ready();
    let wall = s.now;
    if let Some(mut h) = s.edit_host_inventory("demo") {
        let working =
            h.boxes().iter().find(|b| crate::features::home::agent_state(b, wall) == "working").cloned().unwrap();
        for b in h.boxes_mut().iter_mut() {
            if b.parent_sandbox_id.as_deref() == Some("demo-manager") {
                b.runtime.runtime_state = Some("stopped".into());
            }
            if b.id == "demo-manager" {
                b.runtime.agent_status = working.runtime.agent_status.clone();
                b.project_program = Some(crate::model::Program { state: state.into(), kind: kind.map(str::to_owned) });
            }
        }
    }
    s
}

fn terraform_status(s: &State) -> String {
    let m = super::home::model(s, 1500.0, false);
    m.managers.iter().find(|g| g.name == "terraform-manager").map(|g| g.status.clone()).unwrap()
}

#[test]
fn a_manager_that_is_working_says_so_with_no_worker_working() {
    assert_eq!(terraform_status(&manager_itself("working", None)), "Running \u{b7} working");
}

#[test]
fn a_manager_waiting_on_you_says_so_with_no_worker_waiting() {
    assert_eq!(terraform_status(&manager_itself("blocked", Some("question"))), "Running \u{b7} waiting on you");
}

/// A computer whose boxes all failed has boxes, and their disk (review #106 M3).
#[test]
fn a_computer_with_only_failed_boxes_is_not_no_boxes() {
    let mut s = home_ready();
    if let Some(mut h) = s.edit_host_inventory("demo") {
        for b in h.boxes_mut().iter_mut() {
            b.runtime.runtime_state = Some("failed".into());
        }
    }
    let m = super::home::model(&s, 1500.0, false);
    let demo = m.computers.iter().find(|c| c.host == "demo").expect("the demo computer");
    assert!(demo.line.ends_with(" GiB") && !demo.line.contains("running"), "{}", demo.line);
}

/// The rect of the text `text` inside the element keyed `key`.
fn text_in(rt: &Runtime<State>, key: &str, text: &str) -> [f32; 4] {
    let all = rt.elements();
    let row = all.iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("{key}"));
    all.iter()
        .find(|e| e.path.starts_with(&row.path) && e.text.as_deref() == Some(text))
        .unwrap_or_else(|| panic!("{text:?} in {key}"))
        .rect
}

/// Board 16: a worker's whole name in the wide layout, as wide as where the card has room, and
/// no dash column (review #106 M4).
#[test]
fn a_worker_name_is_not_cut_in_the_wide_layout() {
    let key = "home-worker-demo-demo-worker-reviews";
    let name = "Nudge reviews over 7 days";
    let wide = drawn(alone(six_managers()), (1500.0, 1100.0));
    let roomy = drawn(alone(six_managers()), (760.0, 2400.0));
    let (w, r) = (text_in(&wide, key, name), text_in(&roomy, key, name));
    assert!((w[2] - r[2]).abs() < 0.5, "cut to {} of {}", w[2], r[2]);
    let row = rect_of(&wide, key);
    let dash = wide.elements().into_iter().any(|e| e.text.as_deref() == Some("\u{2014}") && {
        let [x, y, ..] = e.rect;
        x >= row[0] && x <= row[0] + row[2] && y >= row[1] && y <= row[1] + row[3]
    });
    assert!(!dash, "no dash column");
}

/// The disk figure beside *Review* is the reason for the button: it wraps rather than being cut
/// (review #106 M5).
#[test]
fn the_held_disk_beside_review_is_not_cut() {
    let s = alone(six_managers());
    let line = super::home::model(&s, 1500.0, false).computers[0].line.clone();
    assert!(line.contains(" of them hold"), "{line}");
    let wide = drawn(alone(six_managers()), (1500.0, 1100.0));
    let roomy = drawn(alone(six_managers()), (760.0, 2400.0));
    let (w, r) = (text_in(&wide, "home-pool-demo", &line), text_in(&roomy, "home-pool-demo", &line));
    assert!(w[3] > r[3] + 4.0, "wraps beside Review in 400: {w:?}, one line with room: {r:?}");
}
