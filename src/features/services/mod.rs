//! Service inventory, local forwards and navigation to URLs printed by a box.

use crate::app::BoxRef;
use crate::client::Result;
use crate::cx::View;
use crate::model::Sandbox;
use crate::port_forward::Listener;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use url::Url;

mod link;
mod poll;
#[cfg(test)]
mod tests;

pub use link::terminal_links;

const DESKTOP: &str = "ai.discobox.desktop";

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReportedPort {
    pub port: u16,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    addresses: Vec<String>,
    pub service_id: Option<String>,
    pub service_name: Option<String>,
}

impl ReportedPort {
    pub fn is_udp(&self) -> bool {
        self.protocol == "udp"
    }

    pub fn is_desktop(&self) -> bool {
        self.service_id.as_deref() == Some(DESKTOP)
    }

    pub fn protocol(&self) -> &'static str {
        match self.protocol.as_str() {
            "http" => "http",
            "https" => "https",
            "udp" => "udp",
            _ => "tcp",
        }
    }

    pub fn dial_host(&self) -> &str {
        let addresses = &self.addresses;
        if self.is_udp() {
            if addresses.iter().any(|a| matches!(a.as_str(), "0.0.0.0" | "127.0.0.1")) {
                return "127.0.0.1";
            }
            if addresses.iter().any(|a| matches!(a.as_str(), "::" | "[::]" | "::1" | "[::1]")) {
                return "::1";
            }
        } else if addresses.iter().any(|a| {
            matches!(a.as_str(), "0.0.0.0" | "::" | "[::]" | "*" | "127.0.0.1" | "::1" | "[::1]" | "localhost")
        }) {
            return "localhost";
        }
        addresses.iter().find(|a| !a.is_empty()).map(String::as_str).unwrap_or(if self.is_udp() {
            "127.0.0.1"
        } else {
            "localhost"
        })
    }

    pub(crate) fn from_box(b: &Sandbox) -> Vec<Self> {
        b.runtime
            .agent_status
            .as_ref()
            .and_then(|status| status["ports"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|row| serde_json::from_value::<Self>(row.clone()).ok())
            .filter(|port| port.port > 0)
            .collect()
    }

    pub fn key(&self) -> (u16, bool) {
        (self.port, self.is_udp())
    }
}

#[derive(Deserialize)]
pub struct ServiceList {
    pub services: Vec<Service>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    pub id: String,
    pub name: String,
    pub status: String,
    pub description: Option<String>,
    pub problem: Option<String>,
    pub error: Option<String>,
    #[serde(default)]
    ports: Option<Vec<u16>>,
    #[serde(default)]
    declared_ports: Option<Vec<DeclaredPort>>,
    /// The key the box's desktop page asks for, reported on its own declaration only. A client
    /// puts it in the link as `?token=`; it is never shown or logged.
    #[serde(default)]
    access_token: Option<String>,
}

#[derive(Deserialize)]
struct DeclaredPort {
    port: u16,
    protocol: Option<String>,
}

impl Service {
    pub fn is_desktop(&self) -> bool {
        self.id == DESKTOP
    }

