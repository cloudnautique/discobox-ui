//! Home of the new shell (docs/design/new-shell/SPEC.md §5), drawn by `psycho/shell/home.tsx`:
//! what needs you, each manager with its next job, latest report and workers, what changed since
//! you were here, and your computers; or, before the first manager, the way in.
//!
//! Its buttons are mostly the sidebar's (`ShellReview`, `SelectBox`, `HarnessesTab`,
//! `ShellNewManager`); `HomeReview` is its own.

use super::Action;
use super::boxes::{self, BoxItem, BoxKey};
use crate::activity::Activity;
use crate::app::State;
use crate::app::harness_check::Outcome;
use crate::app::home::{agent_state, totals};
use crate::app::managers;
use crate::app::shell::Health;
use crate::app::{BoxRef, Host};
use crate::model::Sandbox;
use crate::resources::{Sort, bytes};
use serde::Serialize;

/// One row under *Needs you*, with the button that deals with it.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
    Harnesses {},
    Nothing {},
}

/// A worker under a manager's card.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeWorker {
    pub key: BoxKey,
    pub name: String,
    /// For its light, drawn as the sidebar draws it.
    pub item: BoxItem,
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
    pub workers: Vec<HomeWorker>,
}

/// One line of *Since you were here*.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeFeedRow {
    pub text: String,
    /// *2 min*, *3 hr*.
    pub when: String,
    /// Newer than the last time Home was looked at.
    pub new: bool,
}

/// One computer under *Your computers*.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeComputer {
    pub host: String,
    pub name: String,
    /// *3 running · 7 stopped*.
    pub counts: String,
    /// *48.0 GiB across 10 boxes*.
    pub disk: String,
    /// *3 stopped boxes hold 21.0 GiB*, when some do.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
}

/// The harness new managers run.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeHarness {
    pub name: String,
    /// *Checked · runs new managers*, or the sign-in's state (`Login::title`) when not checked.
    pub note: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeModel {
    /// `loading`, `unreadable` (this sign-in can't list harnesses), `firstRun` (no managers yet),
    /// `ready` or `noHarness` (managers, none set up).
    pub state: String,
    /// The harness that is set up, when one is.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harness: Option<HomeHarness>,
    pub needs: Vec<HomeNeed>,
    pub managers: Vec<HomeManager>,
    /// Newest first.
    pub feed: Vec<HomeFeedRow>,
    pub computers: Vec<HomeComputer>,
    /// A Getting started box already exists (found on the server): *Continue in Getting started*,
    /// not a new run through step 1.
    pub resume: bool,
    /// The feed and the computers sit side by side.
    pub wide: bool,
    /// Status lights may spin.
    pub animate: bool,
}

/// Home is the page showing: chosen from the sidebar, or what is left when no box is open.
pub fn shown(s: &State) -> bool {
    s.home_showing()
}

/// The set-up harness new managers run: the default if it is set up, else the first that is.
fn harness(s: &State) -> Option<HomeHarness> {
    let mut first = None;
    for h in s.scoped_hosts().filter(|h| h.connection.is_connected()) {
        let Some(state) = s.shell.configs(&h.id) else { continue };
        for c in state.configs.iter().flatten().filter(|c| c.configured != Some(false)) {
            let is_default = state.default.as_deref() == Some(&c.id);
            let checked = s.harness_check(&h.id, &c.id).is_some_and(|c| c.outcome == Outcome::Passed);
            let note = format!(
                "{}{}",
                if checked { "Checked" } else { s.harness_login(&h.id, c).title() },
                if is_default { " \u{b7} runs new managers" } else { "" }
            );
            let found = HomeHarness { name: c.name.clone(), note };
            if is_default {
                return Some(found);
            }
            first.get_or_insert(found);
        }
    }
    first
}

