//! The task rail's list and the header of the task open in it, drawn by `psycho/work/rail.tsx`: the
//! family's issue and pull request links and a card for each task box. The rail's frame and what a
//! task shows (terminal, files, changes, services) are `ui::task_rail`'s.

use super::TasksAction;
use super::boxes::{BoxKey, Light};
use crate::app::{BoxRef, State};
use crate::features::boxes::Action as BoxAction;
use crate::features::task_rail::{Pane, TaskTab};
use crate::ui::bound::suffix;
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

/// The open task's *Start Box*; none while the box can't be started at all.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
pub struct TaskStart {
    pub enabled: bool,
    /// Ends the button's key, so a held press never starts another task (`ui::bound`).
    pub bind: String,
}

/// *Review approvals (2)* for the open task.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
pub struct TaskReview {
    pub count: u32,
    pub bind: String,
}

/// The open task, over its terminal, files, changes or services.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskHeaderModel {
    pub key: BoxKey,
    pub title: String,
    pub tab: TaskTab,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<TaskStart>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<TaskReview>,
}

pub fn header(s: &State, pane: &Pane) -> TaskHeaderModel {
    let target = pane.target();
    let title = s.box_title(target);
    let count = s.approvals.count_for_box(&target.host, &target.id);
    TaskHeaderModel {
        key: BoxKey { host: target.host.clone(), id: target.id.clone() },
        tab: pane.tab(),
        start: s.find_box(target).filter(|b| BoxAction::Start.available(b)).map(|_| TaskStart {
            enabled: s.can_box_action(target, BoxAction::Start),
            bind: suffix(&["start", &target.host, &target.id, &title]),
        }),
        review: (count > 0).then(|| TaskReview {
            count: count as u32,
            bind: suffix(&["review", &target.host, &target.id, &title, &count.to_string()]),
        }),
        title,
    }
}

/// Leaves the open task for the list, with the keyboard on the card it was opened from.
fn back(s: &mut State, tx: Option<&mut Tx>) {
    let card = s.task_rail.pane().map(|pane| format!("work.task.{}", pane.target().id));
    s.close_task_pane();
    if let (Some(card), Some(tx)) = (card, tx) {
        tx.focus_when_shown(card, false);
    }
}

/// Esc outside the terminal: the open task goes back to the list, the list closes. False when the
/// rail isn't on screen.
pub fn escape(s: &mut State, tx: &mut Tx) -> bool {
    if !s.task_rail_visible() {
        return false;
    }
    if s.task_rail.pane().is_some() {
        back(s, Some(tx));
    } else {
        s.close_task_rail();
    }
    true
}

/// Runs a task rail action. Everything but the header's two buttons needs the rail on screen.
pub fn apply(s: &mut State, action: TasksAction, tx: Option<&mut Tx>) {
    match action {
        TasksAction::Toggle {} => return s.toggle_task_rail(),
        TasksAction::Maximize {} => return s.toggle_focus_mode(),
        _ if !s.task_rail_visible() => return,
        _ => {}
    }
    match action {
        TasksAction::Close {} => s.close_task_rail(),
        TasksAction::Open { key } => {
            s.open_task(key.as_ref());
            // The card that had the keyboard is gone. Left alone it would fall to the lead's
            // terminal, where Esc interrupts the agent instead of going back.
            if let (true, Some(tx)) = (s.active_task().is_some(), tx) {
                tx.focus_when_shown("task-back", false);
            }
        }
        TasksAction::Link { url } => {
            let listed = s
                .selected_family()
                .is_some_and(|family| family.work.iter().any(|w| links(w).iter().any(|link| link.url == url)));
            if let (true, Some(tx)) = (listed, tx)
                && let Err(e) = tx.open_url(&url)
            {
                s.notice = Some((e.to_string(), true));
            }
        }
        TasksAction::Back {} => back(s, tx),
        TasksAction::Tab { tab } => s.pick_task_tab(tab),
        TasksAction::Reload {} => s.read_task_pane(),
        TasksAction::Start { key } => s.start_task(&key.as_ref()),
        TasksAction::Review { key } => s.review_task_approvals(&key.as_ref()),
        TasksAction::Toggle {} | TasksAction::Maximize {} => {}
    }
}
