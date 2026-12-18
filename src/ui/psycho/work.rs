//! The Work page (docs/design/new-shell/SPEC.md §5a): leads grouped into state sections. Drawn by
//! `psycho/work/inbox.tsx`.

use super::boxes::{BoxKey, Light};
use crate::app::State;
use crate::features::shell::Page;
use crate::features::work_inbox::InboxFilter;
use crate::work::{self, Family, WorkState};
use serde::{Deserialize, Serialize};

/// A lead box and its family's state.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/work.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Lead {
    pub key: BoxKey,
    pub title: String,
    /// The status of the box that put the family in its section (`work::status_label`).
    pub status: String,
    /// That box's title when it isn't the lead.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The lead's computer.
    pub computer: String,
    /// The repository (or `repo` tag), then the branch.
    pub place: Vec<String>,
    /// The status box's latest activity message.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    pub light: Light,
    pub working: bool,
    pub reachable: bool,
    /// Boxes other than the lead.
    pub tasks: u32,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/work.ts"))]
#[serde(rename_all = "camelCase")]
pub struct WorkSection {
    pub state: WorkState,
    /// `Needs you`, `Working`, …
    pub title: String,
    pub collapsed: bool,
    /// Its header folds it.
    pub foldable: bool,
    pub leads: Vec<Lead>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/work.ts"))]
#[serde(rename_all = "camelCase")]
pub struct InboxModel {
    pub loaded: bool,
    /// Sections with at least one lead, in order. A collapsed one still lists its leads.
    pub sections: Vec<WorkSection>,
    pub filter: InboxFilter,
    /// More than one computer and no scope: rows name their computer.
    pub show_computer: bool,
    /// Status lights may spin: the window is active and motion isn't reduced.
    pub animate_lights: bool,
}

fn lead(s: &State, f: &Family) -> Lead {
    let lead = &f.lead;
    let source = f.status_source();
    let place = [lead.b.repository().or_else(|| lead.b.tag("repo").map(str::to_string)), lead.b.branch()]
        .into_iter()
        .flatten()
        .collect();
    let indicator = source.indicator();
    Lead {
        key: BoxKey { host: lead.host.to_string(), id: lead.b.id.clone() },
        title: lead.title().into_owned(),
        status: work::status_label(source),
        source: (source.key() != lead.key()).then(|| source.title().into_owned()),
        computer: lead.computer.to_string(),
        place,
        activity: source.activity.as_ref().map(|a| a.message.clone()).filter(|m| !m.is_empty()),
        light: indicator.state.into(),
        working: indicator.is_working,
        reachable: s.host(&lead.host).is_some_and(|h| h.connection().is_connected()),
        tasks: f.task_count() as u32,
    }
}

/// The Work page is open, and no box over it.
pub fn shown(s: &State) -> bool {
    s.shell.page() == Page::Work && s.selected_box().is_none()
}

pub fn model(s: &State, animate_lights: bool) -> InboxModel {
    let families = s.inbox_families();
    let sections = WorkState::ALL
        .into_iter()
        .filter_map(|state| {
            let leads: Vec<Lead> = families.iter().filter(|f| f.state() == state).map(|f| lead(s, f)).collect();
            (!leads.is_empty()).then(|| WorkSection {
                state,
                title: state.title().to_owned(),
                collapsed: s.work_inbox.is_collapsed(state),
                foldable: s.work_inbox.can_collapse(),
                leads,
            })
        })
        .collect();
    InboxModel {
        loaded: s.loaded(),
        sections,
        filter: s.work_inbox.filter(),
        show_computer: s.prefs.scope.is_none() && s.hosts.len() > 1,
        animate_lights,
    }
}

/// What a script may ask of the work inbox (`Action::Work`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/work.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum WorkAction {
    /// Opens a lead: its agent, with its tasks beside it.
    OpenLead {
        key: BoxKey,
    },
    ToggleSection {
        state: WorkState,
    },
    Filter {
        filter: InboxFilter,
    },
}

/// Runs a work inbox action.
pub fn apply(s: &mut State, action: WorkAction) {
    match action {
        WorkAction::OpenLead { key } => {
            if s.find_box(&key.as_ref()).is_some() {
                s.open_lead(key.as_ref());
            }
        }
        WorkAction::ToggleSection { state } => s.work_inbox.toggle(state),
        WorkAction::Filter { filter } => s.work_inbox.set_filter(filter),
    }
}
