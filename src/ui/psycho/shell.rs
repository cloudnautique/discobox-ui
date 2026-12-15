//! The new shell's sidebar, nav B (docs/design/new-shell/SPEC.md §1), from the `boxes` and
//! `approvals` areas plus managers and where harnesses stand. Drawn by `psycho/shell/sidebar.tsx`.

use super::boxes::{self, BoxItem};
use super::{Action, ShellAction};
use crate::app::State;
use crate::features::approvals::{Item, Key};
use crate::features::harness::Health;
use crate::features::managers::{self, Node};
use crate::features::shell::HarnessTab;
use rune::Tx;
use serde::Serialize;

/// One pending request, as a row under Needs you.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TreeBox {
    pub item: BoxItem,
    pub depth: u32,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum HarnessState {
    /// Not read yet: no dot, no badge.
    Loading,
    /// None set up: accent dot, *Set up*.
    None,
    /// Ink dot.
    Ready,
}

/// The harness card at the sidebar's foot: the harness and how much of its 5-hour window is used.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct FootCard {
    pub name: String,
    /// Which agent it runs, for its icon.
    pub agent: crate::features::harness::AgentKind,
    /// `38%`.
    pub percent: String,
    /// *of its 5-hour window*, or the window's own title.
    pub window: String,
    /// Used, from 0 to 1.
    #[cfg_attr(test, ts(type = "number"))]
    pub used: super::usage::Number,
    /// At or over 75%: the meter turns warm.
    pub hot: bool,
}

/// An archived box in the Archived section.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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

fn archived(s: &State) -> ArchivedSection {
    let now = chrono::Utc::now().timestamp();
    let mut found: Vec<_> =
        s.scoped_hosts().flat_map(|h| h.boxes().iter().filter(|b| b.is_archived()).map(move |b| (h, b))).collect();
    found.sort_by_key(|(_, b)| (b.archived_at().unwrap_or(i64::MAX), b.title().to_owned()));
    let several = s.scoped_hosts().count() > 1;
    let rows: Vec<ArchivedRow> = found
        .into_iter()
        .map(|(h, b)| {
            let target = crate::app::BoxRef::new(h.id(), &b.id);
            ArchivedRow {
                item: boxes::item(s, h, b),
                note: if several {
                    format!("{} · {}", purge_note(b.archived_at(), now), h.name())
                } else {
                    purge_note(b.archived_at(), now)
                },
                picked: s.boxes.is_picked(&target),
                can_restore: s.can_box_action(&target, crate::features::boxes::Action::Restore),
                can_purge: s.can_box_action(&target, crate::features::boxes::Action::Purge),
            }
        })
        .collect();
    let picked = rows.iter().filter(|r| r.picked).count() as u32;
    let picks = boxes::visible_picks(s);
    let purge_label = match boxes::next_purge(s, &picks) {
        Some((host, ready)) if picks.iter().any(|t| t.host != host) => {
            let name = s.host(&host).map_or(host, |h| h.name().to_owned());
            format!("Purge {} on {name}", ready.len())
        }
        Some((_, ready)) => format!("Purge {}", ready.len()),
        None => format!("Purge {picked}"),
    };
    ArchivedSection { open: s.boxes.archived_open(), rows, picked, purge_label }
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
    pub needs: Vec<Need>,
    /// The computer refused to list requests: *Nothing needs you* would be a guess.
    pub needs_unreadable: bool,
    /// Not asked yet, or the answer hasn't come.
    pub needs_unread: bool,
    pub managers: Vec<ManagerRow>,
    pub boxes: Vec<TreeBox>,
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
    pub harness: HarnessState,
    /// The first harness that reports a 5-hour window, when one does.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harness_card: Option<FootCard>,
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

fn tree_box(s: &State, node: &Node) -> TreeBox {
    TreeBox { item: boxes::item(s, node.host, node.b), depth: node.depth }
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
    let tree = managers::derive(s.scoped_hosts());
    let managers: Vec<ManagerRow> = tree
        .managers
        .iter()
        .map(|m| {
            let workers: Vec<TreeBox> = m.workers.iter().map(|n| tree_box(s, n)).collect();
            ManagerRow {
                item: boxes::item(s, m.host, m.b),
                workers_open: !s.sidebar_collapsed(&format!("workers:{}/{}", m.host.id(), m.b.id)),
                workers_needs: workers.iter().any(|w| needs_you(s, &w.item)),
                workers,
            }
        })
        .collect();
    let box_rows: Vec<TreeBox> = tree.boxes.iter().map(|n| tree_box(s, n)).collect();
    let managers_needs = managers.iter().any(|m| needs_you(s, &m.item) || m.workers_needs);
    let boxes_needs = box_rows.iter().any(|b| needs_you(s, &b.item));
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
        needs: needs(s),
        needs_unreadable: s.approvals.error().is_some(),
        needs_unread: s.approvals.unread(),
        managers,
        managers_open: !s.sidebar_collapsed("managers"),
        boxes_open: !s.sidebar_collapsed("boxes"),
        managers_needs,
        boxes_needs,
        pool: s.hosts.iter().any(|h| h.connection().is_connected()),
        boxes: box_rows,
        archived: archived(s),
        harness: match s.harness_health() {
            Health::Loading | Health::Unreadable => HarnessState::Loading,
            Health::None => HarnessState::None,
            Health::Ready => HarnessState::Ready,
        },
        harness_card: harness_card(s),
        menu: !cfg!(target_os = "macos"),
        animate,
        width: super::usage::Number(f64::from(crate::ui::shell_sidebar::WIDTH)),
    }
}

fn harness_card(s: &State) -> Option<FootCard> {
    let page = super::harnesses::usage_page(s);
    let card = page.cards.iter().find(|c| c.windows.iter().any(|w| w.title == "5-hour window"))?;
    let w = card.windows.iter().find(|w| w.title == "5-hour window")?;
    Some(FootCard {
        name: card.name.clone(),
        agent: card.agent,
        percent: w.percent.clone(),
        window: "of its 5-hour window".into(),
        used: super::usage::Number(w.used.0),
        hot: w.hot,
    })
}

/// Runs a sidebar action. Each names its target, which must still resolve.
pub fn apply(s: &mut State, action: Action, tx: Option<&mut Tx>) {
    match action {
        Action::Shell { action: ShellAction::Menu {} } => {
            if let Some(tx) = tx {
                crate::app_menu(s, tx);
            }
        }
        Action::Shell { action: ShellAction::ComputerMenu {} } => {
            if let Some(tx) = tx {
                crate::ui::sidebar::computers_menu(s, "side-computer", tx);
            }
        }
        Action::ToggleSidebar { key } => s.toggle_sidebar_section(&key),
        Action::OpenPoolResources { host } => s.open_pool_resources(&host),
        Action::Shell { action: ShellAction::Home {} } => s.open_home(),
        Action::Shell { action: ShellAction::NewManager {} } => s.new_manager(),
        Action::Shell { action: ShellAction::Review { host, kind, id } } => {
            s.review_approval_row(Key { host, kind, id })
        }
        Action::Shell { action: ShellAction::Setup { target: SetupTarget::Harnesses } } => {
            s.open_harnesses(HarnessTab::Harnesses)
        }
        Action::Shell { action: ShellAction::Setup { target } } => crate::settings::open(
            s,
            Some(match target {
                SetupTarget::Credentials => crate::settings::Tab::Credentials,
                _ => crate::settings::Tab::Connections,
            }),
        ),
        _ => {}
    }
}

/// One of Setup's three icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum SetupTarget {
    Harnesses,
    Credentials,
    Settings,
}
