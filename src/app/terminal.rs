use super::task_rail::{Surface, Tab};
use super::{BoxRef, Host, Presence, State};
use crate::client::SharedClient;
use crate::client::attach::{Event, Session, Status, Target};
use crate::model::Exec;
use crate::terminal::{Size, Terminal};
use std::sync::Arc;

pub(super) const HIDDEN_SESSION_LIMIT: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Workspace,
    Task,
}

impl Slot {
    const ALL: [Self; 2] = [Self::Workspace, Self::Task];
}

#[derive(Clone, PartialEq, Eq)]
pub struct Scope {
    target: BoxRef,
    exec: String,
    generation: u64,
    project: Option<String>,
}

pub(super) struct Pane {
    scope: Scope,
    client: SharedClient,
    term: Terminal,
    measured: Option<Size>,
    live: Option<Live>,
}

struct Live {
    session: Option<Session>,
    _task: Option<crate::jobs::Task>,
    status: Status,
    previous: Option<String>,
}

impl State {
    fn running_terminal(&self, slot: Slot) -> Option<(&Host, &BoxRef, &Exec)> {
        if self.files_cover_terminal() {
            return None;
        }
        let (target, exec) = match slot {
            Slot::Workspace => {
                let details = self.details.current().filter(|d| {
                    Some(&d.target) == self.selection.selected() && Some(&d.target) == self.selection.live()
                })?;
                (&details.target, details.shown()?)
            }
            Slot::Task => {
                let Surface::Task(pane) = &self.task_rail.surface else { return None };
                if !self.task_rail_visible()
                    || pane.tab != Tab::Terminal
                    || Some(&pane.target) == self.selection.selected()
                {
                    return None;
                }
                let exec = &pane.terminal.as_ref()?.as_ref().ok()?.exec;
                if !exec.is_harness() {
                    return None;
                }
                (&pane.target, exec.as_ref())
            }
        };
        let host = self.host(&target.host)?;
        let sandbox = host.find(&target.id)?;
        (sandbox.has_running_runtime()
            && !self.is_pending(target)
            && exec.id != "primary"
            && exec.tty
            && exec.is_running())
        .then_some((host, target, exec))
    }

    pub(super) fn has_live_terminal(&self) -> bool {
        self.current_pane(Slot::Workspace).is_some_and(|pane| pane.live.is_some())
    }

    fn pane_slot(&self, slot: Slot) -> &Option<Pane> {
        match slot {
            Slot::Workspace => &self.terminal,
            Slot::Task => &self.task_terminal,
        }
    }

    fn pane_slot_mut(&mut self, slot: Slot) -> &mut Option<Pane> {
        match slot {
            Slot::Workspace => &mut self.terminal,
            Slot::Task => &mut self.task_terminal,
        }
    }

    pub(super) fn sync_terminal(&mut self) -> bool {
        let visible = self.window.presence() != Presence::Hidden;
        let hosts = &self.hosts;
        self.terminal_cache.retain_mut(|pane| pane.rebind(hosts));
        let mut changed = false;

        // Retire both old panes before taking anything from the cache. A box can move
        // between the task pane and the workspace while keeping its logical session.
        let measurements = Slot::ALL.map(|slot| {
            let scope = self.terminal_scope_in(slot);
            let mut pane = self.pane_slot_mut(slot).take()?;
            let measured = pane.measured;
            if pane.rebind(&self.hosts) {
                if scope.as_ref() == Some(&pane.scope) || self.pending_terminal_target(slot) == Some(&pane.scope.target)
                {
                    pane.set_visible(visible && scope.is_some());
                    *self.pane_slot_mut(slot) = Some(pane);
                    return measured;
                }
                let ended = self
                    .details
                    .current()
                    .filter(|d| d.target == pane.scope.target && d.loaded)
                    .is_some_and(|d| !d.execs.iter().any(|e| e.id == pane.scope.exec && e.is_running()));
                // Task sessions keep workers awake only while their terminal is open.
                // A direct move into the workspace can reuse the same session.
                let moved_to_workspace = slot == Slot::Task
                    && (self.terminal_scope().as_ref() == Some(&pane.scope)
                        || self.pending_terminal_target(Slot::Workspace) == Some(&pane.scope.target));
                if pane.live.is_some() && !ended && (slot == Slot::Workspace || moved_to_workspace) {
                    pane.set_visible(false);
                    self.terminal_cache.push(pane);
                }
            }
            if self.previous_terminal_open == Some(slot) {
                self.previous_terminal_open = None;
            }
            changed = true;
            measured
        });

        for (slot, measured) in Slot::ALL.into_iter().zip(measurements) {
            if self.pane_slot(slot).is_some() {
                continue;
            }
            let scope = self.terminal_scope_in(slot);
            // Reserve a cached session for the incoming pane while its exec list loads.
            // A worker only becomes visible after the exec identity is confirmed.
            let pending = self.pending_terminal_target(slot);
            let cached = self
                .terminal_cache
                .iter()
                .rposition(|pane| scope.as_ref() == Some(&pane.scope) || pending == Some(&pane.scope.target));
            let pane = if let Some(index) = cached {
                let mut pane = self.terminal_cache.remove(index);
                pane.set_visible(visible && scope.is_some());
                if scope.is_some()
                    && let Some(size) = measured
                {
                    pane.resize_session(size);
                }
                Some(pane)
            } else {
                scope.and_then(|scope| self.make_terminal(slot, scope, measured))
            };
            changed |= pane.is_some();
            *self.pane_slot_mut(slot) = pane;
        }
        let excess = self.terminal_cache.len().saturating_sub(HIDDEN_SESSION_LIMIT);
        drop(self.terminal_cache.drain(..excess));
        changed
    }

