//! Service inventory, local forwards and navigation to URLs printed by a box.

use crate::app::{BoxRef, Msg, Presence, State};
use crate::client::{Operation, Request, Result, decode};
use crate::model::Sandbox;
use crate::port_forward::{Destination, Listener};
use rune::Tx;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use url::{Host, Url};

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
    pub report: ReportedPort,
    pub local: u16,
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
    pub rows: Vec<Service>,
    pub read_error: Option<String>,
    pub forward_error: Option<String>,
    dial_error: Option<String>,
    pub finding: bool,
    pub reading: bool,
    /// The services listing has answered for this identity.
    listed: bool,
    ports_read_at: Option<f64>,
    ports_reading: bool,
    ports_requested: bool,
    port_failures: u32,
    pub revision: u64,
    next_services: Option<f64>,
    bindings: Bindings,
    retained: HashMap<Identity, Bindings>,
    pending_link: Option<(Url, f64)>,
    open_link: Option<Url>,
    pub link_missing: Option<String>,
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

    pub fn take_open_link(&mut self) -> Option<Url> {
        self.open_link.take()
    }

    pub fn error(&self) -> Option<&str> {
        self.forward_error.as_deref().or(self.dial_error.as_deref())
    }

    /// Nothing to show yet: the listing hasn't answered, it failed with nothing to say, and there
    /// are no last-known rows. A relist (`relist_services_in`) keeps its rows on screen.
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
}

impl State {
    pub fn service_target(&self, slot: Slot) -> Option<&BoxRef> {
        match slot {
            Slot::Workspace => self.selection.selected(),
            Slot::Task => self.active_task().map(|pane| &pane.target),
        }
    }

    pub fn services_in(&self, slot: Slot) -> &Session {
        match slot {
            Slot::Workspace => &self.services,
            Slot::Task => &self.task_services,
        }
    }

    fn services_in_mut(&mut self, slot: Slot) -> &mut Session {
        match slot {
            Slot::Workspace => &mut self.services,
            Slot::Task => &mut self.task_services,
        }
    }

    fn service_identity(&self, slot: Slot) -> Option<Identity> {
        let target = self.service_target(slot)?;
        let h = self.host(&target.host)?;
        let b = h.find(&target.id)?;
        if !h.connection.is_connected() || h.project_id.is_none() {
            return None;
        }
        let live = b.has_running_runtime() && !self.is_pending(target);
        Some(Identity { target: target.clone(), generation: h.generation, live })
    }

    pub fn services_visible(&self) -> bool {
        self.inspector_shown() && self.prefs.inspector_section == "services"
    }

    fn services_visible_in(&self, slot: Slot) -> bool {
        match slot {
            // The new shell's pill bar counts ports even while the panel is tucked.
            Slot::Workspace => self.services_visible() || self.network_pane_visible() || self.panel_available(),
            Slot::Task => self.task_target(crate::app::task_rail::Tab::Services).is_some(),
        }
    }

    /// The listing is read while it's on screen, and while a desktop waits for its access key.
    fn services_wanted_in(&self, slot: Slot) -> bool {
        self.services_visible_in(slot) || self.desktops.wants_listing(slot)
    }

    pub fn services_wake(&self) -> Option<f64> {
        Slot::ALL
            .into_iter()
            .filter_map(|slot| {
                self.services_in(slot).next_wake(self.ports_wake_in(slot), self.services_wanted_in(slot))
            })
            .reduce(f64::min)
    }

    pub fn set_inspector_section(&mut self, section: &str) {
        self.prefs.inspector_section = section.into();
        self.prefs_changed();
    }

    pub fn refresh_services_in(&mut self, slot: Slot) {
        let live = self.service_identity(slot).is_some_and(|i| i.live);
        let now = self.now;
        let session = self.services_in_mut(slot);
        session.ports_requested = true;
        if !session.reading && live {
            session.next_services = Some(now);
        }
    }

