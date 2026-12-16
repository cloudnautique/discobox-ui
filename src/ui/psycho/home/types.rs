//! What Home shows: the rows, cards and the model the script draws.

use super::super::boxes::{self, BoxItem, BoxKey};
use serde::{Deserialize, Serialize};

/// One row under *Needs you*, with the button that deals with it.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeNeed {
    /// Unique among the rows, for keys.
    pub id: String,
    pub text: String,
    /// The box it's for, or what is wrong.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The button: *Review*, *Open*, *Harnesses*; none for a row only to read.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<String>,
    /// What the button does.
    pub go: HomeGo,
    /// A second, quieter answer (*Not now*), for a question rather than a problem.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub later: Option<String>,
    /// The managers *Recognise existing managers?* lists, each with a tick (none ticked until
    /// the person ticks it). Empty for every other row.
    pub rows: Vec<RecogniseRow>,
    /// Key suffix of this row's button when it confirms something (`ui::bound::suffix`): empty
    /// for rows that only navigate.
    pub bind: String,
}

/// One manager the question lists: its name and computer are what the box wrote, cleaned.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RecogniseRow {
    pub key: boxes::BoxKey,
    pub name: String,
    pub computer: String,
    pub ticked: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(tag = "to", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HomeGo {
    /// The approval sheet, on that request.
    Request {
        host: String,
        kind: String,
        id: String,
    },
    /// Opens the box; opening a box starts nothing.
    Box {
        key: BoxKey,
    },
    /// A manager's Reports page.
    ManagerReports {
        key: BoxKey,
    },
    Harnesses {},
    /// *Recognise them*: the one-time question about managers this desktop didn't make.
    Recognise {},
    Nothing {},
}

/// The newest request, as a card of its own (DESIGN.md, *Needs-you card*).
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NeedCard {
    pub id: String,
    /// The asking box's avatar.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<boxes::Avatar>,
    /// *Triage 4 new issues wants to open a pull request*.
    pub title: String,
    /// *to acme/web with your GitHub credential · asked 5 min ago by a worker of terraform-manager*.
    pub detail: String,
    /// The branch, when the box has one.
    pub chips: Vec<String>,
    /// What *Review* does.
    pub go: HomeGo,
    /// Allow once and Deny answer here: a repository-scoped GitHub request. Anything else shows
    /// only *Review*, which opens the sheet.
    pub inline: bool,
    /// What the card shows (`words::card_fingerprint`): Allow once and Deny carry it back.
    pub shown: String,
    /// Key suffix of the card's controls (`ui::bound::suffix`): another request, or the same one
    /// drawn with other content, gets other keys.
    pub bind: String,
    /// An answer is on its way: `allow` or `deny`.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<String>,
    /// Why the last answer didn't go through.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// An answered card, for the moment it stays to say what happened.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AnsweredCard {
    pub title: String,
    /// *Allowed once* or *Denied*.
    pub result: String,
}

/// A worker under a manager's card.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeWorker {
    pub key: BoxKey,
    pub name: String,
    /// For its light, drawn as the sidebar draws it.
    pub item: BoxItem,
    /// The live status written into its name, shown after it: *Running tests*.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
    /// *working*, *done*, *idle*, *waiting*, *stopped*, …
    pub state: String,
    /// *ready* when it says its work is ready, else *—*: the listing carries no git state, so
    /// *+N −M*, *dirty* and *clean* have nothing to come from yet.
    pub diff: String,
    /// *8.6 GiB*, when the listing reports it.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk: Option<String>,
}

/// A manager's newest report.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeReport {
    pub title: String,
    /// Its first paragraph.
    pub summary: String,
    /// *Report · 5 min ago*.
    pub when: String,
}

/// A manager's card.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeManager {
    pub key: BoxKey,
    pub name: String,
    pub item: BoxItem,
    /// *Next: today · 16:30 · Triage new issues*, from the soonest wake.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<HomeReport>,
    /// Its folders have been read, so no report means none was written.
    pub files_loaded: bool,
    /// Stopped: its folders aren't read, and what was last read shows.
    pub stopped: bool,
    /// *Running · 3 workers working*, *Running · 1 worker waiting on you*, *Running · nothing to do
    /// until 18:00*, or *Stopped*.
    pub status: String,
    /// At most four, ordered waiting, failed, working, done, stopped.
    pub workers: Vec<HomeWorker>,
    /// Workers past those four: *N more workers*, which opens the manager.
    pub more_workers: usize,
    /// A 44 px line rather than a card: with four or more managers, one with nothing going on.
    pub quiet: bool,
    /// *Last report 2 days ago*, or *No reports yet*, for its line.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_report: Option<String>,
    /// Events per hour over the last 24, oldest first, scaled so the busiest hour is 100. Events are
    /// the feed's, about this manager or its workers.
    pub activity: Vec<u8>,
    /// Their number, for the chart's accessible name.
    pub activity_events: usize,
}

