//! The `boxes` area (docs/PSYCHOSCRIPT.md, "Area models and actions"): every box the sidebar can
//! show, its rows after search, filter, grouping and scope, and the selection. Any view may draw
//! from it; the box list (`psycho/boxes/list.tsx`) is the first.

use super::Action;
use crate::app::{ActivityFilter, BoxRef, Host, SidebarRow, State};
use crate::model::{IndicatorState, Sandbox};
use crate::prefs::Grouping;
use rune::Tx;
use serde::Serialize;

/// A box's identity: the computer it is on and its id. Every box action names one.
#[derive(Clone, Debug, Hash, PartialEq, Eq, Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
pub struct BoxKey {
    pub host: String,
    #[serde(rename = "box")]
    pub id: String,
}

impl BoxKey {
    pub fn of(h: &Host, b: &Sandbox) -> BoxKey {
        BoxKey { host: h.id.clone(), id: b.id.clone() }
    }

    pub fn as_ref(&self) -> BoxRef {
        BoxRef::new(&self.host, &self.id)
    }
}

/// The status light's colour (`widgets::status_light`).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Light {
    On,
    Off,
    Attention,
    Error,
    Unavailable,
}

impl From<IndicatorState> for Light {
    fn from(state: IndicatorState) -> Light {
        match state {
            IndicatorState::On => Light::On,
            IndicatorState::Off => Light::Off,
            IndicatorState::Attention => Light::Attention,
            IndicatorState::Error => Light::Error,
            IndicatorState::Unavailable => Light::Unavailable,
        }
    }
}

/// A repair badge: needed (filled, red) or in progress, with its tooltip.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Repair {
    pub needed: bool,
    pub tooltip: String,
}

/// Everything about one box a view may show.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BoxItem {
    pub key: BoxKey,
    pub title: String,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// `running`, `stopped`, … (`Lifecycle`, lower case).
    pub lifecycle: String,
    /// `Running`, `Stopped`, …
    pub lifecycle_title: String,
    pub light: Light,
    /// The status light's working arc.
    pub working: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// The box this app runs in.
    pub this_box: bool,
    /// The computer's name.
    pub computer: String,
    /// The computer is connected; last-known boxes of one that isn't are dimmed.
    pub reachable: bool,
    /// The id of an action in flight (`start`, `stop`, …).
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending: Option<String>,
    /// The runtime's error message.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Running with a warning.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repair: Option<Repair>,
    /// The upgrade badge's tooltip, when an upgrade is available.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade: Option<String>,
    /// Selected, or part of the multiple selection.
    pub selected: bool,
    /// The box actions available now, by id (`start`, `stop`, `archive`, …).
    pub actions: Vec<String>,
    /// `key=value` or `key` for each tag.
    pub tags: Vec<String>,
    pub avatar: Avatar,
}

/// A box's avatar: its initials and whose work it is (`docs/design/act4/DESIGN.md` §Avatars).
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Avatar {
    /// `TM`, `T4`.
    pub initials: String,
    /// A manager's hue (`violet`, `orchid`, `teal`, `ember`), also its workers'; empty for a box
    /// that works for no manager.
    pub hue: String,
    /// `manager`, `worker` or `box`: a manager draws the hue's base, a worker its tint.
    pub kind: String,
}

/// `Grouping`, as the sidebar groups boxes.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum GroupKind {
    Repository,
    Parent,
    Harness,
    State,
    Tag,
    None,
}

impl From<Grouping> for GroupKind {
    fn from(g: Grouping) -> GroupKind {
        match g {
            Grouping::Repository => GroupKind::Repository,
            Grouping::Parent => GroupKind::Parent,
            Grouping::Harness => GroupKind::Harness,
            Grouping::State => GroupKind::State,
            Grouping::Tag => GroupKind::Tag,
            Grouping::None => GroupKind::None,
        }
    }
}

/// One row of the box list, in order.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "row", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum BoxRow {
    /// `Current box` or `Boxes`.
    Section {
        title: String,
    },
    Group {
        name: String,
        kind: GroupKind,
        count: u32,
        collapsed: bool,
    },
    Box {
        item: Box<BoxItem>,
        depth: u32,
        has_children: bool,
    },
}

/// `ActivityFilter`.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Filter {
    All,
    Running,
    NeedsAttention,
    Archived,
}

impl From<ActivityFilter> for Filter {
    fn from(f: ActivityFilter) -> Filter {
        match f {
            ActivityFilter::All => Filter::All,
            ActivityFilter::Running => Filter::Running,
            ActivityFilter::NeedsAttention => Filter::NeedsAttention,
            ActivityFilter::Archived => Filter::Archived,
        }
    }
}

