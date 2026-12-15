//! Where the keyboard is wanted next: focus mode (*Maximize Agent*: the sidebar, the task rail and
//! the companion shells hide) and the agent's terminal.

use crate::app::BoxRef;
use crate::features::shell::ManagerTab;

/// A page that stood in for the box's terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    /// A manager's Overview, Reports or Jobs.
    Manager(ManagerTab),
    /// A worker's Activity.
    Activity,
}

/// What focus mode covers on the box it began on, to bring back after it.
pub struct Front {
    pub target: BoxRef,
    /// The terminal that was in front.
    pub exec: Option<String>,
    /// Files was open. It is set aside, not closed: it keeps its folder and its running transfer.
    pub files: bool,
    /// The page that was in front of the terminal.
    pub page: Option<Over>,
}

#[derive(Default)]
pub struct Focus {
    mode: bool,
    front: Option<Front>,
    agent: Option<BoxRef>,
    /// A click on a pane wants the keyboard once that pane's terminal is the live one.
    terminal: bool,
}

impl Focus {
    pub fn mode(&self) -> bool {
        self.mode
    }

    /// Focus mode begins; `front` is what it covers.
    pub fn enter_mode(&mut self, front: Option<Front>) {
        self.mode = true;
        self.front = front;
    }

    /// Focus mode ends; returns what it covered.
    pub fn leave_mode(&mut self) -> Option<Front> {
        self.mode = false;
        self.front.take()
    }

    /// The box whose Files is set aside until focus mode ends.
    pub fn files_aside(&self) -> Option<&BoxRef> {
        self.front.as_ref().filter(|front| front.files).map(|front| &front.target)
    }

    /// Files was opened or closed by hand meanwhile: there is nothing to bring back.
    pub fn forget_files(&mut self) {
        if let Some(front) = &mut self.front {
            front.files = false;
        }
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
