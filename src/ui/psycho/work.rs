//! The work inbox, part of the `boxes` area (docs/PSYCHOSCRIPT.md): leads grouped into state
//! sections, each with the detail the box list has. Drawn by `psycho/boxes/inbox.tsx`.

use super::Action;
use super::boxes::{BoxKey, Light};
use crate::app::{BoxRef, InboxFilter, State};
use crate::work::{self, Family, WorkState};
use serde::{Deserialize, Serialize};

/// `WorkState`: the inbox's sections, in order.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Work {
    NeedsYou,
    Transitioning,
    Working,
    Ready,
    Running,
    Stopped,
    Unknown,
}

impl Work {
    fn of(state: WorkState) -> Work {
        match state {
            WorkState::NeedsYou => Work::NeedsYou,
            WorkState::Transitioning => Work::Transitioning,
            WorkState::Working => Work::Working,
            WorkState::Ready => Work::Ready,
            WorkState::Running => Work::Running,
            WorkState::Stopped => Work::Stopped,
            WorkState::Unknown => Work::Unknown,
        }
    }

    fn state(self) -> WorkState {
        match self {
            Work::NeedsYou => WorkState::NeedsYou,
            Work::Transitioning => WorkState::Transitioning,
            Work::Working => WorkState::Working,
            Work::Ready => WorkState::Ready,
            Work::Running => WorkState::Running,
            Work::Stopped => WorkState::Stopped,
            Work::Unknown => WorkState::Unknown,
        }
    }
}

/// `InboxFilter`.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum WorkFilter {
    All,
    NeedsYou,
    Working,
    Running,
    Stopped,
}

impl From<InboxFilter> for WorkFilter {
    fn from(f: InboxFilter) -> WorkFilter {
        match f {
            InboxFilter::All => WorkFilter::All,
            InboxFilter::NeedsYou => WorkFilter::NeedsYou,
            InboxFilter::Working => WorkFilter::Working,
            InboxFilter::Running => WorkFilter::Running,
            InboxFilter::Stopped => WorkFilter::Stopped,
        }
    }
}

impl From<WorkFilter> for InboxFilter {
    fn from(f: WorkFilter) -> InboxFilter {
        match f {
            WorkFilter::All => InboxFilter::All,
            WorkFilter::NeedsYou => InboxFilter::NeedsYou,
            WorkFilter::Working => InboxFilter::Working,
            WorkFilter::Running => InboxFilter::Running,
            WorkFilter::Stopped => InboxFilter::Stopped,
        }
    }
}

/// A lead box and its family's state.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
    /// The selected box is in this family.
    pub selected: bool,
    /// Boxes other than the lead.
    pub tasks: u32,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct WorkSection {
    pub state: Work,
    /// `Needs you`, `Working`, …
    pub title: String,
    pub collapsed: bool,
    pub leads: Vec<Lead>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct InboxModel {
    pub loaded: bool,
    /// Sections with at least one lead, in order. A collapsed one still lists its leads.
    pub sections: Vec<WorkSection>,
    pub filter: WorkFilter,
    pub search: String,
    /// More than one computer and no scope: rows name their computer.
    pub show_computer: bool,
    /// Every family in scope, before search and filter.
    pub total: u32,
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
        title: lead.title().to_owned(),
        status: work::status_label(source),
        source: (source.key() != lead.key()).then(|| source.title().to_owned()),
        computer: lead.computer.to_string(),
        place,
        activity: source.activity.as_ref().map(|a| a.message.clone()).filter(|m| !m.is_empty()),
        light: indicator.state.into(),
        working: indicator.is_working,
        reachable: s.host(&lead.host).is_some_and(|h| h.connection.is_connected()),
        selected: s.selected.as_ref().is_some_and(|r| f.contains(&r.host, &r.id)),
        tasks: f.task_count() as u32,
    }
}

pub fn model(s: &State, animate_lights: bool) -> InboxModel {
    let families = s.inbox_families();
    let sections = WorkState::ALL
        .into_iter()
        .filter_map(|state| {
            let leads: Vec<Lead> = families.iter().filter(|f| f.state() == state).map(|f| lead(s, f)).collect();
            (!leads.is_empty()).then(|| WorkSection {
                state: Work::of(state),
                title: state.title().to_owned(),
                collapsed: s.inbox_collapsed.contains(&state),
                leads,
            })
        })
        .collect();
    InboxModel {
        loaded: s.loaded(),
        sections,
        filter: s.inbox_filter.into(),
        search: s.search.text.clone(),
        show_computer: s.prefs.scope.is_none() && s.hosts.len() > 1,
        total: s.work_families().len() as u32,
        animate_lights,
    }
}

/// Runs a work inbox action.
pub fn apply(s: &mut State, action: Action) {
    match action {
        Action::OpenLead { key } => {
            if s.host(&key.host).is_some_and(|h| h.boxes.iter().any(|b| b.id == key.id)) {
                s.open_lead(BoxRef::new(&key.host, &key.id));
            }
        }
        Action::ToggleInboxSection { state } => s.toggle_inbox_section(state.state()),
        Action::SetInboxFilter { filter } => s.inbox_filter = filter.into(),
        _ => {}
    }
}
