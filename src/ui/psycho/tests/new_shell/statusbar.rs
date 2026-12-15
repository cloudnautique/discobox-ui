//! The bar at the window's foot (`psycho/shell/statusbar.tsx`) and header B's state row.

use super::*;
use crate::features::new_box::SourceDelivery;
use crate::ui::psycho::{statusbar, workspace};

#[test]
fn scene_status_bar() {
    let s = open_box("demo-ui");
    let count = s.approvals.count();
    assert!(count > 0);
    let a11y = scene(s);
    says(&a11y, &["Toggle sidebar", "Refresh workspace", "Reload terminals", "Shells \u{b7} "]);
    says(&a11y, &[&format!("Approvals ({count})")]);
    // Header B is still the only header row, and the computer isn't named while it is connected.
    never_says(&a11y, &["Toggle inspector", "Maximize agent", "Demo computer", "Manual refresh", "Reconnect"]);
    // It is on every page; the shells controls only where the terminals are.
    let mut s = shell();
    s.open_home();
    let a11y = scene(s);
    says(&a11y, &["Toggle sidebar", "Refresh workspace", "Approvals ("]);
    never_says(&a11y, &["Shells \u{b7} ", "New shell", "Reload terminals"]);
}

#[test]
fn the_refresh_badge_names_the_policy() {
    for (set, says_it) in [
        ((true, true, true), Some("Manual refresh")),
        ((false, true, true), Some("Details paused")),
        ((false, false, true), Some("Usage paused")),
        ((false, false, false), None),
    ] {
        let mut s = shell();
        let policy = &mut s.prefs.discobox_refresh_policy;
        (policy.manual, policy.pause_details, policy.pause_usage) = set;
        assert_eq!(statusbar::model(&s).refresh_override.as_deref(), says_it);
    }
    let mut s = shell();
    s.prefs.discobox_refresh_policy.manual = true;
    says(&scene(s), &["Manual refresh"]);
}

/// The sidebar's button works when the sidebar is hidden, which is when it is needed.
#[test]
fn the_bar_hides_and_shows_the_sidebar() {
    let mut rt = runtime(open_box("demo-ui"));
    press(&mut rt, "toggle-sidebar");
    assert!(!rt.state.prefs.sidebar_visible);
    press(&mut rt, "toggle-sidebar");
    assert!(rt.state.prefs.sidebar_visible);
}

#[test]
fn the_approvals_count_opens_the_inbox() {
    let mut rt = runtime(open_box("demo-ui"));
    press(&mut rt, "approval-inbox");
    assert!(rt.state.approvals.open());
}

#[test]
fn the_shells_button_shows_and_hides_the_shells_it_counts() {
    let shown = |s: &State| s.shell_layout().is_some_and(|l| l.selected().is_some());
    let mut rt = runtime(open_box("demo-ui"));
    assert!(!shown(&rt.state));
    press(&mut rt, "toggle-shells");
    assert!(shown(&rt.state));
    press(&mut rt, "toggle-shells");
    assert!(!shown(&rt.state));
}

