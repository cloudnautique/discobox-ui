//! Home's own state (docs/design/new-shell/SPEC.md §5): *Since you were here*, the feed of what
//! the app saw change between inventory reads, and the totals under *Your computers*.
//!
//! Nothing here asks the server anything. The feed starts empty and fills as the app runs: a
//! computer's first listing is only remembered, and each later listing is compared with the last
//! one. The time Home was last looked at is kept in `homeLastViewedAt`, so entries newer than it
//! are marked new on the next visit.

use super::{BoxRef, Host, State};
use crate::activity::{Activity, ActivityState};
use crate::model::{Lifecycle, Sandbox};
use crate::resources::Sort;
use std::collections::{HashMap, VecDeque};

/// The feed keeps this many entries, newest first.
pub const FEED_LIMIT: usize = 50;
/// A stopped box this big holds enough disk to be worth a look.
pub const BIG_DISK: f64 = 4.0 * 1024.0 * 1024.0 * 1024.0;

#[derive(Clone, Debug, PartialEq)]
pub struct FeedEntry {
    /// Wall time, in seconds since the epoch.
    pub at: f64,
    pub host: String,
    pub text: String,
    /// The box it is about, when it is about one: a manager's activity counts its own and its
    /// workers'.
    pub box_id: Option<String>,
}

/// What a box looked like at the last listing.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    title: String,
    state: &'static str,
    archived: bool,
    /// A box the app made for a moment (a sign-in or a check): not news.
    transient: bool,
}

/// A request being answered from Home's card (Allow once or Deny), until the server replies.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InlineAnswer {
    pub key: crate::approvals::Key,
    pub deny: bool,
    /// What the request asked, for the result line.
    pub title: String,
}

/// The result of an inline answer, shown in the card's place for a moment before it leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct Answered {
    pub title: String,
    /// *Allowed once* or *Denied*.
    pub result: String,
    /// Wall time at which the card goes.
    pub until: f64,
}

/// A GitHub credential the server holds, as far as naming one on a request needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Credential {
    pub name: String,
    pub well_known: String,
    /// The hosts its routes reach.
    pub hosts: Vec<String>,
}

/// How long an answered card stays, in seconds.
pub const ANSWERED_FOR: f64 = 2.0;

#[derive(Default)]
pub struct HomeState {
    /// The GitHub credentials each computer holds, read once per connection while a request that
    /// Home answers is showing.
    pub credentials: HashMap<String, Vec<Credential>>,
    asked_credentials: HashMap<String, u64>,
    pub inline: Option<InlineAnswer>,
    pub answered: Option<Answered>,
    /// Why the last inline answer didn't go through: *Open Review to choose a credential.*
    pub inline_error: Option<(crate::approvals::Key, String)>,
    /// Newest first, at most `FEED_LIMIT`.
    pub feed: VecDeque<FeedEntry>,
    /// Each computer's boxes at its last listing, by id.
    seen: HashMap<String, HashMap<String, Seen>>,
    /// Each manager's newest report, once its folder has been read.
    reports: HashMap<(String, String), Option<String>>,
    /// `homeLastViewedAt` as it was when this visit began: newer entries are new.
    pub since: Option<f64>,
    /// Home was showing at the last tick.
    showing: bool,
}

/// What a box's agent is doing, in a word: *working*, *done*, *idle*, *waiting* or *stopped*, or
/// the box's own state (*starting*, *failed*, …) when it isn't running.
pub fn agent_state(b: &Sandbox, wall: f64) -> &'static str {
    match reported_state(b, wall) {
        "unavailable" => "running",
        state => state,
    }
}

