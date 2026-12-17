//! What one build of the sidebar's model costs, by count: each thing every row needs is worked
//! out once per build, and nothing looks a box up again to ask what it allows.

use super::*;
use crate::features::boxes::LOOKUPS;
use crate::features::managers::{DERIVED, ORDERED};
use crate::features::sidebar::LISTED;
use crate::prefs::Grouping;
use crate::scenes::fixtures::multiply_boxes;
use crate::ui::psycho::shell;

/// How often a build did each thing.
#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    /// Listings (searched, filtered and grouped).
    listed: usize,
    /// Manager trees.
    derived: usize,
    /// Passes over every manager to place one by when it was made.
    ordered: usize,
    /// Box lookups to ask what a box allows.
    lookups: usize,
}

fn counts(f: impl FnOnce()) -> Counts {
    let now =
        || Counts { listed: LISTED.get(), derived: DERIVED.get(), ordered: ORDERED.get(), lookups: LOOKUPS.get() };
    let before = now();
    f();
    let after = now();
    Counts {
        listed: after.listed - before.listed,
        derived: after.derived - before.derived,
        ordered: after.ordered - before.ordered,
        lookups: after.lookups - before.lookups,
    }
}

/// The demo, its boxes copied until it lists about `n`, with one box in twenty archived (never a
/// manager) so the Archived section has rows too.
pub(super) fn demo_with(n: usize) -> State {
    let mut s = shell();
    multiply_boxes(&mut s, n);
    for h in s.hosts.iter_mut() {
        let plain = h.boxes_mut().iter_mut().filter(|b| !crate::features::managers::is_manager(b));
        for b in plain.step_by(20) {
            b.runtime.state = "archived".into();
            b.runtime.display_state = None;
            b.runtime.state_changed_at = Some("2026-12-17T00:00:00Z".into());
        }
    }
    s
}

fn rows(m: &shell::ShellSidebarModel) -> usize {
    m.managers.iter().map(|m| 1 + m.workers.len()).sum::<usize>()
        + m.boxes.len()
        + m.groups.iter().map(|g| g.count as usize).sum::<usize>()
        + m.archived.rows.len()
}

#[test]
fn one_sidebar_build_at_200_boxes_works_out_each_thing_once() {
    let s = demo_with(200);
    let mut model = None;
    let c = counts(|| model = Some(shell::model(&s, false)));
    let model = model.unwrap();
    assert!(rows(&model) >= 190, "about 200 rows: {}", rows(&model));
    assert!(!model.managers.is_empty() && !model.archived.rows.is_empty(), "managers and archived boxes too");
    // The manager order is asked for only by a manager without a hue tag, as the demo's are.
    assert_eq!(c, Counts { listed: 1, derived: 1, ordered: 1, lookups: 0 });
}

/// Ticks in the Archived section and picks in the list ask only about the boxes ticked or
/// picked, and still list once.
#[test]
fn ticks_and_picks_ask_about_those_boxes_only() {
    let mut s = demo_with(200);
    let archived: Vec<BoxRef> =
        s.sidebar_listing().archived.iter().take(3).map(|(h, b)| BoxRef::new(h.id(), &b.id)).collect();
    assert_eq!(archived.len(), 3);
    s.boxes.set_picks(archived.clone());
    let c = counts(|| drop(shell::model(&s, false)));
    assert_eq!((c.listed, c.derived, c.ordered), (1, 1, 1));
    assert!(c.lookups <= archived.len(), "a lookup for each tick at most: {c:?}");

    let picked: Vec<BoxRef> = s.sidebar_listing().drawn().into_iter().take(4).collect();
    s.selection.set_picks(picked.clone());
    let c = counts(|| assert!(shell::model(&s, false).bulk.is_some()));
    // The bulk bar asks what the drawn picks allow, against a listing of its own.
    assert_eq!((c.derived, c.ordered), (2, 1), "{c:?}");
    assert!(c.lookups <= archived.len() + picked.len() * crate::features::boxes::Action::BULK.len(), "{c:?}");
}

/// Every grouping builds its rows the same way: one listing, and no lookups.
#[test]
fn every_grouping_lists_once() {
    for grouping in [Grouping::Repository, Grouping::Harness, Grouping::State, Grouping::None, Grouping::Parent] {
        let mut s = demo_with(200);
        s.set_grouping(grouping, None);
        let c = counts(|| drop(shell::model(&s, false)));
        assert_eq!((c.listed, c.lookups), (1, 0), "{grouping:?}: {c:?}");
        assert!(c.derived <= 1 && c.ordered <= 1, "{grouping:?}: {c:?}");
    }
}

/// How long a build of the sidebar's model takes at 50, 200 and 1,000 boxes. A measurement,
/// not a check: `cargo test --release sidebar_build_times -- --ignored --nocapture`.
#[test]
#[ignore]
fn sidebar_build_times() {
    for n in [8, 50, 200, 1000] {
        let s = demo_with(n);
        let model = shell::model(&s, false);
        let c = counts(|| drop(shell::model(&s, false)));
        let mut times: Vec<f64> = (0..41)
            .map(|_| {
                let at = std::time::Instant::now();
                std::hint::black_box(shell::model(&s, false));
                at.elapsed().as_secs_f64() * 1e6
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!(
            "sidebar build: {n:>5} boxes, {:>5} rows: median {:>8.0} µs, min {:>8.0} µs; {c:?}",
            rows(&model),
            times[times.len() / 2],
            times[0]
        );
    }
}

/// Writes the sidebar's model for the demo in several states to `$SIDEBAR_MODEL_DUMP`, to compare
/// two builds of the app: `cargo test sidebar_model_dump -- --ignored`.
#[test]
#[ignore]
fn sidebar_model_dump() {
    let Ok(path) = std::env::var("SIDEBAR_MODEL_DUMP") else { return };
    let mut out = Vec::new();
    for n in [0, 200] {
        let mut s = demo_with(n);
        out.push((format!("{n} plain"), shell::model(&s, false)));
        let archived: Vec<BoxRef> =
            s.sidebar_listing().archived.iter().take(2).map(|(h, b)| BoxRef::new(h.id(), &b.id)).collect();
        s.boxes.set_picks(archived);
        s.toggle_archived();
        let picked: Vec<BoxRef> = s.sidebar_listing().drawn().into_iter().take(3).collect();
        s.selection.set_picks(picked);
        out.push((format!("{n} ticked"), shell::model(&s, true)));
        for grouping in [Grouping::Repository, Grouping::Harness, Grouping::State, Grouping::None] {
            s.set_grouping(grouping, None);
            out.push((format!("{n} {grouping:?}"), shell::model(&s, false)));
        }
        s.set_grouping(Grouping::Parent, None);
        s.sidebar.search_mut().replace_text("triage");
        out.push((format!("{n} searched"), shell::model(&s, false)));
    }
    let text: Vec<String> =
        out.iter().map(|(name, m)| format!("== {name}\n{}", serde_json::to_string_pretty(m).unwrap())).collect();
    std::fs::write(path, text.join("\n")).unwrap();
}