/// A stopped box with no shells can't have one: the button is off, says why, and a script that
/// asks anyway gets nothing.
#[test]
fn a_stopped_box_offers_no_new_shell() {
    // With terminal reads paused, no saved shell is known either.
    let mut s = shell();
    s.prefs.discobox_refresh_policy.pause_details = true;
    s.select(BoxRef::new("demo", "demo-tests"));
    s.tick(0.0);
    let control = statusbar::model(&s).shells.expect("its terminal shows");
    assert_eq!((control.title.as_str(), control.enabled), ("New shell", false));
    assert_eq!(control.help.as_deref(), Some("Start this box to open a new shell."));
    apply(&mut s, json_action(r#"{"type":"shell","action":{"what":"toggleShells"}}"#), None);
    assert!(!s.shell_busy());
}

#[test]
fn a_computer_that_isnt_connected_is_named_with_reconnect() {
    let mut s = shell();
    s.disconnect("demo");
    let mut rt = runtime(s);
    says(&rt.a11y_json(), &["Disconnected", "Reconnect"]);
    press(&mut rt, "reconnect");
    for t in 1..4 {
        rt.state.tick(f64::from(t));
    }
    assert!(statusbar::model(&rt.state).connection.is_none(), "connected again");
}

/// A request arriving or a policy changing never changes the bar's height, so the terminal above
/// it is never resized by what the bar says.
#[test]
fn what_the_bar_says_never_resizes_the_terminal() {
    let quiet = runtime(open_box("demo-ui"));
    let mut s = open_box("demo-ui");
    s.prefs.discobox_refresh_policy.manual = true;
    let paused = runtime(s);
    assert_eq!(rect_of(&quiet, "pane-agent"), rect_of(&paused, "pane-agent"));
}

fn state_of(s: &State) -> Option<(String, String)> {
    let (h, b) = s.selected_box().expect("a box");
    workspace::box_state(s, h, b).map(|m| (m.title, m.detail))
}

/// `open_box`, with its runtime replaced by `runtime`.
fn box_with(id: &str, runtime: &str) -> State {
    let mut s = open_box(id);
    s.prefs.discobox_refresh_policy.manual = true;
    let b = s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == id).expect("the box");
    b.runtime = serde_json::from_str(runtime).expect("a runtime");
    s
}

#[test]
fn a_stopped_box_says_so_and_what_to_do() {
    let s = open_box("demo-api");
    let stopped = "Saved terminal output is read-only. Start the box to continue working.";
    assert_eq!(state_of(&s), Some(("Box stopped".into(), stopped.into())));
    says(&scene(s), &["Box stopped", stopped]);
    let s = box_with("demo-api", r#"{"state":"archived"}"#);
    let restore = "Restore the box to continue working. Saved terminal output is read-only.";
    assert_eq!(state_of(&s), Some(("Box \u{b7} Archived".into(), restore.into())));
    // A failed box offers Repair, not Start.
    let (title, detail) = state_of(&open_box("demo-tests")).expect("not running");
    assert_eq!(title, "Box \u{b7} Needs attention");
    assert_eq!(detail, "Saved terminal output is read-only.");
    assert_eq!(state_of(&open_box("demo-ui")), None);
}

#[test]
fn a_starting_box_says_what_it_waits_for() {
    let said = |runtime: &str| state_of(&box_with("demo-api", runtime)).expect("not running");
    assert_eq!(said(r#"{"state":"awaiting_source"}"#), ("Starting box…".into(), "waiting for source delivery".into()));
    let waiting = "Waiting for Discobox to finish preparing this box.";
    assert_eq!(said(r#"{"state":"provisioning"}"#), ("Starting box…".into(), waiting.into()));
    let mut s = box_with("demo-api", r#"{"state":"starting"}"#);
    let b = s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == "demo-api").unwrap();
    b.preparation_status = Some("pulling the image".into());
    assert_eq!(state_of(&s).unwrap().1, "pulling the image");
    // A repair isn't a start.
    assert_ne!(said(r#"{"state":"failed","displayState":"repairing"}"#).0, "Starting box…");
}

/// A delivery that failed says so on screen at once, without the inventory changing, and stays
/// with its own box.
#[test]
fn a_failed_source_delivery_is_shown_with_its_warning() {
    let mut rt = runtime(box_with("demo-api", r#"{"state":"awaiting_source"}"#));
    says(&rt.a11y_json(), &["Starting box…"]);
    let target = rt.state.selection.selected().cloned().unwrap();
    let why = "box demo-api was created but source delivery failed; do not create again: no access";
    rt.state.source_deliveries.insert(target.clone(), SourceDelivery::Failed(why.into()));
    rt.invalidate();
    rt.frame(1.0);
    rt.frame(1.3);
    let a11y = rt.a11y_json();
    says(&a11y, &["Source delivery failed", why]);
    never_says(&a11y, &["Starting box…"]);
    // Once it has run and stopped, the old failure is not why.
    let mut s = open_box("demo-api");
    s.source_deliveries.insert(target, SourceDelivery::Failed(why.into()));
    assert_eq!(state_of(&s).unwrap().0, "Box stopped");
}

/// A delivery that failed here (a dropped poll, a stall) while the box got its source anyway: it
/// ran, it was stopped, and it is started again. The old failure isn't said at any point.
#[test]
fn a_start_after_a_stop_never_says_an_old_delivery_failure() {
    let mut s = box_with("demo-api", r#"{"state":"awaiting_source"}"#);
    let target = s.selection.selected().cloned().unwrap();
    s.source_deliveries.insert(target.clone(), SourceDelivery::Failed("do not create again".into()));
    assert_eq!(state_of(&s).unwrap().0, "Source delivery failed");
    let mut now = 10.0;
    let mut settle = |s: &mut State| {
        for _ in 0..6 {
            now += 10.0;
            s.refresh();
            s.tick(now);
        }
    };
    settle(&mut s);
    assert!(s.source_deliveries.is_empty(), "the inventory says the box is past waiting for its source");
    s.box_action(&target, "start", None);
    settle(&mut s);
    assert_eq!(state_of(&s), None, "running");
    s.box_action(&target, "stop", None);
    settle(&mut s);
    assert_eq!(state_of(&s).unwrap().0, "Box stopped");
    let starting = ("Starting box…".to_owned(), "Waiting for Discobox to finish preparing this box.".to_owned());
    s.boxes.hold(&target, "start");
    assert_eq!(state_of(&s), Some(starting.clone()), "the press");
    s.boxes.release(&target, "start");
    let b = s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == "demo-api").unwrap();
    b.runtime = serde_json::from_str(r#"{"state":"starting"}"#).unwrap();
    assert_eq!(state_of(&s), Some(starting), "and the server's own starting");
}
