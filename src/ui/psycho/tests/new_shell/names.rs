//! Rule 3 of docs/design/act5/SPEC.md: Home and the sidebar show a box's name, and the live
//! status written into it apart from it.

use super::*;

/// The demo with a worker and the manager named as a busy server writes them.
fn busy_names() -> State {
    let mut s = home_ready();
    let mut h = s.edit_host_inventory("demo").unwrap();
    for b in h.boxes_mut() {
        match b.id.as_str() {
            "demo-worker-triage" => b.display_name = "\u{280B} Triage 4 new issues: Running tests".into(),
            "demo-manager" => b.display_name = "terraform-manager: 3 monitors still running".into(),
            "demo-ui" => b.display_name = "Review PR #93: new-shell follow-ups".into(),
            _ => {}
        }
    }
    s
}

#[test]
fn the_sidebar_and_home_show_names_without_status() {
    let a11y = scene(busy_names());
    says(&a11y, &["Triage 4 new issues", "Running tests", "terraform-manager", "3 monitors still running"]);
    says(&a11y, &["Review PR #93: new-shell follow-ups"]);
    never_says(&a11y, &["\u{280B}", "issues: Running", "manager: 3 monitors"]);
}

#[test]
fn a_worker_carries_what_it_is_doing_beside_its_name() {
    let s = busy_names();
    let m = super::home::model(&s, 1100.0, false);
    let manager = &m.managers[0];
    assert_eq!(manager.name, "terraform-manager");
    assert_eq!(manager.item.doing.as_deref(), Some("3 monitors still running"));
    let triage = manager.workers.iter().find(|w| w.key.id == "demo-worker-triage").unwrap();
    assert_eq!((triage.name.as_str(), triage.doing.as_deref()), ("Triage 4 new issues", Some("Running tests")));
    assert_eq!(triage.item.avatar.initials, super::workspace::initials("Triage 4 new issues"));
}

/// A name that changes only its status is the same box to the feed.
#[test]
fn the_feed_names_a_box_without_its_status() {
    let mut s = busy_names();
    s.observe_home_boxes("demo", 100.0);
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .iter_mut()
        .find(|b| b.id == "demo-worker-triage")
        .unwrap()
        .runtime
        .runtime_state = Some("stopped".into());
    s.observe_home_boxes("demo", 200.0);
    let texts: Vec<&str> = s.home.feed().iter().map(|e| e.text.as_str()).collect();
    assert!(texts.contains(&"Triage 4 new issues went to stopped"), "{texts:?}");
}

/// Renaming still starts from, and saves, the whole stored name.
#[test]
fn rename_keeps_the_full_stored_name() {
    let s = busy_names();
    let b = s.host("demo").unwrap().find("demo-worker-triage").unwrap();
    assert_eq!(b.title(), "\u{280B} Triage 4 new issues: Running tests");
    let item = super::boxes::item(&s, s.host("demo").unwrap(), b);
    assert_eq!(item.title, "\u{280B} Triage 4 new issues: Running tests", "the stored name is what Rename shows");
    assert_eq!(item.name, "Triage 4 new issues");
}

/// The sidebar and the Tasks page draw the name, not the stored name: a drawn line that differs
/// from the row's name is its own label, so a stored name drawn would show here.
#[test]
fn the_sidebar_and_the_tasks_page_draw_the_name_not_the_stored_one() {
    let mut s = busy_names();
    s.open_taskboard();
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    let all = rt.accessibility_json().to_string();
    assert!(all.contains("\"key\":\"side-box-demo-demo-manager\",\"name\":\"terraform-manager, Running\""), "{all}");
    assert!(all.contains("Triage 4 new issues"), "the task's row on the page: {all}");
    for stored in ["Triage 4 new issues: Running tests", "\u{280B}", "terraform-manager: 3 monitors"] {
        assert!(!all.contains(stored), "{stored} is drawn");
    }
}

/// Rename opens on the whole stored name, status and all, and saves what is in the field.
#[test]
fn rename_opens_on_the_stored_name() {
    let mut s = busy_names();
    s.open_box_action(crate::features::boxes::Action::Rename, vec![BoxRef::new("demo", "demo-worker-triage")]);
    assert_eq!(s.boxes.sheet_input().unwrap().text, "\u{280B} Triage 4 new issues: Running tests");
}

