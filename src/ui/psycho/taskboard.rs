//! The tasks lane's area (Act 6): the Tasks page (`Page::Taskboard`; `tasks` is the task rail's),
//! board 32. Every task in scope under the manager that runs it, then *Tasks without a manager*,
//! then *Archived*. Drawn by `psycho/taskboard/view.tsx`; the search field is Rust's
//! (`ui::taskboard`).

use super::boxes::{self, BoxItem, BoxKey, Light};
use crate::app::{BoxRef, Host, State};
use crate::features::harness::AgentKind;
use crate::features::taskboard::{Line, Rank};
use crate::model::Sandbox;
use rune::Tx;
use serde::{Deserialize, Serialize};

/// One task as a row: what it is doing, its agent and how long it has been so.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/taskboard.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskLine {
    pub item: BoxItem,
    /// What it wants of you, when a request waits on it; else what it is doing; else its state.
    pub doing: String,
    /// Attention while it waits on you; else the box's own light.
    pub light: Light,
    pub working: bool,
    pub agent: AgentKind,
    /// *14 min*, *2 days*: since its state last changed (or it was made).
    pub when: String,
    /// Below the group's top: a task another task started is one deeper than its parent.
    pub depth: u32,
    pub waiting: bool,
}

/// The card's head: the manager, and the soonest thing it has set itself to do.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/taskboard.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskManager {
    pub item: BoxItem,
    /// *Next: Triage new issues, today 18:00*; none until its wakes are read, or with none.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// One card: a manager's tasks, or (no manager) *Tasks without a manager*.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/taskboard.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskGroup {
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manager: Option<TaskManager>,
    pub tasks: Vec<TaskLine>,
}

/// What the Tasks page may show.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/taskboard.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskboardModel {
    /// Some computer in scope has listed its boxes.
    pub loaded: bool,
    /// The search field's text.
    pub query: String,
    /// The search hides something.
    pub narrowed: bool,
    /// *9 tasks. 5 are running and one is waiting on you.*
    pub sentence: String,
    pub total: u32,
    pub running: u32,
    pub waiting: u32,
    pub groups: Vec<TaskGroup>,
    /// Folded at the foot of the page: restore, purge, and picking several to purge.
    pub archived: super::shell::ArchivedSection,
    /// More than one computer is known: *All computers*, or the one in scope, opens the switcher.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// Some computer in scope is listed and another is not: rows name their computer.
    pub show_computer: bool,
    /// A computer is in scope: *No matching tasks* offers *Show all computers*.
    pub scoped: bool,
    /// Status lights may spin.
    pub animate: bool,
    /// What the search field shows (text, caret, composition, focus), so typing renders again: the
    /// field is a Rust slot, and the script draws only when its model changes.
    #[cfg_attr(test, ts(skip))]
    #[serde(skip)]
    pub field: u64,
}

/// The Tasks page is open, and no box over it.
pub fn shown(s: &State) -> bool {
    s.taskboard_showing()
}

/// A request waits on this box (it asked, or a task it leads asked for it).
fn waiting(s: &State, h: &Host, b: &Sandbox) -> bool {
    s.approvals.host_items(h.id()).any(|n| n.sandbox() == b.id)
}

fn when(b: &Sandbox, now: f64) -> String {
    let at = b.runtime.state_changed_at.as_deref().or(b.created_at.as_deref());
    at.and_then(crate::activity::parse_server_date)
        .map_or_else(String::new, |at| super::home::short_ago((now - at).max(0.0) as i64))
}

fn line(s: &State, rows: &boxes::Rows, l: &Line, now: f64) -> TaskLine {
    let item = rows.item(l.host, l.b);
    let doing = if l.waiting {
        // The oldest request it has: what it wants, in words (§2).
        s.approvals
            .host_items(l.host.id())
            .find(|n| n.sandbox() == l.b.id)
            .map_or_else(|| "Needs you".to_owned(), super::shell::approval_short)
    } else if l.rank() == Rank::Running {
        item.doing.clone().unwrap_or_else(|| {
            let activity = crate::activity::Activity::of(l.b, 0, item.reachable, now);
            if activity.message.is_empty() { activity.label } else { activity.message }
        })
    } else {
        item.lifecycle_title.clone()
    };
    TaskLine {
        light: if l.waiting { Light::Attention } else { item.light },
        working: item.working && !l.waiting,
        agent: AgentKind::named(
            l.b.config.harness_config_id.as_deref().unwrap_or(""),
            &l.b.harness_name().unwrap_or_default(),
        ),
        when: when(l.b, now),
        depth: l.depth,
        waiting: l.waiting,
        doing: crate::activity::clean_text(&doing, 120),
        item,
    }
}

