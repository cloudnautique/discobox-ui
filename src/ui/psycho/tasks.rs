//! The task rail's task list, part of the workspace: the family's issue and pull request links
//! and a card for each task box. Drawn by `psycho/tasks/list.tsx`. The rail's frame (side by
//! side, or stacked when narrow), the task pane and the network pane stay in `ui::task_rail`.

use super::Action;
use super::boxes::{BoxKey, Light};
use crate::app::{BoxRef, State};
use crate::features::task_rail::Surface;
use crate::work::{self, Family};
use rune::Tx;
use serde::Serialize;

/// An issue or pull request of a piece of work, opened in the browser.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskLink {
    /// `Issue #12`, `PR #18`.
    pub label: String,
    pub url: String,
}

/// A task box's card.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskCard {
    pub key: BoxKey,
    pub title: String,
    /// The `job` tag and the status (`review · Stopped`), or just the status.
    pub note: String,
    /// The box's latest activity message.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    pub light: Light,
    pub working: bool,
    /// The selected box: its card isn't pressable.
    pub current: bool,
}

/// One issue or pull request under the lead, with the task boxes that carry it.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskWork {
    /// The work's title, above its links; none when it has no issue or pull request.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub links: Vec<TaskLink>,
    pub tasks: Vec<TaskCard>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskListModel {
    /// Boxes other than the lead.
    pub count: u32,
    /// The lead's title.
    pub lead: String,
    pub work: Vec<TaskWork>,
    /// Status lights may spin: the window is active and motion isn't reduced.
    pub animate_lights: bool,
}

fn links(w: &work::Work) -> Vec<TaskLink> {
    let issue = w.id.issue.and_then(|n| Some((format!("Issue #{n}"), w.github_url(n, false)?)));
    let pulls = w.pull_requests.iter().filter_map(|n| Some((format!("PR #{n}"), w.github_url(*n, true)?)));
    issue.into_iter().chain(pulls).map(|(label, url)| TaskLink { label, url }).collect()
}

pub fn model(s: &State, family: &Family, animate_lights: bool) -> TaskListModel {
    let work = family
        .work
        .iter()
        .map(|w| {
            let referenced = w.id.issue.is_some() || !w.pull_requests.is_empty();
            let tasks = w
                .boxes
                .iter()
                .filter(|item| item.key() != family.lead.key())
                .map(|item| {
                    let state = work::status_label(item);
                    let indicator = item.indicator();
                    TaskCard {
                        key: BoxKey { host: item.host.to_string(), id: item.b.id.clone() },
                        title: item.title().to_owned(),
                        note: item
                            .b
                            .tag("job")
                            .filter(|job| !job.is_empty())
                            .map_or(state.clone(), |job| format!("{job} · {state}")),
                        activity: item.activity.as_ref().map(|a| a.message.clone()).filter(|m| !m.is_empty()),
                        light: indicator.state.into(),
                        working: indicator.is_working,
                        current: s.selection.selected() == Some(&BoxRef::new(&item.host, &item.b.id)),
                    }
                })
                .collect();
            TaskWork { title: referenced.then(|| w.title()), links: links(w), tasks }
        })
        .collect();
    TaskListModel { count: family.task_count() as u32, lead: family.lead.title().to_owned(), work, animate_lights }
}

/// Runs a task list action. The list shows only while the rail is visible on its task surface.
pub fn apply(s: &mut State, action: Action, tx: Option<&mut Tx>) {
    if !s.task_rail_visible() || !matches!(s.task_rail.surface(), Surface::Tasks) {
        return;
    }
    match action {
        Action::OpenTask { key } => s.open_task(BoxRef::new(&key.host, &key.id)),
        Action::ToggleTaskServices {} => s.toggle_task_services(),
        Action::OpenTaskLink { url } => {
            let listed = s
                .selected_family()
                .is_some_and(|family| family.work.iter().any(|w| links(w).iter().any(|link| link.url == url)));
            if let (true, Some(tx)) = (listed, tx)
                && let Err(e) = tx.open_url(&url)
            {
                s.notice = Some((e.to_string(), true));
            }
        }
        _ => {}
    }
}
