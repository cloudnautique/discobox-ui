//! The Pool resources sheet, drawn by `psycho/pool/sheet.tsx`: the pool's health and metrics,
//! every non-archived box on it, and the Stop and Clear Caches confirmations.
//!
//! Rust formats every reading (sizes, cores, ages, "Idle" for a box that isn't running) and
//! decides what is enabled; the script lays it out. The modal sheet around it, the pool and sort
//! menus, and the Network & Trust page (it edits text) stay in Rust.

use super::Action;
use crate::app::{State, pool_resources::Confirm};
use crate::model::Sandbox;
use crate::resources::{self, Health, Sort};
use rune::{PopupItem, PopupMenu, Tx};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum PoolHealth {
    Unknown,
    Healthy,
    Stale,
    Warning,
    Blocked,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PoolConfirmModel {
    /// Clear Caches (which stops every running box), or Stop Selected.
    pub clear: bool,
    /// The titles of the boxes that will stop.
    pub boxes: Vec<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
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
}

pub fn model(s: &State) -> PoolSheetModel {
    let r = s.pool_resources.as_ref().expect("the pool sheet is open");
    let boxes = s.resource_boxes();
    let pool = r.snapshot.pools.iter().find(|pool| Some(&pool.id) == r.pool.as_ref()).map(|pool| {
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
            boxes: boxes.iter().map(|b| row(b, r.lead_title(b), r.selected.contains(&b.id))).collect(),
            unplaced: s.unplaced_resource_boxes(),
            can_stop: boxes.iter().any(|b| b.is_running() && r.selected.contains(&b.id)),
        }
    });
    let confirm = r.confirm.as_ref().map(|confirm| {
        let (clear, ids) = match confirm {
            Confirm::Clear(ids) => (true, ids),
            Confirm::Stop(ids) => (false, ids),
        };
        PoolConfirmModel {
            clear,
            boxes: boxes.iter().filter(|b| ids.contains(&b.id)).map(|b| b.title().to_owned()).collect(),
        }
    });
    PoolSheetModel {
        computer: r.name.clone(),
        busy: r.busy,
        current: s.pool_resources_current(),
        demo: r.demo,
        error: r.error.clone(),
        notice: r.notice.clone(),
        sort: r.sort.name().to_owned(),
        pool,
        confirm,
    }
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
        title: b.title().to_owned(),
        lead: lead.map(str::to_owned),
        running: b.is_running(),
        selected,
        cpu: Sort::Cpu.shown(b),
        memory: Sort::Memory.shown(b),
        disk: Sort::Disk.shown(b),
        details,
    }
}

/// Runs a Pool resources request. Each `State` method checks again what the view disables
/// (busy, a reconnected computer, the demo, a box that isn't running).
pub fn apply(s: &mut State, action: Action, tx: Option<&mut Tx>) {
    let Some(r) = &s.pool_resources else { return };
    if r.network.is_some() {
        return;
    }
    let ready = !r.busy && s.pool_resources_current();
    match action {
        Action::ClosePool {} => s.close_pool_resources(),
        Action::RefreshPool {} if r.confirm.is_none() => s.read_pool_resources(),
        Action::PoolNetwork {} if ready && r.confirm.is_none() => s.read_pool_network(),
        Action::TogglePoolBox { id } if r.confirm.is_none() => s.toggle_resource_box(id),
        Action::ReviewPoolStop {} if r.confirm.is_none() => s.review_pool_action(false),
        Action::ReviewPoolClear {} if r.confirm.is_none() => s.review_pool_action(true),
        Action::CommitPool {} => s.commit_pool_action(),
        Action::PoolMenu {} if ready && r.confirm.is_none() => {
            let Some(tx) = tx else { return };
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
        Action::PoolSortMenu {} if r.confirm.is_none() => {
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
        _ => {}
    }
}
