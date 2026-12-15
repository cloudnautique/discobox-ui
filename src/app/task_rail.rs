//! Independent task reads and the lead's focus and maximization state.

use super::audit_tools::{Session, open_session, session_screen};
use super::{BoxRef, Msg, SidebarMode, State};
use crate::client::{ClientError, Operation, Request, Result, decode};
use crate::model::{Exec, ExecList, Screen};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Terminal,
    Files,
    Changes,
    Services,
}

impl Tab {
    pub const ALL: [(Tab, &'static str); 4] =
        [(Tab::Terminal, "Terminal"), (Tab::Files, "Files"), (Tab::Changes, "Changes"), (Tab::Services, "Services")];
}

pub struct TerminalPreview {
    pub exec: Box<Exec>,
    pub screen: Option<Result<Screen>>,
}

#[derive(Default)]
pub enum Changes {
    #[default]
    Empty,
    Loading,
    NoSaved,
    Session(Box<Session>),
    Error(ClientError),
}

pub struct Pane {
    pub target: BoxRef,
    pub tab: Tab,
    pub terminal: Option<Result<TerminalPreview>>,
    generation: u64,
    presentation: u64,
    ticket: u64,
    changes_ticket: u64,
    pub changes: Changes,
    pub(super) running: bool,
}

#[derive(Default)]
pub enum Surface {
    #[default]
    Tasks,
    Task(Pane),
    Network(Pane),
}

impl Surface {
    pub fn pane(&self) -> Option<&Pane> {
        match self {
            Self::Task(p) | Self::Network(p) => Some(p),
            Self::Tasks => None,
        }
    }

    fn pane_mut(&mut self) -> Option<&mut Pane> {
        match self {
            Self::Task(p) | Self::Network(p) => Some(p),
            Self::Tasks => None,
        }
    }
}

#[derive(Default)]
pub struct TaskRail {
    pub surface: Surface,
    next_ticket: u64,
    focus_mode: bool,
    maximized: Option<Maximized>,
    pub(crate) focus_agent: Option<BoxRef>,
    /// A click on a pane wants the keyboard once that pane's terminal is the live one.
    pub(crate) focus_terminal: bool,
}

struct Maximized {
    target: BoxRef,
    exec: Option<String>,
}

pub struct Update {
    target: BoxRef,
    generation: u64,
    ticket: u64,
    content: PaneUpdate,
}

enum PaneUpdate {
    Terminal(Result<TerminalPreview>),
    Changes(Result<Option<Box<Exec>>>),
    ChangesScreen(Result<Screen>),
}

impl State {
    pub fn task_rail_visible(&self) -> bool {
        self.sidebar.mode() == SidebarMode::Inbox
            && !self.inspector_shown()
            && !self.in_focus_mode()
            && self.task_rail.maximized.is_none()
    }

    pub fn agent_maximized(&self) -> bool {
        self.task_rail.maximized.is_some()
    }

    pub fn in_focus_mode(&self) -> bool {
        self.task_rail.focus_mode
    }

    pub fn toggle_focus_mode(&mut self) {
        self.task_rail.focus_mode = !self.task_rail.focus_mode;
        if self.task_rail.focus_mode {
            self.request_agent_focus();
        }
    }

    pub fn toggle_agent_maximized(&mut self) {
        if self.task_rail.maximized.is_some() {
            self.restore_agent_layout();
        } else if let Some(target) = self.selection.selected().cloned() {
            self.task_rail.maximized =
                Some(Maximized { target, exec: self.details.current().and_then(|d| d.exec.clone()) });
            self.request_agent_focus();
        }
    }

    pub(super) fn restore_agent_layout(&mut self) {
        self.task_rail.focus_mode = false;
        if let Some(saved) = self.task_rail.maximized.take()
            && self.selection.selected() == Some(&saved.target)
            && let Some(exec) =
                saved.exec.filter(|id| self.details.current().is_some_and(|d| d.execs.iter().any(|e| &e.id == id)))
        {
            self.show_terminal(&exec);
        }
    }

    pub fn request_agent_focus(&mut self) {
        self.task_rail.focus_agent = self.selection.selected().cloned();
        if let Some(d) = self.details.current().filter(|d| Some(&d.target) == self.selection.selected())
            && let Some(id) = d.terminals().into_iter().find(|e| e.is_harness()).map(|e| e.id.clone())
        {
            self.show_terminal(&id);
        }
    }

    /// True once, after a pane click: the caller focuses the live terminal when it is shown.
    pub fn take_terminal_focus(&mut self) -> bool {
        std::mem::take(&mut self.task_rail.focus_terminal)
    }

    pub fn take_agent_focus(&mut self) -> bool {
        let Some(target) = self.task_rail.focus_agent.as_ref() else { return false };
        if self.selection.selected() != Some(target) {
            self.task_rail.focus_agent = None;
            return false;
        }
        let Some(d) = self.details.current().filter(|d| &d.target == target && (d.loaded || d.error.is_some())) else {
            return false;
        };
        if let Some(agent) = d.terminals().into_iter().find(|e| e.is_harness()).map(|e| e.id.clone()) {
            self.show_terminal(&agent);
        }
        self.task_rail.focus_agent = None;
        true
    }

    pub fn close_task_pane(&mut self) {
        self.task_rail.surface = Surface::Tasks;
        if self.details.current().is_some_and(|d| {
            Some(&d.target) == self.selection.selected()
                && d.agent().is_some_and(|agent| d.exec.as_deref() != Some(agent.id.as_str()))
        }) {
            self.selection.end_live();
        }
        self.request_agent_focus();
    }

    pub fn open_task(&mut self, target: BoxRef) {
        if self.selection.selected() == Some(&target)
            || !self.selected_family().is_some_and(|family| {
                family.lead.key() != (target.host.as_str(), target.id.as_str())
                    && family.contains(&target.host, &target.id)
            })
        {
            return;
        }
        let Some(pane) = self.task_pane(target, Tab::Terminal) else { return };
        self.task_rail.surface = Surface::Task(pane);
        self.read_task_pane();
    }

    pub fn toggle_task_services(&mut self) {
        if matches!(self.task_rail.surface, Surface::Network(_)) {
            self.close_task_pane();
            return;
        }
        let Some(target) = self.selection.selected().cloned() else { return };
        let Some(pane) = self.task_pane(target, Tab::Services) else { return };
        self.task_rail.surface = Surface::Network(pane);
        self.read_task_pane();
    }

    fn task_pane(&mut self, target: BoxRef, tab: Tab) -> Option<Pane> {
        let generation = self.host(&target.host)?.generation;
        self.task_rail.next_ticket += 1;
        Some(Pane {
            target,
            tab,
            terminal: None,
            generation,
            presentation: self.task_rail.next_ticket,
            ticket: 0,
            changes_ticket: 0,
            changes: Changes::Empty,
            running: false,
        })
    }

    pub fn pick_task_tab(&mut self, tab: Tab) {
        let Surface::Task(pane) = &mut self.task_rail.surface else { return };
        if pane.tab != tab {
            pane.tab = tab;
            self.read_task_pane();
        }
    }

    pub(crate) fn active_task(&self) -> Option<&Pane> {
        let Surface::Task(pane) = &self.task_rail.surface else { return None };
        (self.task_rail_visible()
            && !self.files.visible
            && self.selection.selected() != Some(&pane.target)
            && self.host(&pane.target.host).is_some_and(|h| h.generation == pane.generation)
            && self.selected_family().is_some_and(|f| f.contains(&pane.target.host, &pane.target.id)))
        .then_some(pane)
    }

    pub(crate) fn task_target(&self, tab: Tab) -> Option<&BoxRef> {
        self.active_task().filter(|pane| pane.tab == tab).map(|pane| &pane.target)
    }

    pub(crate) fn network_pane_visible(&self) -> bool {
        self.task_rail_visible()
            && !self.files.visible
            && matches!(&self.task_rail.surface, Surface::Network(pane) if Some(&pane.target) == self.selection.selected())
    }

    pub(crate) fn task_service_slot(&self) -> crate::services::Slot {
        if matches!(self.task_rail.surface, Surface::Network(_)) {
            crate::services::Slot::Workspace
        } else {
            crate::services::Slot::Task
        }
    }

    pub(crate) fn task_services_key(&self) -> Option<String> {
        (self.network_pane_visible() || self.task_target(Tab::Services).is_some())
            .then(|| self.task_rail.surface.pane().unwrap().presentation.to_string())
    }

    fn task_runtime_ready(&self, target: &BoxRef) -> bool {
        self.find_box(target).is_some_and(|b| b.has_running_runtime()) && !self.is_pending(target)
    }

    pub fn read_task_pane(&mut self) {
        let Some(pane) = self.task_rail.surface.pane() else { return };
        let target = pane.target.clone();
        let running = self.task_runtime_ready(&target);
        let became_running = running && !pane.running;
        let tab = pane.tab;
        let pane = self.task_rail.surface.pane_mut().unwrap();
        pane.running = running;
        if became_running {
            pane.changes = Changes::Empty;
            pane.changes_ticket = 0;
        }
        match tab {
            Tab::Files => {
                if !self.sync_files() && self.task_target(Tab::Files).is_some() {
                    self.load_files(self.files.directory.clone());
                }
                return;
            }
            Tab::Services => {
                self.refresh_services_in(self.task_service_slot());
                return;
            }
            Tab::Changes => {
                self.read_task_changes();
                return;
            }
            Tab::Terminal => {}
        }
        let Some(h) = self.host(&target.host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let generation = h.generation;
        let connected = h.connection.is_connected() && self.task_rail.surface.pane().unwrap().generation == generation;
        let live = running && (h.is_demo() || self.terminals.live() && h.client.terminal_transport().is_some());
        let client = h.client.clone();
        self.task_rail.next_ticket += 1;
        let ticket = self.task_rail.next_ticket;
        let pane = self.task_rail.surface.pane_mut().unwrap();
        pane.ticket = ticket;
        pane.terminal = None;
        if !connected {
            pane.terminal = Some(Err(ClientError::new("The task’s computer disconnected.")));
            return;
        }
        self.jobs.spawn(move || {
            let request = |op| Request::new(op).project(&project).sandbox(&target.id);
            let result = client
                .perform(&request(Operation::Execs))
                .and_then(|body| decode::<ExecList>(Operation::Execs, &body))
                .and_then(|list| {
                    let exec = list
                        .execs
                        .into_iter()
                        .filter(|e| e.tty && e.id != "primary")
                        .min_by_key(|e| (!e.is_harness(), !e.primary))
                        .ok_or_else(|| ClientError::new("No agent terminal is available for this task."))?;
                    let screen = (!(live && exec.is_harness() && exec.is_running()))
                        .then(|| session_screen(&client, &request(Operation::Screen).exec(&exec.id)));
                    Ok(TerminalPreview { exec: Box::new(exec), screen })
                });
            Msg::Task(Box::new(Update { target, generation, ticket, content: PaneUpdate::Terminal(result) }))
        });
    }

    fn read_task_changes(&mut self) {
        let Some(target) = self.task_target(Tab::Changes).cloned() else { return };
        let Some(host) = self.host(&target.host).filter(|h| h.connection.is_connected()) else { return };
        let Some(project) = host.project_id.clone() else { return };
        let (client, generation) = (host.client.clone(), host.generation);
        let pane = self.task_rail.surface.pane_mut().unwrap();
        if let Changes::Session(session) = &mut pane.changes {
            if let Some(req) = session.request_screen(project) {
                let ticket = pane.changes_ticket;
                self.jobs.spawn(move || {
                    Msg::Task(Box::new(Update {
                        target,
                        generation,
                        ticket,
                        content: PaneUpdate::ChangesScreen(session_screen(&client, &req)),
                    }))
                });
            }
            return;
        }
        if matches!(pane.changes, Changes::Loading) {
            return;
        }
        pane.changes = Changes::Loading;
        self.task_rail.next_ticket += 1;
        let ticket = self.task_rail.next_ticket;
        pane.changes_ticket = ticket;
        let running = pane.running;
        self.jobs.spawn(move || {
            let request = |op| Request::new(op).project(&project).sandbox(&target.id);
            let result = if running {
                open_session(&client, &request(Operation::OpenTool).named("ai.discobox.diff")).map(Some)
            } else {
                client
                    .perform(&request(Operation::Execs))
                    .and_then(|body| decode::<ExecList>(Operation::Execs, &body))
                    .map(|list| {
                        list.execs
                            .into_iter()
                            .rev()
                            .find(|exec| {
                                !exec.id.is_empty()
                                    && exec.id != "primary"
                                    && exec.tty
                                    && !exec.primary
                                    && exec.metadata.get("tool").is_some_and(|tool| tool == "ai.discobox.diff")
                                    && exec.metadata.get("review").is_none_or(|review| review != "true")
                            })
                            .map(Box::new)
                    })
            };
            Msg::Task(Box::new(Update { target, generation, ticket, content: PaneUpdate::Changes(result) }))
        });
    }

    pub(super) fn task_changes_wake(&self) -> Option<f64> {
        self.task_target(Tab::Changes)?;
        self.details_interval(true)?;
        let pane = self.task_rail.surface.pane()?;
        match &pane.changes {
            Changes::Session(session) if pane.running || session.screen.is_none() && session.error.is_none() => {
                session.screen_wake()
            }
            _ => None,
        }
    }

    pub(super) fn tick_task_changes(&mut self) {
        if self.task_changes_wake().is_some_and(|at| at <= self.now)
            || self.active_task().is_some_and(|pane| pane.tab == Tab::Changes && matches!(pane.changes, Changes::Empty))
        {
            self.read_task_changes();
        }
    }

    pub(super) fn apply_task_rail(&mut self, update: Update) {
        let Update { target, generation, ticket, content } = update;
        if self.host(&target.host).is_none_or(|h| h.generation != generation) {
            return;
        }
        let Some(pane) = self.task_rail.surface.pane_mut().filter(|p| p.target == target) else { return };
        match content {
            PaneUpdate::Terminal(result) if pane.ticket == ticket => pane.terminal = Some(result),
            PaneUpdate::Changes(result) if pane.changes_ticket == ticket => {
                pane.changes = match result {
                    Ok(Some(exec)) => {
                        Changes::Session(Box::new(Session::new(target, generation, ticket, *exec, self.now)))
                    }
                    Ok(None) => Changes::NoSaved,
                    Err(e) => Changes::Error(e),
                };
                if matches!(pane.changes, Changes::Session(_)) {
                    self.read_task_changes();
                }
            }
            PaneUpdate::ChangesScreen(result) if pane.changes_ticket == ticket => {
                if let Changes::Session(session) = &mut pane.changes {
                    session.apply_screen(result, self.now);
                }
            }
            _ => {}
        }
    }

    pub(super) fn reconcile_task_rail(&mut self) -> bool {
        if self.sidebar.mode() != SidebarMode::Inbox && !matches!(self.task_rail.surface, Surface::Tasks) {
            self.task_rail.surface = Surface::Tasks;
            return true;
        }
        if let Some(pane) = self.task_rail.surface.pane() {
            let visible = match &self.task_rail.surface {
                Surface::Task(_) => {
                    self.selection.selected() != Some(&pane.target)
                        && self
                            .selected_family()
                            .is_some_and(|family| family.contains(&pane.target.host, &pane.target.id))
                }
                Surface::Network(_) => self.selection.selected() == Some(&pane.target),
                Surface::Tasks => true,
            };
            if !visible || self.host(&pane.target.host).is_none_or(|h| h.generation != pane.generation) {
                self.task_rail.surface = Surface::Tasks;
                return true;
            }
            if self.task_runtime_ready(&pane.target) != pane.running {
                self.read_task_pane();
                return true;
            }
        }
        false
    }
}
