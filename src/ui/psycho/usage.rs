//! The harness usage shelf at the foot of the sidebar, drawn by `psycho/usage/shelf.tsx`.
//!
//! Rust works out every label (computer count, reading ages, short window titles, rounded
//! percentages) and the bar fractions; the script lays them out. The resize handle is a Rust
//! host node (`usageResize`), because drags stay in Rust.

use super::Action;
use crate::app::State;
use crate::features::usage::{Computer, Window, unix_now};
use serde::Serialize;

/// A float that hashes by its bits, so a model holding one can still be memoized by hash.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Number(pub f64);

impl std::hash::Hash for Number {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

/// One quota window's bar.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct QuotaBar {
    /// `5h`, `Week`, or the window's own title.
    pub title: String,
    /// Used, from 0 to 1, and the rest: the bar's two flex weights, as the Rust view computed them.
    #[cfg_attr(test, ts(type = "number"))]
    pub used: Number,
    #[cfg_attr(test, ts(type = "number"))]
    pub rest: Number,
    /// `38%`.
    pub percent: String,
    /// 90% or more used.
    pub warning: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HarnessReading {
    pub name: String,
    /// `Last reading 2 d ago`.
    pub age: String,
    pub bars: Vec<QuotaBar>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ComputerCard {
    pub name: String,
    /// The last refresh's error; the card shows "Refresh delayed" with it as help.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub delayed: Option<String>,
    pub readings: Vec<HarnessReading>,
    /// What to say when there are no readings.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub empty: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UsageShelfModel {
    pub expanded: bool,
    /// `1 computer`, `2 computers`.
    pub computers_label: String,
    /// Expanded and a computer is being read.
    pub reading: bool,
    /// The cards' maximum height before they scroll (`harnessUsageShelfHeight`, 120 to 320).
    #[cfg_attr(test, ts(type = "number"))]
    pub max_height: Number,
    pub cards: Vec<ComputerCard>,
}

pub fn model(s: &State) -> UsageShelfModel {
    let expanded = s.prefs.harness_usage_expanded;
    let count = s.hosts.iter().filter(|h| h.connection().is_connected()).count();
    let now = unix_now();
    UsageShelfModel {
        expanded,
        computers_label: if count == 1 { "1 computer".into() } else { format!("{count} computers") },
        reading: expanded && s.usage.computers().values().any(|c| c.reading),
        max_height: Number(f64::from(s.prefs.harness_usage_shelf_height.clamp(120.0, 320.0) as f32)),
        cards: if expanded { s.usage.computers().values().map(|c| card(c, now)).collect() } else { Vec::new() },
    }
}

fn card(computer: &Computer, now: i64) -> ComputerCard {
    let readings = computer
        .snapshot
        .readings
        .values()
        .map(|reading| HarnessReading {
            name: reading.name.clone(),
            age: crate::ui::usage::reading_age(now.saturating_sub(reading.timestamp).max(0), false),
            bars: reading.windows.iter().map(bar).collect(),
        })
        .collect::<Vec<_>>();
    let empty = readings
        .is_empty()
        .then(|| if computer.reading { "Loading usage…" } else { "No usage readings yet." }.to_owned());
    ComputerCard { name: computer.name.clone(), delayed: computer.error.clone(), readings, empty }
}

fn bar(window: &Window) -> QuotaBar {
    QuotaBar {
        title: crate::ui::usage::short_title(&window.title).to_owned(),
        used: Number(f64::from((window.used / 100.0) as f32)),
        rest: Number(f64::from((1.0 - window.used / 100.0) as f32)),
        percent: format!("{:.0}%", window.used),
        warning: window.used >= 90.0,
    }
}

pub fn apply(s: &mut State, action: Action) {
    match action {
        Action::ToggleUsage {} => s.toggle_usage(),
        Action::UsageDetails {} => {
            s.usage.set_details(true);
            if s.usage.computers().is_empty() {
                s.refresh_usage();
            }
        }
        _ => {}
    }
}
