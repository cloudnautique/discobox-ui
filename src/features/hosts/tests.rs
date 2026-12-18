use super::*;
use crate::model::Sandbox;

fn made(id: &str) -> Sandbox {
    Sandbox { id: id.into(), ..Sandbox::default() }
}

/// A box the server made is listed from now on: views built from the list see it (the revision
/// moves), and a read that was already under way, and doesn't list it, doesn't take it away.
#[test]
fn a_box_made_moves_the_revision_and_survives_a_read_already_in_flight() {
    let mut hosts = Hosts::new(vec![crate::hosts::demo()]);
    let generation = hosts.find("demo").unwrap().generation;
    let before = hosts.revision();
    hosts.find_mut("demo").unwrap().refreshing = true;
    hosts.box_made("demo", generation, made("sbx_new"));
    assert_ne!(hosts.revision(), before, "caches built from the list rebuild");
    let h = hosts.find("demo").unwrap();
    assert!(h.boxes.iter().any(|b| b.id == "sbx_new"));
    assert!(h.created_during_refresh.iter().any(|b| b.id == "sbx_new"), "the read in flight will keep it");
    // Listed already: nothing changes.
    let again = hosts.revision();
    hosts.box_made("demo", generation, made("sbx_new"));
    assert_eq!(hosts.revision(), again);
}

fn event(id: &str, program: &str) -> crate::client::events::BoxEvent {
    serde_json::from_value(serde_json::json!({"projectId":"demo","sandboxId":id,"name":"x","state":"ready",
        "displayState":"Running","runtimeState":"running","program":{"state":program}}))
    .unwrap()
}

fn deliver(s: &mut crate::app::State, update: crate::client::events::Update) {
    let generation = s.hosts.find("demo").unwrap().generation;
    let scope = crate::jobs::Scope::new("demo", generation);
    s.apply(crate::app::Msg::Host(scope, HostMsg::Events(update)), 1.0);
}

/// An event about one listed box remakes that box's row alone, and one that changes nothing moves
/// nothing: a computer with hundreds of boxes doesn't copy and compare all of them per event.
/// (Each in-place change is checked against a full rebuild in debug builds.)
#[test]
fn an_event_for_one_listed_box_changes_its_row_alone() {
    use crate::client::events::Update;
    let mut s = crate::app::State::new(vec![crate::hosts::demo()], crate::prefs::Prefs::default());
    crate::scenes::fixtures::connect_demo(&mut s, 4);
    let ids: Vec<String> = s.hosts.find("demo").unwrap().boxes.iter().map(|b| b.id.clone()).collect();
    deliver(&mut s, Update::Replace(ids.iter().map(|id| (id.clone(), event(id, "idle"))).collect()));
    assert!(s.hosts.find("demo").unwrap().rows_from_events);
    let before: Vec<Sandbox> = s.hosts.find("demo").unwrap().boxes.clone();

    let revision = s.hosts.revision();
    deliver(&mut s, Update::Upsert(Box::new(event(&ids[0], "working"))));
    let after = &s.hosts.find("demo").unwrap().boxes;
    assert_ne!(s.hosts.revision(), revision, "a changed row is a change");
    assert_eq!(after[0].project_program.as_ref().unwrap().state, "working");
    assert_eq!(after[1..], before[1..], "every other row is as it was");

    let revision = s.hosts.revision();
    deliver(&mut s, Update::Upsert(Box::new(event(&ids[0], "working"))));
    assert_eq!(s.hosts.revision(), revision, "the same event again changes nothing");

    // A box the listing doesn't know yet, and a list edited directly, take the full rebuild.
    deliver(&mut s, Update::Upsert(Box::new(event("sbx_new", "working"))));
    assert!(s.hosts.find("demo").unwrap().boxes.iter().any(|b| b.id == "sbx_new"));
    let generation = s.hosts.find("demo").unwrap().generation;
    s.hosts.box_made("demo", generation, made("sbx_made"));
    assert!(!s.hosts.find("demo").unwrap().rows_from_events);
    deliver(&mut s, Update::Upsert(Box::new(event(&ids[1], "working"))));
    let h = s.hosts.find("demo").unwrap();
    assert!(h.rows_from_events && h.boxes == h.events.rows());
}
