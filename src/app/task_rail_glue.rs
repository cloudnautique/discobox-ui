//! `State`'s side of the task rail (`features/task_rail`): what shows it, and what its panes
//! ask of the sidebar, files, services, terminals and the open box's details.

use super::{BoxRef, SidebarMode, State};
use crate::features::task_rail::{Changes, Pane, Surface, Tab, Update};

impl State {
    pub fn task_rail_visible(&self) -> bool {
        self.sidebar.mode() == SidebarMode::Inbox
            && !self.inspector_shown()
            && !self.in_focus_mode()
            && !self.task_rail.is_maximized()
    }

    pub fn agent_maximized(&self) -> bool {
        self.task_rail.is_maximized()
    }

    pub fn in_focus_mode(&self) -> bool {
        self.task_rail.focus_mode()
    }

    pub fn toggle_focus_mode(&mut self) {
        if self.task_rail.toggle_focus_mode() {
            self.request_agent_focus();
        }
    }

    pub fn toggle_agent_maximized(&mut self) {
        if self.task_rail.is_maximized() {
            self.restore_agent_layout();
        } else if let Some(target) = self.selection.selected().cloned() {
            let exec = self.details.current().and_then(|d| d.exec().clone());
            self.task_rail.maximize(target, exec);
            self.request_agent_focus();
        }
    }

    pub(super) fn restore_agent_layout(&mut self) {
        self.task_rail.leave_focus_mode();
        if let Some((target, exec)) = self.task_rail.take_maximized()
            && self.selection.selected() == Some(&target)
            && let Some(exec) =
                exec.filter(|id| self.details.current().is_some_and(|d| d.execs().iter().any(|e| &e.id == id)))
        {
            self.show_terminal(&exec);
        }
    }

    pub fn request_agent_focus(&mut self) {
        self.task_rail.want_agent_focus(self.selection.selected().cloned());
        if let Some(d) = self.details.current().filter(|d| Some(d.target()) == self.selection.selected())
            && let Some(id) = d.terminals().into_iter().find(|e| e.is_harness()).map(|e| e.id.clone())
        {
            self.show_terminal(&id);
        }
    }

    /// True once, after a pane click: the caller focuses the live terminal when it is shown.
    pub fn take_terminal_focus(&mut self) -> bool {
        self.task_rail.take_terminal_focus()
    }

    pub fn take_agent_focus(&mut self) -> bool {
        let Some(target) = self.task_rail.agent_focus().cloned() else { return false };
        if self.selection.selected() != Some(&target) {
            self.task_rail.clear_agent_focus();
            return false;
        }
        let Some(d) = self.details.current().filter(|d| d.target() == &target && (d.loaded() || d.error().is_some()))
        else {
            return false;
        };
        if let Some(agent) = d.terminals().into_iter().find(|e| e.is_harness()).map(|e| e.id.clone()) {
            self.show_terminal(&agent);
        }
        self.task_rail.clear_agent_focus();
        true
    }

