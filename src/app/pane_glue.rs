//! `State`'s side of the pane beside a manager's chat (`features/shell/pane.rs`): what it shows,
//! and moving between Summary, the manager and its tasks. A task in the pane is the task rail's
//! open task.

use super::{BoxRef, State};
use crate::features::shell::{ManagerPaneTab, PaneShows};
use crate::features::task_rail::TaskTab;

impl State {
    /// What the pane beside the selected manager's chat shows; none when no manager is open or
    /// the panel icon hid the pane.
    pub fn pane_shows(&self) -> Option<PaneShows> {
        self.selected_manager()?;
        if self.shell.pane_hidden() || self.in_focus_mode() {
            return None;
        }
        if self.active_task().is_some() {
            return Some(PaneShows::Task);
        }
        Some(self.shell.pane_manager_tab(&self.view()).map_or(PaneShows::Summary, PaneShows::Manager))
    }

    /// The manager on one of its tabs in the pane, in place of a task.
    pub fn show_manager_in_pane(&mut self, tab: ManagerPaneTab) {
        if self.selected_manager().is_none() {
            return;
        }
        self.task_rail.close_pane();
        self.shelling(|sh, cx| sh.show_manager_in_pane(cx, tab));
        match tab {
            ManagerPaneTab::Terminal => self.focus.want_terminal(),
            ManagerPaneTab::Services => self.refresh_services_in(crate::features::services::Slot::Workspace),
            ManagerPaneTab::Files | ManagerPaneTab::Details => {}
        }
    }

    /// ✕, Esc, or *Terminal* pressed again: the pane goes back to Summary.
    pub fn pane_to_summary(&mut self) {
        self.task_rail.close_pane();
        self.shelling(|sh, cx| sh.pane_to_summary(cx));
    }

    /// The header's *Terminal* and ⌘2: the manager's terminal in the pane, or Summary again.
    pub fn toggle_manager_terminal(&mut self) {
        if self.selected_manager().is_none() {
            return;
        }
        if self.pane_shows() == Some(PaneShows::Manager(ManagerPaneTab::Terminal)) {
            self.pane_to_summary();
        } else {
            self.show_manager_in_pane(ManagerPaneTab::Terminal);
        }
    }

    /// A task row, in the chat or in Summary: the task in the pane, on Activity. Only a task of the
    /// open manager.
    pub fn open_task_in_pane(&mut self, target: BoxRef) {
        if self.selected_manager().is_none() {
            return;
        }
        self.shelling(|sh, cx| sh.pane_to_summary(cx));
        self.shell.show_pane();
        self.open_task_on(target, TaskTab::Activity);
    }

    /// The panel icon: hides the pane, or shows it again where it was.
    pub fn toggle_pane(&mut self) {
        self.shell.toggle_pane_hidden();
    }
}
