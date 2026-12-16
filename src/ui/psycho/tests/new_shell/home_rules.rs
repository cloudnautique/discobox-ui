//! Home's rules that the review found untested (review #106 M6): the breakpoints and the 1500 cap,
//! what makes a manager need you, the computers' order and *N more*, and what a card and a quiet
//! line say.

use super::home_fixtures::*;
use super::*;

/// One column under 860, two from 860, wide from 1280.
#[test]
fn the_breakpoints_are_860_and_1280() {
    let s = alone(home_ready());
    let columns = |w: f32| super::home::model(&s, w, false).columns;
    assert_eq!(columns(859.0), "one");
    assert_eq!(columns(860.0), "two");
    assert_eq!(columns(1279.0), "two");
    assert_eq!(columns(1280.0), "wide");
}

/// On a very wide window the managers and the right column stay within 1500.
#[test]
fn the_content_stops_at_1500() {
    let rt = drawn(alone(six_managers()), (2200.0, 1100.0));
    let managers = rect_of(&rt, "home-managers");
    let side = rect_of(&rt, "home-side");
    let span = side[0] + side[2] - managers[0];
    assert!(span <= 1500.5 && span > 1400.0, "{span}");
}

/// `id`, on the demo computer, becomes a worker of `manager`.
fn adopt(s: &mut State, id: &str, manager: &str) {
    let mut h = s.edit_host_inventory("demo").unwrap();
    let b = h.boxes_mut().iter_mut().find(|b| b.id == id).unwrap();
    b.parent_sandbox_id = Some(manager.into());
}

fn needs(s: &State, manager: &str) -> bool {
    s.manager_facts(s.now).iter().find(|f| f.key.1 == manager).map(|f| f.needs).unwrap()
}

/// A manager needs you when one of its boxes has a request, waits on you, or has a problem,
/// each on its own.
#[test]
fn a_request_a_waiting_box_or_a_problem_each_make_a_manager_need_you() {
    let mut s = six_managers();
    assert!(!needs(&s, "docs-manager") && !needs(&s, "ops-manager") && !needs(&s, "qa-manager"));
    // demo-ui has requests; demo-tests failed and needs attention.
    adopt(&mut s, "demo-ui", "docs-manager");
    adopt(&mut s, "demo-tests", "qa-manager");
    {
        let mut h = s.edit_host_inventory("demo").unwrap();
        let working = h.boxes().iter().find(|b| b.id == "demo-worker-triage").cloned().unwrap();
        let mut w = working;
        w.id = "ops-worker".into();
        w.parent_sandbox_id = Some("ops-manager".into());
        w.project_program = Some(crate::model::Program { state: "blocked".into(), kind: Some("question".into()) });
        h.boxes_mut().push(w);
    }
    assert!(needs(&s, "docs-manager"), "a request");
    assert!(needs(&s, "ops-manager"), "a task waiting on you");
    assert!(needs(&s, "qa-manager"), "a task with a problem");
}

/// A computer with *Review* comes first even when it is listed second.
#[test]
fn a_computer_with_review_comes_first() {
    let mut s = home_ready();
    let client = std::sync::Arc::new(crate::client::DemoClient::new(false));
    s.hosts.add(crate::app::Host::new("lab", "Lab", "demo://lab", true, client));
    s.connect_all();
    for t in 0..8 {
        s.tick(f64::from(t));
    }
    // The demo computer's stopped boxes run, so it holds nothing; the lab still does.
    for b in s.edit_host_inventory("demo").unwrap().boxes_mut().iter_mut() {
        b.runtime.runtime_state = Some("running".into());
    }
    s.open_home();
    let m = super::home::model(&s, 1100.0, false);
    let hosts: Vec<(&str, bool)> = m.computers.iter().map(|c| (c.host.as_str(), c.review)).collect();
    assert_eq!(hosts, [("lab", true), ("demo", false)]);
}

/// *N more* shows every computer until Home is left; coming back shows four again.
#[test]
fn the_opened_computers_close_when_home_is_left() {
    let mut s = home_ready();
    s.tick(1.0);
    s.home.open_computers();
    assert!(super::home::model(&s, 1100.0, false).computers_open);
    s.select(BoxRef::new("demo", "demo-ui"));
    s.tick(2.0);
    s.open_home();
    s.tick(3.0);
    assert!(!super::home::model(&s, 1100.0, false).computers_open);
}

/// Quiet lines are drawn in the visit's order, top to bottom.
#[test]
fn quiet_lines_are_drawn_in_order() {
    let rt = drawn(alone(six_managers()), (1500.0, 1100.0));
    let tops: Vec<f32> = ["docs", "ops", "qa", "release"]
        .iter()
        .map(|n| rect_of(&rt, &format!("home-manager-demo-{n}-manager"))[1])
        .collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
}

/// A card leaves out *No reports yet*; the quiet line keeps it.
#[test]
fn no_reports_yet_is_for_the_quiet_line_only() {
    let mut s = six_managers();
    if let Some(mut h) = s.edit_host_inventory("demo") {
        h.boxes_mut().retain(|b| !["docs-manager", "ops-manager", "qa-manager"].contains(&b.id.as_str()));
    }
    let m = super::home::model(&s, 1500.0, false);
    let release = m.managers.iter().find(|g| g.name == "release-manager").unwrap();
    assert!(!release.quiet && release.last_report.as_deref() == Some("No reports yet"));
    let rt = drawn(alone(s), (1500.0, 1100.0));
    let card = rect_of(&rt, "home-manager-demo-release-manager");
    let inside = rt
        .elements()
        .into_iter()
        .any(|e| e.text.as_deref() == Some("No reports yet") && e.rect[1] >= card[1] && e.rect[1] <= card[1] + card[3]);
    assert!(!inside, "a card doesn't say No reports yet");
}

/// A quiet line with a report says *Last report …* when it was written.
#[test]
fn a_quiet_line_says_when_its_last_report_was_written() {
    let mut s = six_managers();
    let now = s.now;
    s.tick(now);
    let target = BoxRef::new("demo", "docs-manager");
    let generation = s.host("demo").unwrap().generation();
    // Report times are wall-clock times, as Home reads them.
    let written = crate::activity::now() - 2.0 * 86_400.0 - 60.0;
    let reply = crate::features::managers::Managers::reply_at_for_test(&target, generation, "r.md", Some(written));
    s.apply(crate::app::Msg::Managers(Box::new(reply)), now + 1.0);
    s.tick(now + 2.0);
    let m = super::home::model(&s, 1500.0, false);
    let docs = m.managers.iter().find(|g| g.name == "docs-manager").unwrap();
    assert!(docs.quiet);
    assert_eq!(docs.last_report.as_deref(), Some("Last report 2 days ago"));
    let rt = drawn(alone(s), (1500.0, 1100.0));
    text_in(&rt, "home-manager-demo-docs-manager", "Last report 2 days ago");
}
