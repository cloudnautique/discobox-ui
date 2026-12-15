//! Independent task reads and the lead's focus and maximization state.

use crate::app::BoxRef;
use crate::client::{ClientError, Result};
use crate::features::audit_tools::Session;
use crate::model::{Exec, Screen};

mod read;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Terminal,
    Files,
    Changes,
    Services,
}

impl Tab {
    pub const ALL: [(Tab, &'static str); 4] =
        [(Tab::Terminal, "Terminal"), (Tab::Files, "Files"), (Tab::Changes, "Changes"), (Tab::Services, "Services")];
}

pub struct TerminalPreview {
    pub(crate) exec: Box<Exec>,
    pub(crate) screen: Option<Result<Screen>>,
}

#[derive(Default)]
pub enum Changes {
    #[default]
    Empty,
    Loading,
    NoSaved,
    Session(Box<Session>),
    Error(ClientError),
}

pub struct Pane {
    pub(in crate::features::task_rail) target: BoxRef,
    pub(in crate::features::task_rail) tab: Tab,
    pub(in crate::features::task_rail) terminal: Option<Result<TerminalPreview>>,
    generation: u64,
    presentation: u64,
    ticket: u64,
    changes_ticket: u64,
    pub(crate) changes: Changes,
    running: bool,
}

#[derive(Default)]
pub enum Surface {
    #[default]
    Tasks,
    Task(Pane),
    Network(Pane),
}

impl Surface {
    pub fn pane(&self) -> Option<&Pane> {
        match self {
            Self::Task(p) | Self::Network(p) => Some(p),
            Self::Tasks => None,
        }
    }

    fn pane_mut(&mut self) -> Option<&mut Pane> {
        match self {
            Self::Task(p) | Self::Network(p) => Some(p),
            Self::Tasks => None,
        }
    }
}

#[derive(Default)]
pub struct TaskRail {
    surface: Surface,
    next_ticket: u64,
    focus_mode: bool,
    maximized: Option<Maximized>,
    focus_agent: Option<BoxRef>,
    /// A click on a pane wants the keyboard once that pane's terminal is the live one.
    focus_terminal: bool,
}

struct Maximized {
    target: BoxRef,
    exec: Option<String>,
}

pub struct Update {
    target: BoxRef,
    generation: u64,
    ticket: u64,
    content: PaneUpdate,
}

impl Update {
    /// The connection it was asked of.
    pub fn asked_of(&self) -> (&str, u64) {
        (&self.target.host, self.generation)
    }
}

enum PaneUpdate {
    Terminal(Result<TerminalPreview>),
    Changes(Result<Option<Box<Exec>>>),
    ChangesScreen(Result<Screen>),
}

impl Pane {
    pub fn terminal(&self) -> &Option<Result<TerminalPreview>> {
        &self.terminal
    }

    pub fn target(&self) -> &BoxRef {
        &self.target
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// The connection the pane was opened on.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Its box had a live runtime when last looked at.
    pub fn running(&self) -> bool {
        self.running
    }
}

impl TaskRail {
    pub fn surface(&self) -> &Surface {
        &self.surface
    }

    pub fn is_network(&self) -> bool {
        matches!(self.surface, Surface::Network(_))
    }

    pub fn is_maximized(&self) -> bool {
        self.maximized.is_some()
    }

    pub fn focus_mode(&self) -> bool {
        self.focus_mode
    }

    /// Flips focus mode; true when it is now on.
    pub fn toggle_focus_mode(&mut self) -> bool {
        self.focus_mode = !self.focus_mode;
        self.focus_mode
    }

    pub fn leave_focus_mode(&mut self) {
        self.focus_mode = false;
    }

    pub fn maximize(&mut self, target: BoxRef, exec: Option<String>) {
        self.maximized = Some(Maximized { target, exec });
    }

    /// The box and terminal that were in front before the agent was maximized.
    pub fn take_maximized(&mut self) -> Option<(BoxRef, Option<String>)> {
        self.maximized.take().map(|m| (m.target, m.exec))
    }

    /// The agent of `target` takes the keyboard once its terminal is live.
    pub fn want_agent_focus(&mut self, target: Option<BoxRef>) {
        self.focus_agent = target;
    }

    pub fn agent_focus(&self) -> Option<&BoxRef> {
        self.focus_agent.as_ref()
    }

    pub fn clear_agent_focus(&mut self) {
        self.focus_agent = None;
    }

    /// A click on a pane wants the keyboard once that pane's terminal is the live one.
    pub fn want_terminal_focus(&mut self) {
        self.focus_terminal = true;
    }

    /// True once, after a pane click.
    pub fn take_terminal_focus(&mut self) -> bool {
        std::mem::take(&mut self.focus_terminal)
    }

    pub fn close_pane(&mut self) {
        self.surface = Surface::Tasks;
    }

    pub fn new_pane(&mut self, generation: u64, target: BoxRef, tab: Tab) -> Pane {
        self.next_ticket += 1;
        Pane {
            target,
            tab,
            terminal: None,
            generation,
            presentation: self.next_ticket,
            ticket: 0,
            changes_ticket: 0,
            changes: Changes::Empty,
            running: false,
        }
    }

    pub fn show_task(&mut self, pane: Pane) {
        self.surface = Surface::Task(pane);
    }

    pub fn show_network(&mut self, pane: Pane) {
        self.surface = Surface::Network(pane);
    }

    /// Switches the task pane's tab; true when it changed.
    pub fn pick_tab(&mut self, tab: Tab) -> bool {
        let Surface::Task(pane) = &mut self.surface else { return false };
        let changed = pane.tab != tab;
        pane.tab = tab;
        changed
    }

    /// Names the pane among the ones shown before it, for what hangs off it (its services).
    pub fn presentation_key(&self) -> Option<String> {
        self.surface.pane().map(|pane| pane.presentation.to_string())
    }

    /// A read of the open pane begins: whether its box is running is noted, and what it shows.
    pub fn begin_read(&mut self, running: bool) -> Option<(BoxRef, Tab)> {
        let pane = self.surface.pane_mut()?;
        let became_running = running && !pane.running;
        pane.running = running;
        if became_running {
            pane.changes = Changes::Empty;
            pane.changes_ticket = 0;
        }
        Some((pane.target.clone(), pane.tab))
    }

    /// When the Changes tab's terminal wants reading again.
    pub fn changes_wake(&self, polling: bool) -> Option<f64> {
        if !polling {
            return None;
        }
        let pane = self.surface.pane()?;
        match &pane.changes {
            Changes::Session(session) if pane.running || session.screen.is_none() && session.error.is_none() => {
                session.screen_wake()
            }
            _ => None,
        }
    }

    /// Takes in an answer; true when the Changes terminal should be read again.
    pub fn apply(&mut self, now: f64, update: Update) -> bool {
        let Update { target, generation, ticket, content } = update;
        let Some(pane) = self.surface.pane_mut().filter(|p| p.target == target) else { return false };
        match content {
            PaneUpdate::Terminal(result) if pane.ticket == ticket => pane.terminal = Some(result),
            PaneUpdate::Changes(result) if pane.changes_ticket == ticket => {
                pane.changes = match result {
                    Ok(Some(exec)) => Changes::Session(Box::new(Session::new(target, generation, ticket, *exec, now))),
                    Ok(None) => Changes::NoSaved,
                    Err(e) => Changes::Error(e),
                };
                return matches!(pane.changes, Changes::Session(_));
            }
            PaneUpdate::ChangesScreen(result) if pane.changes_ticket == ticket => {
                if let Changes::Session(session) = &mut pane.changes {
                    session.apply_screen(result, now);
                }
            }
            _ => {}
        }
        false
    }
}