/// [`agent_state`], with `unavailable` for a box whose activity report is stale or lost.
fn reported_state(b: &Sandbox, wall: f64) -> &'static str {
    match b.lifecycle() {
        Lifecycle::Running => {}
        Lifecycle::Stopped | Lifecycle::Paused => return "stopped",
        Lifecycle::Starting | Lifecycle::Provisioning => return "starting",
        Lifecycle::Stopping => return "stopping",
        Lifecycle::Archived => return "archived",
        Lifecycle::Failed => return "failed",
        Lifecycle::Unknown => return "unknown",
    }
    if b.tag("ready").is_some() {
        return "done";
    }
    let activity = Activity::of(b, 0, true, wall);
    match activity.state {
        // A stale or interrupted report says nothing about what the box is doing.
        ActivityState::Unavailable => "unavailable",
        ActivityState::Working => "working",
        ActivityState::Finished => "done",
        ActivityState::Idle => "idle",
        _ if activity.needs_you() => "waiting",
        _ => "running",
    }
}

/// Moving to or from `unavailable`: the listing lost the box's activity, not the box its work.
fn flaps(was: &str, now: &str) -> bool {
    was == "unavailable" || now == "unavailable"
}

fn seen(b: &Sandbox, wall: f64) -> Seen {
    Seen {
        title: b.title().to_owned(),
        state: reported_state(b, wall),
        archived: b.is_archived(),
        transient: b.tag(super::signin::TAG).is_some() || b.tag(super::harness_check::TAG).is_some(),
    }
}

/// What changed between two listings of one computer, as feed lines.
fn changes(before: &HashMap<String, Seen>, after: &[Sandbox], wall: f64) -> Vec<(Option<String>, String)> {
    let mut lines: Vec<(Option<String>, String)> = Vec::new();
    for b in after {
        let now = seen(b, wall);
        if now.transient {
            continue;
        }
        match before.get(&b.id) {
            None if now.archived => {}
            None => lines.push((Some(b.id.clone()), format!("{} created", now.title))),
            Some(was) if now.archived && !was.archived => {
                lines.push((Some(b.id.clone()), format!("{} archived", now.title)))
            }
            // A report that goes stale and comes back is not a change in the box.
            Some(was) if !now.archived && was.state != now.state && !flaps(was.state, now.state) => {
                lines.push((Some(b.id.clone()), format!("{} went to {}", now.title, now.state)))
            }
            Some(_) => {}
        }
    }
    let mut gone: Vec<(&String, &Seen)> = before.iter().filter(|(id, _)| !after.iter().any(|b| b.id == **id)).collect();
    gone.sort_by(|a, b| a.1.title.cmp(&b.1.title));
    lines.extend(
        gone.into_iter()
            .filter(|(_, s)| !s.archived && !s.transient)
            .map(|(id, s)| (Some(id.clone()), format!("{} deleted", s.title))),
    );
    lines
}

/// A computer's boxes, counted for *Your computers*.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub running: u32,
    pub stopped: u32,
    /// Boxes that aren't archived.
    pub boxes: u32,
    /// Disk across those boxes, in bytes.
    pub disk: f64,
    /// Stopped boxes holding a lot of disk, biggest first.
    pub held: Vec<String>,
    pub held_disk: f64,
}

pub fn totals(h: &Host) -> Totals {
    let mut t = Totals::default();
    let mut held: Vec<(&Sandbox, f64)> = Vec::new();
    for b in h.boxes.iter().filter(|b| !b.is_archived()) {
        t.boxes += 1;
        let disk = Sort::Disk.reading(b).unwrap_or(0.0);
        t.disk += disk;
        match b.lifecycle() {
            Lifecycle::Running => t.running += 1,
            Lifecycle::Stopped | Lifecycle::Paused => {
                t.stopped += 1;
                if disk >= BIG_DISK {
                    held.push((b, disk));
                }
            }
            _ => {}
        }
    }
    held.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    t.held_disk = held.iter().map(|(_, d)| d).sum();
    t.held = held.into_iter().map(|(b, _)| b.id.clone()).collect();
    t
}

impl HomeState {
    /// Puts an entry where its time says, newest first, whatever order entries arrive in (a clock
    /// that stepped back, a report read late, seeded demo data). Equal times keep the later push first.
    fn push(&mut self, entry: FeedEntry) {
        let at = self.feed.iter().take_while(|e| e.at > entry.at).count();
        self.feed.insert(at, entry);
        self.feed.truncate(FEED_LIMIT);
    }
}

