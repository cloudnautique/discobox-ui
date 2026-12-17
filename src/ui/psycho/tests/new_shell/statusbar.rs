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
fn the_approvals_count_opens_the_needs_you_page() {
    let mut rt = runtime(open_box("demo-ui"));
    press(&mut rt, "approval-inbox");
    assert_eq!(rt.state.shell.page(), crate::features::shell::Page::NeedsYou);
    assert!(rt.state.selection.selected().is_none());
}

#[test]
fn the_shells_button_shows_and_hides_the_shells_it_counts() {
    let shown = |s: &State| s.shell_layout().is_some_and(|l| l.selected().is_some());
    let mut rt = runtime(open_box("demo-ui"));
    assert!(!shown(&rt.state));
    let key = key_starting(&rt, "toggle-shells~").expect("the task has shells");
    press(&mut rt, &key);
    assert!(shown(&rt.state));
    press(&mut rt, &key);
    assert!(!shown(&rt.state));
}

/// A stopped box with no shells can't have one: the button is off and says why.
#[test]
fn a_stopped_box_offers_no_new_shell() {
    // With terminal reads paused, no saved shell is known either.
    let mut s = shell();
    s.prefs.discobox_refresh_policy.pause_details = true;
    s.select(BoxRef::new("demo", "demo-tests"));
    s.tick(0.0);
    let control = statusbar::model(&s).shells.expect("its terminal shows");
    assert_eq!((control.title.as_str(), control.enabled), ("New shell", false));
    assert_eq!(control.help.as_deref(), Some("Start this task to open a new shell."));
}

