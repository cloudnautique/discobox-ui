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

    fn from_box(b: Sandbox) -> Vec<Self> {
        if !b.has_running_runtime() {
            return Vec::new();
        }
        b.runtime
            .agent_status
            .and_then(|mut status| status.get_mut("ports").map(serde_json::Value::take))
            .and_then(|ports| match ports {
                serde_json::Value::Array(rows) => Some(
                    rows.into_iter()
                        .filter_map(|row| serde_json::from_value::<Self>(row).ok())
                        .filter(|p| p.port > 0)
                        .collect(),
                ),
                _ => None,
            })
            .unwrap_or_default()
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
    bound_epoch: u64,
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

    pub fn is_available(&self) -> bool {
        self.bindings.available.load(Ordering::Relaxed)
    }

    /// Tests: forget every forward, as if the box reported no ports.
    #[cfg(test)]
    pub(crate) fn clear_ports_for_test(&mut self) {
        self.bindings.forwards.clear();
    }
}

impl State {
    fn service_identity(&self) -> Option<Identity> {
        let (h, b) = self.selected_box()?;
        if !h.connection.is_connected() || h.project_id.is_none() {
            return None;
        }
        let target = BoxRef::new(&h.id, &b.id);
        let live = b.has_running_runtime() && !self.is_pending(&target);
        Some(Identity { target, generation: h.generation, live })
    }

    pub fn services_visible(&self) -> bool {
        self.prefs.inspector_open && self.prefs.inspector_section == "services"
    }

    pub fn set_inspector_section(&mut self, section: &str) {
        self.prefs.inspector_section = section.into();
        self.prefs_changed();
    }

    pub fn refresh_services(&mut self) {
        self.request_ports();
        if !self.services.reading && self.service_identity().is_some_and(|i| i.live) {
            self.services.next_services = Some(self.now);
        }
    }

    pub fn open_services(&mut self) {
        self.prefs.inspector_open = true;
        self.set_inspector_section("services");
    }

    pub fn reconnect_ports(&mut self) {
        self.services = Session {
            epoch: self.services.epoch.wrapping_add(1),
            revision: self.services.revision.wrapping_add(1),
            retained: std::mem::take(&mut self.services.retained),
            ..Session::default()
        };
        self.tick_services(self.now);
        // Reconnecting may already have started a fresh read.
        if !self.services.ports_reading {
            self.request_ports();
        }
    }

    pub(crate) fn request_ports(&mut self) {
        self.services.ports_requested = true;
    }

    pub(crate) fn ports_wake(&self) -> Option<f64> {
        let s = &self.services;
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
        let interval: f64 = match self.presence {
            Presence::Focused => 2.0,
            Presence::Visible => 10.0,
            Presence::Hidden if s.ports().next().is_some() => 30.0,
            Presence::Hidden => return None,
        };
        let backoff = if s.port_failures == 0 { 0.0 } else { 2_f64.powi(s.port_failures as i32 + 1) };
        Some(s.ports_read_at.map_or(self.now, |at| at + interval.max(backoff)))
    }

