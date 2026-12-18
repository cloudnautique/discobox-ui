//! Home's own state (docs/design/new-shell/SPEC.md §5): *Since you were here*, the feed of what
//! the app saw change between inventory reads, and the totals under *Your computers*.
//!
//! Nothing here asks the server anything. The feed starts empty and fills as the app runs: a
//! computer's first listing is only remembered, and each later listing is compared with the last
//! one. The time Home was last looked at is kept in `homeLastViewedAt`, so entries newer than it
//! are marked new on the next visit.

use crate::activity::{Activity, ActivityState};
use crate::app::Host;
use crate::model::{Lifecycle, Sandbox};
use crate::resources::Sort;
use std::collections::HashMap;

/// A stopped box this big holds enough disk to be worth a look.
pub const BIG_DISK: f64 = 4.0 * 1024.0 * 1024.0 * 1024.0;

/// What changed. The feed records every change; Home folds them into outcomes (`fold`).
#[derive(Clone, Debug, PartialEq)]
pub enum FeedKind {
    Created,
    /// The box's state: `working`, `done`, `failed`, `stopped`, …
    State(String),
    Archived,
    Deleted,
    /// A manager wrote a report; the entry's title is the report's.
    Report,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FeedEntry {
    /// Wall time, in seconds since the epoch.
    pub(crate) at: f64,
    pub(crate) host: String,
    /// The line the change reads as (*Triage went to working*), for the activity log and tests.
    pub(crate) text: String,
    /// The box it is about, when it is about one: a manager's activity counts its own and its
    /// workers'.
    pub(crate) box_id: Option<String>,
    pub(crate) kind: FeedKind,
    /// The box's title when it changed, or the report's.
    pub(crate) title: String,
}

impl FeedEntry {
    pub(crate) fn new(at: f64, host: &str, box_id: Option<String>, kind: FeedKind, title: &str) -> Self {
        let text = match &kind {
            FeedKind::Created => format!("{title} created"),
            FeedKind::State(state) => format!("{title} went to {state}"),
            FeedKind::Archived => format!("{title} archived"),
            FeedKind::Deleted => format!("{title} deleted"),
            FeedKind::Report => format!("Report: {title}"),
        };
        Self { at, host: host.to_owned(), text, box_id, kind, title: title.to_owned() }
    }

    /// An entry from its line, for tests and snap scenes that write the line.
    pub(crate) fn from_text(at: f64, host: &str, box_id: Option<String>, text: &str) -> Self {
        let (kind, title) = if let Some(title) = text.strip_prefix("Report: ") {
            (FeedKind::Report, title)
        } else if let Some((title, state)) = text.rsplit_once(" went to ") {
            (FeedKind::State(state.to_owned()), title)
        } else if let Some(title) = text.strip_suffix(" created") {
            (FeedKind::Created, title)
        } else if let Some(title) = text.strip_suffix(" archived") {
            (FeedKind::Archived, title)
        } else if let Some(title) = text.strip_suffix(" deleted") {
            (FeedKind::Deleted, title)
        } else {
            // Not a change the fold knows: it counts as nothing to report.
            (FeedKind::Created, text)
        };
        let mut e = Self::new(at, host, box_id, kind, title);
        text.clone_into(&mut e.text);
        e
    }
}

/// What a box looked like at the last listing.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Seen {
    pub(super) title: String,
    pub(super) state: &'static str,
    pub(super) archived: bool,
    /// A box the app made for a moment (a sign-in or a check): not news.
    pub(super) transient: bool,
}

pub fn agent_state(b: &Sandbox, wall: f64) -> &'static str {
    match reported_state(b, wall) {
        "unavailable" => "running",
        state => state,
    }
}

/// [`agent_state`], with `unavailable` for a box whose activity report is stale or lost.
pub(super) fn reported_state(b: &Sandbox, wall: f64) -> &'static str {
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

pub(super) fn seen(b: &Sandbox, wall: f64) -> Seen {
    Seen {
        // The name, not the status written into it: a box that changes what it is doing is
        // the same box.
        title: crate::features::boxes::names::shown(&b.title()).name,
        state: reported_state(b, wall),
        archived: b.is_archived(),
        transient: b.tag(crate::features::harness::SIGNIN_TAG).is_some()
            || b.tag(crate::features::harness::CHECK_TAG).is_some(),
    }
}

/// What a box looks like now, keeping its last real state while its activity report is lost or
/// stale: the listing lost the report, not the box its work, so the next real state is compared
/// with the last one.
pub(super) fn carry(was: Option<&Seen>, mut now: Seen) -> Seen {
    if now.state == "unavailable"
        && let Some(was) = was
    {
        now.state = was.state;
    }
    now
}

/// States worth naming even when the box is first seen in them.
fn news(state: &str) -> bool {
    matches!(state, "failed" | "done" | "waiting" | "working")
}

/// A box id, what happened to it and its title then.
pub(super) type Change = (String, FeedKind, String);

/// What changed between two listings of one computer, as feed lines.
pub(super) fn changes(before: &HashMap<String, Seen>, after: &[Sandbox], wall: f64) -> Vec<Change> {
    let mut lines: Vec<Change> = Vec::new();
    for b in after {
        let was = before.get(&b.id);
        let now = carry(was, seen(b, wall));
        if now.transient {
            continue;
        }
        match was {
            None if now.archived => {}
            // Made and already failed, done or waiting between two listings (a laptop that slept):
            // named, not only created.
            None => {
                lines.push((b.id.clone(), FeedKind::Created, now.title.clone()));
                if news(now.state) {
                    lines.push((b.id.clone(), FeedKind::State(now.state.to_owned()), now.title));
                }
            }
            Some(was) if now.archived && !was.archived => lines.push((b.id.clone(), FeedKind::Archived, now.title)),
            // `unavailable` is never a change: a lost report keeps the last real state.
            Some(was) if !now.archived && was.state != now.state && now.state != "unavailable" => {
                lines.push((b.id.clone(), FeedKind::State(now.state.to_owned()), now.title))
            }
            Some(_) => {}
        }
    }
    let mut gone: Vec<(&String, &Seen)> = before.iter().filter(|(id, _)| !after.iter().any(|b| b.id == **id)).collect();
    gone.sort_by(|a, b| a.1.title.cmp(&b.1.title));
    lines.extend(
        gone.into_iter()
            .filter(|(_, s)| !s.archived && !s.transient)
            .map(|(id, s)| (id.clone(), FeedKind::Deleted, s.title.clone())),
    );
    lines
}

/// A computer's boxes, counted for *Your computers*.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub(crate) running: u32,
    pub(crate) stopped: u32,
    /// Boxes that aren't archived.
    pub(crate) boxes: u32,
    /// Disk across those boxes, in bytes.
    pub(crate) disk: f64,
    /// Stopped boxes holding a lot of disk, biggest first.
    pub(crate) held: Vec<String>,
    pub(crate) held_disk: f64,
}

pub fn totals(h: &Host) -> Totals {
    let mut t = Totals::default();
    let mut held: Vec<(&Sandbox, f64)> = Vec::new();
    for b in h.boxes().iter().filter(|b| !b.is_archived()) {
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