/// A manager's Overview shows no terminals, so the bar has no shells controls there, and a script
/// that asks anyway makes no shell and shows none, though the box is running and could.
#[test]
fn a_page_without_terminals_takes_no_shell_action() {
    let act = |s: &mut State, op: &str| {
        let text =
            format!(r#"{{"type":"statusBar","action":{{"op":"{op}","key":{{"host":"demo","box":"demo-manager"}}}}}}"#);
        apply(s, json_action(&text), None);
    };
    let shown = |s: &State| s.shell_layout().is_some_and(|l| l.selected().is_some());
    for (known, what) in [(false, "newShell"), (true, "toggleShells")] {
        let mut s = shell();
        s.select(BoxRef::new("demo", "demo-manager"));
        s.set_manager_tab(crate::features::shell::ManagerTab::Terminal);
        // Its one shell is known once its terminals are read.
        for _ in 0..if known { 4 } else { 1 } {
            s.tick(0.0);
        }
        assert_eq!(statusbar::model(&s).shells.map(|c| c.any), Some(known));
        s.jobs.set_inline(false);
        s.set_manager_tab(crate::features::shell::ManagerTab::Overview);
        assert!(s.can_new_shell(), "the task itself could have one");
        assert!(statusbar::model(&s).shells.is_none());
        act(&mut s, what);
        assert!(!s.shell_busy() && !shown(&s), "{what} from Overview");
        s.set_manager_tab(crate::features::shell::ManagerTab::Terminal);
        act(&mut s, what);
        assert!(s.shell_busy() || shown(&s), "{what} works where the bar offers it");
    }
}

/// While a shell is made the bar says so: the button is off with a reason, beside a spinner.
#[test]
fn a_shell_being_made_shows_a_spinner() {
    let mut s = shell();
    s.prefs.discobox_refresh_policy.pause_details = true;
    let target = BoxRef::new("demo", "demo-ui");
    s.select(target.clone());
    s.tick(0.0);
    let generation = s.host("demo").unwrap().generation();
    let control = |s: &State| statusbar::model(s).shells.expect("its terminal shows");
    assert_eq!((control(&s).enabled, control(&s).busy, control(&s).help), (true, false, None));
    let mut rt = runtime(s);
    assert!(rt.find("shell-busy").is_none());
    rt.state.shells.begin(target, generation);
    rt.invalidate();
    rt.frame(1.0);
    rt.frame(1.3);
    assert!(rt.find("shell-busy").is_some());
    says(&rt.a11y_json(), &["Opening or closing a shell…"]);
    let now = control(&rt.state);
    assert_eq!((now.enabled, now.help.as_deref()), (false, Some("Opening or closing a shell…")));
}

#[test]
fn a_computer_that_isnt_connected_is_named_with_reconnect() {
    let mut s = shell();
    s.disconnect("demo");
    let mut rt = runtime(s);
    says(&rt.a11y_json(), &["Disconnected", "Reconnect"]);
    let key = key_starting(&rt, "reconnect~").expect("Reconnect is drawn");
    press(&mut rt, &key);
    for t in 1..4 {
        rt.state.tick(f64::from(t));
    }
    assert!(statusbar::model(&rt.state).connection.is_none(), "connected again");
}

/// Presses `key`, changes the state under it, then releases where it was pressed.
fn held(rt: &mut Runtime<State>, key: &str, change: impl FnOnce(&mut State)) {
    let (x, y) = rt.find(key).expect("drawn");
    rt.pointer_down(x, y);
    change(&mut rt.state);
    rt.invalidate();
    rt.frame(rt.state.now + 0.3);
    rt.pointer_up(x, y);
    rt.frame(rt.state.now + 0.4);
}

/// P3: a press begun on one computer's Reconnect never connects another.
#[test]
fn a_held_reconnect_never_connects_another_computer() {
    let mut s = shell();
    s.hosts.add(crate::app::Host::new(
        "lab",
        "Lab",
        "discobox://lab",
        false,
        std::sync::Arc::new(crate::client::DemoClient::new(false)),
    ));
    s.disconnect("demo");
    s.disconnect("lab");
    s.prefs.scope = Some("demo".into());
    let server = s.host("demo").unwrap().server_key();
    let mut rt = runtime(s);
    let before = key_starting(&rt, "reconnect~").expect("for the demo");
    held(&mut rt, &before, |s| s.prefs.scope = Some("lab".into()));
    let after = key_starting(&rt, "reconnect~").expect("for Lab");
    assert_ne!(before, after);
    let connection = |s: &State, id: &str| s.host(id).unwrap().connection().clone();
    for id in ["demo", "lab"] {
        assert_eq!(connection(&rt.state, id), crate::app::Connection::Disconnected, "{id}");
    }
    // The action carries the server it was drawn for: another one under the same name is left alone.
    let reconnect = |server: &str| StatusBarAction::Reconnect { host: "demo".into(), server: server.into() };
    statusbar::apply(&mut rt.state, reconnect("another server"));
    assert_eq!(connection(&rt.state, "demo"), crate::app::Connection::Disconnected);
    statusbar::apply(&mut rt.state, reconnect(&server));
    assert_ne!(connection(&rt.state, "demo"), crate::app::Connection::Disconnected);
}

/// P3: a press begun on *Shells · N* never reaches another box's.
#[test]
fn a_held_shells_press_never_reaches_another_box() {
    let mut rt = runtime(open_box("demo-ui"));
    let before = key_starting(&rt, "toggle-shells~").expect("demo-ui has shells");
    held(&mut rt, &before, |s| {
        s.select(BoxRef::new("demo", "demo-api"));
        for _ in 0..4 {
            s.tick(s.now);
        }
    });
    let after = key_starting(&rt, "toggle-shells~").expect("demo-api has shells");
    assert_ne!(before, after);
    assert!(rt.state.shell_layout().is_none_or(|l| l.selected().is_none()), "nothing was shown");
    // Its action names the box too.
    apply(
        &mut rt.state,
        json_action(r#"{"type":"statusBar","action":{"op":"toggleShells","key":{"host":"demo","box":"demo-ui"}}}"#),
        None,
    );
    assert!(rt.state.shell_layout().is_none_or(|l| l.selected().is_none()));
}

/// P3: *New shell* is another control than *Shells · N*, so a press that began on one never does
/// the other, and neither does its action.
#[test]
fn new_shell_and_shells_are_different_controls() {
    let mut s = shell();
    s.prefs.discobox_refresh_policy.pause_details = true;
    s.select(BoxRef::new("demo", "demo-ui"));
    s.tick(0.0);
    let act = |s: &mut State, op: &str| {
        let text =
            format!(r#"{{"type":"statusBar","action":{{"op":"{op}","key":{{"host":"demo","box":"demo-ui"}}}}}}"#);
        apply(s, json_action(&text), None);
    };
    let shells = |s: &State| s.details.current().map_or(0, |d| d.execs().iter().filter(|e| e.is_shell()).count());
    act(&mut s, "toggleShells");
    assert_eq!((shells(&s), s.shell_busy()), (0, false), "no shells to show, and none is made");
    let mut rt = runtime(s);
    let first = key_starting(&rt, "first-shell~").expect("none known yet");
    assert!(key_starting(&rt, "toggle-shells~").is_none());
    held(&mut rt, &first, |s| {
        s.prefs.discobox_refresh_policy.pause_details = false;
        s.reload_screen();
        for t in 1..5 {
            s.tick(f64::from(t) * 10.0);
        }
    });
    let known = shells(&rt.state);
    assert!(known > 0, "the task's shells were read during the press");
    assert!(key_starting(&rt, "toggle-shells~").is_some() && key_starting(&rt, "first-shell~").is_none());
    act(&mut rt.state, "newShell");
    for t in 5..8 {
        rt.state.tick(f64::from(t) * 10.0);
    }
    assert_eq!((shells(&rt.state), rt.state.shell_busy()), (known, false), "no shell was made");
    assert!(rt.state.shell_layout().is_none_or(|l| l.selected().is_none()), "and none was shown");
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
    let (h, b) = s.selected_box().expect("a task");
    workspace::box_state(s, h, b).map(|m| (m.title, m.detail))
}

/// `open_box`, with its runtime replaced by `runtime`.
fn box_with(id: &str, runtime: &str) -> State {
    let mut s = open_box(id);
    s.prefs.discobox_refresh_policy.manual = true;
    let b = s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == id).expect("the task");
    b.runtime = serde_json::from_str(runtime).expect("a runtime");
    s
}

#[test]
fn a_stopped_box_says_so_and_what_to_do() {
    let s = open_box("demo-api");
    let stopped = "Saved terminal output is read-only. Start the task to continue working.";
    assert_eq!(state_of(&s), Some(("Task stopped".into(), stopped.into())));
    says(&scene(s), &["Task stopped", stopped]);
    let s = box_with("demo-api", r#"{"state":"archived"}"#);
    let restore = "Restore the task to continue working. Saved terminal output is read-only.";
    assert_eq!(state_of(&s), Some(("Task \u{b7} Archived".into(), restore.into())));
    // A failed box offers Repair, not Start.
    let (title, detail) = state_of(&open_box("demo-tests")).expect("not running");
    assert_eq!(title, "Task \u{b7} Needs attention");
    assert_eq!(detail, "Saved terminal output is read-only.");
    assert_eq!(state_of(&open_box("demo-ui")), None);
}

#[test]
fn a_starting_box_says_what_it_waits_for() {
    let said = |runtime: &str| {
        let mut s = box_with("demo-api", runtime);
        s.source_deliveries.insert(BoxRef::new("demo", "demo-api"), SourceDelivery::Delivering);
        state_of(&s).expect("not running")
    };
    assert_eq!(said(r#"{"state":"awaiting_source"}"#), ("Starting task…".into(), "waiting for source delivery".into()));
    let waiting = "Waiting for Discobox to finish preparing this task.";
    assert_eq!(said(r#"{"state":"provisioning"}"#), ("Starting task…".into(), waiting.into()));
    let mut s = box_with("demo-api", r#"{"state":"starting"}"#);
    let b = s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == "demo-api").unwrap();
    b.preparation_status = Some("pulling the image".into());
    assert_eq!(state_of(&s).unwrap().1, "pulling the image");
    // A repair isn't a start.
    assert_ne!(said(r#"{"state":"failed","displayState":"repairing"}"#).0, "Starting task…");
}

/// A delivery that failed says so on screen at once, without the inventory changing, and stays
/// with its own box.
#[test]
fn a_failed_source_delivery_is_shown_with_its_warning() {
    let mut s = box_with("demo-api", r#"{"state":"awaiting_source"}"#);
    let target = s.selection.selected().cloned().unwrap();
    s.source_deliveries.insert(target.clone(), SourceDelivery::Delivering);
    let mut rt = runtime(s);
    says(&rt.a11y_json(), &["Starting task…"]);
    let why = "task demo-api was created but source delivery failed; do not create again: no access";
    rt.state.source_deliveries.insert(target.clone(), SourceDelivery::Failed(why.into()));
    rt.invalidate();
    rt.frame(1.0);
    rt.frame(1.3);
    let a11y = rt.a11y_json();
    says(&a11y, &["Source delivery failed", why]);
    never_says(&a11y, &["Starting task…"]);
    // Once it has run and stopped, the old failure is not why.
    let mut s = open_box("demo-api");
    s.source_deliveries.insert(target, SourceDelivery::Failed(why.into()));
    assert_eq!(state_of(&s).unwrap().0, "Task stopped");
}

/// Archiving such a box says both why it can't start and that the archive is under way. A start says
/// it once, in its own row.
#[test]
fn the_failure_row_leaves_room_for_working_on_it() {
    let working = "Working on it…";
    for delivery in [Some(SourceDelivery::Failed("no access".into())), None] {
        let mut s = box_with("demo-api", r#"{"state":"awaiting_source"}"#);
        let target = s.selection.selected().cloned().unwrap();
        let title = if delivery.is_some() { "Source delivery failed" } else { "Task \u{b7} Needs attention" };
        if let Some(delivery) = delivery {
            s.source_deliveries.insert(target.clone(), delivery);
        }
        let mut rt = runtime(s);
        never_says(&rt.a11y_json(), &[working]);
        rt.state.boxes.hold(&target, "archive");
        rt.invalidate();
        rt.frame(1.0);
        rt.frame(1.3);
        says(&rt.a11y_json(), &[title, working]);
    }
    // *Start & Open in…* is a start as well.
    for start in ["start", "editor-start"] {
        let s = open_box("demo-api");
        let target = s.selection.selected().cloned().unwrap();
        let mut rt = runtime(s);
        rt.state.boxes.hold(&target, start);
        rt.invalidate();
        rt.frame(1.0);
        rt.frame(1.3);
        let a11y = rt.a11y_json();
        says(&a11y, &["Starting task…"]);
        never_says(&a11y, &[working]);
    }
}

/// After a restart the app knows of no delivery, so a box still waiting for its source says it
/// needs attention, not that it is starting, in the row and beside its name.
#[test]
fn a_box_waiting_for_a_source_nobody_here_delivers_needs_attention() {
    let mut s = box_with("demo-api", r#"{"state":"awaiting_source"}"#);
    let target = s.selection.selected().cloned().unwrap();
    let beside = |s: &State| {
        let (h, b) = s.selected_box().unwrap();
        crate::ui::psycho::boxes::item(s, h, b).lifecycle_title
    };
    let (title, detail) = state_of(&s).unwrap();
    assert_eq!((title.as_str(), beside(&s).as_str()), ("Task \u{b7} Needs attention", "Needs attention"));
    assert!(detail.ends_with("Do not create it again."), "{detail}");
    let mut rt = runtime(s);
    let a11y = rt.a11y_json();
    says(&a11y, &["Task \u{b7} Needs attention", &detail]);
    never_says(&a11y, &["Starting task…", "Unknown"]);
    // The header and the sidebar follow the delivery, without the inventory changing.
    rt.state.source_deliveries.insert(target.clone(), SourceDelivery::Delivering);
    rt.invalidate();
    rt.frame(1.0);
    rt.frame(1.3);
    let a11y = rt.a11y_json();
    says(&a11y, &["Starting task…"]);
    never_says(&a11y, &["Task \u{b7} Needs attention", "Unknown"]);
    s = rt.state;
    for (delivery, title) in [
        (SourceDelivery::Delivering, "Starting"),
        (SourceDelivery::Delivered, "Starting"),
        (SourceDelivery::Failed("no".into()), "Needs attention"),
    ] {
        s.source_deliveries.insert(target.clone(), delivery);
        assert_eq!(beside(&s), title);
    }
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
    assert!(s.source_deliveries.is_empty(), "the inventory says the task is past waiting for its source");
    s.box_action(&target, "start", None);
    settle(&mut s);
    assert_eq!(state_of(&s), None, "running");
    s.box_action(&target, "stop", None);
    settle(&mut s);
    assert_eq!(state_of(&s).unwrap().0, "Task stopped");
    let starting = ("Starting task…".to_owned(), "Waiting for Discobox to finish preparing this task.".to_owned());
    s.boxes.hold(&target, "start");
    assert_eq!(state_of(&s), Some(starting.clone()), "the press");
    s.boxes.release(&target, "start");
    let b = s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == "demo-api").unwrap();
    b.runtime = serde_json::from_str(r#"{"state":"starting"}"#).unwrap();
    assert_eq!(state_of(&s), Some(starting), "and the server's own starting");
}