    pub fn tick_services(&mut self, now: f64) -> bool {
        let identity = self.service_identity();
        let mut changed = self.services.identity != identity;
        let (hosts, pending) = (&self.hosts, &self.pending_actions);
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
        self.services.retained.retain(|id, _| still_running(id));
        if changed {
            let live = identity.as_ref().is_some_and(|i| i.live);
            let mut retained = std::mem::take(&mut self.services.retained);
            if let Some(old) = self.services.identity.take().filter(still_running)
                && !self.services.bindings.forwards.is_empty()
            {
                retained.insert(old, std::mem::take(&mut self.services.bindings));
            }
            let bindings = identity.as_ref().and_then(|id| retained.remove(id)).unwrap_or_default();
            self.services = Session {
                next_services: live.then_some(now),
                revision: self.services.revision.wrapping_add(1),
                epoch: self.services.epoch.wrapping_add(1),
                identity: identity.clone(),
                bindings,
                retained,
                ..Session::default()
            };
        }
        changed |= self.finish_terminal_link(now);
        let Some(identity) = identity else { return changed };
        let read_ports = self.ports_wake().is_some_and(|at| at <= now);
        let read_services =
            identity.live && self.services_visible() && self.services.next_services.is_some_and(|at| at <= now);
        if !read_ports && !read_services {
            return changed;
        }
        let host = self.host(&identity.target.host).unwrap();
        let client = host.client.clone();
        let project = host.project_id.clone().unwrap();
        let sandbox = identity.target.id;
        let epoch = self.services.epoch;
        if read_ports {
            self.services.ports_reading = true;
            self.services.ports_requested = false;
            if self.services.ports_read_at.is_none() && self.services.bindings.forwards.is_empty() {
                self.services.finding = true;
                self.services.revision = self.services.revision.wrapping_add(1);
                changed = true;
            }
            let (c, p, b) = (client.clone(), project.clone(), sandbox.clone());
            self.jobs.spawn(move || {
                let result = c
                    .perform(&Request::new(Operation::Sandbox).project(p).sandbox(b))
                    .and_then(|body| decode::<Sandbox>(Operation::Sandbox, &body))
                    .map(|b| if b.has_running_runtime() { ReportedPort::from_box(b) } else { Vec::new() });
                Msg::Services { epoch, update: Update::Ports(result) }
            });
        }
        if read_services {
            self.services.reading = true;
            self.services.next_services = None;
            self.jobs.spawn(move || {
                let result = client
                    .perform(&Request::new(Operation::Services).project(project).sandbox(sandbox))
                    .and_then(|body| decode::<ServiceList>(Operation::Services, &body));
                Msg::Services { epoch, update: Update::Services(result) }
            });
            self.services.revision = self.services.revision.wrapping_add(1);
        }
        changed || read_services
    }

    pub fn apply_services(&mut self, epoch: u64, update: Update, now: f64) -> bool {
        let changed = self.update_services(epoch, update, now);
        if changed {
            self.services.revision = self.services.revision.wrapping_add(1);
        }
        changed
    }

    fn update_services(&mut self, epoch: u64, update: Update, now: f64) -> bool {
        if let Update::DialFailed { identity, port, message } = update {
            if Some(identity) == self.service_identity()
                && self.services.bindings.forwards.get(&port).is_some_and(|f| f.bound_epoch == epoch)
            {
                if self.services.dial_error.as_ref() == Some(&message) {
                    return false;
                }
                self.services.dial_error = Some(message);
                return true;
            }
            return false;
        }
        if self.services.epoch != epoch
            || self.services.identity.is_none()
            || self.services.identity != self.service_identity()
        {
            return false;
        }
        match update {
            Update::Services(result) => {
                self.services.reading = false;
                let interval = self.details_interval(false);
                self.services.next_services = interval.map(|interval| now + interval);
                match result {
                    Ok(list) => {
                        self.services.rows = list.services;
                        self.services.read_error = None;
                    }
                    Err(e) => self.services.read_error = Some(e.message),
                }
            }
            Update::Ports(result) => {
                let was_finding = std::mem::take(&mut self.services.finding);
                self.services.ports_reading = false;
                self.services.ports_read_at = Some(now);
                let was_available = self.services.is_available();
                let old_error = self.services.forward_error.take();
                let mut changed = was_finding;
                match result {
                    Ok(ports) => {
                        self.services.port_failures = 0;
                        changed |= self.services.dial_error.take().is_some();
                        self.services.bindings.available.store(true, Ordering::Relaxed);
                        let mut reports = BTreeMap::new();
                        for port in ports {
                            reports.entry(port.key()).or_insert(port);
                        }
                        if !self.services.ports().map(|f| &f.report).eq(reports.values()) {
                            let before: Vec<_> = self.services.ports().map(|f| (f.report.clone(), f.local)).collect();
                            self.sync_ports(reports.into_values().collect());
                            changed |= !self
                                .services
                                .ports()
                                .map(|f| (&f.report, f.local))
                                .eq(before.iter().map(|(report, local)| (report, *local)));
                        }
                    }
                    Err(e) => {
                        self.services.port_failures = (self.services.port_failures + 1).min(6);
                        self.services.bindings.available.store(false, Ordering::Relaxed);
                        self.services.forward_error = Some(e.message);
                    }
                }
                return changed
                    || was_available != self.services.is_available()
                    || old_error != self.services.forward_error;
            }
            Update::DialFailed { .. } => unreachable!("handled before applying poll results"),
        }
        true
    }