    pub fn missing_ports(&self, forwards: &Session) -> Vec<u16> {
        let declared: Vec<_> = if let Some(ports) = self.declared_ports.as_ref().filter(|p| !p.is_empty()) {
            ports.iter().map(|p| (p.port, p.protocol.as_deref().map(|proto| proto == "udp"))).collect()
        } else {
            self.ports.iter().flatten().map(|p| (*p, None)).collect()
        };
        declared
            .into_iter()
            .filter(|(port, udp)| {
                !forwards.ports().any(|f| f.report.port == *port && udp.is_none_or(|udp| udp == f.report.is_udp()))
            })
            .map(|(port, _)| port)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

pub struct Forward {
    pub(crate) report: ReportedPort,
    pub(crate) local: u16,
    _listener: Option<Listener>,
    binding: (Slot, u64),
}

impl Forward {
    pub fn url(&self, scheme: &str) -> Option<String> {
        (!self.report.is_udp() && matches!(scheme, "http" | "https"))
            .then(|| format!("{scheme}://127.0.0.1:{}", self.local))
    }

    pub fn address(&self) -> String {
        self.url(match self.report.protocol() {
            proto @ ("http" | "https") => proto,
            _ => "",
        })
        .unwrap_or_else(|| format!("127.0.0.1:{}", self.local))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Workspace,
    Task,
}

impl Slot {
    const ALL: [Self; 2] = [Self::Workspace, Self::Task];

    fn index(self) -> usize {
        self as usize
    }
}

#[derive(PartialEq, Eq, Hash, Clone)]
pub struct Identity {
    target: BoxRef,
    generation: u64,
    live: bool,
}

#[derive(Default)]
pub struct Session {
    identity: Option<Identity>,
    epoch: u64,
    rows: Vec<Service>,
    read_error: Option<String>,
    forward_error: Option<String>,
    dial_error: Option<String>,
    finding: bool,
    reading: bool,
    /// The services listing has answered for this identity.
    listed: bool,
    ports_read_at: Option<f64>,
    ports_reading: bool,
    ports_requested: bool,
    port_failures: u32,
    revision: u64,
    next_services: Option<f64>,
    bindings: Bindings,
    pending_link: Option<(Url, f64)>,
    open_link: Option<Url>,
    link_missing: Option<String>,
}

#[derive(Default)]
struct Bindings {
    forwards: BTreeMap<(u16, bool), Forward>,
    available: Arc<AtomicBool>,
}

pub enum Update {
    Ports(Result<Vec<ReportedPort>>),
    Services(Result<ServiceList>),
    DialFailed { identity: Identity, port: (u16, bool), message: String },
}

impl Session {
    pub fn ports(&self) -> impl Iterator<Item = &Forward> {
        self.bindings.forwards.values()
    }

    pub fn is_for(&self, host: &str, box_id: &str) -> bool {
        self.identity.as_ref().is_some_and(|i| i.target.host == host && i.target.id == box_id)
    }

    pub fn next_wake(&self, ports_wake: Option<f64>, services_visible: bool) -> Option<f64> {
        ports_wake
            .into_iter()
            .chain(self.next_services.filter(|_| services_visible))
            .chain(self.pending_link.as_ref().map(|(_, at)| *at))
            .reduce(f64::min)
    }

    pub fn rows(&self) -> &[Service] {
        &self.rows
    }

    pub fn read_error(&self) -> Option<&str> {
        self.read_error.as_deref()
    }

    /// The ports are being found for the first time.
    pub fn finding(&self) -> bool {
        self.finding
    }

    pub fn reading(&self) -> bool {
        self.reading
    }

    /// Changes whenever something a pane shows does.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn link_missing(&self) -> Option<&str> {
        self.link_missing.as_deref()
    }

    pub fn take_open_link(&mut self) -> Option<Url> {
        self.open_link.take()
    }

    pub fn error(&self) -> Option<&str> {
        self.forward_error.as_deref().or(self.dial_error.as_deref())
    }

    /// Nothing to show yet: the listing hasn't answered, it failed with nothing to say, and there
    /// are no last-known rows. A relist (`Services::relist`) keeps its rows on screen.
    pub fn awaiting_services(&self) -> bool {
        !self.listed && self.rows.is_empty() && self.read_error.is_none()
    }

    pub fn is_available(&self) -> bool {
        self.bindings.available.load(Ordering::Relaxed)
    }

    /// The desktop's access key, once the services listing has answered: `Some(None)` is a box
    /// whose agent reports none (it predates the key), and `None` means the listing hasn't answered,
    /// so no desktop link can be built yet.
    pub fn desktop_access(&self) -> Option<Option<&str>> {
        self.listed.then(|| {
            self.rows
                .iter()
                .find(|row| row.is_desktop())
                .and_then(|row| row.access_token.as_deref())
                .filter(|token| !token.is_empty())
        })
    }

    /// Tests: forget every forward, as if the box reported no ports.
    #[cfg(test)]
    pub(crate) fn clear_ports_for_test(&mut self) {
        self.bindings.forwards.clear();
    }

    /// Tests: a forward the box's fixture doesn't report, with no listener.
    #[cfg(test)]
    pub(crate) fn forward_for_test(&mut self, report: serde_json::Value) {
        let report: ReportedPort = serde_json::from_value(report).expect("a reported port");
        let forward = Forward { local: report.port, report, _listener: None, binding: (Slot::Workspace, self.epoch) };
        self.bindings.forwards.insert(forward.report.key(), forward);
    }

    #[cfg(test)]
    pub(crate) fn rows_for_test(&mut self) -> &mut Vec<Service> {
        &mut self.rows
    }

    #[cfg(test)]
    pub(crate) fn read_error_for_test(&mut self, error: Option<String>) {
        self.read_error = error;
    }

    #[cfg(test)]
    pub(crate) fn forward_error_for_test(&mut self, error: Option<String>) {
        self.forward_error = error;
    }

    #[cfg(test)]
    pub(crate) fn finding_for_test(&mut self, finding: bool) {
        self.finding = finding;
    }
}

/// What the rest of the window says about the two slots: where each points, what is on screen.
/// `State`'s glue builds it; this feature owns nothing of it.
#[derive(Default)]
pub struct Wiring {
    /// The box each slot points at.
    targets: [Option<BoxRef>; 2],
    /// Boxes with a start or stop under way.
    pending: Vec<BoxRef>,
    /// The slot's services are on screen (or counted by a visible pill bar).
    shown: [bool; 2],
    /// A desktop is waiting for the listing's access key.
    wants_key: [bool; 2],
    /// How often the listing is re-read; `None` while it should not be.
    interval: Option<f64>,
}

impl Wiring {
    /// What each slot is told by `of`: its box, whether its services are on screen, and whether a
    /// desktop waits for its key.
    pub fn new(pending: Vec<BoxRef>, interval: Option<f64>, of: impl Fn(Slot) -> (Option<BoxRef>, bool, bool)) -> Self {
        let [workspace, task] = Slot::ALL.map(of);
        Self {
            targets: [workspace.0, task.0],
            pending,
            shown: [workspace.1, task.1],
            wants_key: [workspace.2, task.2],
            interval,
        }
    }

    /// The listing is read while it is on screen, and while a desktop waits for its access key.
    fn wanted(&self, slot: Slot) -> bool {
        self.shown[slot.index()] || self.wants_key[slot.index()]
    }

    fn identity(&self, view: &View, slot: Slot) -> Option<Identity> {
        let target = self.targets[slot.index()].as_ref()?;
        let h = view.host(&target.host)?;
        let b = h.find(&target.id)?;
        if !h.connection().is_connected() || h.project_id().is_none() {
            return None;
        }
        let live = b.has_running_runtime() && !self.pending.contains(target);
        Some(Identity { target: target.clone(), generation: h.generation(), live })
    }
}

/// The two places a box's services are read: the workspace's selected box and the task rail's.
#[derive(Default)]
pub struct Services {
    workspace: Session,
    task: Session,
    /// Forwards of boxes that stopped being shown but are still running, kept to come back to.
    retained: HashMap<Identity, Bindings>,
}

impl Services {
    pub fn workspace(&self) -> &Session {
        &self.workspace
    }

    pub fn task(&self) -> &Session {
        &self.task
    }

    pub fn session(&self, slot: Slot) -> &Session {
        match slot {
            Slot::Workspace => &self.workspace,
            Slot::Task => &self.task,
        }
    }

    fn session_mut(&mut self, slot: Slot) -> &mut Session {
        match slot {
            Slot::Workspace => &mut self.workspace,
            Slot::Task => &mut self.task,
        }
    }

    #[cfg(test)]
    pub(crate) fn workspace_mut(&mut self) -> &mut Session {
        &mut self.workspace
    }

    #[cfg(test)]
    pub(crate) fn task_mut(&mut self) -> &mut Session {
        &mut self.task
    }

    pub fn request_ports(&mut self) {
        self.workspace.ports_requested = true;
    }

    pub fn dismiss_missing_link(&mut self) {
        self.workspace.link_missing = None;
    }

    pub fn take_open_link(&mut self) -> Option<Url> {
        self.workspace.take_open_link()
    }

    pub fn is_current(&self, view: &View, wiring: &Wiring, slot: Slot, target: &BoxRef) -> bool {
        let session = self.session(slot);
        session.is_for(&target.host, &target.id) && session.identity == wiring.identity(view, slot)
    }

    pub fn wake(&self, view: &View, wiring: &Wiring) -> Option<f64> {
        Slot::ALL
            .into_iter()
            .filter_map(|slot| self.session(slot).next_wake(self.ports_wake(view, wiring, slot), wiring.wanted(slot)))
            .reduce(f64::min)
    }

    /// Reads ports again, and the listing too if the box is running.
    pub fn refresh(&mut self, view: &View, wiring: &Wiring, slot: Slot) {
        let live = wiring.identity(view, slot).is_some_and(|i| i.live);
        let session = self.session_mut(slot);
        session.ports_requested = true;
        if !session.reading && live {
            session.next_services = Some(view.now);
        }
    }

    /// Reads the listing again and forgets its last answer until then, so the desktop's key (made
    /// at every boot) is this boot's.
    pub fn relist(&mut self, view: &View, wiring: &Wiring, slot: Slot) {
        self.session_mut(slot).listed = false;
        self.refresh(view, wiring, slot);
    }
}
