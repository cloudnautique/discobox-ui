//! Rule 2 of docs/design/act5/SPEC.md: the feed folds into one row per box, with its outcome.

use super::{FeedEntry, FeedKind, FeedOutcome, Known, fold};

fn state(at: f64, id: &str, title: &str, s: &str) -> FeedEntry {
    FeedEntry::new(at, "h", Some(id.into()), FeedKind::State(s.into()), title)
}

fn entry(at: f64, id: &str, title: &str, kind: FeedKind) -> FeedEntry {
    FeedEntry::new(at, "h", Some(id.into()), kind, title)
}

/// Newest first, as the feed keeps them.
fn newest_first(mut v: Vec<FeedEntry>) -> Vec<FeedEntry> {
    v.sort_by(|a, b| b.at.total_cmp(&a.at));
    v
}

fn codex(_: &str, id: &str) -> Option<Known> {
    (id != "gone").then(|| Known { name: id.to_owned(), agent: Some("Codex".into()) })
}

#[test]
fn a_box_that_only_started_and_stopped_has_no_row_and_is_counted_in_the_roll_up() {
    let feed = newest_first(vec![
        entry(1.0, "a", "Quiet", FeedKind::Created),
        state(2.0, "a", "Quiet", "stopping"),
        state(3.0, "a", "Quiet", "stopped"),
        state(4.0, "a", "Quiet", "starting"),
        state(5.0, "a", "Quiet", "idle"),
    ]);
    let rows = fold(&feed, &codex);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, FeedOutcome::Rollup(1));
    assert_eq!(rows[0].at, 5.0, "dated by its newest entry");
}

#[test]
fn done_then_archived_is_one_finished_row_that_says_so() {
    let feed = newest_first(vec![
        state(1.0, "v", "Verify review 5", "working"),
        state(2.0, "v", "Verify review 5", "done"),
        entry(3.0, "v", "Verify review 5", FeedKind::Archived),
    ]);
    let rows = fold(&feed, &codex);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, FeedOutcome::Finished);
    assert_eq!(rows[0].sub.as_deref(), Some("by Codex, then archived"));
    assert_eq!(rows[0].at, 2.0, "dated by the entry that gave the outcome");
}

#[test]
fn the_same_box_under_three_titles_is_one_row_named_by_the_newest() {
    let feed = newest_first(vec![
        state(1.0, "b", "Review PR", "working"),
        state(2.0, "b", "Review PR: Running tests", "idle"),
        state(3.0, "b", "Review PR: 3 monitors still running", "working"),
    ]);
    let rows = fold(&feed, &codex);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].name, "Review PR: 3 monitors still running");
    assert_eq!(rows[0].outcome, FeedOutcome::Working);
}

#[test]
fn the_first_outcome_that_applies_wins() {
    // Latest state first: failed, waiting, working; then done at any point; then deleted.
    let feed = newest_first(vec![
        state(1.0, "f", "F", "done"),
        state(2.0, "f", "F", "failed"),
        state(1.0, "w", "W", "done"),
        state(2.0, "w", "W", "waiting"),
        state(1.0, "d", "D", "working"),
        state(2.0, "d", "D", "done"),
        state(3.0, "d", "D", "stopped"),
        entry(1.0, "gone", "G", FeedKind::Created),
        entry(2.0, "gone", "G", FeedKind::Deleted),
    ]);
    let rows = fold(&feed, &codex);
    let of = |name: &str| rows.iter().find(|r| r.name == name).unwrap().outcome;
    assert_eq!(of("F"), FeedOutcome::Failed);
    assert_eq!(of("W"), FeedOutcome::Waiting);
    assert_eq!(of("D"), FeedOutcome::Finished);
    assert_eq!(of("G"), FeedOutcome::Deleted);
    assert!(rows.iter().find(|r| r.name == "G").unwrap().sub.is_none());
}

#[test]
fn reports_group_by_manager_and_count_the_earlier_ones() {
    let feed = newest_first(vec![
        entry(1.0, "m", "Hourly, 19:27", FeedKind::Report),
        entry(2.0, "m", "Hourly, 20:27", FeedKind::Report),
        state(3.0, "m", "web-manager", "working"),
    ]);
    let rows = fold(&feed, &codex);
    assert_eq!(rows.len(), 2, "a manager's state and its reports are rows of their own: {rows:?}");
    let report = rows.iter().find(|r| r.outcome == FeedOutcome::Report).unwrap();
    assert_eq!(report.name, "Hourly, 20:27");
    assert_eq!(report.manager.as_deref(), Some("m"));
    assert_eq!(report.sub.as_deref(), Some("and 1 earlier report"));
}

#[test]
fn rows_are_newest_first_with_the_roll_up_last() {
    let feed = newest_first(vec![
        state(10.0, "q", "Quiet", "stopped"),
        state(5.0, "a", "A", "done"),
        state(7.0, "b", "B", "working"),
    ]);
    let rows = fold(&feed, &codex);
    let names: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.outcome)).collect();
    assert_eq!(names, [("B", FeedOutcome::Working), ("A", FeedOutcome::Finished), ("", FeedOutcome::Rollup(1))]);
}

/// Deleted or archived while working or waiting: no longer *is working* or *is waiting for you*.
#[test]
fn a_box_gone_while_working_or_waiting_is_not_still_live() {
    let feed = newest_first(vec![
        state(1.0, "w", "Worker", "working"),
        entry(2.0, "w", "Worker", FeedKind::Deleted),
        state(1.0, "q", "Asker", "waiting"),
        entry(2.0, "q", "Asker", FeedKind::Archived),
        state(1.0, "f", "Breaker", "failed"),
        entry(2.0, "f", "Breaker", FeedKind::Archived),
    ]);
    let rows = fold(&feed, &codex);
    let of = |name: &str| rows.iter().find(|r| r.name == name).map(|r| r.outcome);
    assert_eq!(of("Worker"), Some(FeedOutcome::Deleted));
    assert_eq!(of("Asker"), None, "archived with nothing to report: {rows:?}");
    assert_eq!(rows.last().map(|r| r.outcome), Some(FeedOutcome::Rollup(1)));
    assert_eq!(of("Breaker"), Some(FeedOutcome::Failed), "a failure is still news");
    // Working again after a restore is live again.
    let restored = newest_first(vec![
        state(1.0, "w", "Worker", "working"),
        entry(2.0, "w", "Worker", FeedKind::Archived),
        state(3.0, "w", "Worker", "working"),
    ]);
    assert_eq!(fold(&restored, &codex)[0].outcome, FeedOutcome::Working);
}

/// *then archived* only while the box stays archived: a state change after it is a restore.
#[test]
fn then_archived_goes_once_the_box_is_restored() {
    let feed = newest_first(vec![
        state(1.0, "v", "Verify", "done"),
        entry(2.0, "v", "Verify", FeedKind::Archived),
        state(3.0, "v", "Verify", "stopped"),
    ]);
    let rows = fold(&feed, &codex);
    assert_eq!(rows[0].outcome, FeedOutcome::Finished);
    assert_eq!(rows[0].sub.as_deref(), Some("by Codex"));
}

/// A manager that wrote a report and went idle is its report's row, not also an *other box*.
#[test]
fn a_manager_with_a_report_is_not_counted_again_in_the_roll_up() {
    let feed = newest_first(vec![entry(1.0, "m", "Hourly", FeedKind::Report), state(2.0, "m", "web-manager", "idle")]);
    let rows = fold(&feed, &codex);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].outcome, FeedOutcome::Report);
}
