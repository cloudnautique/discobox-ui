//! The Pool resources sheet, drawn by `psycho/pool/sheet.tsx`: the pool's health and metrics,
//! every non-archived box on it, and the Stop and Clear Caches confirmations.
//!
//! Rust formats every reading (sizes, cores, ages, "Idle" for a box that isn't running) and
//! decides what is enabled; the script lays it out. The modal sheet around it, the pool and sort
//! menus, and the Network & Trust page (it edits text) stay in Rust.

use crate::app::State;
use crate::features::pool_resources::Confirm;
use crate::model::Sandbox;
use crate::resources::{self, Health, Sort};
use rune::{PopupItem, PopupMenu, Tx};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pool.ts"))]
#[serde(rename_all = "camelCase")]
pub enum PoolHealth {
    Unknown,
    Healthy,
    Stale,
    Warning,
    Blocked,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pool.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PoolProcess {
    pub name: String,
    /// `0.40 cores`.
    pub cpu: String,
    /// `512.0 MiB`.
    pub memory: String,
}

/// What a selected box shows under its row.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pool.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PoolBoxDetails {
    /// `2 minutes`, when the report says when it was measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub age: Option<String>,
    pub sources: String,
    pub data: String,
    pub resident: String,
    pub processes: Vec<PoolProcess>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pool.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PoolBox {
    pub id: String,
    pub title: String,
    /// The lead's title, for a child box.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub lead: Option<String>,
    /// Only running boxes can be selected and stopped.
    pub running: bool,
    pub selected: bool,
    /// `1.20 cores`, `—` when unreported, `Idle` when the box isn't running.
    pub cpu: String,
    pub memory: String,
    pub disk: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub details: Option<PoolBoxDetails>,
}

/// The pool's storage walk, when it reported one.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pool.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PoolStorage {
    pub data: String,
    pub cache: String,
    pub build: String,
    /// `3 minutes`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub age: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pool.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PoolModel {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub platform: Option<String>,
    pub health: PoolHealth,
    /// The health messages, joined.
    pub health_message: String,
    /// `—` when unreported.
    pub cpu: String,
    pub cpu_capacity: String,
    pub memory: String,
    pub memory_capacity: String,
    pub disk_free: String,
    pub disk_capacity: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub storage: Option<PoolStorage>,
    /// Every non-archived box on the pool, stopped ones included, in the chosen sort.
    pub boxes: Vec<PoolBox>,
    /// Boxes with no reported pool, when the project has several pools.
    pub unplaced: usize,
    /// A running box is selected.
    pub can_stop: bool,
    /// The list scrolls on its own when it is this tall: exactly its first `rows_fit` rows, so
    /// the note that says how many show is true. Absent when every row fits, or when the window
    /// has no room for two rows and the whole sheet scrolls instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub list_max: Option<u32>,
    /// How many rows are in view without scrolling.
    pub rows_fit: usize,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pool.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PoolConfirmModel {
    /// Clear Caches (which stops every running box), or Stop Selected.
    pub clear: bool,
    /// The titles of the boxes that will stop.
    pub boxes: Vec<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pool.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PoolSheetModel {
    /// The computer's name.
    pub computer: String,
    /// A read or change is running.
    pub busy: bool,
    /// The computer is still the connection the sheet opened on.
    pub current: bool,
    /// Stop and Clear Caches are offered only in the demo.
    pub demo: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub notice: Option<String>,
    /// `Disk`, `CPU` or `Memory`.
    pub sort: String,
    /// The chosen pool, once reports are read.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub pool: Option<PoolModel>,
    /// A Stop or Clear Caches confirmation in place of the resources.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub confirm: Option<PoolConfirmModel>,
    /// The tallest the scrolling body may be, from the window's height.
    pub body_max: u32,
}

/// A box row: padding and one line of text.
const ROW_HEIGHT: u32 = 35;
/// The space between rows, and between a row's lines.
const ROW_GAP: u32 = 6;
/// A line of caption text, rounded up.
const NOTE_LINE: u32 = 14;
/// What the sheet's body holds around the list when only the controls, a one-line health
/// message, the metric cards, the cache note, the heading and the column titles are shown.
const BASE_CHROME: u32 = 240;
/// The window's height the sheet leaves free: its margin, title bar and footer.
const SHEET_CHROME: u32 = 240;

/// The tallest the sheet's body may be in a window `height` tall.
fn body_max(height: f32) -> u32 {
    (height as u32).saturating_sub(SHEET_CHROME).clamp(340, 720)
}

/// Lines `text` takes wrapped at about `per_line` characters.
fn lines(text: &str, per_line: usize) -> u32 {
    text.chars().count().div_ceil(per_line).max(1) as u32
}

/// A row's height: its line and, selected, what is shown under it.
fn row_height(b: &PoolBox) -> u32 {
    let below = b.details.as_ref().map_or(0, |d| u32::from(d.age.is_some()) + 1 + d.processes.len() as u32);
    ROW_HEIGHT + below * (ROW_GAP + NOTE_LINE)
}

/// What the sheet shows in its body besides the list, from what the model will draw.
fn chrome(pool: &PoolModel, s: &PoolSheetModel) -> u32 {
    let section = 11;
    let mut chrome = BASE_CHROME + (lines(&pool.health_message, 100) - 1) * NOTE_LINE;
    if let Some(storage) = &pool.storage {
        chrome += NOTE_LINE + section + if storage.age.is_some() { NOTE_LINE + section } else { 0 };
    }
    if let Some(error) = &s.error {
        chrome += lines(error, 90) * 17 + 8;
    }
    if let Some(notice) = &s.notice {
        chrome += lines(notice, 100) * NOTE_LINE + 8;
    }
    // Below the list: the note about it, the unplaced boxes, the demo's buttons, a reconnect note.
    chrome += NOTE_LINE + section;
    if pool.unplaced > 0 {
        chrome += NOTE_LINE + section;
    }
    if s.demo {
        chrome += 24 + section;
    }
    if !s.current && s.error.is_none() {
        chrome += NOTE_LINE + section;
    }
    // Slack for what the estimate can't see, such as a wrapped title.
    chrome + 8
}

/// Sizes the box list to the room the body has: the most rows that fit, and their exact height.
fn fit_list(pool: &mut PoolModel, s: &PoolSheetModel, body: u32) {
    let room = body.saturating_sub(chrome(pool, s));
    let (mut used, mut fit) = (0, 0);
    for b in &pool.boxes {
        let height = row_height(b);
        let next = used + height + if fit > 0 { ROW_GAP } else { 0 };
        if next > room {
            break;
        }
        (used, fit) = (next, fit + 1);
    }
    pool.rows_fit = fit;
    pool.list_max = (fit >= 2 && fit < pool.boxes.len()).then_some(used);
}

pub fn model(s: &State, window_height: f32) -> PoolSheetModel {
    let r = s.pool_resources.as_ref().expect("the pool sheet is open");
    let boxes = s.resource_boxes();
    let mut pool = r.snapshot.pools.iter().find(|pool| Some(&pool.id) == r.pool.as_ref()).map(|pool| {
        let (health, messages) =
            pool.health(resources::epoch(), r.error.is_some(), r.invalidated.get(&pool.id).copied());
        let walk = &pool.resources["storage"]["walk"];
        PoolModel {
            id: pool.id.clone(),
            label: pool.label().to_owned(),
            platform: pool.platform.clone(),
            health: match health {
                Health::Unknown => PoolHealth::Unknown,
                Health::Healthy => PoolHealth::Healthy,
                Health::Stale => PoolHealth::Stale,
                Health::Warning => PoolHealth::Warning,
                Health::Blocked => PoolHealth::Blocked,
            },
            health_message: messages.join(" "),
            cpu: resources::cpu(pool.total(Sort::Cpu, &boxes)),
            cpu_capacity: resources::cpu(pool.cpu_capacity()),
            memory: resources::bytes(pool.total(Sort::Memory, &boxes)),
            memory_capacity: resources::bytes(pool.memory_capacity()),
            disk_free: resources::bytes(pool.disk_free()),
            disk_capacity: resources::bytes(pool.disk_capacity()),
            storage: (!walk.is_null()).then(|| PoolStorage {
                data: resources::bytes(resources::number(&walk["dataBytes"])),
                cache: resources::bytes(resources::number(&walk["cacheBytes"])),
                build: resources::bytes(resources::number(&walk["buildBytes"])),
                age: walk["observedAt"].as_str().and_then(resources::report_age),
            }),
            boxes: boxes.iter().map(|b| row(b, r.lead_title(b).as_deref(), r.selected.contains(&b.id))).collect(),
            unplaced: s.unplaced_resource_boxes(),
            can_stop: boxes.iter().any(|b| b.is_running() && r.selected.contains(&b.id)),
            list_max: None,
            rows_fit: 0,
        }
    });
    let confirm = r.confirm.as_ref().map(|confirm| {
        let (clear, ids) = match confirm {
            Confirm::Clear(ids) => (true, ids),
            Confirm::Stop(ids) => (false, ids),
        };
        PoolConfirmModel {
            clear,
            boxes: boxes.iter().filter(|b| ids.contains(&b.id)).map(|b| b.title().into_owned()).collect(),
        }
    });
    let mut sheet = PoolSheetModel {
        computer: r.name.clone(),
        busy: r.busy,
        current: s.pool_resources_current(),
        demo: r.demo,
        error: r.error.clone(),
        notice: r.notice.clone(),
        sort: r.sort.name().to_owned(),
        pool: None,
        confirm,
        body_max: body_max(window_height),
    };
    if let Some(pool) = &mut pool {
        fit_list(pool, &sheet, sheet.body_max);
    }
    sheet.pool = pool;
    sheet
}

fn row(b: &Sandbox, lead: Option<&str>, selected: bool) -> PoolBox {
    let details = b.runtime.resources.as_ref().filter(|_| selected).map(|report| PoolBoxDetails {
        age: report["observedAt"].as_str().and_then(resources::report_age),
        sources: resources::bytes(resources::number(&report["storage"]["sourcesBytes"])),
        data: resources::bytes(resources::number(&report["storage"]["dataBytes"])),
        resident: resources::bytes(resources::number(&report["memory"]["residentBytes"])),
        processes: report["processes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|process| {
                let name = process["name"].as_str().or(process["command"].as_str())?;
                Some(PoolProcess {
                    name: name.to_owned(),
                    cpu: resources::cpu(resources::number(&process["vcpus"])),
                    memory: resources::bytes(resources::number(&process["residentBytes"])),
                })
            })
            .collect(),
    });
    PoolBox {
        id: b.id.clone(),
        title: b.title().into_owned(),
        lead: lead.map(str::to_owned),
        running: b.is_running(),
        selected,
        cpu: Sort::Cpu.shown(b),
        memory: Sort::Memory.shown(b),
        disk: Sort::Disk.shown(b),
        details,
    }
}

/// What a script may ask of the Pool resources sheet (`Action::Pool`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/pool.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum PoolAction {
    /// *Pool resources* for one computer.
    Open {
        host: String,
    },
    Close {},
    Refresh {},
    /// Opens the Rust menu of the computer's pools.
    Menu {},
    /// Opens the Rust menu of sort orders.
    SortMenu {},
    /// Reads the pool's network settings and shows the Network & Trust page.
    Network {},
    /// Selects or deselects a running box by id.
    ToggleBox {
        id: String,
    },
    /// Opens the Stop confirmation for the selected running boxes (demo only).
    ReviewStop {},
    /// Opens the Clear Caches confirmation (demo only).
    ReviewClear {},
    /// Runs the confirmation that is showing.
    Commit {},
}

