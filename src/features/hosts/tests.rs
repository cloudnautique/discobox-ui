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
