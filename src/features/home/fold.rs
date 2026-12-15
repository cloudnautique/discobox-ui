//! Folds the raw feed into what *Since you were here* shows: one row per box, with its outcome
//! (docs/design/act5/SPEC.md, Rule 2). The feed keeps every change; only this view folds them.

use super::feed::{FeedEntry, FeedKind};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedOutcome {
    Failed,
    Waiting,
    Working,
    Finished,
    Report,
    Deleted,
    /// Everything with nothing to report, counted: the number of boxes.
    Rollup(usize),
}

/// One folded row, before it is words.
#[derive(Clone, Debug, PartialEq)]
pub struct Folded {
    pub outcome: FeedOutcome,
    pub host: String,
    /// The box it is about (the manager, for a report). None for a roll-up.
    pub box_id: Option<String>,
    /// The box's title in its newest entry, or the report's.
    pub name: String,
    /// The manager's name, for a report.
    pub manager: Option<String>,
    /// *by Codex*, *by Codex, then archived*, *and 1 earlier report*.
    pub sub: Option<String>,
    /// The entry that gave the outcome: the row is dated by it.
    pub at: f64,
}

/// What the app knows of a box now: its name and the agent it runs.
pub struct Known {
    pub name: String,
    pub agent: Option<String>,
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct Key {
    host: String,
    /// The box, or the entry's own title when it names none.
    id: String,
    report: bool,
}

/// `entries` newest first. `known` says what a box is now; `None` means it is gone.
pub fn fold<'a>(
    entries: impl IntoIterator<Item = &'a FeedEntry>,
    known: &dyn Fn(&str, &str) -> Option<Known>,
) -> Vec<Folded> {
    let mut order: Vec<Key> = Vec::new();
    let mut groups: HashMap<Key, Vec<&FeedEntry>> = HashMap::new();
    for e in entries {
        let key = Key {
            host: e.host.clone(),
            id: e.box_id.clone().unwrap_or_else(|| format!("\0{}", e.title)),
            report: e.kind == FeedKind::Report,
        };
        match groups.get_mut(&key) {
            Some(g) => g.push(e),
            None => {
                groups.insert(key.clone(), vec![e]);
                order.push(key);
            }
        }
    }
    let mut rows = Vec::new();
    let mut quiet: Vec<(Key, f64)> = Vec::new();
    for key in order {
        let group = &groups[&key];
        let id = group[0].box_id.as_deref();
        let now = id.and_then(|id| known(&key.host, id));
        match outcome(group) {
            Some((outcome, at, entry)) => {
                let name = group[0].title.clone();
                let sub = match outcome {
                    FeedOutcome::Report => match group.len() - 1 {
                        0 => None,
                        1 => Some("and 1 earlier report".to_owned()),
                        n => Some(format!("and {n} earlier reports")),
                    },
                    FeedOutcome::Deleted => None,
                    _ => {
                        let by = now.as_ref().and_then(|k| k.agent.as_deref()).map(|a| format!("by {a}"));
                        // Archived after the outcome, and not brought back since: a state change
                        // after the archive means it was restored.
                        let archived = group
                            .iter()
                            .find(|e| e.kind != FeedKind::Report)
                            .is_some_and(|newest| newest.kind == FeedKind::Archived && newest.at >= entry.at);
                        match (by, archived) {
                            (Some(by), true) => Some(format!("{by}, then archived")),
                            (Some(by), false) => Some(by),
                            (None, true) => Some("then archived".to_owned()),
                            (None, false) => None,
                        }
                    }
                };
                rows.push(Folded {
                    outcome,
                    host: key.host.clone(),
                    box_id: id.map(str::to_owned),
                    name,
                    manager: (outcome == FeedOutcome::Report).then(|| now.map(|k| k.name)).flatten(),
                    sub,
                    at,
                });
            }
            None => quiet.push((key.clone(), group[0].at)),
        }
    }
    // A manager whose report has a row is not another box that started or stopped.
    quiet.retain(|(k, _)| {
        !rows.iter().any(|r: &Folded| {
            r.outcome == FeedOutcome::Report && r.host == k.host && r.box_id.as_deref() == Some(k.id.as_str())
        })
    });
    let quiet: Vec<f64> = quiet.into_iter().map(|(_, at)| at).collect();
    rows.sort_by(|a, b| b.at.total_cmp(&a.at));
    if let Some(at) = quiet.iter().copied().max_by(f64::total_cmp) {
        rows.push(Folded {
            outcome: FeedOutcome::Rollup(quiet.len()),
            host: String::new(),
            box_id: None,
            name: String::new(),
            manager: None,
            sub: None,
            at,
        });
    }
    rows
}

/// The first outcome that applies to a group (newest entry first), the time it is dated by and
/// the entry that gave it.
fn outcome<'a>(group: &[&'a FeedEntry]) -> Option<(FeedOutcome, f64, &'a FeedEntry)> {
    let latest = group.iter().copied().find(|e| matches!(e.kind, FeedKind::State(_)));
    let state = |e: &FeedEntry| match &e.kind {
        FeedKind::State(s) => s.clone(),
        _ => String::new(),
    };
    if let Some(e) = latest {
        let found = match state(e).as_str() {
            "failed" => Some(FeedOutcome::Failed),
            "waiting" => Some(FeedOutcome::Waiting),
            "working" => Some(FeedOutcome::Working),
            _ => None,
        };
        // A box archived or deleted since is no longer working or waiting (a failure stays news).
        let gone_since = group.iter().any(|g| matches!(g.kind, FeedKind::Archived | FeedKind::Deleted) && g.at >= e.at);
        if let Some(o) = found.filter(|o| *o == FeedOutcome::Failed || !gone_since) {
            return Some((o, e.at, e));
        }
    }
    if let Some(e) = group.iter().copied().find(|e| matches!(&e.kind, FeedKind::State(s) if s == "done")) {
        return Some((FeedOutcome::Finished, e.at, e));
    }
    if let Some(e) = group.iter().copied().find(|e| e.kind == FeedKind::Report) {
        return Some((FeedOutcome::Report, e.at, e));
    }
    group.iter().copied().find(|e| e.kind == FeedKind::Deleted).map(|e| (FeedOutcome::Deleted, e.at, e))
}
