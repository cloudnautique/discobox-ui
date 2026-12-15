//! The terminals: the panes the workspace and the task rail show, the live sessions behind them
//! and the hidden ones kept warm. The state is private. What `State` knows and the feature must
//! not reach for (which box and exec the selection, the details and the task rail want in each
//! slot, which exec has ended) is handed to it as `Inputs`, built by `State` for each call; the
//! computers come as a slice and the clock and jobs through `Cx`.

use crate::app::{BoxRef, Host, Msg};
use crate::client::attach::{Event, Status};
use crate::features::shell::Page;

mod pane;
mod read;
mod sync;
#[cfg(test)]
mod tests;
use pane::{Live, Pane};
#[cfg(test)]
pub(crate) use tests::TerminalFixture;

pub(crate) const HIDDEN_SESSION_LIMIT: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Workspace,
    Task,
}

impl Slot {
    pub(crate) const ALL: [Self; 2] = [Self::Workspace, Self::Task];

    fn index(self) -> usize {
        match self {
            Slot::Workspace => 0,
            Slot::Task => 1,
        }
    }
}

/// Which terminal a pane shows: a box, its exec, and the connection it was made on.
#[derive(Clone, PartialEq, Eq)]
pub struct Scope {
    pub(super) target: BoxRef,
    pub(super) exec: String,
    pub(super) generation: u64,
    pub(super) project: Option<String>,
}

/// A running terminal a slot wants shown, as `State` found it.
#[derive(Clone, Debug)]
pub struct Want {
    pub(crate) target: BoxRef,
    pub(crate) exec: String,
    /// The exec is a harness (the demo draws a different screen for it).
    pub(crate) harness: bool,
}

/// The exec list of the box whose details are loaded, for telling that a pane's exec has ended.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub(crate) target: BoxRef,
    pub(crate) loaded: bool,
    pub(crate) running: Vec<String>,
}

/// What `State` hands the feature for one call.
#[derive(Clone, Debug)]
pub struct Inputs {
    /// What each slot wants shown, by `Slot::index`.
    pub(crate) want: [Option<Want>; 2],
    /// The box a slot is about to show, while its exec list loads.
    pub(crate) pending: [Option<BoxRef>; 2],
    pub(crate) details: Option<Loaded>,
    pub(crate) page: Page,
    /// For the diagnostics log only: what is selected, attached, and shown by the details.
    pub(crate) selected: Option<BoxRef>,
    pub(crate) live: Option<BoxRef>,
    pub(crate) shown: Option<(String, bool, bool)>,
}

/// What a terminal's session brings back.
pub enum TerminalsMsg {
    Event { scope: Scope, event: Event },
}

impl TerminalsMsg {
    /// The connection a terminal's event came over.
    pub fn asked_of(&self) -> Option<(&str, u64)> {
        match self {
            TerminalsMsg::Event { scope, .. } => Some((&scope.target.host, scope.generation)),
        }
    }
}

impl From<TerminalsMsg> for Msg {
    fn from(m: TerminalsMsg) -> Msg {
        Msg::Terminals(Box::new(m))
    }
}

/// The computers, and whether the window is hidden, for the calls that don't take a `Cx`.
#[derive(Clone, Copy)]
pub struct Env<'a> {
    pub(crate) hosts: &'a [Host],
    pub(crate) hidden: bool,
}

#[derive(Default)]
pub struct Terminals {
    workspace: Option<Pane>,
    task: Option<Pane>,
    cache: Vec<Pane>,
    /// Sessions dial the server; off for headless scenes and snapshots.
    live: bool,
    /// The saved-output strip is open for this slot.
    previous_open: Option<Slot>,
}

impl Terminals {
    /// Whether sessions dial the server.
    pub fn live(&self) -> bool {
        self.live
    }

    pub fn set_live(&mut self, on: bool) {
        self.live = on;
    }

    pub fn previous_open(&self) -> Option<Slot> {
        self.previous_open
    }

    pub fn set_previous_open(&mut self, slot: Option<Slot>) {
        self.previous_open = slot;
    }

    fn slot(&self, slot: Slot) -> &Option<Pane> {
        match slot {
            Slot::Workspace => &self.workspace,
            Slot::Task => &self.task,
        }
    }

    fn slot_mut(&mut self, slot: Slot) -> &mut Option<Pane> {
        match slot {
            Slot::Workspace => &mut self.workspace,
            Slot::Task => &mut self.task,
        }
    }

    /// What a session brought back; true when something shown changed.
    pub fn update(&mut self, env: Env, inputs: &Inputs, msg: TerminalsMsg) -> bool {
        let TerminalsMsg::Event { scope, event } = msg;
        self.apply(env, inputs, &scope, event)
    }

    /// Headless scenes exercise the strip without dialing an endpoint.
    pub fn scene(&mut self, status: Status) {
        if let Some(pane) = &mut self.workspace {
            pane.set_scene(status);
        }
    }

    /// A pane in the workspace slot, for tests.
    #[cfg(test)]
    pub(crate) fn has_workspace_pane(&self) -> bool {
        self.workspace.is_some()
    }

    #[cfg(test)]
    pub(crate) fn has_task_pane(&self) -> bool {
        self.task.is_some()
    }

    #[cfg(test)]
    pub(crate) fn cached(&self) -> usize {
        self.cache.len()
    }
}
