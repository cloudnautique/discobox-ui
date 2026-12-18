//! The pane beside a manager's chat (Act 6, §2): Summary (its tasks, what it has scheduled, its
//! latest report and repository), the manager on Terminal, Files, Services or Details, or one of
//! its tasks. Drawn by `psycho/manager/pane.tsx`; what Rust draws (terminals, files, a task's
//! tabs) is its `pane-body` slot.

use super::boxes::{self, BoxItem, BoxKey};
use super::chat::{TaskRow, created, task_when};
use crate::app::{BoxRef, Host, State};
use crate::features::shell::{ManagerPaneTab, PaneShows};
use crate::features::task_rail::TaskTab;
use crate::model::Sandbox;
use serde::{Deserialize, Serialize};

/// Summary's width, and with an ask in it (§2).
pub const SUMMARY: f32 = 244.0;
/// The manager's or a task's pane, until the divider is dragged.
pub const WIDTH: f32 = 430.0;
/// The narrowest the pane and the chat may be dragged to.
pub const PANE_MIN: f32 = 360.0;
pub const CHAT_MIN: f32 = 420.0;
/// Below this much room beside the sidebar, the pane covers the chat.
pub const COVERS: f32 = 780.0;
/// Scheduled rows shown before *N more*.
pub const SCHEDULED_SHOWN: usize = 3;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pane.ts"))]
#[serde(rename_all = "camelCase")]
pub enum PaneKind {
    Summary,
    Manager,
    Task,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pane.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PaneModel {
    pub shows: PaneKind,
    /// The pane covers the chat: Summary gets a ✕ too.
    pub covers: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<Summary>,
    /// The manager or task the pane shows, above its tabs.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<PaneHead>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manager_tab: Option<ManagerPaneTab>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_tab: Option<TaskTab>,
    /// The manager's Services or Details, which the script draws; anything else is the slot.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<super::inspector::InspectorModel>,
    pub animate: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pane.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PaneHead {
    pub item: BoxItem,
    /// *Same conversation as the chat*; for a task, *Working for 9 min · Codex*.
    pub sub: String,
    /// The task can be started from here (it is stopped).
    pub start: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pane.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub tasks: Vec<TaskRow>,
    /// Soonest first; passed ones first of all.
    pub scheduled: Vec<ScheduledRow>,
    /// Behind *N more*.
    pub more: u32,
    /// The wakes couldn't be read: *Can't read its schedule*, never that there is none.
    pub scheduled_unreadable: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<ReportLine>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository: Option<RepositoryLine>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pane.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ScheduledRow {
    pub title: String,
    /// *Today, 18:00*; *Due 2 hr ago* once passed.
    pub when: String,
    pub due: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pane.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ReportLine {
    pub path: String,
    pub title: String,
    /// *1 hr ago*.
    pub when: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pane.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RepositoryLine {
    pub name: String,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// When a wake is due, by the day: *Today, 18:00*, *Tomorrow, 09:00*, *Mon, 09:00*,
/// *21 December, 09:00*; *Due 2 hr ago* once passed.
pub fn scheduled_when(at: f64, now: f64) -> (String, bool) {
    use chrono::{Local, TimeZone};
    if at <= now {
        return (format!("Due {}", super::managers::ago((now - at) as i64)), true);
    }
    let (Some(when), Some(today)) =
        (Local.timestamp_opt(at as i64, 0).single(), Local.timestamp_opt(now as i64, 0).single())
    else {
        return (String::new(), false);
    };
    let day = match (when.date_naive() - today.date_naive()).num_days() {
        0 => "Today".to_owned(),
        1 => "Tomorrow".to_owned(),
        2..=6 => when.format("%a").to_string(),
        _ => when.format("%-d %B").to_string(),
    };
    (format!("{day}, {}", when.format("%H:%M")), false)
}

/// The manager's tasks, not archived, as rows.
/// The manager's tasks: the workers the sidebar and the header count (its tree), so the Summary
/// lists the tasks *N tasks running* counts from, a task's own tasks included.
fn task_rows(s: &State, h: &Host, b: &Sandbox, now: f64) -> Vec<TaskRow> {
    let tree = crate::features::managers::derive([h]);
    super::managers::workers(&tree, h, b)
        .iter()
        .map(|w| TaskRow { item: boxes::item(s, h, w.b), when: task_when(w.b, created(w.b), now) })
        .collect()
}

fn summary(s: &State, h: &Host, b: &Sandbox) -> Summary {
    let now = crate::features::usage::unix_now() as f64;
    let target = BoxRef::new(h.id(), &b.id);
    let files = s.manager_files(&target);
    let mut scheduled: Vec<ScheduledRow> = files
        .map(|f| f.wakes.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|w| {
            let (when, due) = scheduled_when(w.modified?, now);
            Some(ScheduledRow { title: w.title.clone(), when, due })
        })
        .collect();
    let more = if s.shell.scheduled_open() == Some(&target) {
        0
    } else {
        let more = scheduled.len().saturating_sub(SCHEDULED_SHOWN);
        scheduled.truncate(SCHEDULED_SHOWN);
        more
    };
    let report = files.and_then(|f| {
        let r = f.reports.first()?;
        let title =
            f.latest.as_deref().map_or_else(|| r.name.clone(), |text| super::managers::report_title(text, &r.name));
        let when = r.modified.map_or_else(String::new, |at| super::managers::ago((now - at) as i64));
        Some(ReportLine { path: r.path.clone(), title, when })
    });
    let repository = b
        .tag("repo")
        .map(str::to_owned)
        .or_else(|| b.repository())
        .map(|name| RepositoryLine { name, branch: b.tag("branch").map(str::to_owned).filter(|b| !b.is_empty()) });
    Summary {
        tasks: task_rows(s, h, b, now),
        scheduled,
        more: more as u32,
        scheduled_unreadable: files.is_some_and(|f| f.error.is_some()),
        report,
        repository,
    }
}

/// A task's line under its name: *Working for 9 min · Codex*.
fn task_sub(t: &Sandbox, item: &BoxItem, now: f64) -> String {
    let since = task_when(t, created(t), now);
    let state = match () {
        _ if item.working && t.has_running_runtime() && !since.is_empty() => format!("Working for {since}"),
        _ if item.working => "Working".to_owned(),
        _ => t.lifecycle().title().to_owned(),
    };
    match t.harness_name() {
        Some(agent) => format!("{state} \u{b7} {agent}"),
        None => state,
    }
}

pub fn model(s: &State, h: &Host, b: &Sandbox, shows: PaneShows, covers: bool, animate: bool) -> PaneModel {
    let now = crate::features::usage::unix_now() as f64;
    let mut m = PaneModel {
        shows: PaneKind::Summary,
        covers,
        summary: None,
        head: None,
        manager_tab: None,
        task_tab: None,
        details: None,
        animate,
    };
    match shows {
        PaneShows::Summary => m.summary = Some(summary(s, h, b)),
        PaneShows::Manager(tab) => {
            m.shows = PaneKind::Manager;
            let sub = if !b.has_running_runtime() {
                b.lifecycle().title().to_owned()
            } else if crate::features::chat::readable(b) {
                "Same conversation as the chat".to_owned()
            } else {
                b.lifecycle().title().to_owned()
            };
            m.head = Some(PaneHead { item: boxes::item(s, h, b), sub, start: false });
            m.manager_tab = Some(tab);
            if matches!(tab, ManagerPaneTab::Services | ManagerPaneTab::Details) {
                m.details = Some(super::inspector::model(s, h, b));
            }
        }
        PaneShows::Task => {
            m.shows = PaneKind::Task;
            if let Some(pane) = s.active_task()
                && let Some(t) = h.find(&pane.target().id)
            {
                let item = boxes::item(s, h, t);
                m.head = Some(PaneHead {
                    sub: task_sub(t, &item, now),
                    item,
                    start: crate::features::boxes::Action::Start.available(t),
                });
                m.task_tab = Some(pane.tab());
            }
        }
    }
    m
}

/// What a script may ask of the pane (`Action::Pane`). Each names what it was drawn for, and acts
/// only on the open manager and its own tasks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pane.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PaneAction {
    /// The header's *Terminal*: the manager's terminal, or Summary again.
    Terminal {},
    /// *Needs you N*: Summary, where asks will be (slice 5).
    Summary {},
    /// One of the manager's tabs.
    Manager { tab: ManagerPaneTab },
    /// One of the open task's tabs, for that task.
    TaskTab { key: BoxKey, tab: TaskTab },
    /// A task row in Summary.
    OpenTask { key: BoxKey },
    /// ✕: back to Summary, or, on Summary covering the chat, the pane hides.
    Close {},
    /// *N more* in Scheduled.
    MoreScheduled {},
    /// *Latest report*: the Reports tab on it.
    OpenReport { path: String },
    /// *Start* on a stopped task, for that task.
    StartTask { key: BoxKey },
    /// The arrow by the name: the manager or one of its tasks (Rust popup).
    Switch {},
    /// *Show N earlier steps* in a task's Activity, for that task.
    ShowEarlier { key: BoxKey },
}

/// The open manager, whose pane this is.
fn manager(s: &State) -> Option<BoxRef> {
    s.selected_manager().map(|(h, b)| BoxRef::new(h.id(), &b.id))
}

/// `key` is one of the open manager's tasks.
fn ours(s: &State, manager: &BoxRef, key: &BoxKey) -> bool {
    key.host == manager.host
        && s.host(&key.host).is_some_and(|h| {
            let tree = crate::features::managers::derive([h]);
            tree.group(manager).is_some_and(|m| m.workers.iter().any(|w| w.b.id == key.id))
        })
}

/// `key` is the task the pane shows.
fn open_task(s: &State, key: &BoxKey) -> bool {
    s.pane_shows() == Some(PaneShows::Task) && s.active_task().is_some_and(|p| *p.target() == key.as_ref())
}

pub fn apply(s: &mut State, action: PaneAction, tx: Option<&mut rune::Tx>) {
    let Some(manager) = manager(s) else { return };
    match action {
        PaneAction::Terminal {} => s.toggle_manager_terminal(),
        PaneAction::Summary {} => {
            s.pane_to_summary();
            s.shell.show_pane();
        }
        PaneAction::Manager { tab } => s.show_manager_in_pane(tab),
        PaneAction::TaskTab { key, tab } if open_task(s, &key) => s.pick_task_tab(tab),
        PaneAction::OpenTask { key } if ours(s, &manager, &key) => s.open_task_in_pane(key.as_ref()),
        PaneAction::Close {} => match s.pane_shows() {
            Some(PaneShows::Summary) => s.toggle_pane(),
            Some(_) => s.pane_to_summary(),
            None => {}
        },
        PaneAction::MoreScheduled {} => s.shell.open_scheduled(Some(manager)),
        PaneAction::OpenReport { path } => {
            if s.manager_files(&manager).is_some_and(|f| f.reports.iter().any(|r| r.path == path)) {
                s.set_manager_tab(crate::features::shell::ManagerTab::Reports);
                s.select_manager_report(&path);
            }
        }
        PaneAction::StartTask { key } if open_task(s, &key) => s.start_task(&key.as_ref()),
        PaneAction::Switch {} => {
            if let Some(tx) = tx {
                switch_menu(s, &manager, tx);
            }
        }
        PaneAction::ShowEarlier { key } if open_task(s, &key) => s.shell.show_earlier_steps(Some(key.as_ref())),
        _ => {}
    }
}

/// The switcher: the manager, then its tasks. The chat stays.
fn switch_menu(s: &State, manager: &BoxRef, tx: &mut rune::Tx) {
    use rune::{PopupItem, PopupMenu};
    let Some(h) = s.host(&manager.host) else { return };
    let Some(m) = h.find(&manager.id) else { return };
    let shown = s.active_task().filter(|_| s.pane_shows() == Some(PaneShows::Task)).map(|p| p.target().id.clone());
    let mut menu = PopupMenu::new().item(PopupItem::new("manager", m.title().into_owned()).checked(shown.is_none()));
    let mut ids = Vec::new();
    let tree = crate::features::managers::derive([h]);
    for t in super::managers::workers(&tree, h, m).iter().map(|w| w.b) {
        ids.push(t.id.clone());
        menu = menu.item(
            PopupItem::new(format!("task:{}", t.id), t.title().into_owned())
                .checked(shown.as_deref() == Some(t.id.as_str())),
        );
    }
    let host = manager.host.clone();
    tx.popup_menu(menu, "pane-switch", move |s: &mut State, picked, _tx| {
        if picked == Some("manager") {
            s.show_manager_in_pane(ManagerPaneTab::Terminal);
        } else if let Some(id) = picked.and_then(|p| p.strip_prefix("task:")).filter(|id| ids.iter().any(|i| i == id)) {
            s.open_task_in_pane(BoxRef::new(&host, id));
        }
    });
}