impl From<Filter> for ActivityFilter {
    fn from(f: Filter) -> ActivityFilter {
        match f {
            Filter::All => ActivityFilter::All,
            Filter::Running => ActivityFilter::Running,
            Filter::NeedsAttention => ActivityFilter::NeedsAttention,
            Filter::Archived => ActivityFilter::Archived,
        }
    }
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BoxesModel {
    /// Some computer in scope has listed its boxes.
    pub loaded: bool,
    pub rows: Vec<BoxRow>,
    pub search: String,
    pub filter: Filter,
    pub tag_filters: Vec<String>,
    pub tag_match_all: bool,
    pub grouping: GroupKind,
    /// More than one computer and no scope: rows name their computer.
    pub show_computer: bool,
    /// Live boxes in scope, running ones, and ones that need attention.
    pub total: u32,
    pub running: u32,
    pub attention: u32,
    /// Boxes in the multiple selection.
    pub selection: u32,
}

/// What the sidebar's box list slot receives (`psycho/boxes/list.tsx`).
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BoxListModel {
    pub boxes: BoxesModel,
    pub connections: super::connections::ConnectionsModel,
    /// Status lights may spin: the window is active and motion isn't reduced.
    pub animate_lights: bool,
}

pub fn item(s: &State, h: &Host, b: &Sandbox) -> BoxItem {
    let target = BoxRef::new(&h.id, &b.id);
    let (hue, worker) = crate::app::managers::hue_of(s, &h.id, b).unzip();
    let avatar = Avatar {
        initials: super::workspace::initials(b.title()),
        hue: hue.unwrap_or_default().to_owned(),
        kind: match (hue, worker) {
            (None, _) => "box",
            (Some(_), Some(true)) => "worker",
            _ => "manager",
        }
        .to_owned(),
    };
    let indicator = s.box_indicator(h, b);
    let tags = b.meta.as_ref().and_then(|m| m.tags.as_ref());
    BoxItem {
        key: BoxKey::of(h, b),
        title: b.title().to_owned(),
        description: b.description().map(str::to_owned),
        lifecycle: format!("{:?}", b.lifecycle()).to_lowercase(),
        lifecycle_title: b.lifecycle().title().to_owned(),
        light: indicator.state.into(),
        working: indicator.is_working,
        repository: b.repository(),
        branch: b.branch(),
        harness: b.harness_name(),
        this_box: s.own_box.as_deref() == Some(b.id.as_str()),
        computer: h.name.clone(),
        reachable: h.connection.is_connected(),
        pending: s.boxes.pending().iter().find(|(r, _)| *r == target).map(|(_, a)| a.clone()),
        error: b.runtime.error_message.clone().filter(|e| !e.is_empty()),
        warning: b.running_warning().map(str::to_owned),
        repair: b.repair_tooltip().map(|tooltip| Repair { needed: b.needs_repair(), tooltip }),
        upgrade: b.upgrade_tooltip().map(str::to_owned),
        selected: s.selected.as_ref() == Some(&target) || s.box_selection.contains(&target),
        actions: crate::features::boxes::Action::ALL
            .into_iter()
            .filter(|a| s.can_box_action(&target, *a))
            .map(|a| a.id().to_owned())
            .collect(),
        tags: tags
            .into_iter()
            .flatten()
            .map(|(k, v)| if v.is_empty() { k.clone() } else { format!("{k}={v}") })
            .collect(),
        avatar,
    }
}

pub fn model(s: &State) -> BoxesModel {
    let rows = s
        .sidebar_rows()
        .into_iter()
        .map(|r| match r {
            SidebarRow::Section(title) => BoxRow::Section { title: title.to_owned() },
            SidebarRow::Group { name, kind, count, collapsed } => {
                BoxRow::Group { name, kind: kind.into(), count: count as u32, collapsed }
            }
            SidebarRow::Box { host, b, depth, has_children } => {
                BoxRow::Box { item: Box::new(item(s, host, b)), depth: depth as u32, has_children }
            }
        })
        .collect();
    let (total, running, attention) = s.counts();
    BoxesModel {
        loaded: s.loaded(),
        rows,
        search: s.search.text.clone(),
        filter: s.filter.into(),
        tag_filters: s.tag_filters.clone(),
        tag_match_all: s.tag_match_all,
        grouping: s.prefs.box_grouping.into(),
        show_computer: s.prefs.scope.is_none() && s.hosts.len() > 1,
        total: total as u32,
        running: running as u32,
        attention: attention as u32,
        selection: s.box_selection.len() as u32,
    }
}

/// Runs a `boxes` action. Each names its box by key, which must still resolve.
pub fn apply(s: &mut State, action: Action, tx: Option<&mut Tx>) {
    let _ = tx;
    match action {
        Action::SelectBox { key, shift, add } => {
            if s.host(&key.host).is_some_and(|h| h.boxes.iter().any(|b| b.id == key.id)) {
                let mods = rune::Mods { shift, cmd: add, ..Default::default() };
                s.click_box_row(key.as_ref(), mods);
            }
        }
        Action::ConfirmBox { key, action } => {
            // The same confirmation sheet the box menu opens; it checks the box and whether the
            // action is available, and nothing runs until it is confirmed.
            if let Some(action) = crate::features::boxes::Action::parse(&action) {
                s.open_box_action(action, vec![key.as_ref()]);
            }
        }
        Action::ToggleGroup { name } => s.toggle_group(&name),
        Action::ToggleArchived {} => {
            s.shell.archived_open = !s.shell.archived_open;
            s.prefs.shell_archived_open = s.shell.archived_open;
            s.prefs_changed();
        }
        Action::PickArchived { key } => {
            let target = key.as_ref();
            if s.find_box(&target).is_some_and(Sandbox::is_archived) {
                match s.shell.archive_picks.iter().position(|t| *t == target) {
                    Some(at) => drop(s.shell.archive_picks.remove(at)),
                    None => s.shell.archive_picks.push(target),
                }
            }
        }
        Action::PickAllArchived {} => {
            let all: Vec<BoxRef> = s
                .scoped_hosts()
                .flat_map(|h| h.boxes.iter().filter(|b| b.is_archived()).map(|b| BoxRef::new(&h.id, &b.id)))
                .collect();
            // All in view ticked already: untick them. Ticks on a computer out of scope are not
            // touched either way; they stay for when it is shown again.
            let all_ticked = all.iter().all(|t| s.shell.archive_picks.contains(t));
            s.shell.archive_picks.retain(|t| !all.contains(t));
            if !all_ticked {
                s.shell.archive_picks.extend(all);
            }
        }
        Action::PurgePicked {} => purge_picked(s),
        Action::SetFilter { filter } => s.filter = filter.into(),
        Action::ClearFilters {} => {
            s.filter = ActivityFilter::All;
            s.tag_filters.clear();
        }
        _ => {}
    }
}

/// The computer a purge starts with: the first, in ticked order, that has a box that can go now,
/// and those boxes.
/// The ticked archived boxes the person can see: those on the computers in scope. The Purge link
/// and the purge itself both start from these, so they never act on a tick that is out of view.
pub(crate) fn visible_picks(s: &State) -> Vec<BoxRef> {
    s.shell
        .archive_picks
        .iter()
        .filter(|t| s.scoped_hosts().any(|h| h.id == t.host) && s.find_box(t).is_some_and(Sandbox::is_archived))
        .cloned()
        .collect()
}

pub(crate) fn next_purge(s: &State, picks: &[BoxRef]) -> Option<(String, Vec<BoxRef>)> {
    let mut seen: Vec<&str> = Vec::new();
    for t in picks {
        if seen.contains(&t.host.as_str()) {
            continue;
        }
        seen.push(&t.host);
        let ready: Vec<BoxRef> = picks
            .iter()
            .filter(|p| p.host == t.host && s.can_box_action(p, crate::features::boxes::Action::Purge))
            .cloned()
            .collect();
        if !ready.is_empty() {
            return Some((t.host.clone(), ready));
        }
    }
    None
}

/// Purge what is ticked, a computer at a time (a sheet runs against one): the first computer with
/// something purgeable. It never does nothing silently: what can't go now, and what waits for the
/// next round, is said in a notice, and stays ticked.
pub(crate) fn purge_picked(s: &mut State) {
    // Ticks of boxes no longer archived are forgotten; ticks of another computer than the one in
    // scope are kept for when it is shown again, but this action never acts on them.
    let kept: Vec<BoxRef> = std::mem::take(&mut s.shell.archive_picks)
        .into_iter()
        .filter(|t| s.find_box(t).is_some_and(Sandbox::is_archived))
        .collect();
    s.shell.archive_picks = kept;
    let picks = visible_picks(s);
    if picks.is_empty() {
        return;
    }
    if s.action_sheet().is_some() {
        s.notice = Some(("Finish or close the box action that is open first, then Purge again.".into(), true));
        return;
    }
    let name = |s: &State, host: &str| s.host(host).map_or_else(|| host.to_owned(), |h| h.name.clone());
    let chosen = next_purge(s, &picks);
    let mut notes = Vec::new();
    let mut hosts: Vec<&str> = Vec::new();
    for t in &picks {
        if !hosts.contains(&t.host.as_str()) {
            hosts.push(&t.host);
        }
    }
    let mut after = chosen.is_none();
    for host in hosts {
        let computer = name(s, host);
        let all = picks.iter().filter(|t| t.host == host).count();
        if chosen.as_ref().is_some_and(|(h, _)| h == host) {
            let ready = chosen.as_ref().map_or(0, |(_, r)| r.len());
            if all > ready {
                notes.push(format!(
                    "{} on {computer} can’t be purged yet: still archiving, busy, or the computer isn’t connected.",
                    all - ready
                ));
            }
            after = true;
        } else if after && chosen.is_some() {
            notes.push(format!("{all} on {computer} stay ticked: Purge again for them."));
        } else {
            notes.push(format!(
                "{all} on {computer} can’t be purged yet: still archiving, busy, or the computer isn’t connected."
            ));
        }
    }
    let Some((_, ready)) = chosen else {
        s.notice = Some((notes.join(" "), true));
        return;
    };
    s.open_box_action(crate::features::boxes::Action::Purge, ready);
    if s.action_sheet().is_none() {
        notes.push("The purge couldn’t be opened. Try again.".into());
    }
    if !notes.is_empty() {
        s.notice = Some((notes.join(" "), true));
    }
}
