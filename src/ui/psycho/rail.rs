//! The services rail: the open box's forwarded ports, one press away while the side panel is
//! collapsed. Drawn by `psycho/inspector/rail.tsx`; `ui::workspace` places it.

use super::inspector::{self, ServicesAction};
use crate::app::{BoxRef, Host, State};
use crate::features::services::{Forward, Slot};
use crate::keys::{AppAction, display};
use crate::model::Sandbox;
use rune::{PopupAnchor, Tx};
use serde::{Deserialize, Serialize};

pub const WIDTH: f32 = 52.0;

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/rail.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RailPort {
    pub port: u16,
    pub udp: bool,
    pub desktop: bool,
    /// HTTP or HTTPS: a globe; anything else is a network port.
    pub web: bool,
    /// The port on this computer, written under the icon.
    pub local: u16,
    pub label: String,
    pub help: String,
    /// Key suffix of its button (`inspector::port_bind`).
    pub bind: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/rail.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RailModel {
    pub finding: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub error: Option<String>,
    /// Desktop first, then by port.
    pub ports: Vec<RailPort>,
    /// *Toggle Inspector*'s shortcut; empty when the person cleared it.
    pub shortcut: String,
}

fn port(target: &BoxRef, f: &Forward) -> RailPort {
    let r = &f.report;
    let name = r.service_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Port {}", r.port));
    RailPort {
        port: r.port,
        udp: r.is_udp(),
        desktop: r.is_desktop(),
        web: matches!(r.protocol(), "http" | "https"),
        local: f.local,
        label: if r.is_desktop() {
            "Open Desktop".into()
        } else {
            format!("Open {name}, local port {}, task port {}", f.local, r.port)
        },
        help: format!(
            "{name}\nBox port: {} ({})\nOn this computer: {}",
            r.port,
            r.protocol().to_uppercase(),
            f.address()
        ),
        bind: inspector::port_bind(target, r.key()),
    }
}

/// What the rail shows for box `b` on host `h`; nothing of another box's while this one's services
/// are still to be read.
pub fn model(s: &State, h: &Host, b: &Sandbox) -> RailModel {
    let session = s.services.workspace();
    let current = session.is_for(h.id(), &b.id);
    let target = BoxRef::new(h.id(), &b.id);
    let mut ports: Vec<RailPort> =
        if current { session.ports().map(|f| port(&target, f)).collect() } else { Vec::new() };
    ports.sort_by_key(|p| !p.desktop);
    RailModel {
        finding: current && session.finding(),
        error: session.error().filter(|_| current).map(str::to_owned),
        ports,
        shortcut: display(s.shortcuts.spec(AppAction::ToggleInspector)),
    }
}

/// The menu of one of the open box's ports: *Open as HTTP*, *Open as HTTPS*, *Copy Address*.
pub fn menu(s: &State, key: (u16, bool), anchor: impl Into<PopupAnchor>, tx: &mut Tx) {
    let address = s.services.workspace().ports().find(|f| f.report.key() == key).map(Forward::address);
    if let Some(address) = address {
        crate::ui::services::port_menu_in(s, Slot::Workspace, key, address, anchor, tx);
    }
}

/// What a script may ask of the services rail (`Action::Rail`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/rail.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum RailAction {
    /// A press on a port of the rail: Desktop opens, a web port opens in the browser, another TCP
    /// port asks how, and a UDP port's address is copied.
    Port { port: u16, udp: bool },
    /// What the rail's error opens: the panel's Services.
    Services {},
    /// Shows the inspector in the rail's place, or tucks it again.
    ToggleInspector {},
}

/// Runs one of the rail's actions. What a port's press does follows from its forward, never from
/// the script; `inspector::apply` re-checks that the port may open.
pub fn apply(s: &mut State, action: RailAction, tx: Option<&mut Tx>) {
    match action {
        RailAction::Port { port, udp } => {
            let forward = s.services.workspace().ports().find(|f| f.report.key() == (port, udp));
            let Some((desktop, protocol)) = forward.map(|f| (f.report.is_desktop(), f.report.protocol().to_owned()))
            else {
                return;
            };
            match protocol.as_str() {
                "http" if desktop => inspector::apply(s, ServicesAction::OpenDesktop {}, tx),
                "http" | "https" => inspector::apply(s, ServicesAction::OpenPort { port, udp }, tx),
                _ if udp => inspector::apply(s, ServicesAction::CopyAddress { port, udp }, tx),
                // Anchored to the port, not the pointer: a key press has no pointer.
                _ => {
                    if let (Some(tx), Some(target)) = (tx, s.service_target(Slot::Workspace)) {
                        let bind = inspector::port_bind(target, (port, udp));
                        menu(s, (port, udp), format!("rail-{port}-{udp}{bind}"), tx);
                    }
                }
            }
        }
        RailAction::Services {} => s.open_services(),
        RailAction::ToggleInspector {} => s.toggle_inspector(),
    }
}
