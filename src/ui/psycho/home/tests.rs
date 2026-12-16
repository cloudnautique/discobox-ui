use super::*;
use crate::features::home::FeedEntry;
fn text(runs: &[BriefingRun]) -> String {
    runs.iter().map(|r| r.text.as_str()).collect()
}

#[test]
fn the_greeting_follows_the_hour() {
    assert_eq!(greeting(0), "Good morning.");
    assert_eq!(greeting(11), "Good morning.");
    assert_eq!(greeting(12), "Good afternoon.");
    assert_eq!(greeting(17), "Good afternoon.");
    assert_eq!(greeting(18), "Good evening.");
}

#[test]
fn the_briefing_says_what_was_done_and_what_waits() {
    let b = briefing("ready", "terraform-manager", 2, 1, 0);
    assert_eq!(text(&b), "terraform-manager finished 2 tasks and wrote 1 report. Nothing needs you.");
    assert!(b[0].strong && b[0].text == "terraform-manager");
    let b = briefing("ready", "Your managers", 1, 0, 1);
    assert_eq!(text(&b), "Your managers finished 1 task. One thing is waiting on you.");
    let b = briefing("ready", "m", 0, 2, 3);
    assert_eq!(text(&b), "m wrote 2 reports. 3 things are waiting on you.");
}

#[test]
fn a_quiet_day_is_all_quiet() {
    assert_eq!(text(&briefing("ready", "m", 0, 0, 0)), "All quiet since yesterday.");
    assert_eq!(text(&briefing("ready", "m", 0, 0, 2)), "All quiet since yesterday. 2 things are waiting on you.");
}

#[test]
fn first_run_and_no_harness_have_their_own_lines() {
    assert_eq!(text(&briefing("firstRun", "", 0, 0, 0)), "Let\u{2019}s set up your first manager.");
    assert!(text(&briefing("noHarness", "", 0, 0, 1)).starts_with("A harness needs setting up"));
    assert!(briefing("loading", "", 0, 0, 0).is_empty());
}

fn at(hours_ago: f64, host: &str, box_id: &str) -> FeedEntry {
    FeedEntry::new(
        100_000.0 - hours_ago * 3_600.0,
        host,
        Some(box_id.into()),
        crate::features::home::FeedKind::Created,
        box_id,
    )
}

#[test]
fn the_bars_count_a_managers_own_and_its_workers_events_by_hour() {
    let feed = vec![
        at(0.1, "h", "m"),
        at(0.5, "h", "w"),
        at(0.9, "h", "w"),
        at(2.5, "h", "m"),
        at(23.5, "h", "w"),
        at(30.0, "h", "w"),
        at(0.2, "h", "other"),
        at(0.2, "elsewhere", "m"),
    ];
    let (bars, total) = activity_bars(&feed, "h", &["m", "w"], 100_000.0);
    assert_eq!(bars.len(), 24);
    assert_eq!(total, 5, "older than a day, another task or another computer don't count");
    assert_eq!(bars[23], 100, "the busiest hour is the last one");
    assert_eq!(bars[21], 33);
    assert_eq!(bars[0], 33);
    assert_eq!(bars[10], 0);
}

#[test]
fn no_events_is_a_flat_chart() {
    let (bars, total) = activity_bars(&[], "h", &["m"], 0.0);
    assert!(bars.iter().all(|b| *b == 0) && total == 0);
}
