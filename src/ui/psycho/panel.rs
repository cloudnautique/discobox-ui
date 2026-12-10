//! The panel (docs/design/new-shell/SPEC.md §3): one per window, about the open workspace. Tucked
//! it is the pill bar in the header; open it floats over the terminal at a corner, or docks as a
//! column beside it. Drawn by `psycho/panel/panel.tsx`; `src/ui/workspace.rs` places it.

use super::Action;
use super::boxes::BoxKey;
use super::managers::{self, WorkerRow};
use super::shell::Need;
use super::usage::Number;
use crate::app::shell::PanelTab;
use crate::app::{Host, State};
use crate::model::Sandbox;
use crate::prefs::PanelCorner;
use serde::Serialize;

/// The panel's width, floating or docked.
pub const WIDTH: f32 = 372.0;

/// A service and where its ports are forwarded.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PanelService {
    pub name: String,
    pub status: String,
    /// Each port in the box, and the address it is forwarded to on this computer once it is.
    pub ports: Vec<PanelPort>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PanelPort {
    pub port: u16,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

/// A forwarded port that no service declares, or the box's desktop: the same truth the inspector's
/// Services section shows.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PanelForward {
    /// `Desktop`, or `Box 5432 · TCP`.
    pub title: String,
    /// Where it is on this computer.
    pub address: String,
    pub desktop: bool,
    /// Whether the desktop is opening already, so Open Desktop waits.
    pub opening: bool,
}

/// One quota window of the harness's usage.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UsageRow {
    /// `5h`, `Week`.
    pub title: String,
    /// Used, from 0 to 1.
    #[cfg_attr(test, ts(type = "number"))]
    pub used: Number,
    /// `78% · Resets in 3 hr`.
    pub text: String,
    pub hot: bool,
}

/// What the workspace's harness has used: the pill's line and the panel's section.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UsageLine {
    /// *Claude 78% · 5h / 64% wk*, *Claude · no usage reported*, or *No harness*.
    pub pill: String,
    /// The pill when the header is narrow: just the numbers, *78% / 64%*.
    pub short: String,
    /// The session window is at 75% or more.
    pub hot: bool,
    /// The section's title: *<Agent> usage*.
    pub title: String,
    /// What the section says when it has no rows: *<Agent> reports no usage Discobox can read.*
    /// or *No harness.*
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub empty: Option<String>,
    pub rows: Vec<UsageRow>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PanelModel {
    /// Docked as a column; otherwise floating.
    pub docked: bool,
    /// 0 top left, 1 top right, 2 bottom left, 3 bottom right.
    pub corner: u8,
    pub tab: PanelTab,
    /// The shortcut that opens and tucks it, as this platform writes it.
    pub shortcut: String,
    pub name: String,
    /// *Manager page*, *Its box* or *Its manager*: where the link leads.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    pub manager: bool,
    pub needs: Vec<Need>,
    /// Requests couldn't be listed: *Nothing needs you* would be a guess.
    pub needs_unreadable: bool,
    /// Not asked yet, or the answer hasn't come.
    pub needs_unread: bool,
    pub workers: Vec<WorkerRow>,
    /// A manager's wakes, soonest first, and what it wrote lately.
    pub jobs: Vec<managers::JobRow>,
    pub activity: Vec<managers::ActivityLine>,
    pub services: Vec<PanelService>,
    /// The desktop and the other forwarded ports, after the services.
    pub forwards: Vec<PanelForward>,
    /// Why the box's services couldn't be read: *No services yet* would be a guess.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub services_error: Option<String>,
    pub usage: UsageLine,
    pub animate: bool,
}

/// The harness's usage for this box, read for its computer.
pub fn usage(s: &State, h: &Host, b: &Sandbox) -> UsageLine {
    let none = |pill: &str, title: &str, empty: &str| UsageLine {
        pill: pill.into(),
        short: if pill == "No harness" { pill.into() } else { "No usage".into() },
        hot: false,
        title: title.into(),
        empty: Some(empty.into()),
        rows: Vec::new(),
    };
    let Some(name) = b.harness_name() else { return none("No harness", "Harness usage", "No harness.") };
    let short = name.split_whitespace().next().unwrap_or(&name).to_owned();
    let reading = b
        .config
        .harness_config_id
        .as_ref()
        .and_then(|id| s.usage.computers.get(&h.id).and_then(|c| c.snapshot.readings.get(id)));
    let Some(reading) = reading.filter(|r| !r.windows.is_empty()) else {
        return none(
            &format!("{short} · no usage reported"),
            &format!("{name} usage"),
            &format!("{name} reports no usage Discobox can read."),
        );
    };
    let now = crate::usage::unix_now();
    let rows: Vec<UsageRow> = reading
        .windows
        .iter()
        .take(2)
        .map(|w| UsageRow {
            title: crate::ui::usage::short_title(&w.title).to_owned(),
            used: Number(f64::from((w.used / 100.0).clamp(0.0, 1.0) as f32)),
            text: format!("{:.0}% · {}", w.used, crate::ui::usage::reset_labels(w.reset, now).0),
            hot: w.used >= 75.0,
        })
        .collect();
    let session = reading.windows[0].used;
    let pill = match reading.windows.get(1) {
        Some(week) => format!("{short} {session:.0}% · 5h / {:.0}% wk", week.used),
        None => format!("{short} {session:.0}% · 5h"),
    };
    let short = match reading.windows.get(1) {
        Some(week) => format!("{session:.0}% / {:.0}%", week.used),
        None => format!("{session:.0}%"),
    };
    UsageLine { pill, short, hot: session >= 75.0, title: format!("{name} usage"), empty: None, rows }
}