    /// Reads the listing again and forgets its last answer until then, so the desktop's key (made
    /// at every boot) is this boot's.
    pub(crate) fn relist_services_in(&mut self, slot: Slot) {
        self.services_in_mut(slot).listed = false;
        self.refresh_services_in(slot);
    }

    pub fn open_services(&mut self) {
        self.show_inspector();
        self.set_inspector_section("services");
    }

    pub fn reconnect_ports(&mut self) {
        self.reconnect_ports_in(Slot::Workspace);
    }

    pub fn reconnect_ports_in(&mut self, slot: Slot) {
        let session = self.services_in_mut(slot);
        let retained = std::mem::take(&mut session.retained);
        *session = Session {
            epoch: session.epoch.wrapping_add(1),
            revision: session.revision.wrapping_add(1),
            ports_requested: true,
            retained,
            ..Session::default()
        };
        self.tick_services(self.now);
    }

    pub(crate) fn request_ports(&mut self) {
        self.services.ports_requested = true;
    }

    #[cfg(test)]
    pub(crate) fn ports_wake(&self) -> Option<f64> {
        self.ports_wake_in(Slot::Workspace)
    }

    fn ports_wake_in(&self, slot: Slot) -> Option<f64> {
        if slot == Slot::Task && !self.services_visible_in(slot) {
            return None;
        }
        let s = self.services_in(slot);
        if s.ports_reading || !s.identity.as_ref().is_some_and(|i| i.live) {
            return None;
        }
        if s.ports_requested {
            return Some(self.now);
        }
        let policy = self.prefs.discobox_refresh_policy;
        if policy.manual || policy.pause_details {
            return None;
        }
        let interval: f64 = match self.window.presence() {
            Presence::Focused => 2.0,
            Presence::Visible => 10.0,
            Presence::Hidden if s.ports().next().is_some() => 30.0,
            Presence::Hidden => return None,
        };
        let backoff = if s.port_failures == 0 { 0.0 } else { 2_f64.powi(s.port_failures as i32 + 1) };
        Some(s.ports_read_at.map_or(self.now, |at| at + interval.max(backoff)))
    }

    pub fn tick_services(&mut self, now: f64) -> bool {
        let identities = Slot::ALL.map(|slot| self.service_identity(slot));
        let (hosts, pending) = (&self.hosts, &self.boxes.pending());
        let still_running = |id: &Identity| {
            id.live
                && !pending.iter().any(|(b, _)| b == &id.target)
                && hosts.iter().any(|h| {
                    h.id == id.target.host
                        && h.generation == id.generation
                        && h.connection.is_connected()
                        && h.find(&id.target.id).is_some_and(Sandbox::has_running_runtime)
                })
        };
        let mut retained = std::mem::take(&mut self.services.retained);
        retained.retain(|id, _| still_running(id));
        let mut changed = false;

        // Park both old bindings before assigning either slot. A worker can move between them.
        for ((session, identity), slot) in
            [&mut self.services, &mut self.task_services].into_iter().zip(&identities).zip(Slot::ALL)
        {
            if &session.identity == identity {
                continue;
            }
            changed = true;
            let old_identity = session.identity.take();
            let same_box = old_identity
                .as_ref()
                .zip(identity.as_ref())
                .is_some_and(|(old, new)| old.target == new.target && old.generation == new.generation);
            let same_life = old_identity.as_ref().zip(identity.as_ref()).is_some_and(|(old, new)| old.live == new.live);
            if let Some(old) = old_identity.filter(still_running)
                && !session.bindings.forwards.is_empty()
            {
                retained.insert(old, std::mem::take(&mut session.bindings));
            }
            let carried = slot == Slot::Task && same_box;
            let rows = if carried { std::mem::take(&mut session.rows) } else { Vec::new() };
            *session = Session {
                // The rows stay on screen across a restart, but a listing from before it is not
                // this boot's: its desktop key is gone.
                listed: carried && session.listed && same_life,
                next_services: identity.as_ref().filter(|i| i.live).map(|_| now),
                revision: session.revision.wrapping_add(1),
                epoch: session.epoch.wrapping_add(1),
                identity: identity.clone(),
                rows,
                ports_requested: session.ports_requested,
                ..Session::default()
            };
        }
        for (slot, identity) in Slot::ALL.into_iter().zip(identities) {
            if let Some(bindings) = identity.as_ref().and_then(|id| retained.remove(id)) {
                self.services_in_mut(slot).bindings = bindings;
            }
            changed |= self.poll_services(slot, identity, now);
        }
        self.services.retained = retained;
        changed | self.finish_terminal_link(now)
    }