/// Requests, the rows under *Needs you* and the lines about a box with a problem or waiting
/// for you name the box, not its stored name.
#[test]
fn requests_and_needs_name_the_box_without_its_status() {
    let renamed = || {
        let mut s = busy_names();
        let mut h = s.edit_host_inventory("demo").unwrap();
        for b in h.boxes_mut() {
            match b.id.as_str() {
                "demo-ui" => b.display_name = "\u{280B} Native macOS workspace: Running tests".into(),
                "demo-tests" => b.display_name = "Investigate integration tests: Reading logs".into(),
                "demo-worker-triage" => {
                    b.runtime.agent_status = Some(serde_json::json!(
                        {"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"blocked","kind":"question","msg":"Which label?"}}]}
                    ))
                }
                _ => {}
            }
        }
        s
    };
    let names = [
        "Native macOS workspace wants to use the Discobox API",
        "Investigate integration tests has a problem",
        "Triage 4 new issues is waiting for you",
    ];
    let unwanted = ["\u{280B}", "Running tests wants", ": Reading logs", ": Running tests is waiting"];
    let a11y = scene(renamed());
    says(&a11y, &names);
    never_says(&a11y, &unwanted);
    // The rows of the Needs you page.
    let mut page = renamed();
    page.open_needs_you();
    let a11y = scene(page);
    says(&a11y, &names);
    never_says(&a11y, &unwanted);
}

/// A worker whose name carries a status keeps its history on its Activity tab: the steps come
/// from what changed, not from matching the line against its name.
#[test]
fn activity_keeps_the_steps_of_a_box_whose_name_carries_a_status() {
    let mut s = busy_names();
    s.observe_home_boxes("demo", 100.0);
    let stop = |s: &mut State, state: &str, at: f64| {
        s.edit_host_inventory("demo")
            .unwrap()
            .boxes_mut()
            .iter_mut()
            .find(|b| b.id == "demo-worker-triage")
            .unwrap()
            .runtime
            .runtime_state = Some(state.into());
        s.observe_home_boxes("demo", at);
    };
    stop(&mut s, "stopped", 200.0);
    stop(&mut s, "running", 300.0);
    let h = s.host("demo").unwrap();
    let b = h.find("demo-worker-triage").unwrap();
    let titles: Vec<String> =
        crate::ui::psycho::activity::model(&s, h, b, false).steps.into_iter().map(|st| st.title).collect();
    assert!(titles.iter().any(|t| t == "Stopped"), "{titles:?}");
    assert!(titles.iter().any(|t| t == "Started working"), "{titles:?}");
}

/// A manager's report row names the manager, not its status.
#[test]
fn a_report_row_names_the_manager_without_its_status() {
    let mut s = busy_names();
    s.push_home_feed_box_for_test("demo", "demo-manager", "Report: Hourly", crate::activity::now() - 60.0);
    let m = super::home::model(&s, 1100.0, false);
    let report = m.feed.iter().find(|r| r.icon == "doc").unwrap();
    assert_eq!(report.lead.as_deref(), Some("terraform-manager wrote "));
}

/// A stopped worker has nothing beside its name, whatever its name last said.
#[test]
fn a_stopped_worker_shows_no_status() {
    let mut s = busy_names();
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .iter_mut()
        .find(|b| b.id == "demo-worker-triage")
        .unwrap()
        .runtime
        .runtime_state = Some("stopped".into());
    let m = super::home::model(&s, 1100.0, false);
    let triage = m.managers[0].workers.iter().find(|w| w.key.id == "demo-worker-triage").unwrap();
    assert_eq!(triage.doing, None);
}

/// Rows sort by the name shown: a spinner in front doesn't move a box below *Z*.
#[test]
fn a_spinner_does_not_move_a_box_in_the_list() {
    let mut s = busy_names();
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .iter_mut()
        .find(|b| b.id == "demo-worker-triage")
        .unwrap()
        .display_name = "\u{280B} Add labels: Running tests".into();
    let tree = crate::features::managers::derive(s.scoped_hosts());
    let workers: Vec<&str> = tree.managers[0].workers.iter().map(|w| w.b.id.as_str()).collect();
    assert_eq!(workers, ["demo-worker-triage", "demo-worker-reviews"], "Add labels before Nudge reviews");
}
