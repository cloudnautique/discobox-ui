//! `State`'s side of focus (`features/focus`): focus mode, and who gets the keyboard next.

use super::State;

impl State {
    pub fn in_focus_mode(&self) -> bool {
        self.focus.mode()
    }

    pub fn toggle_focus_mode(&mut self) {
        if self.focus.toggle_mode() {
            self.request_agent_focus();
        }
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