fn services_error(s: &State, h: &Host, b: &Sandbox) -> Option<String> {
    (s.services.is_for(&h.id, &b.id) && s.services.rows.is_empty()).then(|| s.services.read_error.clone()).flatten()
}

fn services(s: &State, h: &Host, b: &Sandbox) -> Vec<PanelService> {
    if !s.services.is_for(&h.id, &b.id) {
        return Vec::new();
    }
    s.services
        .rows
        .iter()
        .filter(|r| !r.is_desktop())
        .map(|r| {
            let mut ports: Vec<PanelPort> = s
                .services
                .ports()
                .filter(|f| f.report.service_id.as_deref() == Some(r.id.as_str()))
                .map(|f| PanelPort { port: f.report.port, address: Some(f.address()) })
                .collect();
            ports.extend(r.missing_ports(&s.services).into_iter().map(|port| PanelPort { port, address: None }));
            PanelService { name: r.name.clone(), status: r.status.clone(), ports }
        })
        .collect()
}

fn forwards(s: &State, h: &Host, b: &Sandbox) -> Vec<PanelForward> {
    if !s.services.is_for(&h.id, &b.id) {
        return Vec::new();
    }
    let in_service = |f: &crate::services::Forward| {
        s.services.rows.iter().any(|r| Some(r.id.as_str()) == f.report.service_id.as_deref())
    };
    let desktop = s.services.ports().filter(|f| f.report.is_desktop()).map(|f| PanelForward {
        title: format!("Desktop · Box {} · {}", f.report.port, f.report.protocol().to_uppercase()),
        address: f.address(),
        desktop: true,
        opening: s.desktops.is_opening(),
    });
    let other = s.services.ports().filter(|f| !f.report.is_desktop() && !in_service(f)).map(|f| PanelForward {
        title: format!("Box {} · {}", f.report.port, f.report.protocol().to_uppercase()),
        address: f.address(),
        desktop: false,
        opening: false,
    });
    desktop.chain(other).collect()
}

/// The panel's tab, kept to the ones this workspace has: Workers and Activity are a manager's.
pub fn tab(s: &State, manager: bool) -> PanelTab {
    match s.shell.panel.tab {
        PanelTab::Workers | PanelTab::Activity if !manager => PanelTab::Overview,
        tab => tab,
    }
}

/// The panel's link text for this workspace.
fn link(s: &State, h: &Host, b: &Sandbox) -> Option<String> {
    if crate::app::managers::is_manager(b) {
        Some(if s.manager_tab().is_page() { "Its box" } else { "Manager page" }.into())
    } else {
        managers::manager_of(h, b).map(|_| "Its manager".into())
    }
}

pub fn model(s: &State, h: &Host, b: &Sandbox, animate: bool) -> PanelModel {
    let manager = crate::app::managers::is_manager(b);
    PanelModel {
        docked: s.prefs.panel_docked,
        corner: PanelCorner::ALL.iter().position(|c| *c == s.prefs.panel_corner).unwrap_or(1) as u8,
        tab: tab(s, manager),
        shortcut: crate::keys::display(crate::keys::PANEL_CHORD),
        name: b.title().to_owned(),
        link: link(s, h, b),
        manager,
        needs: managers::needs(s, h, b),
        needs_unreadable: s.approvals.error().is_some(),
        needs_unread: s.approvals.unread(),
        workers: if manager { managers::worker_rows(s, h, b) } else { Vec::new() },
        jobs: if manager { managers::files_view(s, h, b).jobs } else { Vec::new() },
        activity: if manager { managers::activity(s, h, b) } else { Vec::new() },
        services: services(s, h, b),
        forwards: forwards(s, h, b),
        services_error: services_error(s, h, b),
        usage: usage(s, h, b),
        animate,
    }
}

/// Runs a panel action: a pill, the toggle, a corner, Dock or Float, or the link.
pub fn apply(s: &mut State, action: Action) {
    match action {
        Action::OpenPanel { tab } => s.open_panel(tab),
        Action::TogglePanel {} => s.toggle_panel(),
        Action::DockPanel { docked } => s.dock_panel(docked),
        Action::PanelCorner { corner } => {
            if let Some(corner) = PanelCorner::from_index(corner) {
                s.set_panel_corner(corner);
            }
        }
        Action::PanelLink {} => {
            let Some((h, b)) = s.selected_box() else { return };
            if crate::app::managers::is_manager(b) {
                let to = if s.manager_tab().is_page() {
                    crate::app::shell::ManagerTab::Terminal
                } else {
                    crate::app::shell::ManagerTab::Overview
                };
                s.set_manager_tab(to);
            } else if let Some(m) = managers::manager_of(h, b) {
                let key = BoxKey::of(h, m);
                s.select(key.as_ref());
            }
        }
        _ => {}
    }
}
