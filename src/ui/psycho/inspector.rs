//! The inspector beside the selected box (Services, Box and Tags), drawn by
//! `psycho/inspector/view.tsx`.
//!
//! Rust decides what the inspector shows: which ports belong to which service, what is disabled,
//! the facts and their order. [`model`] hands the script that as an [`InspectorModel`], and the
//! script only lays it out. Its requests come back as [`Action`]s and [`apply`] runs them.

use super::Action;
use crate::app::{Host, State};
use crate::model::Sandbox;
use crate::services::Forward;
use rune::Tx;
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
    /// Ports can be opened (not the demo, and the session's forwards are up).
    pub can_open: bool,
    pub desktop_opening: bool,
    pub errors: Vec<String>,
    pub desktop: Vec<Port>,
    pub rows: Vec<ServiceRow>,
    pub other: Vec<Port>,
    pub empty: bool,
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
        services: services(s, h, b),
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

fn services(s: &State, h: &Host, b: &Sandbox) -> ServicesModel {
    let session = &s.services;
    let has_desktop = session.ports().any(|f| f.report.is_desktop());
    let in_service = |f: &Forward| session.rows.iter().any(|r| Some(r.id.as_str()) == f.report.service_id.as_deref());
    let rows = session
        .rows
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
    ServicesModel {
        running: b.has_running_runtime(),
        current: session.is_for(&h.id, &b.id),
        live: b.has_running_runtime() && h.connection.is_connected(),
        reading: session.reading,
        finding: session.finding,
        can_open: !s.is_demo() && session.is_available(),
        desktop_opening: s.desktops.is_opening(),
        errors: [session.read_error.as_deref(), session.error()].into_iter().flatten().map(str::to_owned).collect(),
        desktop: session.ports().filter(|f| f.report.is_desktop()).map(port).collect(),
        rows,
        other: session.ports().filter(|f| !f.report.is_desktop() && !in_service(f)).map(port).collect(),
        empty: session.rows.is_empty() && session.ports().next().is_none() && !session.finding && !session.reading,
    }
}

/// Runs one inspector action against the selected box, re-checking what the Rust view would
/// have disabled. `tx` is `None` only when an action arrives outside a UI transaction (a script
/// task); actions that need one (open, menu, copy) are then dropped.
pub fn apply(s: &mut State, action: Action, tx: Option<&mut Tx>) {
    let live =
        |s: &State| s.selected_box().is_some_and(|(h, b)| b.has_running_runtime() && h.connection.is_connected());
    fn forward(s: &State, key: (u16, bool)) -> Option<&Forward> {
        s.services.ports().find(|f| f.report.key() == key)
    }
    let address = |s: &State, key| forward(s, key).map(Forward::address);
    match action {
        Action::SetSection { section } => s.set_inspector_section(section.pref()),
        Action::CloseInspector {} => s.toggle_inspector(),
        Action::RefreshServices {} => {
            let reading = s.selected_box().is_some_and(|(h, b)| s.services.is_for(&h.id, &b.id) && s.services.reading);
            if live(s) && !reading {
                s.refresh_services();
            }
        }
        Action::ReconnectPorts {} => {
            if !live(s) || s.services.finding {
                return;
            }
            if let Some(target) = s.selected.clone() {
                s.desktops.close(&target);
            }
            s.reconnect_ports();
        }
        Action::OpenDesktop {} => {
            // Only a box that reports a desktop has the button.
            if !s.desktops.is_opening() && s.services.ports().any(|f| f.report.is_desktop()) {
                s.open_desktop();
            }
        }
        Action::OpenPort { port, udp } => {
            // The scheme comes from the forward, never from the script: only an HTTP or HTTPS
            // port that isn't the desktop has an Open button.
            let scheme = forward(s, (port, udp))
                .filter(|f| !f.report.is_desktop())
                .map(|f| f.report.protocol())
                .filter(|proto| matches!(*proto, "http" | "https"));
            if let (Some(tx), Some(scheme)) = (tx, scheme)
                && !s.is_demo()
                && s.services.is_available()
            {
                s.open_service_port((port, udp), scheme, tx);
            }
        }
        Action::PortMenu { port, udp } => {
            // Only a plain TCP port has the menu.
            let tcp = forward(s, (port, udp)).is_some_and(|f| f.report.protocol() == "tcp");
            if let (Some(tx), Some(address), true) = (tx, address(s, (port, udp)), tcp)
                && !s.is_demo()
                && s.services.is_available()
            {
                let at = tx.press_point().map_or((0.0, 0.0), |p| (p.x, p.y));
                crate::ui::services::port_menu(s, (port, udp), address, at, tx);
            }
        }
        Action::CopyAddress { port, udp } => {
            if let (Some(tx), Some(address)) = (tx, address(s, (port, udp))) {
                tx.copy(address);
            }
        }
        // Other views' actions; `psycho::apply` never routes them here.
        _ => {}
    }
}
