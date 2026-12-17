use super::*;
use crate::client::{DemoClient, Operation, Request};
use crate::features::details::DetailsMsg;
use crate::model::{Exec, ExecList, Lifecycle};
use rune::TextEdit;
use std::sync::Arc;

mod box_filters;
mod boxes;
mod connect;
mod creates;
mod fallback;
mod files;
mod lists;
mod shell_selection;
mod task_rail;
mod task_rail_panes;
mod terminals;

pub(super) fn demo_host(id: &str, name: &str) -> Host {
    Host::new(id, name, "demo://", true, Arc::new(DemoClient::new(false)))
}

pub(super) fn connected(hosts: Vec<Host>, prefs: Prefs) -> State {
    let mut s = State::new(hosts, prefs);
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    s
}

pub(super) fn demo() -> State {
    connected(vec![demo_host("local", "This Computer")], Prefs::default())
}

pub(super) fn r(id: &str) -> BoxRef {
    BoxRef::new("local", id)
}

pub(super) fn files_demo() -> State {
    let mut s = demo();
    s.select(r("demo-ui"));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.toggle_files();
    s.load_files("/workspace/discobox".into());
    s.tick(0.0);
    assert!(s.files.loaded);
    s
}

pub(super) fn live_terminal_fixture() -> State {
    live_terminal_fixture_with_prefs(Prefs::default()).0
}

pub(super) fn live_terminal_fixture_with_prefs(
    prefs: Prefs,
) -> (State, Arc<crate::features::terminals::TerminalFixture>) {
    let client = Arc::new(crate::features::terminals::TerminalFixture::new());
    let host = Host::new("local", "Fixture", "fixture", true, client.clone());
    let mut s = State::new(vec![host], prefs);
    // Inline jobs perform fixture reads and never poll the websocket worker.
    s.terminals.set_live(true);
    s.jobs.set_inline(true);
    s.connect_all();
    settle_terminal(&mut s);
    (s, client)
}

pub(super) fn settle_terminal(s: &mut State) {
    for _ in 0..4 {
        s.tick(1.0);
    }
}

/// Ticks until `done` holds, for a background job still on its thread when the test switched
/// back to inline jobs: `settle_terminal`'s fixed ticks never wait for one, so a slow runner
/// could leave it unanswered. Fails after 30 seconds rather than hanging.
pub(super) fn tick_until(s: &mut State, what: &str, done: impl Fn(&State) -> bool) {
    let start = std::time::Instant::now();
    while !done(s) {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "timed out waiting for {what}");
        s.tick(1.0);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
mod project_change;
mod stale_reads;
