use super::*;
use crate::app::State;
use crate::prefs::Prefs;
use crate::resources::GIB;

fn sheet() -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.open_pool_resources("demo");
    s.tick(0.0);
    s
}

fn ids(s: &State) -> Vec<&str> {
    s.resource_boxes().into_iter().map(|b| b.id.as_str()).collect()
}

/// Answers the open sheet's inventory read with `pools` and the flat listing `boxes`.
fn read(s: &mut State, pools: Value, boxes: Value) {
    s.answer_pool_read(pools, boxes);
}

fn stopped(id: &str, pool: Value, disk: f64) -> Value {
    json!({
        "id": id, "displayName": id, "poolId": pool,
        "runtime": {"state": "ready", "runtimeState": "stopped",
            "resources": {"cpu": {"vcpus": 0.4}, "memory": {"currentBytes": GIB}, "storage": {"totalBytes": disk}}},
    })
}

#[test]
fn a_stopped_box_with_disk_usage_is_listed_with_idle_cpu_and_memory() {
    let s = sheet();
    let boxes = s.resource_boxes();
    let b = boxes.iter().find(|b| b.id == "demo-api").expect("the stopped task is listed");
    assert!(!b.is_running());
    assert_eq!(Sort::Disk.shown(b), "5.0 GiB");
    assert_eq!(Sort::Cpu.shown(b), "Idle");
    assert_eq!(Sort::Memory.shown(b), "Idle");
    // Sorting by disk ranks it by its disk like any running box.
    assert_eq!(ids(&s), ["demo-api", "demo-ui"]);
}

#[test]
fn every_stopped_box_on_the_pool_is_listed() {
    let mut s = sheet();
    let local = json!([{"id": "local", "name": "Development"}]);
    let running = json!({"id": "run", "displayName": "run", "poolId": "local",
        "runtime": {"state": "ready", "runtimeState": "running"}});
    let archived = json!({"id": "gone", "poolId": "local", "runtime": {"state": "archived"}});
    read(
        &mut s,
        local,
        json!([
            running,
            stopped("a", json!("local"), 3.0 * GIB),
            stopped("b", json!(""), 2.0 * GIB),
            stopped("c", Value::Null, GIB),
            archived
        ]),
    );
    // One pool: a box whose listing row carries no pool can only be on it. The demo's
    // inventory rows, which this listing left out, are listed as well.
    let mut listed = ids(&s);
    listed.sort_unstable();
    assert_eq!(listed, ["a", "b", "c", "demo-api", "demo-ui", "run"]);
    assert_eq!(s.unplaced_resource_boxes(), 0);
}

#[test]
fn with_several_pools_an_unplaced_box_is_counted_not_guessed() {
    let mut s = sheet();
    let pools = json!([{"id": "local", "name": "Development"}, {"id": "remote", "name": "Experiments"}]);
    read(
        &mut s,
        pools,
        json!([stopped("a", json!("local"), GIB), stopped("b", json!("remote"), GIB), stopped("c", json!(""), GIB)]),
    );
    let local = ids(&s);
    assert!(local.contains(&"a") && local.contains(&"demo-api") && !local.contains(&"b") && !local.contains(&"c"));
    assert_eq!(s.unplaced_resource_boxes(), 1);
}

#[test]
fn only_running_boxes_can_be_selected_and_stopped() {
    let mut s = sheet();
    s.toggle_resource_box("demo-api".into());
    assert!(s.pool_resources.as_ref().unwrap().selected.is_empty());
    s.review_pool_action(false);
    assert!(s.pool_resources.as_ref().unwrap().confirm.is_none());
    s.toggle_resource_box("demo-ui".into());
    s.review_pool_action(false);
    assert!(matches!(&s.pool_resources.as_ref().unwrap().confirm, Some(Confirm::Stop(ids)) if ids == &["demo-ui"]));
    s.pool_resources.as_mut().unwrap().confirm = None;
    // Clearing caches stops only the running boxes.
    s.review_pool_action(true);
    assert!(matches!(&s.pool_resources.as_ref().unwrap().confirm, Some(Confirm::Clear(ids)) if ids == &["demo-ui"]));
}

#[test]
fn every_box_of_a_crowded_pool_is_listed_with_its_lead() {
    let mut s = sheet();
    let (pools, boxes) = crowded_pool();
    read(&mut s, pools, boxes);
    let mut listed = ids(&s);
    // The demo's own inventory rows are on another pool; only the ten are listed.
    listed.retain(|id| !id.starts_with("demo"));
    assert_eq!(listed.len(), 10, "{listed:?}");
    // Sorted by disk: the unreported boxes come last, by title.
    assert_eq!(&listed[..3], ["onboarding", "foundation", "lead"]);
    let r = s.pool_resources.as_ref().unwrap();
    let child = s.resource_boxes().into_iter().find(|b| b.id == "llms").unwrap();
    assert_eq!(r.lead_title(child), Some("Improve obot.ai AI discoverability"));
}

/// cc2:H2: the reply of a connection that has since been replaced still unlocks the sheet.
#[test]
fn a_reply_after_a_reconnect_unlocks_the_sheet_instead_of_wedging_it() {
    let mut s = sheet();
    let target = s.pool_resources.as_ref().unwrap().target.clone();
    s.pool_resources.as_mut().unwrap().busy = true;
    s.pool_resources.as_mut().unwrap().clearing = true;
    *s.hosts[0].generation_mut() += 1;

    let reply = crate::app::Msg::PoolResources(target, Reply::Cache(Ok(Vec::new())));
    assert!(s.apply(reply, 0.0), "the dispatcher hands it to the sheet");
    let r = s.pool_resources.as_ref().unwrap();
    assert!(!r.busy && !r.clearing, "Back and the actions work again");
    assert!(r.error.as_deref().unwrap_or_default().contains("reconnected"));
}