/// *2 min*, *3 hr*, *1 day*: the feed's short form of `ago`.
pub fn short_ago(seconds: i64) -> String {
    match seconds {
        ..=59 => "now".into(),
        60..=3_599 => format!("{} min", seconds / 60),
        3_600..=86_399 => format!("{} hr", seconds / 3_600),
        86_400..=172_799 => "1 day".into(),
        _ => format!("{} days", seconds / 86_400),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn needs(s: &State, state: &str, wall: f64) -> Vec<HomeNeed> {
    let mut out = Vec::new();
    match state {
        "noHarness" => out.push(HomeNeed {
            id: "harness".into(),
            text: "No harness is ready".into(),
            detail: Some(
                "Every box runs a harness. Sign one in and run its check before you ask for another manager.".into(),
            ),
            button: Some("Harnesses".into()),
            go: HomeGo::Harnesses {},
        }),
        "unreadable" => out.push(HomeNeed {
            id: "harness".into(),
            text: "Harnesses can\u{2019}t be read with this sign-in, so their state isn\u{2019}t shown.".into(),
            detail: None,
            button: None,
            go: HomeGo::Nothing {},
        }),
        _ => {}
    }
    // *Nothing needs you* would be a guess.
    if s.approvals.error().is_some() {
        out.push(HomeNeed {
            id: "requests".into(),
            text: "Couldn\u{2019}t read requests.".into(),
            detail: None,
            button: None,
            go: HomeGo::Nothing {},
        });
    }
    if let Some(need) = super::shell::proposal_need(s) {
        out.push(HomeNeed {
            id: format!("request-{}-{}-{}", need.host, need.kind, need.id),
            text: need.short,
            detail: Some(need.box_name),
            button: Some("Review".into()),
            go: HomeGo::Request { host: need.host, kind: need.kind, id: need.id },
        });
    }
    for h in s.scoped_hosts() {
        for item in s.approvals.host_items(&h.id) {
            let need = super::shell::need_of(h, item);
            out.push(HomeNeed {
                id: format!("request-{}-{}-{}", need.host, need.kind, need.id),
                text: need.short,
                detail: Some(need.box_name),
                button: Some("Review".into()),
                go: HomeGo::Request { host: need.host, kind: need.kind, id: need.id },
            });
        }
    }
    let several = s.scoped_hosts().filter(|h| h.connection.is_connected()).count() > 1;
    for h in s.scoped_hosts().filter(|h| h.connection.is_connected()) {
        // With more than one computer, a row says which.
        let on = |detail: Option<String>| match (several, detail) {
            (false, detail) => detail,
            (true, Some(d)) => Some(format!("{} \u{b7} {d}", h.name)),
            (true, None) => Some(h.name.clone()),
        };
        for b in h.boxes.iter().filter(|b| !b.is_archived()) {
            let key = BoxKey::of(h, b);
            let open = |id: String, text: String, detail: Option<String>| HomeNeed {
                id,
                text,
                detail,
                button: Some("Open".into()),
                go: HomeGo::Box { key: key.clone() },
            };
            if b.needs_attention() || b.needs_repair() {
                let detail = b.runtime.error_message.clone().filter(|m| !m.is_empty()).or_else(|| b.repair_tooltip());
                out.push(open(format!("error-{}-{}", h.id, b.id), format!("{} has a problem", b.title()), on(detail)));
            } else if agent_state(b, wall) == "waiting" && s.approvals.count_for_box(&h.id, &b.id) == 0 {
                let label = Activity::of(b, 0, true, wall).label;
                out.push(open(
                    format!("input-{}-{}", h.id, b.id),
                    format!("{} is waiting for you", b.title()),
                    on(Some(label)),
                ));
            }
        }
    }
    out
}

fn worker(s: &State, h: &Host, b: &Sandbox, wall: f64) -> HomeWorker {
    HomeWorker {
        key: BoxKey::of(h, b),
        name: b.title().to_owned(),
        item: boxes::item(s, h, b),
        state: agent_state(b, wall).into(),
        diff: if b.tag("ready").is_some() { "ready".into() } else { "\u{2014}".into() },
        disk: Sort::Disk.reading(b).map(|n| bytes(Some(n))),
    }
}

fn manager(s: &State, m: &managers::Manager, wall: f64) -> HomeManager {
    let files = s.manager_files(&BoxRef::new(&m.host.id, &m.b.id));
    let next = files.and_then(|f| {
        let w = f.wakes.iter().find(|w| w.modified.is_some_and(|at| at >= wall)).or_else(|| f.wakes.first())?;
        Some(match w.modified {
            Some(at) if at >= wall => format!("Next: {} \u{b7} {}", super::managers::wake_when(at, wall), w.title),
            Some(at) => format!("Due {} \u{b7} {}", super::managers::ago((wall - at) as i64), w.title),
            None => format!("Next: {}", w.title),
        })
    });
    let report = files.and_then(|f| {
        let r = f.reports.first()?;
        let text = f.latest.as_deref().unwrap_or("");
        let when = r.modified.map_or_else(
            || "Report".to_owned(),
            |at| format!("Report \u{b7} {}", super::managers::ago((wall - at).max(0.0) as i64)),
        );
        Some(HomeReport {
            title: super::managers::report_title(text, &r.name),
            summary: super::managers::report_summary(text),
            when,
        })
    });
    HomeManager {
        key: BoxKey::of(m.host, m.b),
        name: m.b.title().to_owned(),
        item: boxes::item(s, m.host, m.b),
        next,
        report,
        files_loaded: files.is_some_and(|f| f.loaded),
        stopped: !m.b.has_running_runtime(),
        workers: m.workers.iter().map(|w| worker(s, w.host, w.b, wall)).collect(),
    }
}

fn computers(s: &State) -> Vec<HomeComputer> {
    s.scoped_hosts()
        .filter(|h| h.connection.is_connected() && h.loaded)
        .map(|h| {
            let t = totals(h);
            HomeComputer {
                host: h.id.clone(),
                name: h.name.clone(),
                counts: format!("{} running \u{b7} {} stopped", t.running, t.stopped),
                disk: format!("{} across {}", bytes(Some(t.disk)), plural(t.boxes as usize, "box", "boxes")),
                held: (!t.held.is_empty()).then(|| {
                    format!(
                        "{} {} {}",
                        plural(t.held.len(), "stopped box", "stopped boxes"),
                        if t.held.len() == 1 { "holds" } else { "hold" },
                        bytes(Some(t.held_disk))
                    )
                }),
            }
        })
        .collect()
}

fn feed(s: &State, wall: f64) -> Vec<HomeFeedRow> {
    let since = s.shell.home.since;
    s.shell
        .home
        .feed
        .iter()
        .filter(|e| s.scoped_hosts().any(|h| h.id == e.host))
        .map(|e| HomeFeedRow {
            text: e.text.clone(),
            when: short_ago((wall - e.at).max(0.0) as i64),
            new: since.is_none_or(|since| e.at > since),
        })
        .collect()
}

/// Home's width, beside the sidebar, at which the feed and the computers sit side by side: a
/// 1100 px window with the sidebar showing.
pub const WIDE: f32 = 860.0;

pub fn model(s: &State, width: f32, animate: bool) -> HomeModel {
    let wall = crate::activity::now();
    let tree = managers::derive(s.scoped_hosts());
    let managers: Vec<HomeManager> = tree.managers.iter().map(|m| manager(s, m, wall)).collect();
    let state = match (s.harness_health(), managers.is_empty()) {
        (Health::Loading, _) => "loading",
        (Health::Unreadable, _) => "unreadable",
        (_, true) => "firstRun",
        (Health::None, false) => "noHarness",
        (Health::Ready, false) => "ready",
    };
    HomeModel {
        state: state.into(),
        harness: harness(s),
        needs: needs(s, state, wall),
        managers,
        feed: feed(s, wall),
        computers: computers(s),
        resume: s.onboarding_box().is_some(),
        wide: width >= WIDE,
        animate,
    }
}

/// Home's own buttons.
pub fn apply(s: &mut State, action: Action) {
    if let Action::HomeReview { host } = action {
        s.review_held_boxes(&host);
    }
}