    pub fn close_task_pane(&mut self) {
        self.task_rail.close_pane();
        if self.details.current().is_some_and(|d| {
            Some(d.target()) == self.selection.selected()
                && d.agent().is_some_and(|agent| d.exec().as_deref() != Some(agent.id.as_str()))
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
        self.task_rail.show_task(pane);
        self.read_task_pane();
    }

    pub fn toggle_task_services(&mut self) {
        if self.task_rail.is_network() {
            self.close_task_pane();
            return;
        }
        let Some(target) = self.selection.selected().cloned() else { return };
        let Some(pane) = self.task_pane(target, Tab::Services) else { return };
        self.task_rail.show_network(pane);
        self.read_task_pane();
    }

    fn task_pane(&mut self, target: BoxRef, tab: Tab) -> Option<Pane> {
        let generation = self.host(&target.host)?.generation();
        Some(self.task_rail.new_pane(generation, target, tab))
    }

    pub fn pick_task_tab(&mut self, tab: Tab) {
        if self.task_rail.pick_tab(tab) {
            self.read_task_pane();
        }
    }

    pub(crate) fn active_task(&self) -> Option<&Pane> {
        let Surface::Task(pane) = self.task_rail.surface() else { return None };
        (self.task_rail_visible()
            && !self.files.visible()
            && self.selection.selected() != Some(pane.target())
            && self.host(&pane.target().host).is_some_and(|h| h.generation() == pane.generation())
            && self.selected_family().is_some_and(|f| f.contains(&pane.target().host, &pane.target().id)))
        .then_some(pane)
    }

    pub(crate) fn task_target(&self, tab: Tab) -> Option<&BoxRef> {
        self.active_task().filter(|pane| pane.tab() == tab).map(|pane| pane.target())
    }

    pub(crate) fn network_pane_visible(&self) -> bool {
        self.task_rail_visible()
            && !self.files.visible()
            && matches!(self.task_rail.surface(), Surface::Network(pane) if Some(pane.target()) == self.selection.selected())
    }

    pub(crate) fn task_service_slot(&self) -> crate::features::services::Slot {
        if self.task_rail.is_network() {
            crate::features::services::Slot::Workspace
        } else {
            crate::features::services::Slot::Task
        }
    }

    pub(crate) fn task_services_key(&self) -> Option<String> {
        (self.network_pane_visible() || self.task_target(Tab::Services).is_some())
            .then(|| self.task_rail.presentation_key())
            .flatten()
    }

    fn task_runtime_ready(&self, target: &BoxRef) -> bool {
        self.find_box(target).is_some_and(|b| b.has_running_runtime()) && !self.is_pending(target)
    }

    pub fn read_task_pane(&mut self) {
        let Some(target) = self.task_rail.surface().pane().map(|pane| pane.target().clone()) else { return };
        let running = self.task_runtime_ready(&target);
        let Some((target, tab)) = self.task_rail.begin_read(running) else { return };
        match tab {
            Tab::Files => {
                if !self.sync_files() && self.task_target(Tab::Files).is_some() {
                    self.load_files(self.files.directory().clone());
                }
            }
            Tab::Services => self.refresh_services_in(self.task_service_slot()),
            Tab::Changes => self.read_task_changes(),
            Tab::Terminal => {
                let terminals_live = self.terminals.live();
                let mut cx = crate::cx!(self);
                self.task_rail.read_terminal(&mut cx, target, running, terminals_live);
                self.settle();
            }
        }
    }

    fn read_task_changes(&mut self) {
        let Some(target) = self.task_target(Tab::Changes).cloned() else { return };
        let mut cx = crate::cx!(self);
        self.task_rail.read_changes(&mut cx, target);
        self.settle();
    }

    pub(super) fn task_changes_wake(&self) -> Option<f64> {
        self.task_target(Tab::Changes)?;
        self.task_rail.changes_wake(self.details_interval(true).is_some())
    }

    pub(super) fn tick_task_changes(&mut self) {
        if self.task_changes_wake().is_some_and(|at| at <= self.now)
            || self
                .active_task()
                .is_some_and(|pane| pane.tab() == Tab::Changes && matches!(pane.changes, Changes::Empty))
        {
            self.read_task_changes();
        }
    }

    pub(super) fn apply_task_rail(&mut self, update: Update) {
        if self.task_rail.apply(self.now, update) {
            self.read_task_changes();
        }
    }

    pub(super) fn reconcile_task_rail(&mut self) -> bool {
        if self.sidebar.mode() != SidebarMode::Inbox && !matches!(self.task_rail.surface(), Surface::Tasks) {
            self.task_rail.close_pane();
            return true;
        }
        if let Some(pane) = self.task_rail.surface().pane() {
            let visible = match self.task_rail.surface() {
                Surface::Task(_) => {
                    self.selection.selected() != Some(pane.target())
                        && self
                            .selected_family()
                            .is_some_and(|family| family.contains(&pane.target().host, &pane.target().id))
                }
                Surface::Network(_) => self.selection.selected() == Some(pane.target()),
                Surface::Tasks => true,
            };
            if !visible || self.host(&pane.target().host).is_none_or(|h| h.generation() != pane.generation()) {
                self.task_rail.close_pane();
                return true;
            }
            if self.task_runtime_ready(pane.target()) != pane.running() {
                self.read_task_pane();
                return true;
            }
        }
        false
    }
}