impl State {
    /// Home is the page showing: chosen from the sidebar, or what is left when no box is open.
    pub fn home_showing(&self) -> bool {
        use super::shell::Page;
        self.managers_shell() && matches!(self.shell.page, Page::Home | Page::Box) && self.selected_box().is_none()
    }

    /// Compares a computer's new listing with the last one and adds what changed to the feed.
    /// The first listing is only remembered.
    pub fn observe_home_boxes(&mut self, host: &str, wall: f64) {
        let Some(h) = self.hosts.iter().find(|h| h.id == host) else { return };
        let after: HashMap<String, Seen> = h.boxes.iter().map(|b| (b.id.clone(), seen(b, wall))).collect();
        let lines = match self.shell.home.seen.get(host) {
            Some(before) => changes(before, &h.boxes, wall),
            None => Vec::new(),
        };
        self.shell.home.seen.insert(host.to_owned(), after);
        for (box_id, text) in lines {
            self.shell.home.push(FeedEntry { at: wall, host: host.to_owned(), text, box_id });
        }
    }

    /// A manager's folder was read: a newest report it didn't have before goes in the feed.
    pub fn observe_home_report(&mut self, target: &BoxRef, newest: Option<(&str, &str)>, wall: f64) {
        let key = (target.host.clone(), target.id.clone());
        let path = newest.map(|(path, _)| path.to_owned());
        let known = self.shell.home.reports.insert(key, path.clone());
        if let (Some(Some(before)), Some((path, title))) = (known.as_ref(), newest)
            && before != path
        {
            let text = format!("Report: {title}");
            self.shell.home.push(FeedEntry {
                at: wall,
                host: target.host.clone(),
                text,
                box_id: Some(target.id.clone()),
            });
        }
        if let (Some(None), Some((_, title))) = (known, newest) {
            let text = format!("Report: {title}");
            self.shell.home.push(FeedEntry {
                at: wall,
                host: target.host.clone(),
                text,
                box_id: Some(target.id.clone()),
            });
        }
    }

