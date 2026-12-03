//! Independent task reads and the lead's focus and maximization state.

use super::{BoxRef, Msg, SidebarMode, State};
use crate::client::{ClientError, Operation, Request, Result, decode};
use crate::model::{Exec, ExecList, Screen};
use rune::TextEdit;
use serde::Deserialize;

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

    pub fn unavailable(self) -> &'static str {
        match self {
            Self::Terminal => "Task terminal unavailable",
            Self::Files => "Files unavailable",
            Self::Changes => "Changes unavailable",
            Self::Services => "Services unavailable",
        }
    }

    pub fn start_required(self) -> &'static str {
        match self {
            Self::Terminal => "This box is stopped. Start this box to open its terminal.",
            Self::Files => "Start this box to open its files.",
            Self::Changes => "Start this box to open its changes.",
            Self::Services => "Start this box to open its services and ports.",
        }
    }

    pub fn loading(self) -> &'static str {
        match self {
            Self::Terminal => "Loading task…",
            Self::Files => "Loading files…",
            Self::Changes => "Opening changes…",
            Self::Services => "Loading services…",
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Services {
    pub services: Vec<Service>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Service {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub status: String,
    pub ports: Option<Vec<u16>>,
    pub problem: Option<String>,
    pub error: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Directory {
    pub path: String,
    pub entries: Vec<Entry>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
}

impl Entry {
    pub fn directory(&self) -> bool {
        self.kind == "directory" || self.kind == "dir"
    }
}

pub enum Data {
    Terminal { exec: Box<Exec>, screen: Option<Result<Screen>> },
    Changes(Screen),
    Files(Directory),
    Services(Services),
}

pub struct Pane {
    pub target: BoxRef,
    pub tab: Tab,
    pub path: Box<TextEdit>,
    pub content: Option<Result<Data>>,
    generation: u64,
    ticket: u64,
    changes_exec: Option<String>,
    running: bool,
    pub(super) attach: bool,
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
    focus_agent: Option<BoxRef>,
}

struct Maximized {
    target: BoxRef,
    exec: Option<String>,
}

pub struct Update {
    target: BoxRef,
    generation: u64,
    ticket: u64,
    content: Result<(Data, Option<String>)>,
}

impl State {
    pub fn task_rail_visible(&self) -> bool {
        self.sidebar_mode == SidebarMode::Inbox
            && !self.prefs.inspector_open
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
        } else if let Some(target) = self.selected.clone() {
            self.task_rail.maximized =
                Some(Maximized { target, exec: self.details.as_ref().and_then(|d| d.exec.clone()) });
            self.request_agent_focus();
        }
    }

    pub(super) fn restore_agent_layout(&mut self) {
        self.task_rail.focus_mode = false;
        if let Some(saved) = self.task_rail.maximized.take()
            && self.selected.as_ref() == Some(&saved.target)
            && let Some(exec) =
                saved.exec.filter(|id| self.details.as_ref().is_some_and(|d| d.execs.iter().any(|e| &e.id == id)))
        {
            self.show_terminal(&exec);
        }
    }

    pub fn request_agent_focus(&mut self) {
        self.task_rail.focus_agent = self.selected.clone();
        if let Some(d) = self.details.as_ref().filter(|d| Some(&d.target) == self.selected.as_ref())
            && let Some(id) = d.terminals().into_iter().find(|e| e.is_harness()).map(|e| e.id.clone())
        {
            self.show_terminal(&id);
        }
    }

    pub fn take_agent_focus(&mut self) -> bool {
        let Some(target) = self.task_rail.focus_agent.as_ref() else { return false };
        if self.selected.as_ref() != Some(target) {
            self.task_rail.focus_agent = None;
            return false;
        }
        let Some(d) = self.details.as_ref().filter(|d| &d.target == target && (d.loaded || d.error.is_some())) else {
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
        if self.details.as_ref().is_some_and(|d| {
            Some(&d.target) == self.selected.as_ref()
                && d.agent().is_some_and(|agent| d.exec.as_deref() != Some(agent.id.as_str()))
        }) {
            self.live_selection = None;
        }
        self.request_agent_focus();
    }

    pub fn open_task(&mut self, target: BoxRef) {
        if self.selected.as_ref() == Some(&target)
            || !self.selected_family(&self.work_items()).is_some_and(|family| {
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
        let Some(target) = self.selected.clone() else { return };
        let Some(pane) = self.task_pane(target, Tab::Services) else { return };
        self.task_rail.surface = Surface::Network(pane);
        self.read_task_pane();
    }

    fn task_pane(&self, target: BoxRef, tab: Tab) -> Option<Pane> {
        let generation = self.host(&target.host)?.generation;
        Some(Pane {
            target,
            tab,
            path: Box::new(TextEdit::new("")),
            content: None,
            generation,
            ticket: 0,
            changes_exec: None,
            running: false,
            attach: false,
        })
    }

    pub fn pick_task_tab(&mut self, tab: Tab) {
        let Surface::Task(pane) = &mut self.task_rail.surface else { return };
        if pane.tab != tab {
            pane.tab = tab;
            self.read_task_pane();
        }
    }

    pub fn task_directory(&mut self, path: &str) {
        if let Surface::Task(pane) = &mut self.task_rail.surface
            && pane.tab == Tab::Files
        {
            *pane.path = TextEdit::new(path);
            self.read_task_pane();
        }
    }

    pub(super) fn allow_started_task_terminal(&mut self, target: &BoxRef) {
        if let Surface::Task(pane) = &mut self.task_rail.surface
            && &pane.target == target
        {
            pane.attach = true;
        }
    }

    pub fn read_task_pane(&mut self) {
        let Some(pane) = self.task_rail.surface.pane() else { return };
        let Some(h) = self.host(&pane.target.host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let connected = h.connection.is_connected() && h.generation == pane.generation;
        let sandbox = h.find(&pane.target.id);
        let running = sandbox.is_some_and(|b| b.has_running_runtime());
        let live = pane.attach && self.live_terminals && h.client.terminal_transport().is_some();
        let target = pane.target.clone();
        let (client, tab, generation, path, changes_exec) =
            (h.client.clone(), pane.tab, h.generation, pane.path.text.trim().to_string(), pane.changes_exec.clone());
        let error = if !connected {
            Some("The task’s computer disconnected.")
        } else if !running && tab != Tab::Terminal {
            Some(tab.start_required())
        } else if tab == Tab::Changes && !client.is_demo() {
            Some("Changes is available in Demo.")
        } else {
            None
        };
        self.task_rail.next_ticket += 1;
        let ticket = self.task_rail.next_ticket;
        let pane = self.task_rail.surface.pane_mut().unwrap();
        pane.ticket = ticket;
        pane.running = running;
        pane.content = error.map(|error| Err(ClientError::new(error)));
        if pane.content.is_some() {
            return;
        }
        self.jobs.spawn(move || {
            let request = |op| Request::new(op).project(&project).sandbox(&target.id);
            let execs = || {
                client.perform(&request(Operation::Execs)).and_then(|body| decode::<ExecList>(Operation::Execs, &body))
            };
            let screen = |id| {
                client
                    .perform(&request(Operation::Screen).exec(id))
                    .and_then(|body| decode::<Screen>(Operation::Screen, &body))
            };
            let content = match tab {
                Tab::Terminal => execs().and_then(|list| {
                    let exec = list
                        .execs
                        .into_iter()
                        .filter(|e| e.tty && e.id != "primary")
                        .min_by_key(|e| (!e.is_harness(), !e.primary))
                        .ok_or_else(|| ClientError::new("No agent terminal is available for this task."))?;
                    let screen = (!(running && live && exec.is_running())).then(|| screen(exec.id.clone()));
                    Ok((Data::Terminal { exec: Box::new(exec), screen }, None))
                }),
                Tab::Files => {
                    let mut req = request(Operation::Files);
                    req.remote_path = Some(if path.is_empty() {
                        execs()
                            .ok()
                            .and_then(|list| list.execs.into_iter().find(|e| e.primary).and_then(|e| e.workdir))
                            .filter(|dir| !dir.is_empty())
                            .unwrap_or_else(|| "/workspace".into())
                    } else {
                        path
                    });
                    client
                        .perform(&req)
                        .and_then(|body| decode(Operation::Files, &body))
                        .map(|dir| (Data::Files(dir), None))
                }
                Tab::Services => client
                    .perform(&request(Operation::Services))
                    .and_then(|body| decode(Operation::Services, &body))
                    .map(|services| (Data::Services(services), None)),
                Tab::Changes => {
                    let exec = changes_exec.map_or_else(
                        || {
                            if !client.is_demo() {
                                return Err(ClientError::new("Changes is available in Demo."));
                            }
                            client
                                .perform(&request(Operation::OpenTool).named("ai.discobox.diff"))
                                .and_then(|body| decode::<Exec>(Operation::OpenTool, &body))
                                .map(|exec| exec.id)
                        },
                        Ok,
                    );
                    exec.and_then(|id| screen(id.clone()).map(|screen| (Data::Changes(screen), Some(id))))
                }
            };
            Msg::Task(Box::new(Update { target, generation, ticket, content }))
        });
    }

    pub(super) fn apply_task_rail(&mut self, update: Update) {
        if self.host(&update.target.host).is_none_or(|h| h.generation != update.generation) {
            return;
        }
        let Some(pane) =
            self.task_rail.surface.pane_mut().filter(|p| p.ticket == update.ticket && p.target == update.target)
        else {
            return;
        };
        pane.content = Some(update.content.map(|(data, diff)| {
            if let Data::Files(dir) = &data {
                *pane.path = TextEdit::new(&dir.path);
            }
            if diff.is_some() {
                pane.changes_exec = diff;
            }
            data
        }));
    }

    pub(super) fn reconcile_task_rail(&mut self) -> bool {
        if self.sidebar_mode != SidebarMode::Inbox && !matches!(self.task_rail.surface, Surface::Tasks) {
            self.task_rail.surface = Surface::Tasks;
            return true;
        }
        if let Some(pane) = self.task_rail.surface.pane() {
            let visible = match &self.task_rail.surface {
                Surface::Task(_) => {
                    self.selected.as_ref() != Some(&pane.target)
                        && self
                            .selected_family(&self.work_items())
                            .is_some_and(|family| family.contains(&pane.target.host, &pane.target.id))
                }
                Surface::Network(_) => self.selected.as_ref() == Some(&pane.target),
                Surface::Tasks => true,
            };
            if !visible || self.host(&pane.target.host).is_none_or(|h| h.generation != pane.generation) {
                self.task_rail.surface = Surface::Tasks;
                return true;
            }
            let running = self.find_box(&pane.target).is_some_and(|b| b.has_running_runtime());
            if running != pane.running {
                if !running {
                    self.task_rail.surface.pane_mut().unwrap().attach = false;
                }
                self.read_task_pane();
                return true;
            }
        }
        false
    }
}
