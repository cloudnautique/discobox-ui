//! `State`'s side of focus (`features/focus`): focus mode, and who gets the keyboard next.

use super::State;
use crate::features::focus::{Front, Over};
use crate::features::shell::WorkerTab;

impl State {
    pub fn in_focus_mode(&self) -> bool {
        self.focus.mode()
    }

    /// *Maximize Agent*, or the layout back. Only a box's workspace has an agent to maximize: a page
    /// over its terminal gives way to it first.
    pub fn toggle_focus_mode(&mut self) {
        if self.in_focus_mode() {
            self.leave_focus_mode();
            return;
        }
        let Some(target) = self.selection.selected().cloned() else { return };
        if self.on_onboarding_agent() || self.on_signin() {
            return;
        }
        let page = if self.worker_page() {
            Some(Over::Activity)
        } else {
            Some(self.manager_tab()).filter(|tab| tab.is_page()).map(Over::Manager)
        };
        let front = Front {
            target,
            exec: self.details.current().and_then(|d| d.exec().clone()),
            files: self.files.visible(),
            page,
        };
        self.files.set_visible(false);
        self.show_terminal_tab();
        self.focus.enter_mode(Some(front));
        self.request_agent_focus();
    }

    /// Ends focus mode and brings back what it covered, if its box is still the open one: the
    /// terminal that was in front, when the box still has it, Files, and the page over them.
    pub(super) fn leave_focus_mode(&mut self) {
        let Some(front) = self.focus.leave_mode() else { return };
        if self.selection.selected() != Some(&front.target) {
            return;
        }
        if let Some(exec) = front.exec
            && self.details.current().is_some_and(|d| d.execs().iter().any(|e| e.id == exec))
        {
            self.show_terminal(&exec);
            if front.page.is_none() {
                self.focus.want_terminal();
            }
        }
        if front.files {
            self.files.set_visible(true);
            self.sync_files();
        }
        match front.page {
            Some(Over::Manager(tab)) => self.set_manager_tab(tab),
            Some(Over::Activity) => self.set_worker_tab(WorkerTab::Activity),
            None => {}
        }
    }

    /// Only the agent's terminal shows: focus mode, until a companion shell is brought forward.
    pub fn agent_alone(&self) -> bool {
        self.in_focus_mode() && self.details.current().and_then(|d| d.shown()).is_none_or(|e| e.is_harness())
    }

    pub fn request_agent_focus(&mut self) {
        self.focus.want_agent(self.selection.selected().cloned());
        if let Some(d) = self.details.current().filter(|d| Some(d.target()) == self.selection.selected())
            && let Some(id) = d.terminals().into_iter().find(|e| e.is_harness()).map(|e| e.id.clone())
        {
            self.show_terminal(&id);
        }
    }

    /// True once, after a pane click: the caller focuses the live terminal when it is shown.
    pub fn take_terminal_focus(&mut self) -> bool {
        self.focus.take_terminal()
    }

    pub fn take_agent_focus(&mut self) -> bool {
        let Some(target) = self.focus.agent().cloned() else { return false };
        if self.selection.selected() != Some(&target) {
            self.focus.clear_agent();
            return false;
        }
        let Some(d) = self.details.current().filter(|d| d.target() == &target && (d.loaded() || d.error().is_some()))
        else {
            return false;
        };
        if let Some(agent) = d.terminals().into_iter().find(|e| e.is_harness()).map(|e| e.id.clone()) {
            self.show_terminal(&agent);
        }
        self.focus.clear_agent();
        true
    }
}
