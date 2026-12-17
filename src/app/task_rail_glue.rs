//! `State`'s side of the task rail (`features/task_rail`): when it shows, and what its panes ask of
//! files, services, terminals and the open box's details.

use super::{BoxRef, State};
use crate::features::shell::Page;
use crate::features::task_rail::{Changes, Pane, TaskTab, Update};

impl State {
    /// The open box's family has tasks to list, so the header offers the rail.
    pub fn has_tasks(&self) -> bool {
        self.shell.page() == Page::Box && self.selected_family().is_some_and(|f| f.has_tasks())
    }

    /// The rail shows beside the terminal: wanted, and the box's terminal is what is on screen. A
    /// manager has no rail: its open task shows in the pane beside its chat, unless that is hidden.
    pub fn task_rail_visible(&self) -> bool {
        if self.selected_manager().is_some() {
            return self.shell.page() == Page::Box && !self.in_focus_mode() && !self.shell.pane_hidden();
        }
        self.task_rail.is_open()
            && !self.in_focus_mode()
            && !self.files.visible()
            && !self.worker_page()
            && self.has_tasks()
    }

    /// The header's *Show tasks* / *Hide tasks*.
    pub fn toggle_task_rail(&mut self) {
        if self.task_rail_visible() {
            self.close_task_rail();
            return;
        }
        if !self.has_tasks() {
            return;
        }
        self.task_rail.open();
        self.leave_focus_mode();
        self.show_terminal_tab();
        // The split mounts the terminal again: the keyboard goes back to it.
        self.focus.want_terminal();
    }

    pub fn close_task_rail(&mut self) {
        if self.task_rail.pane().is_some() {
            self.close_task_pane();
        }
        self.task_rail.close();
        self.focus.want_terminal();
    }

    /// Back to the list. The lead is left as it was: attached, with the same terminal in front.
    /// The keyboard stays in the rail (`ui::psycho::tasks::back` puts it on the
    /// card): given to the lead's terminal, the next Esc would interrupt its agent.
    pub fn close_task_pane(&mut self) {
        self.task_rail.close_pane();
    }

    /// Shows a task of the open box's family in the rail. The lead and the open box have their own
    /// terminal already.
    pub fn open_task(&mut self, target: BoxRef) {
        self.open_task_on(target, TaskTab::Terminal);
    }

    /// Shows a task of the open box's family, on `tab`.
    pub(super) fn open_task_on(&mut self, target: BoxRef, tab: TaskTab) {
        if self.selection.selected() == Some(&target)
            || !self.selected_family().is_some_and(|family| {
                family.lead.key() != (target.host.as_str(), target.id.as_str())
                    && family.contains(&target.host, &target.id)
            })
        {
            return;
        }
        let Some(generation) = self.host(&target.host).map(|h| h.generation()) else { return };
        let pane = self.task_rail.new_pane(generation, target, tab);
        self.task_rail.show_task(pane);
        self.read_task_pane();
    }

    pub fn pick_task_tab(&mut self, tab: TaskTab) {
        if self.task_rail.pick_tab(tab) {
            self.read_task_pane();
        }
    }

    /// The rail's *Start Box*, for the task it named when it was drawn.
    pub fn start_task(&mut self, target: &BoxRef) {
        if self.active_task().is_some_and(|pane| pane.target() == target) {
            self.box_action(target, "start", None);
        }
    }

    /// The rail's *Review approvals*, likewise.
    pub fn review_task_approvals(&mut self, target: &BoxRef) {
        if self.active_task().is_some_and(|pane| pane.target() == target) {
            self.open_box_approvals(target.host.clone(), target.id.clone());
        }
    }

    /// The open task, while the rail shows it.
    pub(crate) fn active_task(&self) -> Option<&Pane> {
        let pane = self.task_rail.pane()?;
        (self.task_rail_visible()
            && self.selection.selected() != Some(pane.target())
            && self.host(&pane.target().host).is_some_and(|h| h.generation() == pane.generation())
            && self.selected_family().is_some_and(|f| f.contains(&pane.target().host, &pane.target().id)))
        .then_some(pane)
    }

    pub(crate) fn task_target(&self, tab: TaskTab) -> Option<&BoxRef> {
        self.active_task().filter(|pane| pane.tab() == tab).map(|pane| pane.target())
    }

    /// Names the Services tab on screen, so a press from an earlier one is refused.
    pub(crate) fn task_services_key(&self) -> Option<String> {
        self.task_target(TaskTab::Services)?;
        self.task_rail.presentation_key()
    }

    fn task_runtime_ready(&self, target: &BoxRef) -> bool {
        self.find_box(target).is_some_and(|b| b.has_running_runtime()) && !self.is_pending(target)
    }

    pub fn read_task_pane(&mut self) {
        let Some(target) = self.task_rail.pane().map(|pane| pane.target().clone()) else { return };
        let running = self.task_runtime_ready(&target);
        let Some((target, tab)) = self.task_rail.begin_read(running) else { return };
        match tab {
            TaskTab::Files => {
                if !self.sync_files() && self.task_target(TaskTab::Files).is_some() {
                    self.load_files(self.files.directory().clone());
                }
            }
            TaskTab::Services => self.refresh_services_in(crate::features::services::Slot::Task),
            TaskTab::Changes => self.read_task_changes(),
            // What it did comes from the inventory and the requests, which are read anyway.
            TaskTab::Activity => {}
            TaskTab::Terminal => {
                let terminals_live = self.terminals.live();
                let mut cx = crate::cx!(self);
                self.task_rail.read_terminal(&mut cx, target, running, terminals_live);
                self.settle();
            }
        }
    }

    fn read_task_changes(&mut self) {
        let Some(target) = self.task_target(TaskTab::Changes).cloned() else { return };
        let mut cx = crate::cx!(self);
        self.task_rail.read_changes(&mut cx, target);
        self.settle();
    }

    pub(super) fn task_changes_wake(&self) -> Option<f64> {
        self.task_target(TaskTab::Changes)?;
        self.task_rail.changes_wake(self.details_interval(true).is_some())
    }

    pub(super) fn tick_task_changes(&mut self) {
        if self.task_changes_wake().is_some_and(|at| at <= self.now)
            || self
                .active_task()
                .is_some_and(|pane| pane.tab() == TaskTab::Changes && matches!(pane.changes, Changes::Empty))
        {
            self.read_task_changes();
        }
    }

    pub(super) fn apply_task_rail(&mut self, update: Update) {
        if self.task_rail.apply(self.now, update) {
            self.read_task_changes();
        }
    }

    /// Closes a task that left the open box's family, and reads one again when it starts or stops.
    pub(super) fn reconcile_task_rail(&mut self) -> bool {
        let Some(pane) = self.task_rail.pane() else { return false };
        let target = pane.target();
        let here = self.selection.selected() != Some(target)
            && self.selected_family().is_some_and(|family| family.contains(&target.host, &target.id))
            && self.host(&target.host).is_some_and(|h| h.generation() == pane.generation());
        if !here {
            self.task_rail.close_pane();
            return true;
        }
        if self.task_runtime_ready(target) != pane.running() {
            self.read_task_pane();
            return true;
        }
        false
    }
}
