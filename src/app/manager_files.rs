//! What a manager leaves in its own box (docs/design/new-shell/SPEC.md §4): the reports it
//! writes in `~/reports/` and the wakes it sets in `~/.discobox/wake/`, one file each. Discobox has
//! no scheduler and no job store, so these are the only source: the app lists both folders with
//! `Files` while a manager's page or the panel is showing (and every running manager's while Home
//! is), and reads the newest (or the chosen) report and each wake's first line.
//!
//! A wake's time is its file's modification time, and a file in `.done/` (or any dot file) is
//! not a wake. A stopped manager isn't read, so its pages keep the last read.

use super::{BoxRef, Msg, State};
use crate::client::files::{Entry, FileOp, FileReply};
use crate::client::{ClientError, Result};
use crate::files::transfer::Access;
use std::sync::Arc;

pub const REPORTS: &str = "~/reports";
pub const WAKES: &str = "~/.discobox/wake";

/// How often a manager's folders are read while they show.
const EVERY: f64 = 15.0;
/// A sign-in that is refused won't be let in a few seconds later: ask again after two minutes.
const REFUSED_EVERY: f64 = 120.0;
const MAX_WAKES: usize = 30;
const NOTE_BYTES: usize = 512;
const REPORT_BYTES: usize = 128_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub name: String,
    pub path: String,
    pub modified: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wake {
    pub name: String,
    pub path: String,
    pub modified: Option<f64>,
    /// The note's first line, or the file's name.
    pub title: String,
}

/// A report's text, or why it couldn't be read.
pub type Body = std::result::Result<String, String>;

#[derive(Default)]
pub struct ManagerFiles {
    generation: u64,
    reading: bool,
    next: f64,
    /// Both folders have been read once.
    pub loaded: bool,
    /// Newest first.
    pub reports: Vec<Report>,
    /// Soonest first.
    pub wakes: Vec<Wake>,
    /// The report the person chose; the newest until they do.
    pub selected: Option<String>,
    /// The shown report: its path and text.
    pub body: Option<(String, Body)>,
    /// The newest report's text, for Overview.
    pub latest: Option<String>,
    pub error: Option<String>,
    /// Bumped whenever what is shown changes, so a memoised page redraws.
    pub revision: u64,
}

pub struct Read {
    reports: Vec<Report>,
    wakes: Vec<Wake>,
    latest: Option<String>,
    body: Option<(String, Body)>,
}

pub struct Reply {
    target: BoxRef,
    generation: u64,
    result: Result<Read>,
}

fn missing(error: &ClientError) -> bool {
    let m = error.message.to_lowercase();
    m.contains("not found") || m.contains("no such") || m.contains("404")
}

/// The note's first line, without Markdown's heading marks; the file's name when it has none.
pub fn wake_title(note: &str, name: &str) -> String {
    let line = note.lines().map(|l| l.trim().trim_start_matches('#').trim()).find(|l| !l.is_empty());
    match line {
        Some(line) => line.chars().take(100).collect(),
        None => name.to_owned(),
    }
}

/// The folder's files: not folders, and not dot files (`.done/` holds wakes already taken).
fn files(entries: Vec<Entry>) -> Vec<Entry> {
    entries.into_iter().filter(|e| e.kind == "file" && !e.name.starts_with('.')).collect()
}

