//! The `boxes` area (docs/PSYCHOSCRIPT.md, "Area models and actions"): one box as any view may
//! show it, and what a press on a box does (select it, confirm an action, purge the archived).

use super::bulk;
use crate::app::{BoxRef, Host, State};
use crate::features::sidebar::ActivityFilter;
use crate::model::{IndicatorState, Lifecycle, Sandbox};
use rune::Tx;
use serde::{Deserialize, Serialize};

/// A box's identity: the computer it is on and its id. Every box action names one.
#[derive(Clone, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/boxes.ts"))]
pub struct BoxKey {
    pub host: String,
    #[serde(rename = "box")]
    pub id: String,
}

impl BoxKey {
    pub fn of(h: &Host, b: &Sandbox) -> BoxKey {
        BoxKey { host: h.id().to_owned(), id: b.id.clone() }
    }

    pub fn as_ref(&self) -> BoxRef {
        BoxRef::new(&self.host, &self.id)
    }
}

/// The status light's colour (`widgets::status_light`).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/boxes.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/boxes.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Repair {
    pub needed: bool,
    pub tooltip: String,
}

/// Everything about one box a view may show.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/boxes.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BoxItem {
    pub key: BoxKey,
    /// The stored name, as the server has it: what Rename shows and saves.
    pub title: String,
    /// The name without the live status written into it (`features::boxes::names`): what the
    /// new shell shows.
    pub name: String,
    /// The live status that came in the name: *Running tests*.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/boxes.ts"))]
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

/// The lifecycle in words. One that waits for its source is starting while this window delivers it,
/// and otherwise needs attention (`workspace::box_state` says why).
fn lifecycle_title(s: &State, target: &BoxRef, b: &Sandbox) -> &'static str {
    match b.lifecycle() {
        Lifecycle::Unknown if !b.is_awaiting_source() => Lifecycle::Unknown.title(),
        Lifecycle::Unknown if s.is_delivering_source(target) => Lifecycle::Starting.title(),
        Lifecycle::Unknown => Lifecycle::Failed.title(),
        other => other.title(),
    }
}

/// One box as a row. A view that draws many rows builds them through one [`Rows`].
pub fn item(s: &State, h: &Host, b: &Sandbox) -> BoxItem {
    Rows::new(s).item(h, b)
}

/// The rows of one build: what every row would otherwise work out again is worked out once,
/// when the first row needs it (the order the managers were made in, for their hues).
pub struct Rows<'a> {
    s: &'a State,
    places: std::cell::OnceCell<crate::features::managers::Places<'a>>,
}

impl<'a> Rows<'a> {
    pub fn new(s: &'a State) -> Self {
        Rows { s, places: std::cell::OnceCell::new() }
    }

    pub fn item(&self, h: &Host, b: &Sandbox) -> BoxItem {
        let s = self.s;
        let places = || self.places.get_or_init(|| crate::features::managers::Places::of(&s.hosts));
        row(s, h, b, crate::features::managers::hue_placed(&s.hosts, h.id(), b, places))
    }
}

fn row(s: &State, h: &Host, b: &Sandbox, hue: Option<(&'static str, bool)>) -> BoxItem {
    let target = BoxRef::new(h.id(), &b.id);
    let shown = crate::features::boxes::names::shown(b.title());
    let (hue, worker) = hue.unzip();
    let avatar = Avatar {
        initials: super::workspace::initials(&shown.name),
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
        name: shown.name,
        doing: shown.doing,
        description: b.description().map(str::to_owned),
        lifecycle: format!("{:?}", b.lifecycle()).to_lowercase(),
        lifecycle_title: lifecycle_title(s, &target, b).to_owned(),
        light: indicator.state.into(),
        working: indicator.is_working,
        repository: b.repository(),
        branch: b.branch(),
        harness: b.harness_name(),
        this_box: s.own_box.as_deref() == Some(b.id.as_str()),
        computer: h.name().to_owned(),
        reachable: h.connection().is_connected(),
        pending: s.boxes.pending().iter().find(|(r, _)| *r == target).map(|(_, a)| a.clone()),
        error: b.runtime.error_message.clone().filter(|e| !e.is_empty()),
        warning: b.running_warning().map(str::to_owned),
        repair: b.repair_tooltip().map(|tooltip| Repair { needed: b.needs_repair(), tooltip }),
        upgrade: b.upgrade_tooltip().map(str::to_owned),
        selected: s.selection.selected() == Some(&target) || s.selection.picks().contains(&target),
        actions: s.boxes.actions_on(h, b).into_iter().map(|a| a.id().to_owned()).collect(),
        tags: tags
            .into_iter()
            .flatten()
            .map(|(k, v)| if v.is_empty() { k.clone() } else { format!("{k}={v}") })
            .collect(),
        avatar,
    }
}

/// What a script may ask of the boxes and the sidebar's list of them (`Action::Boxes`). Each names
/// its box by key, which must still resolve.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/boxes.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum BoxesAction {
    /// A press on a box row: `shift` extends the selection, `add` (⌘, or Ctrl off macOS)
    /// toggles the box in it.
    Select {
        key: BoxKey,
        shift: bool,
        add: bool,
    },
    /// Opens the confirmation sheet for a box action by id (`start`, `stop`, `archive`, …),
    /// as the box menu does. Nothing runs until it is confirmed there.
    Confirm {
        key: BoxKey,
        action: String,
    },
    ToggleArchived {},
    PickArchived {
        key: BoxKey,
    },
    PickAllArchived {},
    PurgePicked {},
    /// The filter and grouping menu beside the search field (Rust popup).
    FilterMenu {},
    /// A filter chip's ×: the tag it names, or the state filter with none.
    RemoveFilter {
        #[cfg_attr(test, ts(optional))]
        tag: Option<String>,
    },
    /// Search, state and tags: every box again.
    ClearFilters {},
    /// *Show all computers*, when the one in scope has no match.
    ShowAllComputers {},
    /// Folds a group shut, or opens it.
    ToggleGroup {
        name: String,
    },
    /// Picks every box the sidebar draws on one computer (the bulk bar's *Select All*).
    SelectAll {},
    /// Opens the bulk bar's *Actions…* menu; an item opens that action's confirmation sheet.
    BulkMenu {},
    /// Starts the selected box, as the header's Start button and the stopped bar do.
    Start {
        key: BoxKey,
    },
}

