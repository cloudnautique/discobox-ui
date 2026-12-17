//! The steps that get a demo window to a known state, shared by the scenes and the tests.
//!
//! A step says what it simulates and leaves jobs inline; the scene or test picks the mode it ends
//! in. Each starts from the state the one before it left, on a fixed clock, so a scene and a test
//! that name the same step see the same thing.

use super::managers_scene;
use crate::app::{Host, State};
use crate::client::DemoClient;
use crate::features::onboarding::Step;
use crate::prefs::{ConnectionProfile, Prefs};
use std::sync::Arc;

/// `ticks` ticks with the clock held at `at`: each applies what the one before it asked for.
pub(crate) fn hold(s: &mut State, at: f64, ticks: u32) {
    for _ in 0..ticks {
        s.tick(at);
    }
}

/// `count` ticks, `step` seconds apart, the first at `start`.
pub(crate) fn advance(s: &mut State, start: f64, step: f64, count: u32) {
    for t in 0..count {
        s.tick(start + f64::from(t) * step);
    }
}

/// Copies the boxes of every computer until each lists about `n`, for the tests that measure how
/// a build grows with the inventory. Copy `k` of a box has the id and name `<original>-k`, and
/// its parent is copy `k` of the original's parent, so each copy is a whole demo of its own
/// (managers, workers and archived boxes in the same proportions).
#[cfg(test)]
pub(crate) fn multiply_boxes(s: &mut State, n: usize) {
    for h in s.hosts.iter_mut() {
        let original = h.boxes_mut().clone();
        if original.is_empty() {
            continue;
        }
        let mut k = 2;
        while h.boxes_mut().len() + original.len() <= n.max(original.len()) {
            for b in &original {
                let mut copy = b.clone();
                copy.id = format!("{}-{k}", b.id);
                copy.parent_sandbox_id = b.parent_sandbox_id.as_ref().map(|p| format!("{p}-{k}"));
                if !b.display_name.is_empty() {
                    copy.display_name = format!("{}-{k}", b.display_name);
                }
                h.boxes_mut().push(copy);
            }
            k += 1;
        }
    }
}

/// Connects every computer with jobs inline, then ticks at zero. Four ticks list the boxes; eight
/// also read harnesses and approvals.
pub(crate) fn connect_demo(s: &mut State, ticks: u32) {
    s.jobs.set_inline(true);
    s.connect_all();
    hold(s, 0.0, ticks);
}

/// Adds a connected Lab that has no managers.
pub(crate) fn connect_lab(s: &mut State, ticks: u32) {
    let client = Arc::new(DemoClient::new(false).without_managers());
    s.hosts.add(Host::new("lab", "Lab", "demo://lab", true, client));
    s.jobs.set_inline(true);
    s.connect_all();
    hold(s, 1.0, ticks);
}

/// The demo and a saved, disconnected Lab.
pub(crate) fn demo_and_saved_lab() -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.hosts.add(Host::new("lab", "Lab", "discobox://d1-lab", false, Arc::new(DemoClient::new(false))));
    s.prefs.saved_connections =
        vec![ConnectionProfile { name: "Lab".into(), endpoint: "discobox://d1-lab".into(), ..Default::default() }];
    s.jobs.set_inline(true);
    s.connect_all();
    s.disconnect("lab");
    hold(&mut s, 0.0, 4);
    s
}

/// What the main window sends Settings from [`demo_and_saved_lab`], read again at `clock`.
pub(crate) fn lab_snapshot(clock: f64) -> crate::settings::Snapshot {
    let mut s = demo_and_saved_lab();
    hold(&mut s, clock, 2);
    s.settings_snapshot()
}

/// Runs the demo harness's check on `host` to its end.
pub(crate) fn check_harness(s: &mut State, host: &str) {
    s.run_harness_check(host, "demo-harness");
    advance(s, 10.0, 1.0, 30);
}

/// Starts the Getting started box, as far as its request for GitHub.
pub(crate) fn start_getting_started(s: &mut State) {
    s.start_onboarding();
    advance(s, 60.0, 5.0, 8);
}

/// The managers shell with a checked harness and the Getting started box asking for GitHub.
pub(crate) fn getting_started(s: &mut State) {
    managers_scene(s, None);
    s.jobs.set_inline(true);
    s.open_onboarding(Step::Harness);
    check_harness(s, "demo");
    start_getting_started(s);
}

/// [`getting_started`], its request approved and its manager proposed.
pub(crate) fn proposal_ready(s: &mut State) {
    getting_started(s);
    let key = s.approvals.rows().find(|r| r.key.id == "demo-onboarding-read").map(|r| r.key.clone());
    if let Some(key) = key {
        // Reviewed on the Needs you page, then back to the step it was asked from.
        let step = s.shell.page();
        s.review_approval_row(key);
        advance(s, 120.0, 5.0, 6);
        s.answer_approval(false);
        s.close_approvals();
        s.shell.set_page(step);
    }
    advance(s, 160.0, 6.0, 12);
}