    fn poll_services(&mut self, slot: Slot, identity: Option<Identity>, now: f64) -> bool {
        let mut changed = false;
        let Some(identity) = identity else { return false };
        let read_ports = self.ports_wake_in(slot).is_some_and(|at| at <= now);
        let read_services = identity.live
            && self.services_wanted_in(slot)
            && self.services_in(slot).next_services.is_some_and(|at| at <= now);
        if !read_ports && !read_services {
            return changed;
        }
        let host = self.host(&identity.target.host).unwrap();
        let client = host.client.clone();
        let project = host.project_id.clone().unwrap();
        let sandbox = identity.target.id;
        let session = self.services_in_mut(slot);
        let epoch = session.epoch;
        if read_services {
            session.reading = true;
            session.next_services = None;
            session.revision = session.revision.wrapping_add(1);
        }
        if read_ports {
            session.ports_reading = true;
            session.ports_requested = false;
            if session.ports_read_at.is_none() && session.bindings.forwards.is_empty() {
                session.finding = true;
                session.revision = session.revision.wrapping_add(1);
                changed = true;
            }
            let (c, p, b) = (client.clone(), project.clone(), sandbox.clone());
            self.jobs.spawn(move || {
                let result = c
                    .perform(&Request::new(Operation::Sandbox).project(p).sandbox(b))
                    .and_then(|body| decode::<Sandbox>(Operation::Sandbox, &body))
                    .map(|b| if b.has_running_runtime() { ReportedPort::from_box(&b) } else { Vec::new() });
                Msg::Services { slot, epoch, update: Update::Ports(result) }
            });
        }
        if read_services {
            self.jobs.spawn(move || {
                let result = client
                    .perform(&Request::new(Operation::Services).project(project).sandbox(sandbox))
                    .and_then(|body| decode::<ServiceList>(Operation::Services, &body));
                Msg::Services { slot, epoch, update: Update::Services(result) }
            });
        }
        changed || read_services
    }

    pub fn apply_services(&mut self, slot: Slot, epoch: u64, update: Update, now: f64) -> bool {
        if let Update::DialFailed { identity, port, message } = update {
            // Bindings can outlive the pane that created them.
            let Some(current_slot) = Slot::ALL.into_iter().find(|&current_slot| {
                self.service_identity(current_slot).as_ref() == Some(&identity)
                    && self
                        .services_in(current_slot)
                        .bindings
                        .forwards
                        .get(&port)
                        .is_some_and(|forward| forward.binding == (slot, epoch))
            }) else {
                return false;
            };
            let session = self.services_in_mut(current_slot);
            if session.dial_error.as_ref() == Some(&message) {
                return false;
            }
            session.dial_error = Some(message);
            session.revision = session.revision.wrapping_add(1);
            return true;
        }
        let changed = self.update_services(slot, epoch, update, now);
        if changed {
            let session = self.services_in_mut(slot);
            session.revision = session.revision.wrapping_add(1);
        }
        changed
    }

