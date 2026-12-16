use super::*;
use crate::app::State;
use crate::model::Sandbox;

fn demo_with_inline_jobs() -> State {
    let mut s = State::new(vec![crate::hosts::demo()], crate::prefs::Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    for _ in 0..4 {
        s.tick(0.0);
    }
    s
}

fn boxes(json: &str) -> Vec<Sandbox> {
    serde_json::from_str(json).unwrap()
}

#[test]
fn the_feed_starts_empty_then_says_what_changed_between_listings() {
    let mut s = demo_with_inline_jobs();
    s.home = Home::default();
    s.observe_home_boxes("demo", 100.0);
    assert!(s.home.feed.is_empty(), "a first listing is only remembered");
    let mut h = s.edit_host_inventory("demo").unwrap();
    // One stops, one goes away, one is archived and one is new.
    let stop = h.boxes().iter().position(|b| b.id == "demo-ui").unwrap();
    h.boxes_mut()[stop].runtime.runtime_state = Some("stopped".into());
    h.boxes_mut().retain(|b| b.id != "demo-tests");
    let archive = h.boxes().iter().position(|b| b.id == "demo-worker-reviews").unwrap();
    h.boxes_mut()[archive].runtime.state = "archived".into();
    h.boxes_mut().extend(boxes(
        r#"[{"id":"fresh","displayName":"Fresh task","runtime":{"state":"ready","runtimeState":"running"}}]"#,
    ));
    s.observe_home_boxes("demo", 200.0);
    let texts: Vec<&str> = s.home.feed.iter().map(|e| e.text.as_str()).collect();
    assert!(texts.contains(&"Native macOS workspace went to stopped"), "{texts:?}");
    assert!(texts.contains(&"Investigate integration tests deleted"), "{texts:?}");
    assert!(texts.contains(&"Nudge reviews over 7 days archived"), "{texts:?}");
    assert!(texts.contains(&"Fresh task created"), "{texts:?}");
    // The boxes the app makes for a moment, to sign a harness in or check it, are not news.
    let mut h = s.edit_host_inventory("demo").unwrap();
    h.boxes_mut().extend(boxes(
        r#"[{"id":"si","displayName":"Sign in to X","meta":{"tags":{"signin":""}},"runtime":{"state":"ready","runtimeState":"running"}},
            {"id":"ck","displayName":"Check X","meta":{"tags":{"harness-check":""}},"runtime":{"state":"ready","runtimeState":"running"}}]"#,
    ));
    s.observe_home_boxes("demo", 250.0);
    let mut h = s.edit_host_inventory("demo").unwrap();
    h.boxes_mut().retain(|b| b.id != "si" && b.id != "ck");
    s.observe_home_boxes("demo", 260.0);
    assert!(s.home.feed.iter().all(|e| !e.text.contains(" X")), "{:?}", s.home.feed);
    assert!(s.home.feed.iter().all(|e| e.at == 200.0 && e.host == "demo"));
    // The same listing again adds nothing.
    let before = s.home.feed.len();
    s.observe_home_boxes("demo", 300.0);
    assert_eq!(s.home.feed.len(), before);
}