    fn pending_terminal_target(&self, slot: Slot) -> Option<&BoxRef> {
        if self.files_cover_terminal() {
            return None;
        }
        match slot {
            Slot::Workspace => self.selection.selected().filter(|target| {
                Some(*target) == self.selection.live()
                    && self.details.current().is_none_or(|d| &d.target != *target || !d.loaded && d.error.is_none())
            }),
            Slot::Task => match &self.task_rail.surface {
                Surface::Task(pane)
                    if self.task_rail_visible()
                        && pane.running
                        && Some(&pane.target) != self.selection.selected()
                        && pane.tab == Tab::Terminal
                        && pane.terminal.is_none() =>
                {
                    Some(&pane.target)
                }
                _ => None,
            },
        }
    }

    fn make_terminal(&self, slot: Slot, scope: Scope, measured: Option<Size>) -> Option<Pane> {
        let (host, _, exec) = self.running_terminal(slot)?;
        let client = host.client.clone();
        let size = measured.unwrap_or(Size::DEFAULT);
        if host.is_demo() {
            return Some(Pane { scope, client, term: Terminal::demo(size, exec.is_harness()), measured, live: None });
        }
        if !self.live_terminals
            || self.window.presence() == Presence::Hidden
            || !host.connection.is_connected()
            || client.terminal_transport().is_none()
        {
            crate::diag::log_changed(
                &format!("attach.refused.{}", scope.exec),
                "attach",
                format!(
                    "{}/{} no attach: live_terminals={} hidden={} connected={} transport={}",
                    scope.target.id,
                    scope.exec,
                    self.live_terminals,
                    self.window.presence() == Presence::Hidden,
                    host.connection.is_connected(),
                    client.terminal_transport().is_some()
                ),
            );
            return None;
        }
        crate::diag::log(
            "attach",
            format!(
                "{}/{} attach requested on page {:?}, measured {:?}",
                scope.target.id,
                scope.exec,
                self.shell.page(),
                measured.map(|m| (m.cols, m.rows))
            ),
        );
        let target = Target::new(scope.project.as_deref()?, &scope.target.id, &scope.exec);
        let (session, task, status) = match target {
            Ok(target) => {
                let geometry = measured.map(|size| (size.cols, size.rows));
                let (session, worker) = Session::new(client.clone(), target, geometry, true, self.jobs.stream_waker());
                let task = self.jobs.spawn_task(worker);
                (Some(session), task, Status::Connecting)
            }
            Err(error) => (None, None, Status::Disconnected(error.message)),
        };
        let term = Terminal::live(size, session.as_ref().map(Session::input));
        Some(Pane { scope, client, term, measured, live: Some(Live { session, _task: task, status, previous: None }) })
    }

    fn current_pane(&self, slot: Slot) -> Option<&Pane> {
        let pane = self.pane_slot(slot).as_ref()?;
        let Some((host, target, exec)) = self.running_terminal(slot) else {
            crate::diag::log_changed(
                "pane.hidden",
                "attach",
                format!(
                    "{}/{} pane exists but is not shown: no running terminal for the slot (selected={} live_selection={} details_shown={:?})",
                    pane.scope.target.id,
                    pane.scope.exec,
                    self.selection.selected() == Some(&pane.scope.target),
                    self.selection.live() == Some(&pane.scope.target),
                    self.details.current().and_then(|d| d.shown()).map(|e| (e.id.clone(), e.tty, e.is_running()))
                ),
            );
            return None;
        };
        let matches = &pane.scope.target == target
            && pane.scope.exec == exec.id
            && pane.scope.generation == host.generation
            && pane.scope.project == host.project_id;
        if !matches {
            crate::diag::log_changed(
                "pane.hidden",
                "attach",
                format!(
                    "{}/{} pane exists but is not shown: scope differs (target={} exec={} generation={} project={})",
                    pane.scope.target.id,
                    pane.scope.exec,
                    &pane.scope.target == target,
                    pane.scope.exec == exec.id,
                    pane.scope.generation == host.generation,
                    pane.scope.project == host.project_id
                ),
            );
        }
        matches.then_some(pane)
    }

