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
    assert!(h.boxes().is_empty(), "the old project's boxes are gone");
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
