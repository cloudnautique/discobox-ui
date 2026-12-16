//! Reading a box's ports and listing, and keeping a local forward for each reported port.

use super::{Forward, Identity, ReportedPort, Services, Session, Slot, Update, Wiring};
use crate::app::{Msg, Presence};
use crate::cx::{Cx, View};
use crate::model::Sandbox;
use crate::port_forward::Destination;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

impl Services {
    pub(super) fn ports_wake(&self, view: &View, wiring: &Wiring, slot: Slot) -> Option<f64> {
        if slot == Slot::Task && !wiring.shown[slot.index()] {
            return None;
        }
        let s = self.session(slot);
        if s.ports_reading || !s.identity.as_ref().is_some_and(|i| i.live) {
            return None;
        }
        if s.ports_requested {
            return Some(view.now);
        }
        let policy = view.prefs.discobox_refresh_policy;
        if policy.manual || policy.pause_details {
            return None;
        }
        let interval: f64 = match view.presence {
            Presence::Focused => 2.0,
            Presence::Visible => 10.0,
            Presence::Hidden if s.ports().next().is_some() => 30.0,
            Presence::Hidden => return None,
        };
        let backoff = if s.port_failures == 0 { 0.0 } else { 2_f64.powi(s.port_failures as i32 + 1) };
        Some(s.ports_read_at.map_or(view.now, |at| at + interval.max(backoff)))
    }

    #[cfg(test)]
    pub(crate) fn workspace_ports_wake(&self, view: &View, wiring: &Wiring) -> Option<f64> {
        self.ports_wake(view, wiring, Slot::Workspace)
    }

    /// Starts over for a slot: its forwards are dropped and everything is read again.
    pub fn reconnect(&mut self, cx: &mut Cx, wiring: &Wiring, slot: Slot) {
        let session = self.session_mut(slot);
        *session = Session {
            epoch: session.epoch.wrapping_add(1),
            revision: session.revision.wrapping_add(1),
            ports_requested: true,
            ..Session::default()
        };
        self.tick(cx, wiring);
    }

    pub fn tick(&mut self, cx: &mut Cx, wiring: &Wiring) -> bool {
        let now = cx.now;
        let identities = {
            let view = cx.view();
            Slot::ALL.map(|slot| wiring.identity(&view, slot))
        };
        let still_running = |id: &Identity| {
            id.live
                && !wiring.pending.contains(&id.target)
                && cx.hosts().iter().any(|h| {
                    h.id() == id.target.host
                        && h.generation() == id.generation
                        && h.connection().is_connected()
                        && h.find(&id.target.id).is_some_and(Sandbox::has_running_runtime)
                })
        };
        let mut retained = std::mem::take(&mut self.retained);
        retained.retain(|id, _| still_running(id));
        let mut changed = false;

        // Park both old bindings before assigning either slot. A worker can move between them.
        for ((session, identity), slot) in
            [&mut self.workspace, &mut self.task].into_iter().zip(&identities).zip(Slot::ALL)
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
                self.session_mut(slot).bindings = bindings;
            }
            changed |= self.poll(cx, wiring, slot, identity);
        }
        self.retained = retained;
        changed | self.finish_terminal_link(cx.hosts().iter().any(crate::app::Host::is_demo), now)
    }

    fn poll(&mut self, cx: &mut Cx, wiring: &Wiring, slot: Slot, identity: Option<Identity>) -> bool {
        let mut changed = false;
        let Some(identity) = identity else { return false };
        let now = cx.now;
        let read_ports = self.ports_wake(&cx.view(), wiring, slot).is_some_and(|at| at <= now);
        let read_services =
            identity.live && wiring.wanted(slot) && self.session(slot).next_services.is_some_and(|at| at <= now);
        if !read_ports && !read_services {
            return changed;
        }
        let host = cx.host(&identity.target.host).unwrap();
        let client = host.transport().clone();
        let project = host.project_id().map(str::to_owned).unwrap();
        let sandbox = identity.target.id;
        let session = self.session_mut(slot);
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
            cx.spawn(move || {
                let result = crate::api::Api::new(c, p)
                    .sandbox(&b)
                    .map_err(crate::client::ClientError::from)
                    .map(|b| if b.has_running_runtime() { ReportedPort::from_box(&b) } else { Vec::new() });
                Msg::Services { slot, epoch, update: Update::Ports(result) }
            });
        }
        if read_services {
            cx.spawn(move || {
                let result =
                    crate::api::Api::new(client, project).services(&sandbox).map_err(crate::client::ClientError::from);
                Msg::Services { slot, epoch, update: Update::Services(result) }
            });
        }
        changed || read_services
    }

    pub fn apply(&mut self, cx: &mut Cx, wiring: &Wiring, slot: Slot, epoch: u64, update: Update, now: f64) -> bool {
        if let Update::DialFailed { identity, port, message } = update {
            // Bindings can outlive the pane that created them.
            let view = cx.view();
            let Some(current_slot) = Slot::ALL.into_iter().find(|&current_slot| {
                wiring.identity(&view, current_slot).as_ref() == Some(&identity)
                    && self
                        .session(current_slot)
                        .bindings
                        .forwards
                        .get(&port)
                        .is_some_and(|forward| forward.binding == (slot, epoch))
            }) else {
                return false;
            };
            let session = self.session_mut(current_slot);
            if session.dial_error.as_ref() == Some(&message) {
                return false;
            }
            session.dial_error = Some(message);
            session.revision = session.revision.wrapping_add(1);
            return true;
        }
        let changed = self.update(cx, wiring, slot, epoch, update, now);
        if changed {
            let session = self.session_mut(slot);
            session.revision = session.revision.wrapping_add(1);
        }
        changed
    }

    fn update(&mut self, cx: &mut Cx, wiring: &Wiring, slot: Slot, epoch: u64, update: Update, now: f64) -> bool {
        let current = wiring.identity(&cx.view(), slot);
        let interval = wiring.interval;
        let session = self.session_mut(slot);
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
                            self.sync_ports(cx, slot, reports.into_values().collect());
                            changed |= !self
                                .session(slot)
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
                    || was_available != self.session(slot).is_available()
                    || old_error != self.session(slot).forward_error;
            }
            Update::DialFailed { .. } => unreachable!("handled before applying poll results"),
        }
        true
    }

    fn sync_ports(&mut self, cx: &mut Cx, slot: Slot, ports: Vec<ReportedPort>) {
        let identity = self.session(slot).identity.clone().unwrap();
        let host = cx.host(&identity.target.host).unwrap();
        let demo = host.is_demo();
        let client = host.transport().clone();
        let project = host.project_id().map(str::to_owned).unwrap();
        let sandbox = identity.target.id.clone();
        let publish = Arc::new(cx.publisher());
        let session = self.session_mut(slot);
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
                Err(e) => session.forward_error = Some(format!("Couldn’t forward task port {}: {e}", port.port)),
            }
        }
    }
}