    fn update_services(&mut self, slot: Slot, epoch: u64, update: Update, now: f64) -> bool {
        let current = self.service_identity(slot);
        let interval = self.details_interval(false);
        let session = self.services_in_mut(slot);
        if session.epoch != epoch || session.identity.is_none() || session.identity != current {
            return false;
        }
        match update {
            Update::Services(result) => {
                session.reading = false;
                session.next_services = interval.map(|interval| now + interval);
                match result {
                    Ok(list) => {
                        session.rows = list.services;
                        session.listed = true;
                        session.read_error = None;
                    }
                    Err(e) => {
                        if e.refused() {
                            session.next_services = interval.map(|_| now + 300.0);
                        }
                        session.read_error = Some(e.message);
                    }
                }
            }
            Update::Ports(result) => {
                let was_finding = std::mem::take(&mut session.finding);
                session.ports_reading = false;
                session.ports_read_at = Some(now);
                let was_available = session.is_available();
                let old_error = session.forward_error.take();
                let mut changed = was_finding;
                match result {
                    Ok(ports) => {
                        session.port_failures = 0;
                        changed |= session.dial_error.take().is_some();
                        session.bindings.available.store(true, Ordering::Relaxed);
                        let mut reports = BTreeMap::new();
                        for port in ports {
                            reports.entry(port.key()).or_insert(port);
                        }
                        if !session.ports().map(|f| &f.report).eq(reports.values()) {
                            let before: Vec<_> = session.ports().map(|f| (f.report.clone(), f.local)).collect();
                            self.sync_ports(slot, reports.into_values().collect());
                            changed |= !self
                                .services_in(slot)
                                .ports()
                                .map(|f| (&f.report, f.local))
                                .eq(before.iter().map(|(report, local)| (report, *local)));
                        }
                    }
                    Err(e) => {
                        // A refusal won't lift in seconds: straight to the longest wait.
                        session.port_failures = if e.refused() { 6 } else { (session.port_failures + 1).min(6) };
                        session.bindings.available.store(false, Ordering::Relaxed);
                        session.forward_error = Some(e.message);
                    }
                }
                return changed
                    || was_available != self.services_in(slot).is_available()
                    || old_error != self.services_in(slot).forward_error;
            }
            Update::DialFailed { .. } => unreachable!("handled before applying poll results"),
        }
        true
    }

    fn sync_ports(&mut self, slot: Slot, ports: Vec<ReportedPort>) {
        let identity = self.services_in(slot).identity.clone().unwrap();
        let host = self.host(&identity.target.host).unwrap();
        let demo = host.is_demo();
        let client = host.client.clone();
        let project = host.project_id.clone().unwrap();
        let sandbox = identity.target.id.clone();
        let publish = Arc::new(self.jobs.publisher());
        let session = self.services_in_mut(slot);
        let epoch = session.epoch;
        let mut previous = std::mem::take(&mut session.bindings.forwards);
        for port in ports {
            let key = port.key();
            if session.bindings.forwards.contains_key(&key) {
                continue;
            }
            if let Some(mut f) = previous.remove(&key).filter(|f| {
                f.report.dial_host() == port.dial_host()
                    && f.report.protocol() == port.protocol()
                    && f.report.is_desktop() == port.is_desktop()
            }) {
                f.report = port;
                session.bindings.forwards.insert(key, f);
                continue;
            }
            let binding = if demo {
                Ok((port.port, None))
            } else {
                let publish = publish.clone();
                let identity = identity.clone();
                let destination = Destination {
                    client: client.clone(),
                    project: project.clone(),
                    sandbox: sandbox.clone(),
                    port: port.clone(),
                    available: session.bindings.available.clone(),
                    on_error: Arc::new(move |message| {
                        publish(Msg::Services {
                            slot,
                            epoch,
                            update: Update::DialFailed { identity: identity.clone(), port: key, message },
                        })
                    }),
                };
                destination.listen().map(|(local, listener)| (local, Some(listener)))
            };
            match binding {
                Ok((local, listener)) => {
                    session
                        .bindings
                        .forwards
                        .insert(key, Forward { report: port, local, _listener: listener, binding: (slot, epoch) });
                }
                Err(e) => session.forward_error = Some(format!("Couldn’t forward box port {}: {e}", port.port)),
            }
        }
    }

    pub fn open_service_port(&mut self, key: (u16, bool), scheme: &str, tx: &mut Tx) {
        if let Some(target) = self.selection.selected().cloned() {
            self.open_service_port_in(Slot::Workspace, &target, key, scheme, tx);
        }
    }

