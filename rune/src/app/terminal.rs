use super::{BoxRef, Host, Msg, Presence, State};
use crate::client::SharedClient;
use crate::client::attach::{Event, Session, Status, Target};
use crate::model::{Exec, Lifecycle, Sandbox};
use crate::terminal::{Size, Terminal};
use std::sync::Arc;

const HIDDEN_SESSION_LIMIT: usize = 8;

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
    live: Option<Live>,
}

struct Live {
    session: Option<Session>,
    _task: Option<crate::jobs::Task>,
    status: Status,
    previous: Option<String>,
}

impl State {
    fn running_terminal(&self) -> Option<(&Host, &Sandbox, &BoxRef, &Exec)> {
        let (host, sandbox) = self.selected_box()?;
        let details = self.details.as_ref()?;
        if sandbox.lifecycle() != Lifecycle::Running || Some(&details.target) != self.selected.as_ref() {
            return None;
        }
        let exec = details.shown().filter(|exec| exec.id != "primary" && exec.tty && exec.is_running())?;
        Some((host, sandbox, &details.target, exec))
    }

    pub fn can_open_terminal(&self) -> bool {
        self.live_terminals
            && self.terminal().is_none()
            && self.presence != Presence::Hidden
            && self.running_terminal().is_some_and(|(host, sandbox, _, _)| {
                host.connection.is_connected()
                    && host.project_id.is_some()
                    && host.client.terminal_transport().is_some()
                    && sandbox.runtime.runtime_state.as_deref() == Some("running")
            })
    }

    pub(super) fn has_live_terminal(&self) -> bool {
        self.current_pane().is_some_and(|pane| pane.live.is_some())
    }

    /// The only production entry point for opening a new live session.
    pub fn open_terminal(&mut self) -> bool {
        self.sync_terminal();
        if !self.can_open_terminal() {
            return false;
        }
        self.terminal = self.start_live_terminal();
        self.terminal.is_some()
    }

    pub(super) fn sync_terminal(&mut self) -> bool {
        let hosts = &self.hosts;
        self.terminal_cache.retain_mut(|pane| pane.rebind(hosts));
        let invalid = self.terminal.as_mut().is_some_and(|pane| !pane.rebind(hosts));
        if invalid {
            self.terminal = None;
            self.previous_terminal_open = false;
        }
        let visible = self.presence != Presence::Hidden;
        if let Some(pane) = self.current_pane() {
            pane.set_visible(visible);
            return false;
        }
        let previous_size = self.terminal.as_ref().map(|pane| pane.term.size());
        let cached = self
            .terminal_scope()
            .and_then(|scope| self.terminal_cache.iter().position(|pane| pane.scope == scope))
            .map(|index| self.terminal_cache.remove(index));
        if let Some(pane) = self.terminal.take()
            && pane.live.is_some()
            && self.selected.as_ref().is_none_or(|selected| {
                selected != &pane.scope.target
                    || self
                        .details
                        .as_ref()
                        .is_some_and(|details| details.execs.iter().any(|e| e.id == pane.scope.exec && e.is_running()))
            })
        {
            pane.set_visible(false);
            if self.terminal_cache.len() >= HIDDEN_SESSION_LIMIT {
                self.terminal_cache.remove(0);
            }
            self.terminal_cache.push(pane);
        }
        self.terminal = if let Some(mut pane) = cached {
            pane.set_visible(visible);
            if let Some(size) = previous_size {
                pane.resize_session(size);
            }
            Some(pane)
        } else {
            self.make_demo_terminal(previous_size.unwrap_or(Size::DEFAULT))
        };
        self.previous_terminal_open = false;
        invalid || previous_size.is_some() || self.terminal.is_some()
    }

    fn make_demo_terminal(&self, size: Size) -> Option<Pane> {
        let (host, _, _, exec) = self.running_terminal()?;
        if !host.is_demo() {
            return None;
        }
        let scope = self.terminal_scope()?;
        Some(Pane { scope, client: host.client.clone(), term: Terminal::demo(size, exec.is_harness()), live: None })
    }

    fn start_live_terminal(&self) -> Option<Pane> {
        let (host, _, _, _) = self.running_terminal()?;
        let scope = self.terminal_scope()?;
        let client = host.client.clone();
        let target = Target::new(scope.project.as_deref()?, &scope.target.id, &scope.exec);
        let (session, task, status) = match target {
            Ok(target) => {
                let (session, worker) = Session::new(client.clone(), target, None, true, self.jobs.stream_waker());
                let task = self.jobs.spawn_task(worker)?;
                (Some(session), Some(task), Status::Connecting)
            }
            Err(error) => (None, None, Status::Disconnected(error.message)),
        };
        let term = Terminal::live(Size::DEFAULT, session.as_ref().map(Session::input));
        Some(Pane { scope, client, term, live: Some(Live { session, _task: task, status, previous: None }) })
    }