/// *Next: Triage new issues, today 18:00*, from the manager's wake files: the soonest still to
/// come, else the one that is overdue.
fn next(s: &State, h: &Host, m: &Sandbox, now: f64) -> Option<String> {
    let files = s.manager_files(&BoxRef::new(h.id(), &m.id))?;
    let w = files.wakes.iter().find(|w| w.modified.is_some_and(|at| at >= now)).or_else(|| files.wakes.first())?;
    Some(match w.modified {
        Some(at) if at >= now => {
            format!("Next: {}, {}", w.title, super::managers::wake_when(at, now).replace(" \u{b7} ", " "))
        }
        Some(at) => format!("Next: {}, due {}", w.title, super::managers::ago((now - at) as i64)),
        None => format!("Next: {}", w.title),
    })
}

/// The archived boxes the page lists now. Ticks, *Select all* and *Purge* act on these only.
pub fn listed_archived(s: &State) -> Vec<BoxRef> {
    let v = s.view();
    s.taskboard.board(&v, |h, b| waiting(s, h, b)).archived.iter().map(|(h, b)| BoxRef::new(h.id(), &b.id)).collect()
}

/// The Tasks page's model.
pub fn model(s: &State, animate: bool) -> TaskboardModel {
    let v = s.view();
    let board = s.taskboard.board(&v, |h, b| waiting(s, h, b));
    let rows = boxes::Rows::new(s);
    let now = crate::features::usage::unix_now() as f64;
    let groups = board
        .groups
        .iter()
        .map(|g| TaskGroup {
            manager: g.manager.map(|(h, m)| TaskManager { item: rows.item(h, m), next: next(s, h, m, now) }),
            tasks: g.tasks.iter().map(|l| line(s, &rows, l, now)).collect(),
        })
        .collect();
    let narrowed = s.taskboard.narrowed();
    TaskboardModel {
        loaded: s.loaded(),
        query: s.taskboard.search().text.clone(),
        narrowed,
        sentence: crate::features::taskboard::sentence(board.total, board.running, board.waiting),
        total: board.total as u32,
        running: board.running as u32,
        waiting: board.waiting as u32,
        groups,
        archived: super::shell::archived(&rows, s, board.archived, narrowed),
        computer: (s.hosts.len() > 1).then(|| {
            s.prefs
                .scope
                .as_deref()
                .and_then(|id| s.host(id))
                .map_or_else(|| "All computers".to_owned(), |h| h.name().to_owned())
        }),
        show_computer: s.prefs.scope.is_none() && s.hosts.iter().filter(|h| h.connection().is_connected()).count() > 1,
        scoped: s.prefs.scope.is_some() && s.hosts.len() > 1,
        animate,
        field: {
            let mut field = std::hash::DefaultHasher::new();
            std::hash::Hash::hash(s.taskboard.search(), &mut field);
            std::hash::Hasher::finish(&field)
        },
    }
}

/// What a script may ask of the Tasks page (`Action::Taskboard`). Each names its box by key,
/// which must still resolve. Restoring and purging one box, ticking one and folding Archived are
/// the `boxes` area's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/taskboard.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum TaskboardAction {
    /// A task's row: the task. (Beside its manager's chat once the chat has a pane.)
    Open { key: BoxKey },
    /// A card's *Open chat*: the manager it names.
    OpenChat { key: BoxKey },
    /// *New task*: today's New box sheet, for a task without a manager.
    NewTask {},
    /// *All computers*: the computer switcher (Rust popup).
    ComputerMenu {},
    /// *Clear filters*: the search, emptied.
    ClearFilters {},
    /// Archived's *Select all*: every archived box the page lists.
    PickAllArchived {},
    /// Archived's *Purge N*: the ticked ones the page lists, through the confirmation sheet.
    PurgePicked {},
}

pub fn apply(s: &mut State, action: TaskboardAction, tx: Option<&mut Tx>) {
    match action {
        TaskboardAction::Open { key } => {
            let task = s.find_box(&key.as_ref()).is_some_and(|b| !crate::features::managers::is_manager(b));
            if task {
                s.select(key.as_ref());
            }
        }
        TaskboardAction::OpenChat { key } => {
            if s.find_box(&key.as_ref()).is_some_and(crate::features::managers::is_manager) {
                s.select(key.as_ref());
            }
        }
        TaskboardAction::NewTask {} => s.open_new_box(),
        TaskboardAction::ComputerMenu {} => {
            if let Some(tx) = tx {
                crate::ui::sidebar::computers_menu(s, "taskboard-computer", tx);
            }
        }
        TaskboardAction::ClearFilters {} => s.taskboard.clear(),
        TaskboardAction::PickAllArchived {} => {
            let shown = listed_archived(s);
            s.boxes.pick_all(shown);
        }
        TaskboardAction::PurgePicked {} => boxes::purge_listed(s, listed_archived),
    }
}
