//! Home's managers and computers (Act 5 SPEC, rules 4 and 5): a card or a quiet line for each
//! manager, in the order the visit decided, and a row for each computer.

use super::super::boxes::{self, BoxKey};
use super::super::managers::{ago, report_summary, report_title, wake_when};
use super::*;
use crate::app::{BoxRef, Host, State};
use crate::features::boxes::names::shown;
use crate::features::home::arrange::Arrangement;
use crate::features::home::{FeedEntry, agent_state, totals};
use crate::features::managers;
use crate::model::Sandbox;
use crate::resources::{Sort, bytes};

/// Workers a manager's card lists before *N more workers*.
const WORKERS_SHOWN: usize = 4;

pub(super) fn worker(s: &State, h: &Host, b: &Sandbox, wall: f64) -> HomeWorker {
    HomeWorker {
        key: BoxKey::of(h, b),
        name: shown(&b.title()).name,
        // A stopped worker is doing nothing, whatever its name last said.
        doing: shown(&b.title()).doing.filter(|_| b.has_running_runtime()),
        item: boxes::item(s, h, b),
        state: agent_state(b, wall).into(),
        diff: if b.tag("ready").is_some() { "ready".into() } else { "\u{2014}".into() },
        disk: Sort::Disk.reading(b).map(|n| bytes(Some(n))),
    }
}

/// A worker's place on its manager's card: waiting, failed, working, done, then the rest, stopped last.
fn rank(state: &str) -> u8 {
    match state {
        "waiting" => 0,
        "failed" | "error" => 1,
        "working" => 2,
        "done" => 3,
        "stopped" => 5,
        _ => 4,
    }
}

pub(super) fn manager(s: &State, m: &managers::Manager, feed: &[FeedEntry], quiet: bool, wall: f64) -> HomeManager {
    let files = s.manager_files(&BoxRef::new(m.host.id(), &m.b.id));
    let next = files.and_then(|f| {
        let w = f.wakes.iter().find(|w| w.modified.is_some_and(|at| at >= wall)).or_else(|| f.wakes.first())?;
        Some(match w.modified {
            Some(at) if at >= wall => format!("Next: {} \u{b7} {}", wake_when(at, wall), w.title),
            Some(at) => format!("Due {} \u{b7} {}", ago((wall - at) as i64), w.title),
            None => format!("Next: {}", w.title),
        })
    });
    let newest = files.and_then(|f| f.reports.first());
    let report = newest.map(|r| {
        let text = files.and_then(|f| f.latest.as_deref()).unwrap_or("");
        let when = r
            .modified
            .map_or_else(|| "Report".to_owned(), |at| format!("Report \u{b7} {}", ago((wall - at).max(0.0) as i64)));
        HomeReport { title: report_title(text, &r.name), summary: report_summary(text), when }
    });
    // The quiet line keeps *No reports yet*; a card leaves it out.
    let last_report = match newest {
        Some(r) => Some(r.modified.map_or_else(
            || "Last report".to_owned(),
            |at| format!("Last report {}", ago((wall - at).max(0.0) as i64)),
        )),
        None if files.is_some_and(|f| f.loaded) || !m.b.has_running_runtime() => Some("No reports yet".to_owned()),
        None => None,
    };
    let ids: Vec<&str> = std::iter::once(m.b.id.as_str()).chain(m.workers.iter().map(|w| w.b.id.as_str())).collect();
    let (activity, activity_events) = activity_bars(feed, m.host.id(), &ids, wall);
    let mut workers: Vec<HomeWorker> = m.workers.iter().map(|w| worker(s, w.host, w.b, wall)).collect();
    let stopped = !m.b.has_running_runtime();
    let count = |state: &str| workers.iter().filter(|w| w.state == state).count();
    let soonest =
        files.and_then(|f| f.wakes.iter().filter_map(|w| w.modified).filter(|at| *at >= wall).reduce(f64::min));
    // What the manager itself is doing, from its name (Rule 3), follows its state.
    let doing = shown(&m.b.title()).doing.filter(|_| !stopped);
    let state = match &doing {
        Some(doing) => format!("{} \u{b7} {doing}", m.b.lifecycle().title()),
        None if stopped => "Stopped".to_owned(),
        None => m.b.lifecycle().title().to_owned(),
    };
    // The manager's own state: a manager that works or waits on you has something to do now.
    let asks = s.approvals.count_for_box(m.host.id(), &m.b.id) > 0;
    let own = match agent_state(m.b, wall) {
        _ if asks => Own::Waiting,
        "waiting" => Own::Waiting,
        "working" if doing.is_some() => Own::Said,
        "working" => Own::Working,
        _ => Own::Idle,
    };
    let status = status(
        &state,
        !stopped,
        own,
        count("waiting"),
        count("working"),
        soonest.map(|at| until(at, wall)),
        next.as_deref(),
    );
    workers.sort_by_key(|w| rank(&w.state));
    let more_workers = workers.len().saturating_sub(WORKERS_SHOWN);
    workers.truncate(WORKERS_SHOWN);
    HomeManager {
        activity,
        activity_events,
        key: BoxKey::of(m.host, m.b),
        name: shown(&m.b.title()).name,
        item: boxes::item(s, m.host, m.b),
        next,
        report,
        files_loaded: files.is_some_and(|f| f.loaded),
        stopped,
        status,
        workers,
        more_workers,
        quiet,
        last_report,
    }
}

