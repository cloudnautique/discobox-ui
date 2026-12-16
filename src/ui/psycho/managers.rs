//! A manager's header and pages (docs/design/new-shell/SPEC.md §2 and §4): its status, its five
//! tabs, and the Overview, Reports and Jobs pages from what the app already holds. Reports and
//! Jobs read files in the manager's box (slice 8); until then they say they are empty. Drawn by
//! `psycho/workspace/header.tsx` and `psycho/manager/overview.tsx`.

use super::boxes::{self, BoxItem};
use super::shell::{Need, need_of};
use crate::app::{Host, State};
use crate::features::managers::{self, Node};
use crate::features::shell::ManagerTab;
use crate::model::Sandbox;
use serde::{Deserialize, Serialize};

/// What a manager's header adds to header B.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ManagerHeader {
    /// `managerStatus`, under the name: *Stopped*, *Waiting for you* or *Watching*.
    pub status: String,
    /// Something waits for you.
    pub attention: bool,
    pub tab: ManagerTab,
    /// Workers under it, for the pill.
    pub workers: u32,
}

/// A worker on the Overview.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(rename_all = "camelCase")]
pub struct WorkerRow {
    pub item: BoxItem,
    /// Its state and repository.
    pub sub: String,
    /// Pending requests from it.
    pub needs: u32,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ManagerPageModel {
    /// Overview, Reports or Jobs.
    pub tab: ManagerTab,
    pub name: String,
    /// `managerSubtitle`: *Working on <repo> · from <factory>*, or *No repository yet*.
    pub subtitle: String,
    /// The manager's box isn't running: the pages show what was last read.
    pub stopped: bool,
    /// Requests from the manager or its workers.
    pub needs: Vec<Need>,
    pub workers: Vec<WorkerRow>,
    /// The reports and wakes have been read.
    pub files_loaded: bool,
    /// Why they couldn't be read, when they couldn't.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files_error: Option<String>,
    /// Newest first.
    pub reports: Vec<ReportRow>,
    /// The report shown on Reports; its text is the `manager-report` slot.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<ReportView>,
    /// The newest report, for Overview.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest: Option<LatestReport>,
    /// Soonest first.
    pub jobs: Vec<JobRow>,
    pub animate: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ReportRow {
    pub path: String,
    pub name: String,
    /// *Finished 2 hr ago*, or empty when the listing has no time.
    pub finished: String,
    pub selected: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ReportView {
    pub path: String,
    pub name: String,
    pub finished: String,
    /// The report's text: drawn by Rust as Markdown, and here so the page redraws when it changes.
    pub text: String,
    /// The read failed.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(rename_all = "camelCase")]
pub struct LatestReport {
    pub title: String,
    pub finished: String,
    /// Its first paragraph.
    pub summary: String,
    pub path: String,
}

/// One wake the manager has set.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(rename_all = "camelCase")]
pub struct JobRow {
    pub title: String,
    /// The wake file, in the manager's box.
    pub path: String,
    /// *Starts tomorrow · 09:00*, or *Due 2 hr ago* once it has passed.
    pub when: String,
    pub due: bool,
}

/// One line of the panel's Activity: what the manager wrote, when.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ActivityLine {
    pub when: String,
    pub text: String,
}

/// *just now*, *5 min ago*, *2 hr ago*, *3 days ago*.
pub fn ago(seconds: i64) -> String {
    match seconds {
        ..=59 => "just now".into(),
        60..=3_599 => format!("{} min ago", seconds / 60),
        3_600..=86_399 => format!("{} hr ago", seconds / 3_600),
        86_400..=172_799 => "1 day ago".into(),
        _ => format!("{} days ago", seconds / 86_400),
    }
}

/// *Finished 2 hr ago*; empty when the time is unknown.
fn finished(modified: Option<f64>, now: f64) -> String {
    modified.map_or_else(String::new, |at| format!("Finished {}", ago((now - at) as i64)))
}

/// *today · 14:30*, *tomorrow · 09:00*, *Thu · 09:00*, *Dec 21 · 09:00*, in this computer's time.
pub fn wake_when(at: f64, now: f64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let (Some(when), Some(today)) =
        (Local.timestamp_opt(at as i64, 0).single(), Local.timestamp_opt(now as i64, 0).single())
    else {
        return String::new();
    };
    let days = (when.date_naive() - today.date_naive()).num_days();
    let day = match days {
        0 => "today".to_owned(),
        1 => "tomorrow".to_owned(),
        2..=6 => when.format("%a").to_string(),
        _ => format!("{} {}", when.format("%b"), when.day()),
    };
    format!("{day} \u{b7} {}", when.format("%H:%M"))
}

/// A report's title: its first heading, else its file name.
pub fn report_title(text: &str, name: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| l.starts_with('#'))
        .map(|l| l.trim_start_matches('#').trim().to_owned())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| name.to_owned())
}

/// A report's first paragraph: the first run of plain lines after the heading.
pub fn report_summary(text: &str) -> String {
    let mut paragraph: Vec<&str> = Vec::new();
    for line in text.lines().map(str::trim) {
        let plain = !line.is_empty() && !line.starts_with(['#', '|', '-', '*', '>', '`']);
        if plain {
            paragraph.push(line);
        } else if !paragraph.is_empty() {
            break;
        }
    }
    paragraph.join(" ")
}

/// What the manager's folders say, for its pages and the panel.
pub struct FilesView {
    pub loaded: bool,
    pub error: Option<String>,
    pub reports: Vec<ReportRow>,
    pub report: Option<ReportView>,
    pub latest: Option<LatestReport>,
    pub jobs: Vec<JobRow>,
}

pub fn files_view(s: &State, h: &Host, b: &Sandbox) -> FilesView {
    let now = crate::features::usage::unix_now() as f64;
    let Some(files) = s.manager_files(&crate::app::BoxRef::new(h.id(), &b.id)) else {
        return FilesView {
            loaded: false,
            error: None,
            reports: Vec::new(),
            report: None,
            latest: None,
            jobs: Vec::new(),
        };
    };
    let shown = files.body.as_ref().map(|(p, _)| p.as_str());
    let reports: Vec<ReportRow> = files
        .reports
        .iter()
        .map(|r| ReportRow {
            path: r.path.clone(),
            name: r.name.clone(),
            finished: finished(r.modified, now),
            selected: shown == Some(r.path.as_str()),
        })
        .collect();
    let report = files.body.as_ref().and_then(|(path, body)| {
        let r = files.reports.iter().find(|r| r.path == *path)?;
        let (text, error) = match body {
            Ok(text) => (text.clone(), None),
            Err(e) => (String::new(), Some(e.clone())),
        };
        Some(ReportView { path: path.clone(), name: r.name.clone(), finished: finished(r.modified, now), text, error })
    });
    let latest = files.reports.first().zip(files.latest.as_ref()).map(|(r, text)| LatestReport {
        title: report_title(text, &r.name),
        finished: finished(r.modified, now),
        summary: report_summary(text),
        path: r.path.clone(),
    });
    let jobs = files
        .wakes
        .iter()
        .map(|w| {
            let (when, due) = match w.modified {
                Some(at) if at > now => (format!("Starts {}", wake_when(at, now)), false),
                Some(at) => (format!("Due {}", ago((now - at) as i64)), true),
                None => (String::new(), false),
            };
            JobRow { title: w.title.clone(), path: w.path.clone(), when, due }
        })
        .collect();
    FilesView { loaded: files.loaded, error: files.error.clone(), reports, report, latest, jobs }
}

/// The panel's Activity: the reports the manager wrote, newest first.
pub fn activity(s: &State, h: &Host, b: &Sandbox) -> Vec<ActivityLine> {
    let now = crate::features::usage::unix_now() as f64;
    let Some(files) = s.manager_files(&crate::app::BoxRef::new(h.id(), &b.id)) else { return Vec::new() };
    files
        .reports
        .iter()
        .take(6)
        .map(|r| ActivityLine {
            when: r.modified.map_or_else(String::new, |at| ago((now - at) as i64)),
            text: format!("Wrote {}", r.name),
        })
        .collect()
}

fn workers<'a>(h: &'a Host, b: &Sandbox) -> Vec<Node<'a>> {
    managers::derive([h]).managers.into_iter().find(|m| m.b.id == b.id).map(|m| m.workers).unwrap_or_default()
}

