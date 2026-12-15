//! `State`'s side of focus (`features/focus`): focus mode, and who gets the keyboard next.

use super::State;
use crate::features::focus::Front;

impl State {
    pub fn in_focus_mode(&self) -> bool {
        self.focus.mode()
    }

    pub fn toggle_focus_mode(&mut self) {
        if self.in_focus_mode() {
            self.leave_focus_mode();
            return;
        }
        let front = self.selection.selected().cloned().map(|target| Front {
            target,
            exec: self.details.current().and_then(|d| d.exec().clone()),
            files: self.files.visible(),
        });
        self.files.set_visible(false);
        self.focus.enter_mode(front);
        self.request_agent_focus();
    }

    /// Ends focus mode and brings back what it covered, if its box is still the open one: the
    /// terminal that was in front, when the box still has it, and Files.
    pub(super) fn leave_focus_mode(&mut self) {
        let Some(front) = self.focus.leave_mode() else { return };
        if self.selection.selected() != Some(&front.target) {
            return;
        }
        if let Some(exec) = front.exec
            && self.details.current().is_some_and(|d| d.execs().iter().any(|e| e.id == exec))
        {
            self.show_terminal(&exec);
            self.focus.want_terminal();
        }
        if front.files {
            self.files.set_visible(true);
            self.sync_files();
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