    pub fn open_service_port_in(&self, slot: Slot, target: &BoxRef, key: (u16, bool), scheme: &str, tx: &mut Tx) {
        let session = self.services_in(slot);
        if self.is_demo() || !self.service_is_current(slot, target) || !session.is_available() {
            return;
        }
        if let Some(url) = session.bindings.forwards.get(&key).and_then(|f| f.url(scheme)) {
            let _ = tx.open_url(&url);
        }
    }

    pub fn service_is_current(&self, slot: Slot, target: &BoxRef) -> bool {
        let session = self.services_in(slot);
        session.is_for(&target.host, &target.id) && session.identity == self.service_identity(slot)
    }

    pub fn open_terminal_url(&mut self, address: &str, tx: &mut Tx) {
        let Ok(url) = Url::parse(address) else { return };
        if !matches!(url.scheme(), "http" | "https") {
            return;
        }
        self.services.pending_link = None;
        if self.services.identity != self.service_identity(Slot::Workspace) {
            return;
        }
        self.services.pending_link = Some((url, self.now + 10.0));
        if self.finish_terminal_link(self.now)
            && let Some(url) = self.services.take_open_link()
        {
            let _ = tx.open_url(url.as_str());
        }
    }

    fn finish_terminal_link(&mut self, now: f64) -> bool {
        let Some((url, deadline)) = self.services.pending_link.as_ref() else { return false };
        let rewritten = rewrite(url.clone(), self.services.ports().filter(|_| self.services.is_available()));
        if rewritten.is_none() && self.services.finding && now < *deadline {
            return false;
        }
        self.services.pending_link = None;
        match rewritten {
            Some(url) if !self.is_demo() => self.services.open_link = Some(url),
            Some(_) => {}
            None => self.services.link_missing = Some(self.services.error().unwrap_or(
                "Open Services to check the reported ports for this box. The original localhost address wasn’t opened because it could belong to another app on this computer."
            ).to_string()),
        }
        true
    }
}

fn rewrite<'a>(mut url: Url, mut forwards: impl Iterator<Item = &'a Forward>) -> Option<Url> {
    let is_local = match url.host() {
        Some(Host::Domain(host)) => host.trim_end_matches('.').eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Some(Host::Ipv6(ip)) => {
            ip.is_loopback() || ip.is_unspecified() || ip.to_ipv4_mapped().is_some_and(|ip| ip.is_loopback())
        }
        None => false,
    };
    if is_local {
        let local = forwards.find(|f| Some(f.report.port) == url.port_or_known_default() && !f.report.is_udp())?.local;
        url.set_host(Some("127.0.0.1")).ok()?;
        url.set_port(Some(local)).ok()?;
    }
    Some(url)
}

