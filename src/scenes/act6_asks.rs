//! The asks lane's `--snap` scenes (Act 6, SPEC §8): each one it adds, light and dark, goes here.

use super::*;
use crate::ledger::Purpose;

pub(super) const SCENES: Scenes<State> =
    &[("needs-you-managers", |s| needs_you_scene(s, false)), ("needs-you-answered", |s| needs_you_scene(s, true))];

/// The demo with terraform-manager's and web-manager's tasks asking (`DemoClient::with_asks`),
/// both managers made on this desktop.
pub(crate) fn needs_you_demo(s: &mut State) {
    demo_scene(s);
    let client = Arc::new(DemoClient::new(false).with_asks());
    s.hosts.replace(vec![Host::new("demo", "Demo computer", "demo://", true, client)]);
    connect_demo(s, 4);
    let server = s.hosts[0].server_key();
    for id in ["demo-manager", "demo-web-manager"] {
        s.ledger.record(&server, id, Purpose::Manager);
    }
    s.jobs.set_inline(false);
}

/// The Needs you page on its first request; `answered`, after it was approved in its sheet.
pub(crate) fn needs_you_scene(s: &mut State, answered: bool) {
    needs_you_demo(s);
    s.jobs.set_inline(true);
    s.open_needs_you();
    hold(s, 0.0, 2);
    if answered && let Some(key) = s.needs_you.selected().cloned() {
        approve_in_sheet(s, key);
    }
    s.jobs.set_inline(false);
}

/// *Review* on `key`, the demo's token picked (the demo's review offers only that one), *Approve*,
/// and the sheet closed: the page is left to say what happened.
pub(crate) fn approve_in_sheet(s: &mut State, key: crate::features::approvals::Key) {
    s.review_approval_row(key);
    hold(s, 0.0, 2);
    s.approvals.edit(crate::features::approvals::ReviewEdit::PickSecret("demo-token".into()));
    s.answer_approval(false);
    hold(s, 0.0, 4);
    s.close_approvals();
}

/// A second computer, `Lab`, with the same managers and asks, terraform-manager made here.
pub(crate) fn add_asks_lab(s: &mut State) {
    let client = Arc::new(DemoClient::new(false).with_asks());
    s.hosts.add(Host::new("lab", "Lab", "demo://lab", true, client));
    s.jobs.set_inline(true);
    s.connect("lab");
    hold(s, 0.0, 6);
    let server = s.host("lab").expect("the lab").server_key();
    s.ledger.record(&server, "demo-manager", Purpose::Manager);
    s.jobs.set_inline(false);
}