    pub fn terminal(&self) -> Option<&Terminal> {
        self.terminal_in(Slot::Workspace)
    }

    pub fn terminal_in(&self, slot: Slot) -> Option<&Terminal> {
        self.current_pane(slot).map(|pane| &pane.term)
    }

    pub fn terminal_scope(&self) -> Option<Scope> {
        self.terminal_scope_in(Slot::Workspace)
    }

    pub fn terminal_scope_in(&self, slot: Slot) -> Option<Scope> {
        let (host, target, exec) = self.running_terminal(slot)?;
        Some(Scope {
            target: target.clone(),
            exec: exec.id.clone(),
            generation: host.generation,
            project: host.project_id.clone(),
        })
    }

    pub fn terminal_mut(&mut self) -> Option<&mut Terminal> {
        self.terminal_mut_in(Slot::Workspace)
    }

    pub fn terminal_mut_in(&mut self, slot: Slot) -> Option<&mut Terminal> {
        self.current_pane(slot)?;
        self.pane_slot_mut(slot).as_mut().map(|pane| &mut pane.term)
    }

    pub fn resize_terminal(&mut self, slot: Slot, size: Size) {
        if self.current_pane(slot).is_some()
            && let Some(pane) = self.pane_slot_mut(slot)
        {
            pane.resize_session(size);
        }
    }

    pub fn terminal_status(&self, slot: Slot) -> Option<&Status> {
        self.current_pane(slot)?.live.as_ref().map(|live| &live.status)
    }

    pub fn previous_terminal(&self, slot: Slot) -> Option<&str> {
        self.current_pane(slot)?.live.as_ref()?.previous.as_deref()
    }

    pub fn reconnect_terminal(&mut self, slot: Slot) {
        if let Some(session) = self.current_pane(slot).and_then(Pane::session) {
            session.reconnect();
        }
    }

    pub(super) fn terminal_next_wake(&self) -> Option<f64> {
        self.terminal
            .iter()
            .chain(&self.task_terminal)
            .chain(&self.terminal_cache)
            .any(|pane| pane.session().is_some_and(|session| !session.events.is_empty()))
            .then_some(self.now + 0.001)
    }

    pub(super) fn drain_terminal(&mut self) -> bool {
        let mut messages = Vec::new();
        // Bound work on the UI thread when one or more sessions are producing a lot of output.
        for (panes, limit) in [
            (self.terminal.as_mut_slice(), 16),
            (self.task_terminal.as_mut_slice(), 16),
            (&mut self.terminal_cache[..], 4),
        ] {
            for pane in panes {
                let Some(session) = pane.live.as_mut().and_then(|live| live.session.as_mut()) else { continue };
                for _ in 0..limit {
                    let Ok(event) = session.events.try_recv() else { break };
                    messages.push((pane.scope.clone(), event));
                }
            }
        }
        let mut changed = false;
        for (scope, event) in messages {
            changed |= self.apply_terminal(&scope, event);
        }
        changed
    }

    pub(super) fn apply_terminal(&mut self, scope: &Scope, event: Event) -> bool {
        if !self.host(&scope.target.host).is_some_and(|host| host.generation == scope.generation) {
            return false;
        }
        let visible = self.window.presence() != Presence::Hidden
            && Slot::ALL.into_iter().any(|slot| self.current_pane(slot).is_some_and(|pane| pane.scope == *scope));
        let Some(pane) = self
            .terminal
            .iter_mut()
            .chain(&mut self.task_terminal)
            .chain(&mut self.terminal_cache)
            .find(|pane| pane.scope == *scope)
        else {
            return false;
        };
        let Some(live) = &mut pane.live else { return false };
        match event {
            Event::Output(bytes) => pane.term.output(&bytes),
            Event::Status(status) => {
                if live.status == Status::Connected && status != Status::Connected {
                    let text = pane.term.all_text();
                    if !text.is_empty() {
                        live.previous = Some(text);
                    }
                }
                pane.term.set_writable(status == Status::Connected);
                live.status = status;
            }
        }
        visible
    }

