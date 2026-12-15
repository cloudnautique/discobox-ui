//! Where the keyboard is wanted next: focus mode (the sidebar hides) and the agent's terminal.

use crate::app::BoxRef;

#[derive(Default)]
pub struct Focus {
    mode: bool,
    agent: Option<BoxRef>,
    /// A click on a pane wants the keyboard once that pane's terminal is the live one.
    terminal: bool,
}

impl Focus {
    pub fn mode(&self) -> bool {
        self.mode
    }

    /// Flips focus mode; true when it is now on.
    pub fn toggle_mode(&mut self) -> bool {
        self.mode = !self.mode;
        self.mode
    }

    pub fn leave_mode(&mut self) {
        self.mode = false;
    }

    /// The agent of `target` takes the keyboard once its terminal is live.
    pub fn want_agent(&mut self, target: Option<BoxRef>) {
        self.agent = target;
    }

    pub fn agent(&self) -> Option<&BoxRef> {
        self.agent.as_ref()
    }

    pub fn clear_agent(&mut self) {
        self.agent = None;
    }

    /// A click on a pane wants the keyboard once that pane's terminal is the live one.
    pub fn want_terminal(&mut self) {
        self.terminal = true;
    }

    /// True once, after a pane click.
    pub fn take_terminal(&mut self) -> bool {
        std::mem::take(&mut self.terminal)
    }
}