    fn sync_ports(&mut self, ports: Vec<ReportedPort>) {
        let identity = self.services.identity.clone().unwrap();
        let host = self.host(&identity.target.host).unwrap();
        let demo = host.is_demo();
        let client = host.client.clone();
        let project = host.project_id.clone().unwrap();
        let sandbox = identity.target.id.clone();
        let epoch = self.services.epoch;
        let publish = Arc::new(self.jobs.publisher());
        let mut previous = std::mem::take(&mut self.services.bindings.forwards);
        for port in ports {
            let key = port.key();
            if self.services.bindings.forwards.contains_key(&key) {
                continue;
            }
            if let Some(mut f) = previous.remove(&key).filter(|f| {
                f.report.dial_host() == port.dial_host()
                    && f.report.protocol() == port.protocol()
                    && f.report.is_desktop() == port.is_desktop()
            }) {
                f.report = port;
                self.services.bindings.forwards.insert(key, f);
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
                    available: self.services.bindings.available.clone(),
                    on_error: Arc::new(move |message| {
                        publish(Msg::Services {
                            epoch,
                            update: Update::DialFailed { identity: identity.clone(), port: key, message },
                        })
                    }),
                };
                destination.listen().map(|(local, listener)| (local, Some(listener)))
            };
            match binding {
                Ok((local, listener)) => {
                    self.services
                        .bindings
                        .forwards
                        .insert(key, Forward { report: port, local, _listener: listener, bound_epoch: epoch });
                }
                Err(e) => self.services.forward_error = Some(format!("Couldn’t forward box port {}: {e}", port.port)),
            }
        }
    }

    pub fn open_service_port(&mut self, key: (u16, bool), scheme: &str, tx: &mut Tx) {
        if self.is_demo() || self.services.identity != self.service_identity() || !self.services.is_available() {
            return;
        }
        if let Some(url) = self.services.bindings.forwards.get(&key).and_then(|f| f.url(scheme)) {
            let _ = tx.open_url(&url);
        }
    }

    pub fn open_terminal_url(&mut self, address: &str, tx: &mut Tx) {
        let Ok(url) = Url::parse(address) else { return };
        if !matches!(url.scheme(), "http" | "https") {
            return;
        }
        self.services.pending_link = None;
        if self.services.identity != self.service_identity() {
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
        state.apply_services(epoch, Update::Ports(Err(ClientError::new("temporary failure"))), 2.0);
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

        state.selected = None;
        state.reconnect_ports();
        assert_ne!(state.services.epoch, old_epoch);
        state.apply_services(old_epoch, Update::Ports(Ok(Vec::new())), 1.0);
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
            state.refresh_services();
            state.refresh_services();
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
        assert!(
            !state.apply(Msg::Services { epoch, update: Update::Ports(Ok(ports.into_iter().rev().collect())) }, 1.0)
        );
        let error = || Update::Ports(Err(ClientError::new("temporary failure")));
        assert!(state.apply_services(epoch, error(), 2.0));
        assert_eq!(state.ports_wake(), Some(6.0));
        assert!(!state.apply_services(epoch, error(), 6.0));
        assert_eq!(state.ports_wake(), Some(14.0));
        assert!(state.apply_services(epoch, Update::Ports(Ok(vec![])), 14.0));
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
    fn localhost_links_preserve_paths_and_require_a_tcp_forward() {
        let report: ReportedPort = serde_json::from_value(serde_json::json!({"port":5173,"protocol":"http"})).unwrap();
        let forward = Forward { report, local: 61909, _listener: None, bound_epoch: 0 };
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
