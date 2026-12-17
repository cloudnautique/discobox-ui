//! `State`'s side of the terminals (`features/terminals`): what the selection, the details and
//! the task rail want shown in each slot, handed over as `Inputs`, and the entry points the views
//! and the tick call.

use super::State;
use crate::client::attach::Status;
use crate::features::task_rail::TaskTab;
use crate::features::terminals::{Env, Inputs, Loaded, Scope, Slot, TerminalsMsg, Want};
use crate::terminal::{Size, Terminal};

impl State {
    /// The running terminal a slot wants: the selected box's shown exec, or the task rail's.
    fn terminal_want(&self, slot: Slot) -> Option<Want> {
        if self.files_cover_terminal() {
            return None;
        }
        let (target, exec) = match slot {
            // A manager's terminal is attached only while the pane shows it: its chat wakes nothing.
            Slot::Workspace if self.manager_terminal_hidden() => return None,
            Slot::Workspace => {
                let details = self.details.current().filter(|d| {
                    Some(d.target()) == self.selection.selected() && Some(d.target()) == self.selection.live()
                })?;
                (details.target(), details.shown()?)
            }
            Slot::Task => {
                let pane = self.active_task().filter(|pane| pane.tab() == TaskTab::Terminal)?;
                let exec = &pane.terminal().as_ref()?.as_ref().ok()?.exec;
                if !exec.is_harness() {
                    return None;
                }
                (pane.target(), exec.as_ref())
            }
        };
        let host = self.host(&target.host)?;
        let sandbox = host.find(&target.id)?;
        (sandbox.has_running_runtime()
            && !self.is_pending(target)
            && exec.id != "primary"
            && exec.tty
            && exec.is_running())
        .then(|| Want { target: target.clone(), exec: exec.id.clone(), harness: exec.is_harness() })
    }

    /// The selected box is a manager whose terminal the pane doesn't show.
    fn manager_terminal_hidden(&self) -> bool {
        self.selected_manager().is_some() && !self.shell.terminals_showing(&self.view())
    }

    /// The box a slot is about to show, while its exec list loads.
    fn terminal_pending(&self, slot: Slot) -> Option<crate::app::BoxRef> {
        if self.files_cover_terminal() {
            return None;
        }
        match slot {
            Slot::Workspace if self.manager_terminal_hidden() => None,
            Slot::Workspace => self
                .selection
                .selected()
                .filter(|target| {
                    Some(*target) == self.selection.live()
                        && self
                            .details
                            .current()
                            .is_none_or(|d| d.target() != *target || !d.loaded() && d.error().is_none())
                })
                .cloned(),
            Slot::Task => self
                .active_task()
                .filter(|pane| pane.running() && pane.tab() == TaskTab::Terminal && pane.terminal().is_none())
                .map(|pane| pane.target().clone()),
        }
    }

    fn terminal_inputs(&self) -> Inputs {
        Inputs {
            want: Slot::ALL.map(|slot| self.terminal_want(slot)),
            pending: Slot::ALL.map(|slot| self.terminal_pending(slot)),
            details: self.details.current().map(|d| Loaded {
                target: d.target().clone(),
                loaded: d.loaded(),
                running: d.execs().iter().filter(|e| e.is_running()).map(|e| e.id.clone()).collect(),
            }),
            page: self.shell.page(),
            selected: self.selection.selected().cloned(),
            live: self.selection.live().cloned(),
            shown: self.details.current().and_then(|d| d.shown()).map(|e| (e.id.clone(), e.tty, e.is_running())),
        }
    }

    fn terminal_env(&self) -> Env<'_> {
        Env { hosts: &self.hosts, hidden: self.window.presence() == super::Presence::Hidden }
    }

    pub(super) fn has_live_terminal(&self) -> bool {
        self.terminals.has_live(self.terminal_env(), &self.terminal_inputs())
    }

    pub(super) fn sync_terminal(&mut self) -> bool {
        let inputs = self.terminal_inputs();
        let cx = crate::cx!(self);
        let changed = self.terminals.sync(&cx, &inputs);
        self.settle();
        changed
    }

    pub(crate) fn drain_terminal(&mut self) -> bool {
        let inputs = self.terminal_inputs();
        let env = Env { hosts: &self.hosts, hidden: self.window.presence() == super::Presence::Hidden };
        self.terminals.drain(env, &inputs)
    }

    pub(super) fn update_terminals(&mut self, msg: TerminalsMsg) -> bool {
        let inputs = self.terminal_inputs();
        let env = Env { hosts: &self.hosts, hidden: self.window.presence() == super::Presence::Hidden };
        self.terminals.update(env, &inputs, msg)
    }

    pub(crate) fn terminal_next_wake(&self) -> Option<f64> {
        self.terminals.next_wake(self.now)
    }

    pub fn terminal(&self) -> Option<&Terminal> {
        self.terminal_in(Slot::Workspace)
    }

    pub fn terminal_in(&self, slot: Slot) -> Option<&Terminal> {
        self.terminals.terminal_in(self.terminal_env(), &self.terminal_inputs(), slot)
    }

    pub fn terminal_scope(&self) -> Option<Scope> {
        self.terminal_scope_in(Slot::Workspace)
    }

    pub fn terminal_scope_in(&self, slot: Slot) -> Option<Scope> {
        self.terminals.scope_in(self.terminal_env(), &self.terminal_inputs(), slot)
    }

    pub fn terminal_mut(&mut self) -> Option<&mut Terminal> {
        self.terminal_mut_in(Slot::Workspace)
    }

    pub fn terminal_mut_in(&mut self, slot: Slot) -> Option<&mut Terminal> {
        let inputs = self.terminal_inputs();
        let env = Env { hosts: &self.hosts, hidden: self.window.presence() == super::Presence::Hidden };
        self.terminals.terminal_mut_in(env, &inputs, slot)
    }

    pub fn resize_terminal(&mut self, slot: Slot, size: Size) {
        let inputs = self.terminal_inputs();
        let env = Env { hosts: &self.hosts, hidden: self.window.presence() == super::Presence::Hidden };
        self.terminals.resize(env, &inputs, slot, size);
    }

    pub fn terminal_status(&self, slot: Slot) -> Option<&Status> {
        self.terminals.status(self.terminal_env(), &self.terminal_inputs(), slot)
    }

    pub fn previous_terminal(&self, slot: Slot) -> Option<&str> {
        self.terminals.previous(self.terminal_env(), &self.terminal_inputs(), slot)
    }

    pub fn reconnect_terminal(&mut self, slot: Slot) {
        let inputs = self.terminal_inputs();
        let env = Env { hosts: &self.hosts, hidden: self.window.presence() == super::Presence::Hidden };
        self.terminals.reconnect(env, &inputs, slot);
    }

    /// Headless scenes exercise the strip without dialing an endpoint.
    pub fn terminal_scene(&mut self, status: Status) {
        self.terminals.scene(status);
    }
}
