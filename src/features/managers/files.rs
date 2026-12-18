//! What a manager leaves in its own box (docs/design/new-shell/SPEC.md §4): the reports it
//! writes in `~/reports/` and the wakes it sets in `~/.discobox/wake/`, one file each. Discobox has
//! no scheduler and no job store, so these are the only source: the app lists both folders with
//! `Files` while a manager's page or the panel is showing (and every running manager's while Home
//! is), and reads the newest (or the chosen) report and each wake's first line.
//!
//! A wake's time is its file's modification time, and a file in `.done/` (or any dot file) is
//! not a wake. A stopped manager isn't read, so its pages keep the last read.

use crate::app::BoxRef;
use crate::client::files::Entry;
use crate::client::{ClientError, Result};
use crate::features::files::transfer::Access;

pub const REPORTS: &str = "~/reports";
pub const WAKES: &str = "~/.discobox/wake";

/// How often a manager's folders are read while they show.
pub(super) const EVERY: f64 = 15.0;
/// A sign-in that is refused won't be let in a few seconds later: ask again after two minutes.
pub(super) const REFUSED_EVERY: f64 = 120.0;
const MAX_WAKES: usize = 30;
const NOTE_BYTES: usize = 512;
const REPORT_BYTES: usize = 128_000;

/// A report's title: its first heading, else its file name.
pub fn report_title(text: &str, name: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| l.starts_with('#'))
        .map(|l| l.trim_start_matches('#').trim().to_owned())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| name.to_owned())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) modified: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wake {
    name: String,
    pub(crate) path: String,
    pub(crate) modified: Option<f64>,
    /// The note's first line, or the file's name.
    pub(crate) title: String,
}

#[cfg(test)]
impl Wake {
    pub fn for_test(title: &str, at: f64) -> Wake {
        Wake { name: title.into(), path: format!("~/.discobox/wake/{title}"), modified: Some(at), title: title.into() }
    }
}

/// A report's text, or why it couldn't be read.
pub type Body = std::result::Result<String, String>;

#[derive(Default)]
pub struct ManagerFiles {
    /// The folders' reads. The next is due `EVERY` after one starts; a refused one waits
    /// `REFUSED_EVERY` from its start.
    pub(super) poll: crate::data::Poll,
    /// Both folders have been read once.
    pub(crate) loaded: bool,
    /// Newest first.
    pub(crate) reports: Vec<Report>,
    /// Soonest first.
    pub(crate) wakes: Vec<Wake>,
    /// The report the person chose; the newest until they do.
    pub(in crate::features::managers) selected: Option<String>,
    /// The shown report: its path and text.
    pub(crate) body: Option<(String, Body)>,
    /// The newest report's text, for Overview.
    pub(crate) latest: Option<String>,
    pub(crate) error: Option<String>,
    /// Bumped whenever what is shown changes, so a memoised page redraws.
    pub(crate) revision: u64,
}

pub struct Read {
    pub(super) reports: Vec<Report>,
    pub(super) wakes: Vec<Wake>,
    pub(super) latest: Option<String>,
    pub(super) body: Option<(String, Body)>,
}

pub struct Reply {
    pub(super) target: BoxRef,
    pub(super) generation: u64,
    pub(super) result: Result<Read>,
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
    let (bytes, _) = access.read_prefix(path, limit).await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The `limit` soonest wakes, soonest first (an overdue one has the earliest time, so it leads);
/// sorted before it is cut so the soonest is never the one dropped. No time sorts last.
fn soonest(mut entries: Vec<Entry>, limit: usize) -> Vec<Entry> {
    entries.sort_by(|a, b| {
        let (x, y) = (a.modified.unwrap_or(f64::MAX), b.modified.unwrap_or(f64::MAX));
        x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.name.cmp(&b.name))
    });
    entries.truncate(limit);
    entries
}

pub(super) async fn read(access: Access, want: Option<String>) -> Result<Read> {
    let mut reports: Vec<Report> = list(&access, REPORTS)
        .await?
        .into_iter()
        .map(|e| Report { name: e.name, path: e.path, modified: e.modified })
        .collect();
    // Newest first; by name when the server gives no times (a dated name sorts the same way).
    reports.sort_by(|a, b| {
        b.modified.partial_cmp(&a.modified).unwrap_or(std::cmp::Ordering::Equal).then_with(|| b.name.cmp(&a.name))
    });
    let entries = soonest(list(&access, WAKES).await?, MAX_WAKES);
    let mut wakes = Vec::new();
    for e in entries {
        let note = prefix(&access, &e.path, NOTE_BYTES).await.unwrap_or_default();
        wakes.push(Wake { title: wake_title(&note, &e.name), name: e.name, path: e.path, modified: e.modified });
    }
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
    fn the_wake_limit_keeps_the_soonest_even_when_it_comes_last_in_the_listing() {
        let wake = |name: &str, modified: Option<f64>| Entry {
            name: name.into(),
            path: format!("/w/{name}"),
            kind: "file".into(),
            size: 1,
            version: String::new(),
            modified,
        };
        let mut input: Vec<Entry> =
            (0..MAX_WAKES + 3).map(|i| wake(&format!("w{i:02}"), Some(2_000.0 + i as f64))).collect();
        input.push(wake("undated", None));
        input.push(wake("overdue", Some(10.0)));
        input.push(wake("soonest", Some(5.0)));
        let names: Vec<_> = soonest(input, MAX_WAKES).into_iter().map(|e| e.name).collect();
        assert_eq!(names.len(), MAX_WAKES);
        assert_eq!(&names[..3], ["soonest", "overdue", "w00"]);
        assert!(!names.contains(&"undated".to_string()));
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
