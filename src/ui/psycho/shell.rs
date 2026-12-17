//! The new shell's sidebar, nav B (docs/design/new-shell/SPEC.md §1), from the `boxes` and
//! `approvals` areas plus managers and where harnesses stand. Drawn by `psycho/shell/sidebar.tsx`.

use super::boxes::{self, BoxItem};
use crate::app::State;
use crate::features::approvals::{Item, Key};
use crate::features::harness::Health;
use crate::features::managers::Node;
use crate::features::shell::HarnessTab;
use rune::Tx;
use serde::{Deserialize, Serialize};

/// One pending request, as a row under Needs you.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Need {
    pub host: String,
    pub kind: String,
    pub id: String,
    /// *Approve GitHub access*, *Approve GitHub sharing*, *Turn on Discobox API*.
    pub short: String,
    /// The box it's for.
    pub box_name: String,
}

/// A box in a tree: its depth under the tree's root (0 for a root).
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TreeBox {
    pub item: BoxItem,
    pub depth: u32,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ManagerRow {
    pub item: BoxItem,
    pub workers: Vec<TreeBox>,
    /// The worker list shows (the chevron on the manager's row).
    pub workers_open: bool,
    /// Some worker needs you: a request waits on it, or it has a problem.
    pub workers_needs: bool,
}

/// Where harnesses stand (DESIGN, "Harness first").
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub enum HarnessState {
    /// Not read yet: no dot, no badge.
    Loading,
    /// None set up: accent dot, *Set up*.
    None,
    /// Ink dot.
    Ready,
}

/// An archived box in the Archived section.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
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

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ShellSidebarModel {
    /// *Demo*, or the one computer in scope.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// More than one computer is known: the brand row opens a switcher (`ComputerMenu`).
    pub switch: bool,
    /// What the switcher shows: *All computers*, or the one in scope.
    pub scope: String,
    /// Some known computer isn't connected: a warning dot on the switcher.
    pub troubled: bool,
    /// Rows name their computer: several are connected and none is picked.
    pub show_computer: bool,
    /// Some computer in scope has listed its boxes.
    pub loaded: bool,
    /// Home is the open page.
    pub home: bool,
    /// The Work page is.
    pub work: bool,
    /// The Tasks page is.
    pub taskboard: bool,
    /// What *Tasks* counts: every task in scope that isn't archived. Managers aren't tasks.
    pub task_count: u32,
    pub needs: Vec<Need>,
    /// The computer refused to list requests: *Nothing needs you* would be a guess.
    pub needs_unreadable: bool,
    /// Not asked yet, or the answer hasn't come.
    pub needs_unread: bool,
    pub managers: Vec<ManagerRow>,
    pub boxes: Vec<TreeBox>,
    /// The boxes in groups, instead of Managers and the tree under Boxes.
    pub groups: Vec<super::find::BoxGroup>,
    /// Grouped by something else than the managers: there is no Managers section.
    pub grouped: bool,
    /// What the Boxes header counts.
    pub box_count: u32,
    pub find: super::find::FindModel,
    /// The selected box, when the search or a filter hides it, or just did: it may be listed too.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<BoxItem>,
    /// MANAGERS and BOXES show their rows. Collapsed, the header keeps its count.
    pub managers_open: bool,
    pub boxes_open: bool,
    /// Something in the section needs you: a dot on its header when it is collapsed.
    pub managers_needs: bool,
    pub boxes_needs: bool,
    /// A computer is connected: the brand row offers Pool resources.
    pub pool: bool,
    /// Collapsed at the bottom of the list; closed boxes the server purges after a day.
    pub archived: ArchivedSection,
    /// Two or more boxes are picked: the bar above Setup with *Select All* and *Actions…*.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bulk: Option<super::bulk::BulkBar>,
    pub harness: HarnessState,
    /// The usage card at the sidebar's foot (Act 5 §1): none when no agent has a reading.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<super::usage_card::UsageCard>,
    /// The brand row opens the app menu (Settings and the rest of the app menu): no menu bar here.
    pub menu: bool,
    /// Status lights may spin.
    pub animate: bool,
    /// The sidebar's width: the person's, within what the window allows.
    #[cfg_attr(test, ts(type = "number"))]
    pub width: super::usage::Number,
}

/// *Approve GitHub access*, *Approve GitHub sharing*, *Turn on Discobox API*: the short form of a
/// request, for the sidebar and the panel. Other kinds use their own title.
pub fn approval_short(item: &Item) -> String {
    match item.kind() {
        "apiAccess" => "Turn on Discobox API".into(),
        "credential" if !item.consent() => {
            // The box named it: plain and short, so it can't push out or imitate the words around it.
            let name = crate::activity::clean_text(
                crate::features::approvals::string(
                    &item.data,
                    "name",
                    crate::features::approvals::string(&item.data, "wellKnownId", "credential"),
                ),
                40,
            );
            if item.data["delegate"].is_null() {
                format!("Approve {name} access")
            } else {
                format!("Approve {name} sharing")
            }
        }
        _ => item.title(),
    }
}

/// A pending request as a row: what it asks and which box it's for.
pub fn need_of(h: &crate::app::Host, item: &Item) -> Need {
    let box_name = crate::activity::clean_text(
        &h.find(item.sandbox())
            .map_or_else(|| item.sandbox().to_owned(), |b| crate::features::boxes::names::shown(b.title()).name),
        60,
    );
    let Key { host, kind, id } = item.key.clone();
    Need { host, kind, id, short: approval_short(item), box_name }
}

/// The agent's ready proposal, while its sheet is closed (*Not now*): a request like the rest.
pub fn proposal_need(s: &State) -> Option<Need> {
    let (agent, name) = s.proposal_waiting()?;
    let box_name = s
        .find_box(&agent)
        .map_or_else(|| "Getting started".to_owned(), |b| crate::features::boxes::names::shown(b.title()).name);
    Some(Need {
        host: agent.host,
        kind: "proposal".into(),
        id: agent.id,
        short: format!("Manager proposal ready: {name}"),
        box_name,
    })
}

fn needs(s: &State) -> Vec<Need> {
    s.scoped_hosts()
        .flat_map(|h| s.approvals.host_items(h.id()).map(move |item| need_of(h, item)))
        .chain(proposal_need(s))
        .collect()
}

/// A request waits on this box, or it has a problem.
fn needs_you(s: &State, item: &BoxItem) -> bool {
    item.error.is_some() || s.approvals.host_items(&item.key.host).any(|n| n.sandbox() == item.key.id)
}

fn tree_box(rows: &boxes::Rows, node: &Node) -> TreeBox {
    TreeBox { item: rows.item(node.host, node.b), depth: node.depth }
}

fn computer(s: &State) -> Option<String> {
    if s.is_demo() {
        return Some("Demo".into());
    }
    let mut scoped = s.scoped_hosts();
    let only = scoped.next()?;
    scoped.next().is_none().then(|| only.name().to_owned())
}

pub fn model(s: &State, animate: bool) -> ShellSidebarModel {
    let list = s.sidebar_listing();
    let rows = boxes::Rows::new(s);
    let nothing = list.is_empty();
    let managers: Vec<ManagerRow> = list
        .managers
        .iter()
        .map(|m| {
            let workers: Vec<TreeBox> = m.workers.iter().map(|n| tree_box(&rows, n)).collect();
            ManagerRow {
                item: rows.item(m.host, m.b),
                workers_open: m.open,
                workers_needs: workers.iter().any(|w| needs_you(s, &w.item)),
                workers,
            }
        })
        .collect();
    let box_rows: Vec<TreeBox> = list.boxes.iter().map(|n| tree_box(&rows, n)).collect();
    let groups: Vec<_> = list.groups.iter().map(|g| super::find::group(s, &rows, g, |b| needs_you(s, b))).collect();
    let managers_needs = managers.iter().any(|m| needs_you(s, &m.item) || m.workers_needs);
    let boxes_needs = box_rows.iter().any(|b| needs_you(s, &b.item)) || groups.iter().any(|g| g.needs);
    ShellSidebarModel {
        computer: computer(s),
        switch: s.hosts.len() > 1,
        scope: s
            .prefs
            .scope
            .as_deref()
            .and_then(|id| s.host(id))
            .map_or_else(|| "All computers".to_owned(), |h| h.name().to_owned()),
        troubled: s.hosts.iter().any(|h| !h.connection().is_connected()),
        show_computer: s.prefs.scope.is_none() && s.hosts.iter().filter(|h| h.connection().is_connected()).count() > 1,
        loaded: s.loaded(),
        home: super::home::shown(s),
        work: super::work::shown(s),
        taskboard: super::taskboard::shown(s),
        task_count: s
            .scoped_hosts()
            .flat_map(|h| h.boxes())
            .filter(|b| !b.is_archived() && !crate::features::managers::is_manager(b))
            .count() as u32,
        needs: needs(s),
        needs_unreadable: s.approvals.error().is_some(),
        needs_unread: s.approvals.unread(),
        managers,
        managers_open: list.managers_open,
        boxes_open: list.boxes_open,
        managers_needs,
        boxes_needs,
        pool: s.hosts.iter().any(|h| h.connection().is_connected()),
        box_count: box_rows.len() as u32 + groups.iter().map(|g| g.count).sum::<u32>(),
        boxes: box_rows,
        grouped: crate::features::sidebar::grouping(&s.view()) != crate::prefs::Grouping::Parent,
        groups,
        find: super::find::model(s, nothing),
        current: list.current.map(|(h, b)| rows.item(h, b)),
        archived: archived(&rows, s, list.archived, s.sidebar.narrowed()),
        bulk: super::bulk::model(s),
        harness: match s.harness_health() {
            Health::Loading | Health::Unreadable => HarnessState::Loading,
            Health::None => HarnessState::None,
            Health::Ready => HarnessState::Ready,
        },
        usage: super::usage_card::card(s),
        menu: !cfg!(target_os = "macos"),
        animate,
        width: super::usage::Number(f64::from(crate::ui::shell_sidebar::WIDTH)),
    }
}

/// What a script may ask of the shell (`Action::Shell`): its pages, and the sidebar's menus and
/// links.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ShellAction {
    Home {},
    Work {},
    /// The sidebar's *Tasks*: the Tasks page.
    Taskboard {},
    NewManager {},
    /// One request's review sheet.
    Review {
        host: String,
        kind: String,
        id: String,
    },
    Menu {},
    ComputerMenu {},
    Setup {
        target: SetupTarget,
    },
    /// A sidebar section or a manager's workers collapses or expands: `managers`, `boxes` or
    /// `workers:<host>/<box>`.
    FoldSection {
        key: String,
    },
}

