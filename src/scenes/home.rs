//! Act 5 scenes of Home (docs/design/act5/SPEC.md, boards 15–17).

use super::*;
use crate::app::State;

/// Home on a busy day (Act 5, board 15): a long feed that folds into a handful of outcomes, with a
/// box that ran, finished and was archived, two reports, and boxes that only started and stopped.
pub(super) fn busy(s: &mut State) {
    home_scene(s);
    let now = activity::now();
    let mut push =
        |id: &str, text: &str, ago_min: f64| s.push_home_feed_box_for_test("demo", id, text, now - ago_min * 60.0);
    for (mins, state) in [(70.0, "starting"), (66.0, "working"), (40.0, "idle"), (35.0, "done")] {
        push("demo-worker-reviews", &format!("Nudge reviews over 7 days went to {state}"), mins);
    }
    push("demo-worker-reviews", "Nudge reviews over 7 days archived", 30.0);
    push("demo-manager", "Report: Hourly, 19:27\u{2013}20:30", 65.0);
    push("demo-manager", "Report: Hourly, 20:27\u{2013}21:30", 5.0);
    // Seven boxes that only started and stopped, over the last two hours.
    for i in 0..7 {
        let id = format!("busy-quiet-{i}");
        for (k, state) in ["starting", "idle", "stopping", "stopped"].iter().enumerate() {
            push(&id, &format!("Scratch task {i} went to {state}"), 120.0 - f64::from(i) * 9.0 - k as f64 * 2.0);
        }
    }
    // Finished boxes, newest last, so the feed has more than six rows.
    for (i, name) in ["Trial funnel stats", "Verify review 4", "Bump lint rules", "Check flaky retry", "Tidy README"]
        .iter()
        .enumerate()
    {
        let id = format!("busy-done-{i}");
        push(&id, &format!("{name} went to working"), 100.0 - i as f64 * 8.0);
        push(&id, &format!("{name} went to done"), 60.0 - i as f64 * 8.0);
    }
}

/// Adds managers cloned from the demo's: `(id, name, stopped, worker)`, each worker a running copy
/// of the demo's triage worker.
fn add_managers(s: &mut State, managers: &[(&str, &str, bool, Option<&str>)]) {
    let Some(mut h) = s.edit_host_inventory("demo") else { return };
    let Some(manager) = h.boxes().iter().find(|b| b.id == "demo-manager").cloned() else { return };
    let Some(worker) = h.boxes().iter().find(|b| b.id == "demo-worker-triage").cloned() else { return };
    for (id, name, stopped, job) in managers {
        let mut m = manager.clone();
        m.id = (*id).to_owned();
        m.display_name = (*name).to_owned();
        if *stopped {
            m.runtime.runtime_state = Some("stopped".into());
        }
        h.boxes_mut().push(m);
        if let Some(job) = job {
            let mut w = worker.clone();
            w.id = format!("{id}-worker");
            w.display_name = (*job).to_owned();
            w.parent_sandbox_id = Some((*id).to_owned());
            h.boxes_mut().push(w);
        }
    }
}

/// Leaves one thing waiting, as the boards do: the managers are recognised and no box is in
/// error, so the managers, feed and computers fit the 850 px snap.
fn one_thing_waiting(s: &mut State) {
    let ids: Vec<(String, String)> = s
        .scoped_hosts()
        .flat_map(|h| {
            h.boxes()
                .iter()
                .filter(|b| crate::features::managers::is_manager(b))
                .map(|b| (h.id().to_owned(), b.id.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    s.recognise_managers(ids);
    for host in ["demo", "lab"] {
        if let Some(mut h) = s.edit_host_inventory(host) {
            h.boxes_mut().retain(|b| !b.needs_attention());
        }
    }
}

/// Home on a wide window (Act 5, board 16): the sidebar hidden so Home has the whole 1320, two
/// managers with something going on as cards two across, three quiet ones as lines, and the right
/// column 400 wide.
pub(super) fn wide(s: &mut State) {
    busy(s);
    add_managers(
        s,
        &[
            ("snap-web", "web-manager", false, Some("Build the new shell")),
            ("snap-docs", "docs-manager", false, None),
            ("snap-release", "release-manager", true, None),
            ("snap-qa", "qa-manager", false, None),
        ],
    );
    one_thing_waiting(s);
    s.prefs.sidebar_visible = false;
    // The first tick reads the added managers' folders; the second applies what they hold.
    s.jobs.set_inline(true);
    s.tick(1.0);
    s.tick(1.0);
    s.jobs.set_inline(false);
}

/// Home in one column (Act 5, board 17): the sidebar as wide as it goes, so Home is under 860;
/// managers, then the feed's three rows, then the computers.
pub(super) fn narrow(s: &mut State) {
    busy(s);
    add_managers(s, &[("snap-platform", "platform-manager", false, None)]);
    one_thing_waiting(s);
    s.set_shell_sidebar_width(Some(600.0), 1320.0, false);
    s.tick(1.0);
}
