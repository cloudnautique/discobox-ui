//! The new shell's sidebar, nav B (docs/design/new-shell/SPEC.md §1), from the `boxes` and
//! `approvals` areas plus managers and where harnesses stand. Drawn by `psycho/shell/sidebar.tsx`.

use super::boxes::{self, BoxItem};
use crate::app::State;
use crate::features::approvals::{Item, Key};
use crate::features::harness::Health;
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

/// A manager's row in the sidebar.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/shell.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ManagerRow {
    pub item: BoxItem,
    /// What it last said to you (Act 6, SPEC §2 "Sidebar"): the first sentence of its last reply,
    /// never one to a background update, and when. Its conversation not read yet: none.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said: Option<super::chat::SaidLine>,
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
    /// The Needs you page is.
    pub needs_you: bool,
    /// What waits on every connected computer: the Needs you row's count.
    pub needs_count: u32,
    /// Every live manager in scope, a row each. Their tasks are on the Tasks page.
    pub managers: Vec<ManagerRow>,
    /// MANAGERS shows its rows. Collapsed, the header keeps its count.
    pub managers_open: bool,
    /// A manager needs you: a dot on the header when it is collapsed.
    pub managers_needs: bool,
    /// A computer is connected: the brand row offers Pool resources.
    pub pool: bool,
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
            .map_or_else(|| item.sandbox().to_owned(), |b| crate::features::boxes::names::shown(&b.title()).name),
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
        .map_or_else(|| "Getting started".to_owned(), |b| crate::features::boxes::names::shown(&b.title()).name);
    Some(Need {
        host: agent.host,
        kind: "proposal".into(),
        id: agent.id,
        short: format!("Manager proposal ready: {name}"),
        box_name,
    })
}

/// A request waits on this box, or it has a problem.
fn needs_you(s: &State, item: &BoxItem) -> bool {
    item.error.is_some() || s.approvals.host_items(&item.key.host).any(|n| n.sandbox() == item.key.id)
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
    let managers: Vec<ManagerRow> = list
        .managers
        .iter()
        .map(|(h, b)| ManagerRow { item: rows.item(h, b), said: super::chat::said(s, h, b) })
        .collect();
    let managers_needs = managers.iter().any(|m| needs_you(s, &m.item));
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
        needs_you: super::asks_page::shown(s),
        needs_count: s.needs_you_count() as u32,
        managers,
        managers_open: list.managers_open,
        managers_needs,
        pool: s.hosts.iter().any(|h| h.connection().is_connected()),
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
    /// A sidebar section collapses or expands: `managers`.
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