/// Pending requests from a box; a manager's also from its workers.
pub fn needs(s: &State, h: &Host, b: &Sandbox) -> Vec<Need> {
    let mine: Vec<&str> = std::iter::once(b.id.as_str()).chain(workers(h, b).iter().map(|w| w.b.id.as_str())).collect();
    s.approvals.host_items(h.id()).filter(|item| mine.contains(&item.sandbox())).map(|item| need_of(h, item)).collect()
}

pub fn header(s: &State, h: &Host, b: &Sandbox) -> ManagerHeader {
    let waiting = !needs(s, h, b).is_empty();
    let status = if !b.has_running_runtime() {
        b.lifecycle().title().to_owned()
    } else if waiting {
        "Waiting for you".into()
    } else {
        "Watching".into()
    };
    ManagerHeader { status, attention: waiting, tab: s.manager_tab(), workers: workers(h, b).len() as u32 }
}

/// Requests waiting on the manager or its workers, for the pill.
pub fn needs_count(s: &State, h: &Host, b: &Sandbox) -> u32 {
    needs(s, h, b).len() as u32
}

pub fn subtitle(b: &Sandbox) -> String {
    let repo = b.tag("repo").map(str::to_owned).or_else(|| b.repository());
    let Some(repo) = repo else { return "No repository yet".into() };
    match b.tag("factory").filter(|f| !f.is_empty()) {
        Some(factory) => format!("Working on {repo} \u{b7} from {factory}"),
        None => format!("Working on {repo}"),
    }
}