    /// Headless scenes exercise the strip without dialing an endpoint.
    pub fn terminal_scene(&mut self, status: Status) {
        if let Some(pane) = &mut self.terminal {
            pane.term.set_writable(false);
            pane.live = Some(Live { session: None, _task: None, status, previous: Some(pane.term.all_text()) });
        }
    }
}

impl Pane {
    fn session(&self) -> Option<&Session> {
        self.live.as_ref()?.session.as_ref()
    }

    fn set_visible(&self, visible: bool) {
        if let Some(session) = self.session() {
            session.visible(visible);
        }
    }

    fn resize_session(&mut self, size: Size) {
        if self.measured != Some(size) {
            crate::diag::log_changed(
                &format!("attach.size.{}", self.scope.exec),
                "attach",
                format!("{}/{} pane size {}x{}", self.scope.target.id, self.scope.exec, size.cols, size.rows),
            );
        }
        self.term.resize(size);
        self.measured = Some(size);
        if let Some(session) = self.session() {
            session.resize(size.cols, size.rows);
        }
    }

    fn rebind(&mut self, hosts: &[Host]) -> bool {
        let Some(host) = hosts.iter().find(|host| host.id == self.scope.target.host) else { return false };
        if !Arc::ptr_eq(&host.client, &self.client)
            || self.scope.project != host.project_id
            || matches!(host.connection, super::Connection::Disconnected)
            || host.find(&self.scope.target.id).is_none_or(|box_| !box_.has_running_runtime())
        {
            return false;
        }
        // Inventory reconnect bumps its generation. The attach worker's own resume
        // token can survive that as long as the computer and client are unchanged.
        self.scope.generation = host.generation;
        true
    }
}

/// A server-shaped fixture that serves inventory and screens from Demo.
/// Inline jobs never poll its websocket worker.
#[cfg(test)]
pub(super) struct TerminalFixture {
    demo: crate::client::DemoClient,
    api: crate::client::ApiClient,
    requests: std::sync::Mutex<Vec<crate::client::Request>>,
    attaches: std::sync::atomic::AtomicUsize,
}

#[cfg(test)]
impl TerminalFixture {
    pub(super) fn new() -> Self {
        use crate::net::endpoint::Endpoint;

        Self {
            demo: crate::client::DemoClient::new(false),
            api: crate::client::ApiClient::new(Endpoint::Http("http://127.0.0.1:0".into()), Default::default()),
            requests: Default::default(),
            attaches: Default::default(),
        }
    }

    pub(super) fn attach_attempts(&self) -> usize {
        self.attaches.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub(super) fn operations(&self, sandbox: &str) -> Vec<crate::client::Operation> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.sandbox_id.as_deref() == Some(sandbox))
            .map(|r| r.operation)
            .collect()
    }
}

#[cfg(test)]
impl crate::client::Client for TerminalFixture {
    fn perform(&self, request: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
        self.requests.lock().unwrap().push(request.clone());
        self.demo.perform(request)
    }

    fn terminal_transport(&self) -> Option<&crate::net::transport::Transport> {
        self.attaches.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.api.terminal_transport()
    }
}

#[cfg(test)]
mod perf_tests {
    use super::*;

    #[test]
    fn hidden_terminal_output_updates_the_grid_without_invalidating_the_view() {
        let mut state = State::new(vec![crate::hosts::demo()], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..4 {
            state.tick(0.0);
        }
        state.select(BoxRef::new("demo", "demo-ui"));
        for _ in 0..4 {
            state.tick(0.0);
        }
        let mut pane = state.terminal.take().unwrap();
        let (session, sender) = Session::event_fixture();
        pane.live = Some(Live { session: Some(session), _task: None, status: Status::Connected, previous: None });
        state.terminal_cache.push(pane);
        sender
            .try_send(Event::Output(bytes::Bytes::from_static(b"\r\nfrom cached pane")))
            .unwrap_or_else(|_| panic!("fixture receiver"));
        assert!(state.terminal_next_wake().is_some());
        assert!(!state.drain_terminal());
        assert!(state.terminal_cache[0].term.all_text().contains("from cached pane"));

        state.terminal = state.terminal_cache.pop();
        sender
            .try_send(Event::Output(bytes::Bytes::from_static(b"\r\nfrom visible pane")))
            .unwrap_or_else(|_| panic!("fixture receiver"));
        assert!(state.drain_terminal());
        assert!(state.terminal().unwrap().all_text().contains("from visible pane"));
    }
}
