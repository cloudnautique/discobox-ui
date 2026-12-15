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