/// The workers under a manager, each as a row.
pub fn worker_rows(s: &State, h: &Host, b: &Sandbox) -> Vec<WorkerRow> {
    workers(h, b)
        .iter()
        .map(|w| {
            let item = boxes::item(s, h, w.b);
            let sub = [Some(item.lifecycle_title.clone()), item.repository.clone()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" \u{b7} ");
            WorkerRow { item, sub, needs: s.approvals.count_for_box(h.id(), &w.b.id) as u32 }
        })
        .collect()
}

/// The manager a worker belongs to.
pub fn manager_of<'a>(h: &'a Host, b: &Sandbox) -> Option<&'a Sandbox> {
    managers::derive([h]).managers.into_iter().find(|m| m.workers.iter().any(|w| w.b.id == b.id)).map(|m| m.b)
}

pub fn page(s: &State, h: &Host, b: &Sandbox, animate: bool) -> ManagerPageModel {
    let rows = worker_rows(s, h, b);
    let files = files_view(s, h, b);
    ManagerPageModel {
        tab: s.manager_tab(),
        name: b.title().to_owned(),
        subtitle: subtitle(b),
        stopped: !b.has_running_runtime(),
        needs: needs(s, h, b),
        workers: rows,
        files_loaded: files.loaded,
        files_error: files.error,
        reports: files.reports,
        report: files.report,
        latest: files.latest,
        jobs: files.jobs,
        animate,
    }
}

/// What a script may ask of a manager's pages (`Action::Managers`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ManagersAction {
    Tab {
        tab: ManagerTab,
    },
    /// A report on the Reports page, by its path in the manager's box.
    Report {
        path: String,
    },
    /// *Open in Files* on a report: the Files tab, in its folder.
    ReportInFiles {},
    /// *Open box →* on a worker.
    OpenWorker {
        key: boxes::BoxKey,
    },
}

pub fn apply(s: &mut State, action: ManagersAction) {
    match action {
        ManagersAction::Tab { tab } => s.set_manager_tab(tab),
        ManagersAction::OpenWorker { key } => {
            if s.host(&key.host).and_then(|h| h.find(&key.id)).is_some() {
                s.select(key.as_ref());
            }
        }
        ManagersAction::Report { path } => s.select_manager_report(&path),
        ManagersAction::ReportInFiles {} => {
            s.set_manager_tab(ManagerTab::Files);
            s.load_files(crate::features::managers::files::REPORTS.to_owned());
        }
    }
}