/// A box whose activity report goes stale is not a box that changed: the feed doesn't log
/// a move to or from `unavailable`, only the real change after it (compared with the last real state).
#[test]
fn a_stale_activity_report_does_not_flap_the_feed() {
    let mut s = demo_with_inline_jobs();
    s.home = Home::default();
    let mut h = s.edit_host_inventory("demo").unwrap();
    h.boxes_mut().retain(|b| b.id == "demo-manager");
    let reported = 1_767_225_600.0; // 2026-01-01T00:00:00Z
    h.boxes_mut()[0].runtime.state_reported_at = Some("2026-01-01T00:00:00Z".into());
    h.boxes_mut()[0].runtime.agent_status = Some(serde_json::json!(
        {"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"working"}}]}
    ));
    assert_eq!(agent_state(&s.host("demo").unwrap().boxes()[0], reported), "working");
    s.observe_home_boxes("demo", reported);
    // The report goes stale, then comes back.
    assert_eq!(super::feed::reported_state(&s.host("demo").unwrap().boxes()[0], reported + 3_600.0), "unavailable");
    s.observe_home_boxes("demo", reported + 3_600.0);
    s.observe_home_boxes("demo", reported + 1.0);
    assert!(s.home.feed.is_empty(), "no line for a stale report: {:?}", s.home.feed);
    // A real change still shows.
    s.edit_host_inventory("demo").unwrap().boxes_mut()[0].runtime.runtime_state = Some("stopped".into());
    s.observe_home_boxes("demo", reported + 2.0);
    assert_eq!(s.home.feed.front().map(|e| e.text.as_str()), Some("terraform-manager went to stopped"));
}

#[test]
fn an_agent_going_to_work_is_in_the_feed() {
    let mut s = demo_with_inline_jobs();
    s.home = Home::default();
    // Idle first, then working.
    let mut h = s.edit_host_inventory("demo").unwrap();
    let i = h.boxes().iter().position(|b| b.id == "demo-manager").unwrap();
    h.boxes_mut()[i].runtime.agent_status = Some(serde_json::json!(
        {"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"idle"}}]}
    ));
    s.observe_home_boxes("demo", 100.0);
    let mut h = s.edit_host_inventory("demo").unwrap();
    h.boxes_mut()[i].runtime.agent_status = Some(serde_json::json!(
        {"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"working"}}]}
    ));
    s.observe_home_boxes("demo", 200.0);
    assert_eq!(s.home.feed.front().map(|e| e.text.as_str()), Some("terraform-manager went to working"));
}

/// Entries that arrive out of order still read newest first: the demo seeds minutes, then
/// hours (20 hr … 2 min, then 6, 12 and 30 min was the symptom).
#[test]
fn the_feed_is_newest_first_whatever_order_entries_arrive_in() {
    let mut s = State::new(vec![crate::hosts::demo()], crate::prefs::Prefs::default());
    for (text, ago) in
        [("2 min", 2.0), ("6 min", 6.0), ("12 min", 12.0), ("30 min", 30.0), ("20 hr", 1200.0), ("3 hr", 180.0)]
    {
        s.push_home_feed_for_test("demo", text, 10_000.0 - ago * 60.0);
    }
    let texts: Vec<&str> = s.home.feed.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, ["2 min", "6 min", "12 min", "30 min", "3 hr", "20 hr"]);
    // The same time keeps the later one first, as before.
    s.push_home_feed_for_test("demo", "same", 10_000.0 - 2.0 * 60.0);
    assert_eq!(s.home.feed.front().map(|e| e.text.as_str()), Some("same"));
    // Past the limit the oldest go, wherever they came in.
    for i in 0..FEED_LIMIT {
        s.push_home_feed_for_test("demo", "recent", 9_000.0 + i as f64);
    }
    assert!(s.home.feed.iter().all(|e| e.text != "20 hr"));
}

#[test]
fn the_feed_keeps_the_last_five_hundred_newest_first() {
    let mut s = demo_with_inline_jobs();
    assert_eq!(FEED_LIMIT, 500, "one task can use many entries for one folded row");
    for i in 0..FEED_LIMIT + 10 {
        s.push_home_feed_for_test("demo", &format!("entry {i}"), i as f64);
    }
    assert_eq!(s.home.feed.len(), FEED_LIMIT);
    assert_eq!(s.home.feed.front().unwrap().text, format!("entry {}", FEED_LIMIT + 9));
    assert_eq!(s.home.feed.back().unwrap().text, "entry 10");
}

#[test]
fn a_new_report_is_in_the_feed_once_the_folder_was_read_before() {
    let mut s = demo_with_inline_jobs();
    s.home = Home::default();
    let m = BoxRef::new("demo", "demo-manager");
    s.observe_home_report(&m, Some(("/r/a.md", "Weekly triage")), 10.0);
    assert!(s.home.feed.is_empty(), "what was there at the first read isn't news");
    s.observe_home_report(&m, Some(("/r/a.md", "Weekly triage")), 20.0);
    assert!(s.home.feed.is_empty());
    s.observe_home_report(&m, Some(("/r/b.md", "Release notes")), 30.0);
    assert_eq!(s.home.feed.front().map(|e| e.text.as_str()), Some("Report: Release notes"));
    // A first report in a folder that was empty is news too.
    let other = BoxRef::new("demo", "other");
    s.observe_home_report(&other, None, 40.0);
    s.observe_home_report(&other, Some(("/r/c.md", "First")), 50.0);
    assert_eq!(s.home.feed.front().map(|e| e.text.as_str()), Some("Report: First"));
}

#[test]
fn computers_count_running_stopped_disk_and_the_stopped_boxes_that_hold_it() {
    let gib = 1024.0 * 1024.0 * 1024.0;
    let mut s = demo_with_inline_jobs();
    let mut h = s.edit_host_inventory("demo").unwrap();
    *h.boxes_mut() = boxes(&format!(
        r#"[
        {{"id":"a","runtime":{{"state":"ready","runtimeState":"running","resources":{{"storage":{{"totalBytes":{}}}}}}}}},
        {{"id":"b","runtime":{{"state":"ready","runtimeState":"stopped","resources":{{"storage":{{"totalBytes":{}}}}}}}}},
        {{"id":"c","runtime":{{"state":"ready","runtimeState":"stopped","resources":{{"storage":{{"totalBytes":{}}}}}}}}},
        {{"id":"d","runtime":{{"state":"ready","runtimeState":"stopped","resources":{{"storage":{{"totalBytes":{}}}}}}}}},
        {{"id":"e","runtime":{{"state":"archived","resources":{{"storage":{{"totalBytes":{}}}}}}}}},
        {{"id":"f","runtime":{{"state":"failed"}}}}
    ]"#,
        2.0 * gib,
        12.0 * gib,
        1.0 * gib,
        5.0 * gib,
        50.0 * gib
    ));
    let t = totals(s.host("demo").unwrap());
    assert_eq!((t.running, t.stopped, t.boxes), (1, 3, 5), "archived tasks aren't counted");
    assert_eq!(t.disk, 20.0 * gib);
    assert_eq!(t.held, ["b", "d"], "big stopped tasks, biggest first");
    assert_eq!(t.held_disk, 17.0 * gib);
}

#[test]
fn review_selects_the_held_boxes_and_starts_none_of_them() {
    let gib = 1024.0 * 1024.0 * 1024.0;
    let mut s = demo_with_inline_jobs();
    let mut h = s.edit_host_inventory("demo").unwrap();
    for b in h.boxes_mut().iter_mut().filter(|b| matches!(b.id.as_str(), "demo-api" | "demo-worker-reviews")) {
        b.runtime.resources = Some(serde_json::json!({"storage":{"totalBytes": 9.0 * gib}}));
    }
    s.review_held_boxes("demo");
    let mut picked: Vec<&str> = s.selection.picks().iter().map(|b| b.id.as_str()).collect();
    picked.sort_unstable();
    assert_eq!(picked, ["demo-api", "demo-worker-reviews"]);
    assert!(s.selection.selected().is_some_and(|b| picked.contains(&b.id.as_str())));
    for id in picked {
        let b = s.host("demo").unwrap().find(id).unwrap();
        assert!(!b.is_running(), "{id} was started");
    }
    assert!(s.boxes.pending().is_empty(), "nothing was asked of the tasks");
}

#[test]
fn show_more_lasts_until_home_is_left() {
    let mut s = demo_with_inline_jobs();
    s.open_home();
    s.tick_home(100.0);
    s.home.open_feed();
    assert!(s.home.feed_open());
    s.tick_home(150.0);
    assert!(s.home.feed_open(), "staying on Home keeps it open");
    s.select(BoxRef::new("demo", "demo-ui"));
    s.tick_home(200.0);
    s.open_home();
    s.tick_home(300.0);
    assert!(!s.home.feed_open(), "a new visit starts folded");
}

#[test]
fn home_last_viewed_at_is_kept_when_home_is_left_and_read_when_it_opens() {
    let mut s = demo_with_inline_jobs();
    // The window opens on Home: leave it first, so opening it is a new visit.
    s.select(BoxRef::new("demo", "demo-ui"));
    s.tick_home(10.0);
    s.prefs.home_last_viewed_at = Some(50.0);
    s.open_home();
    assert!(s.tick_home(100.0));
    assert_eq!(s.home.since, Some(50.0), "this visit marks what came after the last one");
    assert!(!s.tick_home(150.0), "staying on Home changes nothing");
    s.select(BoxRef::new("demo", "demo-ui"));
    s.tick_home(200.0);
    assert_eq!(s.prefs.home_last_viewed_at, Some(200.0));
    s.open_home();
    s.tick_home(300.0);
    assert_eq!(s.home.since, Some(200.0));
    // Kept under discobox-ui's name.
    let saved = serde_json::to_value(&s.prefs).unwrap();
    assert_eq!(saved["homeLastViewedAt"], 300.0);
}

fn working(s: &mut State, id: &str, state: Option<&str>) {
    let mut h = s.edit_host_inventory("demo").unwrap();
    let i = h.boxes().iter().position(|b| b.id == id).unwrap();
    h.boxes_mut()[i].runtime.agent_status = state.map(|state| {
        serde_json::json!({"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":state}}]})
    });
}

