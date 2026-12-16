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
            push(&id, &format!("Scratch box {i} went to {state}"), 120.0 - f64::from(i) * 9.0 - k as f64 * 2.0);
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
