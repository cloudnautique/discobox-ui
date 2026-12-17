//! The Archived section at the foot of the Tasks page: archived boxes the server purges a day
//! after they were archived, with Restore, Purge and a bulk purge of the ticked ones.

use super::boxes::{self, BoxItem};
use crate::app::State;
use serde::Serialize;

/// An archived box in the Archived section.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/taskboard.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ArchivedRow {
    pub item: BoxItem,
    /// *Purged automatically in 5 hr.*
    pub note: String,
    /// Ticked for a bulk purge.
    pub picked: bool,
    /// Restore is available (the computer is connected and the box can be restored).
    pub can_restore: bool,
    pub can_purge: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/taskboard.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ArchivedSection {
    pub open: bool,
    pub rows: Vec<ArchivedRow>,
    pub picked: u32,
    /// What the link purges next: *Purge 2*, or *Purge 2 on Lab* when the ticks span computers.
    pub purge_label: String,
}

/// How long the server keeps an archived box before it purges it.
const KEPT_SECONDS: i64 = 24 * 3_600;

/// When an archived box will be purged: *Purged automatically in 5 hr.* The server's own
/// 24 hours, counted from when it was archived; without that time, the rule alone.
pub fn purge_note(archived_at: Option<i64>, now: i64) -> String {
    let Some(at) = archived_at else {
        return "Purged automatically 24 hours after it was archived.".into();
    };
    match at + KEPT_SECONDS - now {
        ..=0 => "Purged automatically soon.".into(),
        1..=59 => "Purged automatically in under a minute.".into(),
        left @ 60..=3_599 => format!("Purged automatically in {} min.", left / 60),
        left => format!("Purged automatically in {} hr.", (left + 1_800) / 3_600),
    }
}

/// The Archived section over `found`; `narrowed` (a search or filter hides something) keeps it
/// open, since a match folded away would read as no match.
pub(super) fn archived(
    rows: &boxes::Rows,
    s: &State,
    found: Vec<(&crate::app::Host, &crate::model::Sandbox)>,
    narrowed: bool,
) -> ArchivedSection {
    let now = chrono::Utc::now().timestamp();
    let several = s.scoped_hosts().count() > 1;
    // The ticks among the boxes listed here, as `boxes::visible_picks` has them, without listing
    // them all again.
    let listed: Vec<_> = found.iter().map(|(h, b)| crate::app::BoxRef::new(h.id(), &b.id)).collect();
    let picks = s.boxes.visible_picks(&listed);
    let rows: Vec<ArchivedRow> = found
        .into_iter()
        .map(|(h, b)| {
            let target = crate::app::BoxRef::new(h.id(), &b.id);
            let actions = s.boxes.actions_on(h, b);
            ArchivedRow {
                item: rows.item(h, b),
                note: if several {
                    format!("{} · {}", purge_note(b.archived_at(), now), h.name())
                } else {
                    purge_note(b.archived_at(), now)
                },
                picked: s.boxes.is_picked(&target),
                can_restore: actions.contains(&crate::features::boxes::Action::Restore),
                can_purge: actions.contains(&crate::features::boxes::Action::Purge),
            }
        })
        .collect();
    let picked = rows.iter().filter(|r| r.picked).count() as u32;
    let purge_label = match boxes::next_purge(s, &picks) {
        Some((host, ready)) if picks.iter().any(|t| t.host != host) => {
            let name = s.host(&host).map_or(host, |h| h.name().to_owned());
            format!("Purge {} on {name}", ready.len())
        }
        Some((_, ready)) => format!("Purge {}", ready.len()),
        None => format!("Purge {picked}"),
    };
    ArchivedSection { open: s.boxes.archived_open() || narrowed, rows, picked, purge_label }
}