/// A change made while the report was lost is still a change: working, report lost, stopped
/// reads *went to stopped*, so Home doesn't keep saying the box is working.
#[test]
fn a_change_through_a_lost_report_is_still_in_the_feed() {
    let mut s = demo_with_inline_jobs();
    s.home = Home::default();
    working(&mut s, "demo-manager", Some("working"));
    s.observe_home_boxes("demo", 100.0);
    working(&mut s, "demo-manager", None);
    s.observe_home_boxes("demo", 200.0);
    assert!(s.home.feed.is_empty(), "a lost report is not news: {:?}", s.home.feed);
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .iter_mut()
        .find(|b| b.id == "demo-manager")
        .unwrap()
        .runtime
        .runtime_state = Some("stopped".into());
    s.observe_home_boxes("demo", 300.0);
    assert_eq!(s.home.feed.front().map(|e| e.text.as_str()), Some("terraform-manager went to stopped"));
}

/// A box with no report yet that then works is shown working.
#[test]
fn a_box_with_no_report_yet_that_starts_working_is_in_the_feed() {
    let mut s = demo_with_inline_jobs();
    s.home = Home::default();
    working(&mut s, "demo-manager", None);
    s.observe_home_boxes("demo", 100.0);
    working(&mut s, "demo-manager", Some("working"));
    s.observe_home_boxes("demo", 200.0);
    assert_eq!(s.home.feed.front().map(|e| e.text.as_str()), Some("terraform-manager went to working"));
}

/// A box made and already failed between two listings (a laptop that slept) is named with its
/// state, not only *created*.
#[test]
fn a_box_first_seen_already_failed_is_named() {
    let mut s = demo_with_inline_jobs();
    s.home = Home::default();
    s.observe_home_boxes("demo", 100.0);
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .extend(boxes(r#"[{"id":"late","displayName":"Late task","runtime":{"state":"failed","errorMessage":"no"}}]"#));
    s.observe_home_boxes("demo", 200.0);
    let texts: Vec<&str> = s.home.feed.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, ["Late task went to failed", "Late task created"]);
}