/// Runs a shell action. Each names its target, which must still resolve.
pub fn apply(s: &mut State, action: ShellAction, tx: Option<&mut Tx>) {
    match action {
        ShellAction::Menu {} => {
            if let Some(tx) = tx {
                crate::app_menu(s, tx);
            }
        }
        ShellAction::ComputerMenu {} => {
            if let Some(tx) = tx {
                crate::ui::sidebar::computers_menu(s, "side-computer", tx);
            }
        }
        ShellAction::FoldSection { key } => s.toggle_sidebar_section(&key),
        ShellAction::Home {} => s.open_home(),
        ShellAction::Work {} => s.open_work(),
        ShellAction::Taskboard {} => s.open_taskboard(),
        ShellAction::NewManager {} => s.new_manager(),
        ShellAction::Review { host, kind, id } => s.review_approval_row(Key { host, kind, id }),
        ShellAction::Setup { target } => match target {
            SetupTarget::Harnesses => {
                s.open_harnesses(HarnessTab::Harnesses);
            }
            SetupTarget::Credentials => crate::settings::open(s, Some(crate::settings::Tab::Credentials)),
            SetupTarget::Settings => crate::settings::open(s, Some(crate::settings::Tab::Connections)),
        },
    }
}

/// One of Setup's three icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub enum SetupTarget {
    Harnesses,
    Credentials,
    Settings,
}