    /// Reads a computer's GitHub credentials, once per connection, while Home or a worker's
    /// Activity shows a request that can be answered in place: the card names the credential.
    fn read_home_credentials(&mut self) {
        use crate::client::{Operation, Request};
        if !(self.home_showing() || self.worker_page()) {
            return;
        }
        let wanted: Vec<String> =
            self.approvals.rows().filter(|r| r.answerable_inline()).map(|r| r.key.host.clone()).collect();
        for host in wanted {
            let Some(h) = self.host(&host).filter(|h| h.connection.is_connected()) else { continue };
            if self.shell.home.asked_credentials.get(&host) == Some(&h.generation) {
                continue;
            }
            let Some(project) = h.project_id.clone() else { continue };
            let (client, generation) = (h.client.clone(), h.generation);
            self.shell.home.asked_credentials.insert(host.clone(), generation);
            self.jobs.spawn(move || {
                let secrets = client
                    .perform(&Request::new(Operation::Secrets).project(project))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                    .map(|v| {
                        v["secrets"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|s| super::github_access::is_github(s))
                            .map(|s| Credential {
                                name: s["name"].as_str().unwrap_or_default().to_owned(),
                                well_known: s["wellKnownId"].as_str().unwrap_or_default().to_owned(),
                                hosts: crate::approvals::secret_hosts(s),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                super::Msg::HomeSecrets { host, generation, secrets }
            });
        }
    }

    pub(super) fn apply_home_secrets(&mut self, host: &str, generation: u64, secrets: Vec<Credential>) {
        if self.host(host).is_some_and(|h| h.generation == generation) {
            self.shell.home.credentials.insert(host.to_owned(), secrets);
        }
    }

    /// Keeps `homeLastViewedAt`: the visit that begins remembers the last one, and leaving Home
    /// records when it was last seen.
    pub(crate) fn tick_home(&mut self, wall: f64) -> bool {
        self.read_home_credentials();
        if self.shell.home.answered.as_ref().is_some_and(|a| wall >= a.until) {
            self.shell.home.answered = None;
            return true;
        }
        let showing = self.home_showing();
        if showing == self.shell.home.showing {
            return false;
        }
        self.shell.home.showing = showing;
        if showing {
            self.shell.home.since = self.prefs.home_last_viewed_at;
        }
        self.prefs.home_last_viewed_at = Some(wall);
        self.prefs_changed();
        true
    }

    /// *Review* under a computer: selects its stopped boxes that hold a lot of disk, the biggest
    /// open. Selecting a stopped box starts nothing.
    pub fn review_held_boxes(&mut self, host: &str) {
        let Some(h) = self.host(host) else { return };
        let held = totals(h).held;
        let Some((first, rest)) = held.split_first() else { return };
        self.box_selection.clear();
        self.select(BoxRef::new(host, first));
        for id in rest {
            self.click_box_row(BoxRef::new(host, id), rune::Mods { cmd: true, ..Default::default() });
        }
        // The biggest stays the one open.
        if !rest.is_empty() {
            self.select_preview(BoxRef::new(host, first));
        }
    }

    /// Adds a feed entry, for tests and snap scenes.
    pub fn push_home_feed_for_test(&mut self, host: &str, text: &str, at: f64) {
        self.shell.home.push(FeedEntry { at, host: host.to_owned(), text: text.to_owned(), box_id: None });
    }

    /// Adds a feed entry about one box, for tests and snap scenes.
    pub fn push_home_feed_box_for_test(&mut self, host: &str, box_id: &str, text: &str, at: f64) {
        self.shell.home.push(FeedEntry {
            at,
            host: host.to_owned(),
            text: text.to_owned(),
            box_id: Some(box_id.to_owned()),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        s.shell.home = HomeState::default();
        s.observe_home_boxes("demo", 100.0);
        assert!(s.shell.home.feed.is_empty(), "a first listing is only remembered");
        let h = s.edit_host_inventory("demo").unwrap();
        // One stops, one goes away, one is archived and one is new.
        let stop = h.boxes.iter().position(|b| b.id == "demo-ui").unwrap();
        h.boxes[stop].runtime.runtime_state = Some("stopped".into());
        h.boxes.retain(|b| b.id != "demo-tests");
        let archive = h.boxes.iter().position(|b| b.id == "demo-worker-reviews").unwrap();
        h.boxes[archive].runtime.state = "archived".into();
        h.boxes.extend(boxes(
            r#"[{"id":"fresh","displayName":"Fresh box","runtime":{"state":"ready","runtimeState":"running"}}]"#,
        ));
        s.observe_home_boxes("demo", 200.0);
        let texts: Vec<&str> = s.shell.home.feed.iter().map(|e| e.text.as_str()).collect();
        assert!(texts.contains(&"Native macOS workspace went to stopped"), "{texts:?}");
        assert!(texts.contains(&"Investigate integration tests deleted"), "{texts:?}");
        assert!(texts.contains(&"Nudge reviews over 7 days archived"), "{texts:?}");
        assert!(texts.contains(&"Fresh box created"), "{texts:?}");
        // The boxes the app makes for a moment, to sign a harness in or check it, are not news.
        let h = s.edit_host_inventory("demo").unwrap();
        h.boxes.extend(boxes(
            r#"[{"id":"si","displayName":"Sign in to X","meta":{"tags":{"signin":""}},"runtime":{"state":"ready","runtimeState":"running"}},
                {"id":"ck","displayName":"Check X","meta":{"tags":{"harness-check":""}},"runtime":{"state":"ready","runtimeState":"running"}}]"#,
        ));
        s.observe_home_boxes("demo", 250.0);
        let h = s.edit_host_inventory("demo").unwrap();
        h.boxes.retain(|b| b.id != "si" && b.id != "ck");
        s.observe_home_boxes("demo", 260.0);
        assert!(s.shell.home.feed.iter().all(|e| !e.text.contains(" X")), "{:?}", s.shell.home.feed);
        assert!(s.shell.home.feed.iter().all(|e| e.at == 200.0 && e.host == "demo"));
        // The same listing again adds nothing.
        let before = s.shell.home.feed.len();
        s.observe_home_boxes("demo", 300.0);
        assert_eq!(s.shell.home.feed.len(), before);
    }

    /// A box whose activity report goes stale is not a box that changed: the feed doesn't log
    /// a move to or from `unavailable`, only the real change after it.
    #[test]
    fn a_stale_activity_report_does_not_flap_the_feed() {
        let mut s = demo_with_inline_jobs();
        s.shell.home = HomeState::default();
        let h = s.edit_host_inventory("demo").unwrap();
        h.boxes.retain(|b| b.id == "demo-manager");
        let reported = 1_767_225_600.0; // 2026-01-01T00:00:00Z
        h.boxes[0].runtime.state_reported_at = Some("2026-01-01T00:00:00Z".into());
        h.boxes[0].runtime.agent_status = Some(serde_json::json!(
            {"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"working"}}]}
        ));
        assert_eq!(agent_state(&s.host("demo").unwrap().boxes[0], reported), "working");
        s.observe_home_boxes("demo", reported);
        // The report goes stale, then comes back.
        assert_eq!(reported_state(&s.host("demo").unwrap().boxes[0], reported + 3_600.0), "unavailable");
        s.observe_home_boxes("demo", reported + 3_600.0);
        s.observe_home_boxes("demo", reported + 1.0);
        assert!(s.shell.home.feed.is_empty(), "no line for a stale report: {:?}", s.shell.home.feed);
        // A real change still shows.
        s.edit_host_inventory("demo").unwrap().boxes[0].runtime.runtime_state = Some("stopped".into());
        s.observe_home_boxes("demo", reported + 2.0);
        assert_eq!(s.shell.home.feed.front().map(|e| e.text.as_str()), Some("terraform-manager went to stopped"));
    }

    #[test]
    fn an_agent_going_to_work_is_in_the_feed() {
        let mut s = demo_with_inline_jobs();
        s.shell.home = HomeState::default();
        // Idle first: a box with no report yet is `unavailable`, and a move from that isn't news.
        let h = s.edit_host_inventory("demo").unwrap();
        let i = h.boxes.iter().position(|b| b.id == "demo-manager").unwrap();
        h.boxes[i].runtime.agent_status = Some(serde_json::json!(
            {"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"idle"}}]}
        ));
        s.observe_home_boxes("demo", 100.0);
        let h = s.edit_host_inventory("demo").unwrap();
        h.boxes[i].runtime.agent_status = Some(serde_json::json!(
            {"sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"working"}}]}
        ));
        s.observe_home_boxes("demo", 200.0);
        assert_eq!(s.shell.home.feed.front().map(|e| e.text.as_str()), Some("terraform-manager went to working"));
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
        let texts: Vec<&str> = s.shell.home.feed.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(texts, ["2 min", "6 min", "12 min", "30 min", "3 hr", "20 hr"]);
        // The same time keeps the later one first, as before.
        s.push_home_feed_for_test("demo", "same", 10_000.0 - 2.0 * 60.0);
        assert_eq!(s.shell.home.feed.front().map(|e| e.text.as_str()), Some("same"));
        // Past the limit the oldest go, wherever they came in.
        for i in 0..FEED_LIMIT {
            s.push_home_feed_for_test("demo", "recent", 9_000.0 + i as f64);
        }
        assert!(s.shell.home.feed.iter().all(|e| e.text != "20 hr"));
    }

    #[test]
    fn the_feed_keeps_the_last_fifty_newest_first() {
        let mut s = demo_with_inline_jobs();
        for i in 0..60 {
            s.push_home_feed_for_test("demo", &format!("entry {i}"), f64::from(i));
        }
        assert_eq!(s.shell.home.feed.len(), FEED_LIMIT);
        assert_eq!(s.shell.home.feed.front().unwrap().text, "entry 59");
        assert_eq!(s.shell.home.feed.back().unwrap().text, "entry 10");
    }

    #[test]
    fn a_new_report_is_in_the_feed_once_the_folder_was_read_before() {
        let mut s = demo_with_inline_jobs();
        s.shell.home = HomeState::default();
        let m = BoxRef::new("demo", "demo-manager");
        s.observe_home_report(&m, Some(("/r/a.md", "Weekly triage")), 10.0);
        assert!(s.shell.home.feed.is_empty(), "what was there at the first read isn't news");
        s.observe_home_report(&m, Some(("/r/a.md", "Weekly triage")), 20.0);
        assert!(s.shell.home.feed.is_empty());
        s.observe_home_report(&m, Some(("/r/b.md", "Release notes")), 30.0);
        assert_eq!(s.shell.home.feed.front().map(|e| e.text.as_str()), Some("Report: Release notes"));
        // A first report in a folder that was empty is news too.
        let other = BoxRef::new("demo", "other");
        s.observe_home_report(&other, None, 40.0);
        s.observe_home_report(&other, Some(("/r/c.md", "First")), 50.0);
        assert_eq!(s.shell.home.feed.front().map(|e| e.text.as_str()), Some("Report: First"));
    }

    #[test]
    fn computers_count_running_stopped_disk_and_the_stopped_boxes_that_hold_it() {
        let gib = 1024.0 * 1024.0 * 1024.0;
        let mut s = demo_with_inline_jobs();
        let h = s.edit_host_inventory("demo").unwrap();
        h.boxes = boxes(&format!(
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
        assert_eq!((t.running, t.stopped, t.boxes), (1, 3, 5), "archived boxes aren't counted");
        assert_eq!(t.disk, 20.0 * gib);
        assert_eq!(t.held, ["b", "d"], "big stopped boxes, biggest first");
        assert_eq!(t.held_disk, 17.0 * gib);
    }

    #[test]
    fn review_selects_the_held_boxes_and_starts_none_of_them() {
        let gib = 1024.0 * 1024.0 * 1024.0;
        let mut s = demo_with_inline_jobs();
        let h = s.edit_host_inventory("demo").unwrap();
        for b in h.boxes.iter_mut().filter(|b| matches!(b.id.as_str(), "demo-api" | "demo-worker-reviews")) {
            b.runtime.resources = Some(serde_json::json!({"storage":{"totalBytes": 9.0 * gib}}));
        }
        s.review_held_boxes("demo");
        let mut picked: Vec<&str> = s.box_selection.iter().map(|b| b.id.as_str()).collect();
        picked.sort_unstable();
        assert_eq!(picked, ["demo-api", "demo-worker-reviews"]);
        assert!(s.selected.as_ref().is_some_and(|b| picked.contains(&b.id.as_str())));
        for id in picked {
            let b = s.host("demo").unwrap().find(id).unwrap();
            assert!(!b.is_running(), "{id} was started");
        }
        assert!(s.pending_actions.is_empty(), "nothing was asked of the boxes");
    }

    #[test]
    fn home_last_viewed_at_is_kept_when_home_is_left_and_read_when_it_opens() {
        let mut s = demo_with_inline_jobs();
        s.prefs.shell_layout = crate::prefs::ShellLayout::Managers;
        s.prefs.home_last_viewed_at = Some(50.0);
        s.open_home();
        assert!(s.tick_home(100.0));
        assert_eq!(s.shell.home.since, Some(50.0), "this visit marks what came after the last one");
        assert!(!s.tick_home(150.0), "staying on Home changes nothing");
        s.select(BoxRef::new("demo", "demo-ui"));
        s.tick_home(200.0);
        assert_eq!(s.prefs.home_last_viewed_at, Some(200.0));
        s.open_home();
        s.tick_home(300.0);
        assert_eq!(s.shell.home.since, Some(200.0));
        // Kept under discobox-ui's name.
        let saved = serde_json::to_value(&s.prefs).unwrap();
        assert_eq!(saved["homeLastViewedAt"], 300.0);
    }
}
