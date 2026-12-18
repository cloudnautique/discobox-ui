//! *Since you were here*: the folded feed (docs/design/act5/SPEC.md, Rule 2) as rows to draw.

use super::super::boxes::BoxKey;
use super::*;
use crate::app::State;
use crate::features::home::{FeedOutcome, Known, fold};

/// Every folded row, newest first, the roll-up last.
pub(super) fn rows(s: &State, wall: f64) -> Vec<HomeFeedRow> {
    let since = s.home.since();
    let known = |host: &str, id: &str| {
        let b = s.host(host)?.find(id)?;
        let agent = b.harness_config.as_ref().and_then(|c| c.get("name")).and_then(|n| n.as_str());
        let name = crate::features::boxes::names::shown(&b.title()).name;
        Some(Known { name, agent: agent.filter(|n| !n.is_empty()).map(str::to_owned) })
    };
    let entries = s.home.feed().iter().filter(|e| s.scoped_hosts().any(|h| h.id() == e.host));
    fold(entries, &known)
        .into_iter()
        .map(|f| {
            let key = f
                .box_id
                .as_ref()
                .filter(|id| known(&f.host, id).is_some())
                .map(|id| BoxKey { host: f.host.clone(), id: id.clone() });
            let (icon, lead, strong, rest, go) = match f.outcome {
                FeedOutcome::Failed => (
                    "alert",
                    None,
                    Some(f.name.clone()),
                    Some(" failed".to_owned()),
                    key.map(|key| HomeGo::Box { key }),
                ),
                FeedOutcome::Waiting => (
                    "bell",
                    None,
                    Some(f.name.clone()),
                    Some(" is waiting for you".to_owned()),
                    key.map(|key| HomeGo::Box { key }),
                ),
                FeedOutcome::Working => (
                    "activity",
                    None,
                    Some(f.name.clone()),
                    Some(" is working".to_owned()),
                    key.map(|key| HomeGo::Box { key }),
                ),
                FeedOutcome::Finished => (
                    "check",
                    None,
                    Some(f.name.clone()),
                    Some(" finished".to_owned()),
                    key.map(|key| HomeGo::Box { key }),
                ),
                FeedOutcome::Report => (
                    "doc",
                    Some(format!("{} wrote ", f.manager.clone().unwrap_or_else(|| "A manager".into()))),
                    Some(f.name.clone()),
                    None,
                    key.map(|key| HomeGo::ManagerReports { key }),
                ),
                FeedOutcome::Deleted => ("x", None, Some(f.name.clone()), Some(" deleted".to_owned()), None),
                FeedOutcome::Rollup(n) => (
                    "services",
                    None,
                    None,
                    Some(format!("{n} other {} started or stopped", if n == 1 { "task" } else { "tasks" })),
                    None,
                ),
            };
            let row_key = match (f.outcome, &f.box_id) {
                (FeedOutcome::Rollup(_), _) => "rollup".to_owned(),
                (FeedOutcome::Report, Some(id)) => format!("{}-{id}-report", f.host),
                (_, Some(id)) => format!("{}-{id}", f.host),
                (_, None) => format!("{}-title-{}", f.host, f.name),
            };
            HomeFeedRow {
                key: row_key,
                icon: icon.into(),
                lead,
                strong,
                rest,
                sub: f.sub,
                when: short_ago((wall - f.at).max(0.0) as i64),
                new: since.is_none_or(|since| f.at > since),
                go,
            }
        })
        .collect()
}