pub(crate) async fn list(access: &Access, dir: &str) -> Result<Vec<Entry>> {
    match access.list(dir).await {
        Ok(listing) => Ok(files(listing.entries)),
        Err(error) if missing(&error) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

pub(crate) async fn prefix(access: &Access, path: &str, limit: usize) -> Result<String> {
    match access.request(path, FileOp::ReadPrefix(limit)).await? {
        FileReply::Prefix { bytes, .. } => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        _ => Err(ClientError::new("Missing file")),
    }
}

async fn read(access: Access, want: Option<String>) -> Result<Read> {
    let mut reports: Vec<Report> = list(&access, REPORTS)
        .await?
        .into_iter()
        .map(|e| Report { name: e.name, path: e.path, modified: e.modified })
        .collect();
    // Newest first; by name when the server gives no times (a dated name sorts the same way).
    reports.sort_by(|a, b| {
        b.modified.partial_cmp(&a.modified).unwrap_or(std::cmp::Ordering::Equal).then_with(|| b.name.cmp(&a.name))
    });
    let mut entries = list(&access, WAKES).await?;
    entries.truncate(MAX_WAKES);
    let mut wakes = Vec::new();
    for e in entries {
        let note = prefix(&access, &e.path, NOTE_BYTES).await.unwrap_or_default();
        wakes.push(Wake { title: wake_title(&note, &e.name), name: e.name, path: e.path, modified: e.modified });
    }
    wakes.sort_by(|a, b| {
        let (x, y) = (a.modified.unwrap_or(f64::MAX), b.modified.unwrap_or(f64::MAX));
        x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.name.cmp(&b.name))
    });
    let latest = match reports.first() {
        Some(r) => prefix(&access, &r.path, REPORT_BYTES).await.ok(),
        None => None,
    };
    let path =
        want.filter(|w| reports.iter().any(|r| r.path == *w)).or_else(|| reports.first().map(|r| r.path.clone()));
    let body = match path {
        Some(path) if reports.first().is_some_and(|r| r.path == path) && latest.is_some() => {
            latest.clone().map(|text| (path, Ok(text)))
        }
        Some(path) => {
            let text = prefix(&access, &path, REPORT_BYTES).await.map_err(|e| e.message);
            Some((path, text))
        }
        None => None,
    };
    Ok(Read { reports, wakes, latest, body })
}

impl State {
    pub fn manager_files(&self, target: &BoxRef) -> Option<&ManagerFiles> {
        self.manager_files_by_box.get(&(target.host.clone(), target.id.clone()))
    }

    /// The selected manager's folders are on screen: one of its pages, or the panel.
    fn manager_files_wanted(&self) -> bool {
        self.selected_manager().is_some_and(|(_, b)| b.has_running_runtime())
            && (self.manager_tab().is_page() || self.panel_showing())
    }

    fn read_manager_files(&mut self, target: &BoxRef, now: f64) {
        let Some(host) = self.host(&target.host) else { return };
        let Some(project) = host.project_id.clone() else { return };
        let access =
            Access { client: host.client.clone(), project, sandbox: target.id.clone(), progress: Arc::new(|_| {}) };
        let generation = host.generation;
        let Some(files) = self.manager_files_by_box.get_mut(&(target.host.clone(), target.id.clone())) else { return };
        files.reading = true;
        files.next = now + EVERY;
        let want = files.selected.clone();
        let target = target.clone();
        self.jobs.spawn(move || {
            let result = crate::net::transport::runtime().block_on(read(access, want));
            Msg::ManagerFiles(Reply { target, generation, result })
        });
    }

    /// The managers whose folders are on screen: the selected one's page or panel, and on Home
    /// every running manager in scope. A stopped manager isn't read.
    fn manager_files_targets(&self) -> Vec<BoxRef> {
        let mut out: Vec<BoxRef> = self.selected.clone().filter(|_| self.manager_files_wanted()).into_iter().collect();
        if self.home_showing() {
            let tree = super::managers::derive(self.scoped_hosts().filter(|h| h.connection.is_connected()));
            for m in tree.managers.iter().filter(|m| m.b.has_running_runtime()) {
                let target = BoxRef::new(&m.host.id, &m.b.id);
                if !out.contains(&target) {
                    out.push(target);
                }
            }
        }
        out
    }

    /// Reads the managers' folders while they show, and again every few seconds.
    pub(super) fn tick_manager_files(&mut self, now: f64) -> bool {
        for target in self.manager_files_targets() {
            self.tick_manager_files_of(&target, now);
        }
        false
    }

    fn tick_manager_files_of(&mut self, target: &BoxRef, now: f64) {
        let Some(generation) = self.host(&target.host).map(|h| h.generation) else { return };
        let key = (target.host.clone(), target.id.clone());
        let files =
            self.manager_files_by_box.entry(key).or_insert_with(|| ManagerFiles { generation, ..Default::default() });
        if files.generation != generation {
            *files = ManagerFiles { generation, ..Default::default() };
        }
        if files.reading || files.next > now {
            return;
        }
        self.read_manager_files(target, now);
    }

    /// When the shown managers' folders are next due.
    pub fn manager_files_wake(&self) -> Option<f64> {
        self.manager_files_targets()
            .iter()
            .filter_map(|target| match self.manager_files(target) {
                Some(files) if files.reading => None,
                Some(files) => Some(files.next),
                None => Some(0.0),
            })
            .reduce(f64::min)
    }

    /// Both folders read as empty, for tests.
    #[cfg(test)]
    pub fn set_manager_files_empty_for_test(&mut self, target: &BoxRef) {
        let generation = self.host(&target.host).map_or(0, |h| h.generation);
        let files = ManagerFiles { generation, loaded: true, next: f64::INFINITY, ..Default::default() };
        self.manager_files_by_box.insert((target.host.clone(), target.id.clone()), files);
    }

    /// A report on the Reports page.
    pub fn select_manager_report(&mut self, path: &str) {
        let Some(target) = self.selected.clone().filter(|_| self.selected_manager().is_some()) else { return };
        let key = (target.host.clone(), target.id.clone());
        let Some(files) = self.manager_files_by_box.get_mut(&key) else { return };
        if !files.reports.iter().any(|r| r.path == path) {
            return;
        }
        files.selected = Some(path.to_owned());
        files.revision += 1;
        // Shown at once as loading; the read that follows fills it in.
        files.body = None;
        if !files.reading {
            files.next = 0.0;
        }
        let now = self.now;
        self.tick_manager_files(now);
    }

    pub(super) fn apply_manager_files(&mut self, reply: Reply) {
        let key = (reply.target.host.clone(), reply.target.id.clone());
        let current = self.host(&reply.target.host).map(|h| h.generation);
        let Some(files) = self.manager_files_by_box.get_mut(&key).filter(|f| Some(f.generation) == current) else {
            return;
        };
        files.reading = false;
        files.revision += 1;
        let newest = match &reply.result {
            Ok(read) => Some(read.reports.first().map(|r| {
                let title = crate::ui::psycho::managers::report_title(read.latest.as_deref().unwrap_or(""), &r.name);
                (r.path.clone(), title)
            })),
            Err(_) => None,
        };
        match reply.result {
            Ok(read) => {
                files.loaded = true;
                files.error = None;
                files.reports = read.reports;
                files.wakes = read.wakes;
                files.latest = read.latest;
                // A choice made while this read ran wins: ask again.
                match (&files.selected, &read.body) {
                    (Some(chosen), Some((path, _))) if chosen != path => files.next = 0.0,
                    _ => files.body = read.body,
                }
                if files.selected.as_ref().is_some_and(|p| !files.reports.iter().any(|r| r.path == *p)) {
                    files.selected = None;
                }
            }
            Err(error) => {
                if error.refused() {
                    files.next += REFUSED_EVERY - EVERY;
                }
                files.error = Some(error.message);
            }
        }
        if let Some(newest) = newest {
            let newest = newest.as_ref().map(|(path, title)| (path.as_str(), title.as_str()));
            self.observe_home_report(&reply.target, newest, crate::activity::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wakes_title_is_its_first_line_without_heading_marks_else_its_name() {
        assert_eq!(wake_title("\n## Triage new issues\nLabel them.\n", "triage"), "Triage new issues");
        assert_eq!(wake_title("Nudge reviews\n", "nudge"), "Nudge reviews");
        assert_eq!(wake_title("  \n\n", "nudge-reviews"), "nudge-reviews");
    }

    #[test]
    fn only_plain_files_are_listed_and_dot_entries_are_not() {
        let entry = |name: &str, kind: &str| Entry {
            name: name.into(),
            path: format!("/h/{name}"),
            kind: kind.into(),
            size: 1,
            version: String::new(),
            modified: None,
        };
        let names: Vec<_> = files(vec![
            entry("a.md", "file"),
            entry(".done", "directory"),
            entry(".hidden", "file"),
            entry("sub", "directory"),
        ])
        .into_iter()
        .map(|e| e.name)
        .collect();
        assert_eq!(names, ["a.md"]);
    }

    #[test]
    fn a_listing_reads_modified_at_as_the_servers_rfc3339_date_time() {
        let one = |json: &str| serde_json::from_str::<Entry>(json).unwrap().modified;
        let at = |t: &str| one(&format!(r#"{{"name":"a","path":"/a","type":"file","modifiedAt":"{t}"}}"#));
        assert_eq!(at("2023-11-14T22:13:20Z"), Some(1_700_000_000.0));
        assert_eq!(at("2023-11-14T22:13:20.123456789Z").map(f64::floor), Some(1_700_000_000.0));
        assert_eq!(at("2023-11-14T23:13:20.5+01:00").map(f64::floor), Some(1_700_000_000.0));
        // The guesses are gone: only modifiedAt is read.
        assert_eq!(one(r#"{"name":"a","path":"/a","type":"file","modified":1700000000}"#), None);
        assert_eq!(one(r#"{"name":"a","path":"/a","type":"file"}"#), None);
        // What the demo's Files API sends reads back the same way.
        let sent = serde_json::to_string(&Entry {
            name: "a".into(),
            path: "/a".into(),
            kind: "file".into(),
            size: 1,
            version: String::new(),
            modified: Some(1_700_000_000.0),
        })
        .unwrap();
        assert!(sent.contains(r#""modifiedAt":"2023-11-14T22:13:20Z""#), "{sent}");
        assert_eq!(serde_json::from_str::<Entry>(&sent).unwrap().modified, Some(1_700_000_000.0));
    }
}
