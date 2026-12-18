//! A manager's header and its Reports (Act 6, §2): its status, *Chat* and *Reports*, and the
//! reports it wrote in its box. Drawn by `psycho/workspace/header.tsx` and
//! `psycho/manager/reports.tsx`; its schedule and tasks are in the pane (`pane.rs`).

use super::boxes;
use super::shell::{Need, need_of};
use crate::app::{BoxRef, Host, State};
use crate::features::managers::{Node, Tree};
use crate::features::shell::ManagerTab;
use crate::model::Sandbox;
use serde::{Deserialize, Serialize};

/// What a manager's header adds to header B (Act 6, §2): its status, *Chat* and *Reports*, and on
/// the right the panel icon, *Terminal* and *Needs you N*.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ManagerHeader {
    /// Under the name: *2 things waiting on you*, *3 tasks running*, *Working*, *Ready*, or its
    /// state when it isn't running (*Stopped*).
    pub status: String,
    /// Something waits for you.
    pub attention: bool,
    /// It or a task of its is working: the light is lit.
    pub busy: bool,
    pub tab: ManagerTab,
    /// The pane shows its terminal: *Terminal* is lit.
    pub terminal: bool,
    /// *Terminal*'s shortcut, as this platform writes it.
    pub terminal_shortcut: String,
    /// The pane is showing; the panel icon hides it.
    pub pane: bool,
    /// The panel icon's shortcut.
    pub pane_shortcut: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/managers.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ManagerPageModel {
    pub name: String,
    /// The manager's box isn't running: the page shows what was last read.
    pub stopped: bool,
    /// The reports have been read.
    pub files_loaded: bool,
    /// Why they couldn't be read, when they couldn't.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files_error: Option<String>,
    /// Newest first.
    pub reports: Vec<ReportRow>,
    /// The report shown; its text is the `manager-report` slot.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<ReportView>,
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

pub use crate::features::managers::files::report_title;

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

/// What the manager's reports folder says, for Reports.
pub struct FilesView {
    pub loaded: bool,
    pub error: Option<String>,
    pub reports: Vec<ReportRow>,
    pub report: Option<ReportView>,
}

pub fn files_view(s: &State, h: &Host, b: &Sandbox) -> FilesView {
    let now = crate::features::usage::unix_now() as f64;
    let Some(files) = s.manager_files(&BoxRef::new(h.id(), &b.id)) else {
        return FilesView { loaded: false, error: None, reports: Vec::new(), report: None };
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
    FilesView { loaded: files.loaded, error: files.error.clone(), reports, report }
}

/// The workers of the manager `b`, from its computer's tree; none for any other box.
pub fn workers<'t, 'a>(tree: &'t Tree<'a>, h: &Host, b: &Sandbox) -> &'t [Node<'a>] {
    tree.group(&BoxRef::new(h.id(), &b.id)).map_or(&[], |m| &m.workers)
}

/// Pending requests from a box and, when it is a manager, from its `workers`.
pub fn needs(s: &State, h: &Host, b: &Sandbox, workers: &[Node]) -> Vec<Need> {
    let mine: Vec<&str> = std::iter::once(b.id.as_str()).chain(workers.iter().map(|w| w.b.id.as_str())).collect();
    s.approvals.host_items(h.id()).filter(|item| mine.contains(&item.sandbox())).map(|item| need_of(h, item)).collect()
}

/// The line under a manager's name: what waits on you, else its running tasks, else whether it
/// works. `waiting` counts the requests from it and its `workers`.
pub fn status(s: &State, h: &Host, b: &Sandbox, workers: &[Node], waiting: u32) -> (String, bool) {
    let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    if !b.has_running_runtime() {
        return (b.lifecycle().title().to_owned(), false);
    }
    if waiting > 0 {
        return (plural(waiting as usize, "thing waiting on you", "things waiting on you"), true);
    }
    let running = workers.iter().filter(|w| w.b.has_running_runtime()).count();
    if running > 0 {
        return (plural(running, "task running", "tasks running"), true);
    }
    if boxes::item(s, h, b).working { ("Working".into(), true) } else { ("Ready".into(), false) }
}

/// `waiting` counts the requests from the manager and its `workers`.
pub fn header(s: &State, h: &Host, b: &Sandbox, workers: &[Node], waiting: u32) -> ManagerHeader {
    let (status, busy) = status(s, h, b, workers, waiting);
    ManagerHeader {
        status,
        attention: waiting > 0,
        busy,
        tab: s.manager_tab(),
        terminal: s.pane_shows()
            == Some(crate::features::shell::PaneShows::Manager(crate::features::shell::ManagerPaneTab::Terminal)),
        terminal_shortcut: crate::keys::display(crate::keys::TERMINAL_CHORD),
        pane: s.pane_shows().is_some(),
        pane_shortcut: crate::keys::display(crate::keys::PANEL_CHORD),
    }
}

pub fn page(s: &State, h: &Host, b: &Sandbox, animate: bool) -> ManagerPageModel {
    let files = files_view(s, h, b);
    ManagerPageModel {
        name: b.title().into_owned(),
        stopped: !b.has_running_runtime(),
        files_loaded: files.loaded,
        files_error: files.error,
        reports: files.reports,
        report: files.report,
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
    /// *Open in Files* on a report: the pane's Files tab, in its folder.
    ReportInFiles {},
}

pub fn apply(s: &mut State, action: ManagersAction) {
    match action {
        ManagersAction::Tab { tab } => s.set_manager_tab(tab),
        ManagersAction::Report { path } => s.select_manager_report(&path),
        ManagersAction::ReportInFiles {} => {
            s.show_manager_in_pane(crate::features::shell::ManagerPaneTab::Files);
            s.load_files(crate::features::managers::files::REPORTS.to_owned());
        }
    }
}