/// *today*'s time alone, *tomorrow 09:00*, a weekday within the week (*Mon 09:00*), else the date.
fn until(at: f64, now: f64) -> String {
    use chrono::{Local, TimeZone};
    let (Some(when), Some(today)) =
        (Local.timestamp_opt(at as i64, 0).single(), Local.timestamp_opt(now as i64, 0).single())
    else {
        return String::new();
    };
    let time = when.format("%H:%M");
    match (when.date_naive() - today.date_naive()).num_days() {
        0 => time.to_string(),
        1 => format!("tomorrow {time}"),
        2..=6 => format!("{} {time}", when.format("%a")),
        _ => format!("{} {time}", when.format("%-d %b")),
    }
}

/// What a manager itself is doing, for its status line.
#[derive(Clone, Copy)]
enum Own {
    /// It asked you something.
    Waiting,
    /// It works, and its name doesn't say at what.
    Working,
    /// It works, and the state already says at what.
    Said,
    Idle,
}

/// A manager's status line: its state, then whether it or its workers wait on you or work, else
/// when it next has something to do (*Running · 3 workers working*, *Running · waiting on you*,
/// *Running · nothing to do until 18:00*).
fn status(
    state: &str,
    running: bool,
    own: Own,
    waiting: usize,
    working: usize,
    until: Option<String>,
    next: Option<&str>,
) -> String {
    let more = if !running {
        None
    } else if matches!(own, Own::Waiting) {
        Some("waiting on you".to_owned())
    } else if waiting > 0 {
        Some(format!("{} waiting on you", plural(waiting, "task", "tasks")))
    } else if working > 0 {
        Some(format!("{} working", plural(working, "task", "tasks")))
    } else if matches!(own, Own::Working) {
        Some("working".to_owned())
    } else if matches!(own, Own::Said) {
        None
    } else if let Some(until) = until.filter(|u| !u.is_empty()) {
        Some(format!("nothing to do until {until}"))
    } else {
        next.map(str::to_owned)
    };
    match more {
        Some(more) => format!("{state} \u{b7} {more}"),
        None => state.to_owned(),
    }
}

/// The managers in the visit's order, each a card or a quiet line.
pub(super) fn managers(s: &State, wall: f64) -> Vec<HomeManager> {
    let tree = managers::derive(s.scoped_hosts());
    // What the visit decided, unless a manager came, went or started to need you since the
    // last tick; decided here the same way before the first.
    let arranged: Arrangement =
        crate::features::home::arrange::arrange(s.home.managers(), &s.manager_facts_in(&tree, wall));
    let feed: Vec<FeedEntry> = s.home.feed().iter().cloned().collect();
    let place = |m: &managers::Manager| {
        let key = (m.host.id().to_owned(), m.b.id.clone());
        arranged.order.iter().position(|k| *k == key).unwrap_or(usize::MAX)
    };
    let mut list: Vec<&managers::Manager> = tree.managers.iter().collect();
    list.sort_by_key(|m| place(m));
    list.into_iter()
        .map(|m| {
            let quiet = !arranged.card(&(m.host.id().to_owned(), m.b.id.clone()));
            manager(s, m, &feed, quiet, wall)
        })
        .collect()
}

/// *6 running · 5 stopped · 39.9 GiB*, or with *N of them hold … GiB* in place of the disk when
/// stopped boxes hold a lot. Zero counts are left out; *No boxes* only when it has none (a failed,
/// starting or provisioning box is in neither count, and still a box).
fn computer_line(running: u32, stopped: u32, boxes: u32, disk: f64, held: usize, held_disk: f64) -> String {
    let mut parts = Vec::new();
    if running > 0 {
        parts.push(format!("{running} running"));
    }
    if stopped > 0 {
        parts.push(format!("{stopped} stopped"));
    }
    if held > 0 {
        parts.push(format!("{held} of them {} {}", if held == 1 { "holds" } else { "hold" }, bytes(Some(held_disk))));
    } else if boxes > 0 {
        parts.push(bytes(Some(disk)));
    } else {
        parts.push("No tasks".to_owned());
    }
    parts.join(" \u{b7} ")
}