    fn current_pane(&self) -> Option<&Pane> {
        let pane = self.terminal.as_ref()?;
        let (host, _, target, exec) = self.running_terminal()?;
        (pane.scope.generation == host.generation
            && pane.scope.project == host.project_id
            && pane.scope.target == *target
            && pane.scope.exec == exec.id)
            .then_some(pane)
    }

    pub fn terminal(&self) -> Option<&Terminal> {
        self.current_pane().map(|pane| &pane.term)
    }

    pub fn terminal_scope(&self) -> Option<Scope> {
        let (host, _, target, exec) = self.running_terminal()?;
        Some(Scope {
            target: target.clone(),
            exec: exec.id.clone(),
            generation: host.generation,
            project: host.project_id.clone(),
        })
    }

    pub fn terminal_mut(&mut self) -> Option<&mut Terminal> {
        self.current_pane()?;
        self.terminal.as_mut().map(|pane| &mut pane.term)
    }

    pub fn resize_terminal(&mut self, size: Size) {
        if self.current_pane().is_some()
            && let Some(pane) = &mut self.terminal
        {
            pane.resize_session(size);
        }
    }

    pub fn terminal_status(&self) -> Option<&Status> {
        self.current_pane()?.live.as_ref().map(|live| &live.status)
    }

    pub fn previous_terminal(&self) -> Option<&str> {
        self.current_pane()?.live.as_ref()?.previous.as_deref()
    }

    pub fn reconnect_terminal(&mut self) {
        if let Some(session) = self.current_pane().and_then(|pane| pane.live.as_ref()?.session.as_ref()) {
            session.reconnect();
        }
    }

    pub(super) fn terminal_next_wake(&self) -> Option<f64> {
        self.terminal
            .iter()
            .chain(&self.terminal_cache)
            .any(|pane| pane.session().is_some_and(|session| !session.events.is_empty()))
            .then_some(self.now + 0.001)
    }

    pub(super) fn drain_terminal(&mut self) -> bool {
        let mut messages = Vec::new();
        // Bound work on the UI thread when one or more sessions are producing a lot of output.
        for (panes, limit) in [(self.terminal.as_mut_slice(), 16), (&mut self.terminal_cache[..], 4)] {
            for pane in panes {
                let Some(session) = pane.live.as_mut().and_then(|live| live.session.as_mut()) else { continue };
                for _ in 0..limit {
                    let Ok(event) = session.events.try_recv() else { break };
                    messages.push(Msg::Terminal { scope: pane.scope.clone(), event });
                }
            }
        }
        let changed = !messages.is_empty();
        for message in messages {
            self.apply(message, self.now);
        }
        changed
    }

    pub(super) fn apply_terminal(&mut self, scope: &Scope, event: Event) {
        if !self.host(&scope.target.host).is_some_and(|host| host.generation == scope.generation) {
            return;
        }
        let Some(pane) = self.terminal.iter_mut().chain(&mut self.terminal_cache).find(|pane| pane.scope == *scope)
        else {
            return;
        };
        let Some(live) = &mut pane.live else { return };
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
    }

    pub fn terminal_preview_scene(&mut self) {
        if let Some(host) = self.host_mut("demo") {
            host.client = terminal_preview_client();
            self.live_terminals = true;
            self.sync_terminal();
        }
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
        self.term.resize(size);
        if let Some(session) = self.session() {
            session.resize(size.cols, size.rows);
        }
    }

    fn rebind(&mut self, hosts: &[Host]) -> bool {
        let Some(host) = hosts.iter().find(|host| host.id == self.scope.target.host) else { return false };
        if !Arc::ptr_eq(&host.client, &self.client)
            || self.scope.project != host.project_id
            || matches!(host.connection, super::Connection::Disconnected)
            || host.find(&self.scope.target.id).is_none_or(|box_| box_.lifecycle() != Lifecycle::Running)
        {
            return false;
        }
        // Inventory reconnect bumps its generation. The attach worker's own resume
        // token can survive that as long as the computer and client are unchanged.
        self.scope.generation = host.generation;
        true
    }
}

/// A preview fixture looks like a server in the UI but serves inventory and screens from
/// the demo. Its attach endpoint names an unused loopback port.
pub(super) fn terminal_preview_client() -> SharedClient {
    use crate::client::{ApiClient, Client, DemoClient, Request, Result};
    use crate::net::{endpoint::Endpoint, transport::Transport};

    struct Preview {
        fixtures: DemoClient,
        api: ApiClient,
    }

    impl Client for Preview {
        fn perform(&self, request: &Request) -> Result<Vec<u8>> {
            self.fixtures.perform(request)
        }

        fn terminal_transport(&self) -> Option<&Transport> {
            self.api.terminal_transport()
        }
    }

    Arc::new(Preview {
        fixtures: DemoClient::new(false),
        api: ApiClient::new(Endpoint::Http("http://127.0.0.1:0".into()), Default::default()),
    })
}