pub fn apply(s: &mut State, action: BoxesAction, tx: Option<&mut Tx>) {
    match action {
        BoxesAction::Select { key, shift, add } => {
            if s.host(&key.host).is_some_and(|h| h.boxes().iter().any(|b| b.id == key.id)) {
                let mods = rune::Mods { shift, cmd: add, ..Default::default() };
                s.click_box_row(key.as_ref(), mods);
            }
        }
        BoxesAction::Confirm { key, action } => {
            // The same confirmation sheet the box menu opens; it checks the box and whether the
            // action is available, and nothing runs until it is confirmed.
            if let Some(action) = crate::features::boxes::Action::parse(&action) {
                s.open_box_action(action, vec![key.as_ref()]);
            }
        }
        BoxesAction::ToggleArchived {} => s.toggle_archived(),
        BoxesAction::PickArchived { key } => s.pick_archived(key.as_ref()),
        BoxesAction::PickAllArchived {} => s.pick_all_archived(),
        BoxesAction::PurgePicked {} => purge_picked(s),
        BoxesAction::FilterMenu {} => {
            if let Some(tx) = tx {
                crate::ui::sidebar::filter_menu(s, "side-filter", tx);
            }
        }
        BoxesAction::RemoveFilter { tag: None } => s.sidebar.set_filter(ActivityFilter::All),
        // Only a tag that is on: a second press must not put it back.
        BoxesAction::RemoveFilter { tag: Some(tag) } => {
            if s.sidebar.tag_filters().contains(&tag) {
                s.sidebar.toggle_tag_filter(&tag);
            }
        }
        BoxesAction::ClearFilters {} => s.sidebar.clear_filters(),
        BoxesAction::ShowAllComputers {} => s.set_scope(None),
        BoxesAction::ToggleGroup { name } => s.toggle_group(&name),
        BoxesAction::SelectAll {} => s.select_all_boxes(),
        BoxesAction::BulkMenu {} => bulk::menu(s, tx),
        BoxesAction::Start { key } => {
            if s.selection.selected() == Some(&key.as_ref())
                && s.can_box_action(&key.as_ref(), crate::features::boxes::Action::Start)
            {
                s.start_selected();
            }
        }
    }
}

/// The ticked archived boxes the person can see: those on the computers in scope that the search
/// and filters leave. The Purge link and the purge itself both start from these, so they never act
/// on a tick that is out of view.
pub(crate) fn visible_picks(s: &State) -> Vec<BoxRef> {
    // Nothing ticked: nothing to list again.
    if s.boxes.picks().is_empty() {
        return Vec::new();
    }
    s.boxes.visible_picks(&s.listed_archived())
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
    purge_listed(s, State::listed_archived);
}

/// [`purge_picked`], over the ticks among the archived boxes `listed` says a list shows now (the
/// sidebar's, or the Tasks page's).
pub(crate) fn purge_listed(s: &mut State, listed: impl Fn(&State) -> Vec<BoxRef>) {
    // Ticks of boxes no longer archived are forgotten; ticks of another computer than the one in
    // scope, or that a filter hides, are kept for when they show again, but never acted on here.
    let v = crate::view!(s);
    s.boxes.forget_unarchived(&v);
    let picks = if s.boxes.picks().is_empty() { Vec::new() } else { s.boxes.visible_picks(&listed(s)) };
    if picks.is_empty() {
        return;
    }
    if s.action_sheet().is_some() {
        s.notice = Some(("Finish or close the task action that is open first, then Purge again.".into(), true));
        return;
    }
    let name = |s: &State, host: &str| s.host(host).map_or_else(|| host.to_owned(), |h| h.name().to_owned());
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
