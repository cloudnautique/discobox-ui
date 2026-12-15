//! Where the keyboard is wanted next: focus mode (*Maximize Agent*: the sidebar, the task rail and
//! the companion shells hide) and the agent's terminal.

use crate::app::BoxRef;

#[derive(Default)]
pub struct Focus {
    mode: bool,
    /// The box and terminal that were in front when focus mode began, to bring back after it.
    front: Option<(BoxRef, String)>,
    agent: Option<BoxRef>,
    /// A click on a pane wants the keyboard once that pane's terminal is the live one.
    terminal: bool,
}

impl Focus {
    pub fn mode(&self) -> bool {
        self.mode
    }

    /// Focus mode begins; `front` is the terminal it covers.
    pub fn enter_mode(&mut self, front: Option<(BoxRef, String)>) {
        self.mode = true;
        self.front = front;
    }

    /// Focus mode ends; returns the terminal that was in front before it.
    pub fn leave_mode(&mut self) -> Option<(BoxRef, String)> {
        self.mode = false;
        self.front.take()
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