/// A row per connected computer, those with *Review* first.
pub(super) fn computers(s: &State) -> Vec<HomeComputer> {
    let mut out: Vec<HomeComputer> = s
        .scoped_hosts()
        .filter(|h| h.connection().is_connected() && h.loaded())
        .map(|h| {
            let t = totals(h);
            HomeComputer {
                host: h.id().to_owned(),
                name: h.name().to_owned(),
                line: computer_line(t.running, t.stopped, t.boxes, t.disk, t.held.len(), t.held_disk),
                review: !t.held.is_empty(),
            }
        })
        .collect();
    out.sort_by_key(|c| !c.review);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

    #[test]
    fn a_computer_reads_its_counts_and_disk() {
        assert_eq!(computer_line(6, 5, 11, 39.9 * GIB, 0, 0.0), "6 running \u{b7} 5 stopped \u{b7} 39.9 GiB");
    }

    #[test]
    fn a_zero_count_is_left_out_and_held_disk_replaces_the_total() {
        assert_eq!(computer_line(0, 4, 4, 20.0 * GIB, 2, 10.9 * GIB), "4 stopped \u{b7} 2 of them hold 10.9 GiB");
        assert_eq!(computer_line(3, 0, 3, 2.0 * GIB, 0, 0.0), "3 running \u{b7} 2.0 GiB");
        assert_eq!(computer_line(0, 1, 1, 9.0 * GIB, 1, 9.0 * GIB), "1 stopped \u{b7} 1 of them holds 9.0 GiB");
    }

    /// Boxes in neither count are still boxes (review #106 M3).
    #[test]
    fn a_computer_with_only_failed_or_starting_boxes_has_boxes() {
        assert_eq!(computer_line(0, 0, 1, 3.0 * GIB, 0, 0.0), "3.0 GiB");
        assert_eq!(computer_line(0, 0, 0, 0.0, 0, 0.0), "No tasks");
    }

    #[test]
    fn a_status_line_says_what_the_workers_do_else_when_it_has_work() {
        let idle = Own::Idle;
        assert_eq!(status("Running", true, idle, 1, 2, None, None), "Running \u{b7} 1 task waiting on you");
        assert_eq!(status("Running", true, idle, 0, 3, Some("18:00".into()), None), "Running \u{b7} 3 tasks working");
        assert_eq!(
            status("Running", true, idle, 0, 0, Some("tomorrow 09:00".into()), None),
            "Running \u{b7} nothing to do until tomorrow 09:00"
        );
        assert_eq!(
            status("Running", true, idle, 0, 0, None, Some("Due 2 hr ago \u{b7} Triage")),
            "Running \u{b7} Due 2 hr ago \u{b7} Triage"
        );
        assert_eq!(status("Stopped", false, idle, 2, 0, None, None), "Stopped");
    }

    /// A manager that works or waits on you is never *nothing to do* (review #106 H2).
    #[test]
    fn a_manager_that_works_or_waits_is_not_nothing_to_do() {
        let until = || Some("tomorrow 09:00".to_owned());
        assert_eq!(status("Running", true, Own::Waiting, 0, 0, until(), None), "Running \u{b7} waiting on you");
        assert_eq!(status("Running", true, Own::Waiting, 2, 1, until(), None), "Running \u{b7} waiting on you");
        assert_eq!(status("Running", true, Own::Working, 0, 0, until(), None), "Running \u{b7} working");
        assert_eq!(status("Running", true, Own::Working, 0, 2, until(), None), "Running \u{b7} 2 tasks working");
        assert_eq!(
            status("Running \u{b7} Reading reports", true, Own::Said, 0, 0, until(), None),
            "Running \u{b7} Reading reports"
        );
    }

    /// *18:00* today, *tomorrow 09:00*, a weekday within the week, else the date.
    #[test]
    fn until_says_today_tomorrow_a_weekday_or_the_date() {
        use chrono::{Duration, Local, TimeZone};
        let now = Local.with_ymd_and_hms(2026, 12, 16, 10, 0, 0).unwrap();
        let at = |days: i64, h: u32| {
            let d = (now + Duration::days(days)).date_naive().and_hms_opt(h, 0, 0).unwrap();
            Local.from_local_datetime(&d).unwrap().timestamp() as f64
        };
        let now = now.timestamp() as f64;
        assert_eq!(until(at(0, 18), now), "18:00");
        assert_eq!(until(at(1, 9), now), "tomorrow 09:00");
        assert_eq!(until(at(5, 9), now), "Mon 09:00");
        assert_eq!(until(at(9, 9), now), "25 Dec 09:00");
    }

    #[test]
    fn workers_go_waiting_failed_working_done_stopped() {
        let mut states = ["stopped", "done", "working", "idle", "failed", "waiting"];
        states.sort_by_key(|s| rank(s));
        assert_eq!(states, ["waiting", "failed", "working", "done", "idle", "stopped"]);
    }
}