pub fn terminal_links(content: &str) -> impl Iterator<Item = (std::ops::Range<usize>, &str)> {
    let mut offset = 0;
    content.split_inclusive(char::is_whitespace).filter_map(move |word| {
        let base = offset;
        offset += word.len();
        let start = word.find("https://").into_iter().chain(word.find("http://")).min()?;
        let url = word[start..].trim_end_matches(|c: char| {
            c.is_whitespace() || matches!(c, '.' | ',' | ';' | '"' | '\'' | ')' | '>' | '}' | '`')
        });
        Url::parse(url).ok()?;
        Some((base + start..base + start + url.len(), url))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_port_poll_preserves_addresses_and_retry_reactivates_them() {
        use crate::app::Host;
        use crate::client::{ClientError, DemoClient};
        let host = Host::new("demo", "Demo", "demo://", true, Arc::new(DemoClient::new(false)));
        let mut state = State::new(vec![host], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..4 {
            state.tick(0.0);
        }
        state.select(BoxRef::new("demo", "demo-ui"));
        state.tick(0.0);
        state.tick(0.0);
        assert!(state.services.is_available());
        let before: Vec<_> = state.services.ports().map(Forward::address).collect();
        assert!(!before.is_empty());

        let epoch = state.services.epoch;
        state.services.dial_error = Some("earlier tunnel error".into());
        state.apply_services(Slot::Workspace, epoch, Update::Ports(Err(ClientError::new("temporary failure"))), 2.0);
        assert_eq!(state.services.error(), Some("temporary failure"));
        assert!(!state.services.is_available());
        assert_eq!(state.services.ports().map(Forward::address).collect::<Vec<_>>(), before);
        state.tick(6.0);
        state.tick(6.0);
        assert!(state.services.is_available());
        assert_eq!(state.services.error(), None);
        assert_eq!(state.services.ports().map(Forward::address).collect::<Vec<_>>(), before);

        state.select(BoxRef::new("demo", "demo-api"));
        state.tick(6.0);
        assert_eq!(state.services.ports().count(), 0);
        state.select(BoxRef::new("demo", "demo-ui"));
        state.tick(6.0);
        assert_eq!(state.services.ports().map(Forward::address).collect::<Vec<_>>(), before);
    }

    #[test]
    fn reconnect_with_no_selection_ignores_an_in_flight_ports_reply() {
        let mut state = State::new(vec![crate::hosts::demo()], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..4 {
            state.tick(0.0);
        }
        state.select(BoxRef::new("demo", "demo-ui"));
        state.tick(0.0);
        assert!(state.services.identity.is_some());
        let old_epoch = state.services.epoch;

        state.selection.deselect();
        state.reconnect_ports();
        assert_ne!(state.services.epoch, old_epoch);
        state.apply_services(Slot::Workspace, old_epoch, Update::Ports(Ok(Vec::new())), 1.0);
        assert!(state.services.identity.is_none());
        assert!(!state.services.is_available());
        assert!(state.ports_wake().is_none());
    }

    #[test]
    fn manual_refresh_queues_one_more_ports_read_while_a_read_is_in_flight() {
        for manual in [true, false] {
            let mut state = State::new(vec![crate::hosts::demo()], Default::default());
            state.jobs.set_inline(true);
            state.connect_all();
            for _ in 0..4 {
                state.tick(0.0);
            }
            state.select(BoxRef::new("demo", "demo-ui"));
            state.tick(0.0);
            state.tick(0.0);
            state.prefs.discobox_refresh_policy.manual = manual;
            state.prefs.discobox_refresh_policy.pause_details = !manual;

            state.request_ports();
            state.tick_services(0.0);
            let first = state.jobs.drain();
            assert!(state.services.ports_reading);
            state.refresh_services_in(Slot::Workspace);
            state.refresh_services_in(Slot::Workspace);
            assert_eq!(state.ports_wake(), None);
            for msg in first {
                state.apply(msg, 0.0);
            }
            assert_eq!(state.ports_wake(), Some(0.0));
            state.tick_services(0.0);
            let second = state.jobs.drain();
            let port_replies =
                second.iter().filter(|msg| matches!(msg, Msg::Services { update: Update::Ports(_), .. })).count();
            assert_eq!(port_replies, 1);
            for msg in second {
                state.apply(msg, 0.0);
            }
            assert_eq!(state.ports_wake(), None);
        }
    }

    #[test]
    fn ports_obey_policy_and_presence_and_only_publish_changes() {
        use crate::app::Host;
        use crate::client::{ClientError, DemoClient};
        let host = Host::new("demo", "Demo", "demo://", true, Arc::new(DemoClient::new(false)));
        let mut state = State::new(vec![host], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..4 {
            state.tick(0.0);
        }
        state.select(BoxRef::new("demo", "demo-ui"));
        state.tick(0.0);
        state.tick(0.0);
        let epoch = state.services.epoch;
        let ports: Vec<_> = state.services.ports().map(|p| p.report.clone()).collect();
        assert!(!ports.is_empty());
        assert_eq!(state.ports_wake(), Some(2.0));
        state.set_window_focus(false);
        assert_eq!(state.ports_wake(), Some(10.0));
        state.set_window_visible(false);
        assert_eq!(state.ports_wake(), Some(30.0));
        state.set_window_visible(true);
        state.set_window_focus(true);

        for manual in [false, true] {
            state.prefs.discobox_refresh_policy.manual = manual;
            state.prefs.discobox_refresh_policy.pause_details = !manual;
            assert_eq!(state.ports_wake(), None);
            state.request_ports();
            assert_eq!(state.ports_wake(), Some(state.now));
            state.services.ports_requested = false;
        }
        state.prefs.discobox_refresh_policy.manual = false;
        assert!(!state.apply(
            Msg::Services {
                slot: Slot::Workspace,
                epoch,
                update: Update::Ports(Ok(ports.into_iter().rev().collect()))
            },
            1.0
        ));
        let error = || Update::Ports(Err(ClientError::new("temporary failure")));
        assert!(state.apply_services(Slot::Workspace, epoch, error(), 2.0));
        assert_eq!(state.ports_wake(), Some(6.0));
        assert!(!state.apply_services(Slot::Workspace, epoch, error(), 6.0));
        assert_eq!(state.ports_wake(), Some(14.0));
        assert!(state.apply_services(Slot::Workspace, epoch, Update::Ports(Ok(vec![])), 14.0));
        assert_eq!(state.ports_wake(), Some(16.0));
        state.set_window_visible(false);
        assert_eq!(state.ports_wake(), None);
    }

    #[test]
    fn unresolved_localhost_link_waits_for_discovery_or_deadline() {
        let mut state = State::new(Vec::new(), Default::default());
        let url = Url::parse("http://localhost:8080").unwrap();
        state.services.pending_link = Some((url, 10.0));
        state.services.finding = true;
        assert!(!state.finish_terminal_link(9.9));
        assert!(state.services.link_missing.is_none());
        assert!(state.finish_terminal_link(10.0));
        assert!(state.services.link_missing.is_some());
        assert!(state.services.take_open_link().is_none());
    }

    #[test]
    fn the_listing_reports_the_desktops_access_key() {
        let decode = |json| serde_json::from_value::<ServiceList>(json).unwrap().services;
        let mut session = Session {
            rows: decode(serde_json::json!({"services": [
                {"id": "web", "name": "Web", "status": "running", "accessToken": "not-the-desktop"},
                {"id": "ai.discobox.desktop", "name": "Desktop", "status": "stopped", "accessToken": "k3y"},
            ]})),
            ..Session::default()
        };
        assert_eq!(session.desktop_access(), None, "a listing that hasn't answered has no key yet");
        session.listed = true;
        assert_eq!(session.desktop_access(), Some(Some("k3y")));
        // An agent from before the key reports none: the desktop opens without one.
        session.rows = decode(serde_json::json!({"services": [
            {"id": "ai.discobox.desktop", "name": "Desktop", "status": "stopped"},
        ]}));
        assert_eq!(session.desktop_access(), Some(None));
    }

    #[test]
    fn localhost_links_preserve_paths_and_require_a_tcp_forward() {
        let report: ReportedPort = serde_json::from_value(serde_json::json!({"port":5173,"protocol":"http"})).unwrap();
        let forward = Forward { report, local: 61909, _listener: None, binding: (Slot::Workspace, 0) };
        for host in ["localhost", "127.0.0.2", "[::1]", "0.0.0.0"] {
            let url = Url::parse(&format!("https://{host}:5173/a%2Fb?x=1#test")).unwrap();
            assert_eq!(
                rewrite(url, [&forward].into_iter()).unwrap().as_str(),
                "https://127.0.0.1:61909/a%2Fb?x=1#test"
            );
        }
        let unmapped = Url::parse("http://localhost:7000").unwrap();
        assert!(rewrite(unmapped, [&forward].into_iter()).is_none());
        let direct = Url::parse("https://example.com:5173").unwrap();
        assert_eq!(rewrite(direct.clone(), std::iter::empty()), Some(direct));
        let udp = Forward { report: ReportedPort { protocol: "udp".into(), ..forward.report }, ..forward };
        assert!(rewrite(Url::parse("http://localhost:5173").unwrap(), [&udp].into_iter()).is_none());
    }
}
