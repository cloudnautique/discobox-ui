//! The inspector beside the selected box (Services, Box and Tags), drawn by
//! `psycho/inspector/view.tsx`.
//!
//! Rust decides what the inspector shows: which ports belong to which service, what is disabled,
//! the facts and their order. [`model`] hands the script that as an [`InspectorModel`], and the
//! script only lays it out. Its requests come back as [`Action`]s and [`apply`] runs them.

use super::Action;
use crate::app::{Host, State};
use crate::features::services::{Forward, ReportedPort, Slot};
use crate::model::Sandbox;
use crate::theme::Palette;
use rune::{El, Tx};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "lowercase")]
pub enum Section {
    Services,
    Box,
    Tags,
}

impl Section {
    /// The section a saved `inspector_section` preference names; anything else is Services.
    pub fn from_pref(pref: &str) -> Section {
        match pref {
            "box" => Section::Box,
            "tags" => Section::Tags,
            _ => Section::Services,
        }
    }

    /// The preference value (discobox-ui's key) for this section.
    pub fn pref(self) -> &'static str {
        match self {
            Section::Services => "services",
            Section::Box => "box",
            Section::Tags => "tags",
        }
    }
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
pub struct Fact {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
pub struct Tag {
    pub key: String,
    pub value: String,
}

/// One forwarded port.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Port {
    pub port: u16,
    pub udp: bool,
    /// `http`, `https`, `tcp` or `udp`.
    pub proto: String,
    /// The local address the forward listens on.
    pub address: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub name: Option<String>,
    pub desktop: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ServiceRow {
    pub id: String,
    pub name: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub description: Option<String>,
    /// The service's problem, or its error.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub problem: Option<String>,
    pub ports: Vec<Port>,
    /// Declared ports with no forward, comma separated.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub missing: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ServicesModel {
    /// The box has a running runtime; without one the section only says how to start it.
    pub running: bool,
    /// The services session belongs to this box.
    pub current: bool,
    /// Running and its computer is connected: Refresh and Reconnect work.
    pub live: bool,
    pub reading: bool,
    pub finding: bool,
    /// Live, but its first services answer hasn't arrived: show "Finding ports…" rather than
    /// ports that regroup under their services a moment later.
    pub loading: bool,
    /// Ports can be opened (not the demo, and the session's forwards are up).
    pub can_open: bool,
    pub desktop_opening: bool,
    pub errors: Vec<String>,
    pub desktop: Vec<Port>,
    pub rows: Vec<ServiceRow>,
    pub other: Vec<Port>,
    pub empty: bool,
    pub saved_ports: Vec<u16>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
pub struct TaskServicesModel {
    pane: String,
    services: ServicesModel,
}

pub(crate) fn task_services(s: &State, p: &Palette) -> El {
    let slot = s.task_service_slot();
    let Some((pane, h, b)) = s.task_services_key().and_then(|pane| {
        let target = s.service_target(slot)?;
        let h = s.host(&target.host)?;
        Some((pane, h, h.find(&target.id)?))
    }) else {
        return rune::el();
    };
    s.psycho.render("taskServices", &TaskServicesModel { pane, services: services(s, h, b, slot, true) }, p)
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct InspectorModel {
    pub section: Section,
    pub facts: Vec<Fact>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub description: Option<String>,
    pub tags: Vec<Tag>,
    pub services: ServicesModel,
}

/// Everything the inspector shows for box `b` on host `h`.
pub fn model(s: &State, h: &Host, b: &Sandbox) -> InspectorModel {
    let facts = crate::ui::workspace::box_fact_list(b)
        .into_iter()
        .map(|(label, value)| Fact { label: label.into(), value })
        .collect();
    let tags = b
        .meta
        .as_ref()
        .and_then(|m| m.tags.as_ref())
        .map(|tags| tags.iter().map(|(k, v)| Tag { key: k.clone(), value: v.clone() }).collect())
        .unwrap_or_default();
    InspectorModel {
        section: Section::from_pref(&s.prefs.inspector_section),
        facts,
        description: b.description().map(str::to_owned),
        tags,
        services: services(s, h, b, Slot::Workspace, false),
    }
}

fn port(f: &Forward) -> Port {
    let r = &f.report;
    Port {
        port: r.port,
        udp: r.is_udp(),
        proto: r.protocol().into(),
        address: f.address(),
        name: r.service_name.clone(),
        desktop: r.is_desktop(),
    }
}

fn services(s: &State, h: &Host, b: &Sandbox, slot: Slot, embedded: bool) -> ServicesModel {
    let session = s.services_in(slot);
    let target = crate::app::BoxRef::new(h.id(), &b.id);
    let current = s.service_is_current(slot, &target);
    let running = b.has_running_runtime();
    let has_desktop = session.ports().any(|f| f.report.is_desktop());
    let in_service = |f: &Forward| session.rows().iter().any(|r| Some(r.id.as_str()) == f.report.service_id.as_deref());
    let rows = session
        .rows()
        .iter()
        .filter(|row| !(row.is_desktop() && has_desktop))
        .map(|row| {
            let missing = row.missing_ports(session);
            ServiceRow {
                id: row.id.clone(),
                name: row.name.clone(),
                status: row.status.clone(),
                description: row.description.clone(),
                problem: row.problem.clone().or_else(|| row.error.clone()),
                ports: session
                    .ports()
                    .filter(|f| Some(row.id.as_str()) == f.report.service_id.as_deref())
                    .map(port)
                    .collect(),
                missing: (!missing.is_empty())
                    .then(|| missing.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")),
            }
        })
        .collect();
    let live = running && h.connection().is_connected() && !s.is_pending(&target);
    ServicesModel {
        running,
        current,
        live,
        loading: live && (!current || session.awaiting_services()),
        reading: session.reading(),
        finding: session.finding(),
        can_open: !s.is_demo() && session.is_available(),
        desktop_opening: s.desktops.is_opening(),
        errors: [session.read_error(), session.error()].into_iter().flatten().map(str::to_owned).collect(),
        desktop: session.ports().filter(|f| f.report.is_desktop()).map(port).collect(),
        rows,
        other: session.ports().filter(|f| !f.report.is_desktop() && !in_service(f)).map(port).collect(),
        empty: session.rows().is_empty()
            && session.ports().next().is_none()
            && !session.finding()
            && !session.reading(),
        saved_ports: if embedded && !running {
            let mut ports: Vec<_> = ReportedPort::from_box(b).into_iter().map(|port| port.port).collect();
            ports.sort_unstable();
            ports.dedup();
            ports
        } else {
            Vec::new()
        },
    }
}

/// Runs one inspector action against the selected box, re-checking what the Rust view would
/// have disabled. `tx` is `None` only when an action arrives outside a UI transaction (a script
/// task); actions that need one (open, menu, copy) are then dropped.
pub fn apply(s: &mut State, action: Action, tx: Option<&mut Tx>) {
    match action {
        Action::SetSection { section } => s.set_inspector_section(section.pref()),
        Action::CloseInspector {} => s.toggle_inspector(),
        action => apply_services(s, Slot::Workspace, action, tx),
    }
}

pub(super) fn apply_services(s: &mut State, slot: Slot, action: Action, tx: Option<&mut Tx>) {
    let Some(target) = s.service_target(slot).cloned() else { return };
    let live = s
        .host(&target.host)
        .is_some_and(|h| h.connection().is_connected() && h.find(&target.id).is_some_and(Sandbox::has_running_runtime))
        && !s.is_pending(&target);
    if !live {
        return;
    }
    let session = s.services_in(slot);
    let current = s.service_is_current(slot, &target);
    let can_open = current && !s.is_demo() && session.is_available();
    let forward = |key| current.then(|| session.ports().find(|f| f.report.key() == key)).flatten();
    match action {
        Action::RefreshServices {} if !(current && session.reading()) => s.refresh_services_in(slot),
        Action::ReconnectPorts {} if !(current && session.finding()) => {
            s.desktops.close(&target);
            s.reconnect_ports_in(slot);
        }
        Action::OpenDesktop {}
            if current && !s.desktops.is_opening() && session.ports().any(|f| f.report.is_desktop()) =>
        {
            s.open_desktop_in(slot, target);
        }
        Action::OpenPort { port, udp } if can_open => {
            let scheme = forward((port, udp))
                .filter(|f| !f.report.is_desktop())
                .map(|f| f.report.protocol())
                .filter(|proto| matches!(*proto, "http" | "https"));
            if let (Some(tx), Some(scheme)) = (tx, scheme) {
                s.open_service_port_in(slot, &target, (port, udp), scheme, tx);
            }
        }
        Action::PortMenu { port, udp } if can_open => {
            if let (Some(tx), Some(forward)) = (tx, forward((port, udp)).filter(|f| f.report.protocol() == "tcp")) {
                let at = tx.press_point().map_or((0.0, 0.0), |p| (p.x, p.y));
                crate::ui::services::port_menu_in(s, slot, (port, udp), forward.address(), at, tx);
            }
        }
        Action::CopyAddress { port, udp } => {
            if let (Some(tx), Some(forward)) = (tx, forward((port, udp))) {
                tx.copy(forward.address());
            }
        }
        _ => {}
    }
}
