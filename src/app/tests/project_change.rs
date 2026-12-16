use super::*;

/// cx2:t93. A reconnect that resolves to another project must not leave the old project's boxes
/// listed (and actionable) until the new inventory arrives.
#[test]
fn a_reconnect_to_another_project_starts_with_no_boxes() {
    let mut s = demo();
    assert!(!s.host("local").unwrap().boxes().is_empty());
    s.connect("local");
    let generation = s.host("local").unwrap().generation();
    s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Project(Ok("another-project".into()))), 1.0);
    let h = s.host("local").unwrap();
    assert!(h.boxes().is_empty(), "the old project's tasks are gone");
    assert!(!h.loaded(), "and nothing is loaded until the new listing");
    assert_eq!(h.project_id(), Some("another-project"));
}

/// The same project keeps what it had, so a plain reconnect doesn't blank the window.
#[test]
fn a_reconnect_to_the_same_project_keeps_its_boxes() {
    let mut s = demo();
    let project = s.host("local").unwrap().project_id().unwrap().to_owned();
    let before = s.host("local").unwrap().boxes().len();
    s.connect("local");
    let generation = s.host("local").unwrap().generation();
    s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Project(Ok(project))), 1.0);
    assert_eq!(s.host("local").unwrap().boxes().len(), before);
}

/// cx2:t94. A read is never started on a connection that isn't up: a retained project is the
/// last connection's.
#[test]
fn no_read_starts_while_disconnected_or_connecting() {
    let mut s = demo();
    s.disconnect("local");
    s.read_inventory("local", true);
    assert_eq!(s.hosts[0].reads().in_flight, 0);
    assert!(!s.host("local").unwrap().connection().is_connected());
    s.refresh();
    assert_eq!(s.hosts[0].reads().in_flight, 0, "a late refresh doesn't reconnect it");
    assert!(!s.host("local").unwrap().connection().is_connected());
    s.connect("local");
    s.read_inventory("local", true);
    assert_eq!(s.hosts[0].reads().in_flight, 0, "connecting: the project isn't resolved yet");
}

/// cc3:F5. The selection, the picks and what the details follow are the old project's box ids.
#[test]
fn a_project_change_clears_the_selection_picks_and_details_of_that_computer() {
    let mut s = demo();
    let ids: Vec<String> = s.host("local").unwrap().boxes().iter().map(|b| b.id.clone()).collect();
    assert!(ids.len() >= 2);
    s.select(BoxRef::new("local", &ids[0]));
    s.tick_details(1.0, false);
    assert!(s.details.current().is_some(), "following the selection");
    s.click_box_row(BoxRef::new("local", &ids[1]), rune::Mods { shift: true, ..Default::default() });
    assert!(!s.selection.picks().is_empty());
    s.connect("local");
    let generation = s.host("local").unwrap().generation();
    s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Project(Ok("another-project".into()))), 2.0);
    assert!(s.selection.selected().is_none(), "no old task stays selected");
    assert!(s.selection.picks().iter().all(|b| b.host != "local"), "nor picked");
    assert!(s.details.current().is_none(), "nor followed");
}

/// cx4:t9. B lists a box with the same id as one the person had open in A: it is not restored.
#[test]
fn a_box_with_the_same_id_in_the_new_project_is_not_the_old_selection() {
    let mut s = demo();
    let boxes = s.host("local").unwrap().boxes().to_vec();
    let picked = boxes[1].id.clone();
    s.select(BoxRef::new("local", &picked));
    assert_eq!(s.prefs.last_box.get("local"), Some(&picked));
    s.connect("local");
    let generation = s.host("local").unwrap().generation();
    s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Project(Ok("another-project".into()))), 2.0);
    assert_eq!(s.prefs.last_box.get("local"), None, "its last task was the old project's");
    s.apply(Msg::Host(Scope::new("local", generation), HostMsg::Boxes(Ok(boxes))), 3.0);
    assert_ne!(s.selection.selected().map(|b| b.id.clone()), Some(picked), "not restored by id");
}