/// Runs a Pool resources request. Each `State` method checks again what the view disables
/// (busy, a reconnected computer, the demo, a box that isn't running).
pub fn apply(s: &mut State, action: PoolAction, tx: Option<&mut Tx>) {
    if let PoolAction::Open { host } = action {
        return s.open_pool_resources(&host);
    }
    let Some(r) = &s.pool_resources else { return };
    if r.network.is_some() {
        return;
    }
    let ready = !r.busy && s.pool_resources_current();
    let confirming = r.confirm.is_some();
    match action {
        PoolAction::Close {} => s.close_pool_resources(),
        PoolAction::Commit {} => s.commit_pool_action(),
        // Everything else waits while a confirmation is showing.
        PoolAction::Refresh {}
        | PoolAction::Network {}
        | PoolAction::ToggleBox { .. }
        | PoolAction::ReviewStop {}
        | PoolAction::ReviewClear {}
        | PoolAction::Menu {}
        | PoolAction::SortMenu {}
            if confirming => {}
        PoolAction::Refresh {} => s.read_pool_resources(),
        PoolAction::Network {} => {
            if ready {
                s.read_pool_network();
            }
        }
        PoolAction::ToggleBox { id } => s.toggle_resource_box(id),
        PoolAction::ReviewStop {} => s.review_pool_action(false),
        PoolAction::ReviewClear {} => s.review_pool_action(true),
        PoolAction::Menu {} => {
            let Some(tx) = tx.filter(|_| ready) else { return };
            let mut menu = PopupMenu::new();
            for pool in &r.snapshot.pools {
                menu =
                    menu.item(PopupItem::new(pool.id.clone(), pool.label()).checked(r.pool.as_ref() == Some(&pool.id)));
            }
            tx.popup_menu(menu, "select-pool", |s: &mut State, pick, _| {
                if let Some(id) = pick {
                    s.choose_resource_pool(id.to_string());
                }
            });
        }
        PoolAction::SortMenu {} => {
            let Some(tx) = tx else { return };
            let mut menu = PopupMenu::new();
            for sort in Sort::OPTIONS {
                menu = menu.item(PopupItem::new(sort.name(), sort.name()).checked(r.sort == sort));
            }
            tx.popup_menu(menu, "pool-sort", |s: &mut State, pick, _| {
                if let Some(r) = &mut s.pool_resources
                    && let Some(sort) = Sort::OPTIONS.into_iter().find(|sort| Some(sort.name()) == pick)
                {
                    r.sort = sort;
                }
            });
        }
        PoolAction::Open { .. } => unreachable!("opened above"),
    }
}