/// Hourly event counts over the last 24 hours (oldest first) for a set of boxes, scaled to 0–100,
/// and how many events there were.
pub fn activity_bars(
    feed: &[crate::features::home::FeedEntry],
    host: &str,
    boxes: &[&str],
    wall: f64,
) -> (Vec<u8>, usize) {
    let mut counts = [0u32; 24];
    let mut total = 0;
    for e in feed.iter().filter(|e| e.host == host && e.box_id.as_deref().is_some_and(|b| boxes.contains(&b))) {
        let hours = ((wall - e.at).max(0.0) / 3_600.0) as usize;
        if hours < 24 {
            counts[23 - hours] += 1;
            total += 1;
        }
    }
    let busiest = counts.iter().copied().max().unwrap_or(0).max(1);
    (counts.iter().map(|c| (c * 100 / busiest) as u8).collect(), total)
}

/// One row of *Since you were here*: a box's outcome, or the roll-up of the rest.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeFeedRow {
    /// Which row this is, whatever lands above it: the computer, the box (or the title for an
    /// entry about none) and whether it is a report; `rollup` for the roll-up. A held press stays
    /// on its row (docs/REVIEW.md P3).
    pub key: String,
    /// `alert`, `bell`, `activity`, `check`, `doc`, `x` or `services`.
    pub icon: String,
    /// *web-manager wrote *.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    /// The name or title: the only semibold part.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strong: Option<String>,
    /// * finished*.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rest: Option<String>,
    /// *by Codex, then archived*.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    /// *2 min*, *3 hr*.
    pub when: String,
    /// Newer than the last time Home was looked at.
    pub new: bool,
    /// What the row opens; absent when there is nothing to open.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub go: Option<HomeGo>,
}

/// One computer's row under *Your computers*: it opens Pool resources.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeComputer {
    pub host: String,
    pub name: String,
    /// *6 running · 5 stopped · 39.9 GiB*, or *4 stopped · 2 of them hold 10.9 GiB* when stopped
    /// boxes hold a lot. A zero count is left out.
    pub line: String,
    /// Stopped boxes hold a lot: *Review* selects them.
    pub review: bool,
}

/// The harness new managers run.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeHarness {
    pub name: String,
    /// *Checked · runs new managers*, or the sign-in's state (`Login::title`) when not checked.
    pub note: String,
}

/// A run of the briefing sentence: the key facts are `strong`, the rest `text-secondary`.
#[derive(Clone, Debug, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BriefingRun {
    pub text: String,
    pub strong: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeModel {
    /// *Good morning.* before 12:00, *Good afternoon.* before 18:00, else *Good evening.*
    pub greeting: String,
    /// *Monday, 14 December*, from the local clock.
    pub date: String,
    /// At most two sentences, from fixed templates over what the feed holds; empty while loading.
    pub briefing: Vec<BriefingRun>,
    /// The feed's heading: *Since yesterday* when the last visit was yesterday.
    pub feed_title: String,
    /// `loading`, `unreadable` (this sign-in can't list harnesses), `firstRun` (no managers yet),
    /// `ready` or `noHarness` (managers, none set up).
    pub state: String,
    /// The harness that is set up, when one is.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harness: Option<HomeHarness>,
    pub needs: Vec<HomeNeed>,
    /// The newest request, as a card.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<NeedCard>,
    /// The card just answered, for two seconds.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answered: Option<AnsweredCard>,
    /// Requests besides the card: *N more need you*.
    pub more: usize,
    pub managers: Vec<HomeManager>,
    /// Every folded row, newest first, the roll-up last.
    pub feed: Vec<HomeFeedRow>,
    /// How many rows show before *Show N more*: 6, or 3 in one column.
    pub feed_shown: usize,
    /// *Show N more* was pressed: all of them show.
    pub feed_open: bool,
    /// Every computer, those with *Review* first.
    pub computers: Vec<HomeComputer>,
    /// *N more* under the computers was pressed: all of them show; else four.
    pub computers_open: bool,
    /// A Getting started box already exists (found on the server): *Continue in Getting started*,
    /// not a new run through step 1.
    pub resume: bool,
    /// `one` under 860 wide, `two` up to 1279, `wide` from 1280: the right column is 400 and
    /// manager cards go two across.
    pub columns: String,
    /// Status lights may spin.
    pub animate: bool,
}

/// What a script may ask of Home (`Action::Home`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/home.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum HomeAction {
    /// *Review* under a computer: selects its stopped boxes that hold a lot of disk.
    Review { host: String },
    /// *Recognise existing managers* on Home: records the managers it listed ticked, and only
    /// those, as the person's own. None is *Not now*; either way the question is not asked again.
    Recognise { ids: Vec<BoxKey> },
    /// A tick beside a manager in that list.
    RecogniseToggle { key: BoxKey },
    /// *Show N more* under the feed: all its rows show until Home is left.
    FeedMore {},
    /// *N more* under the computers: all of them show until Home is left.
    ComputersMore {},
}
