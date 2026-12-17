//! The task rail: a lead's tasks beside its terminal, and the one whose terminal, files, changes
//! or services are open there. Its reads are its own; nothing here selects a box.

use crate::app::BoxRef;
use crate::client::{ClientError, Result};
use crate::features::audit_tools::Session;
use crate::model::{Exec, Screen};

mod read;

/// What the open task shows.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/tasks.ts"))]
#[serde(rename_all = "camelCase")]
pub enum TaskTab {
    /// What it did: only beside a manager's chat (Act 6), where a task opens on it.
    Activity,
    #[default]
    Terminal,
    Files,
    Changes,
    Services,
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
    pub(in crate::features::task_rail) tab: TaskTab,
    pub(in crate::features::task_rail) terminal: Option<Result<TerminalPreview>>,
    generation: u64,
    presentation: u64,
    ticket: u64,
    changes_ticket: u64,
    pub(crate) changes: Changes,
    running: bool,
}

#[derive(Default)]
pub struct TaskRail {
    /// The rail is wanted beside the terminal. Window-wide: it stays while moving between leads,
    /// and shows for the ones that have tasks.
    open: bool,
    pane: Option<Pane>,
    next_ticket: u64,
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

    pub fn tab(&self) -> TaskTab {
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
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
    }

    /// The rail closes, and the task in it.
    pub fn close(&mut self) {
        self.open = false;
        self.pane = None;
    }

    /// The task that is open; none while the rail lists them.
    pub fn pane(&self) -> Option<&Pane> {
        self.pane.as_ref()
    }

    /// Back to the list.
    pub fn close_pane(&mut self) {
        self.pane = None;
    }

    pub fn new_pane(&mut self, generation: u64, target: BoxRef, tab: TaskTab) -> Pane {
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
        self.pane = Some(pane);
    }

    /// Switches the task pane's tab; true when it changed.
    pub fn pick_tab(&mut self, tab: TaskTab) -> bool {
        let Some(pane) = &mut self.pane else { return false };
        let changed = pane.tab != tab;
        pane.tab = tab;
        changed
    }

    /// Names the pane among the ones shown before it, for what hangs off it (its services).
    pub fn presentation_key(&self) -> Option<String> {
        self.pane.as_ref().map(|pane| pane.presentation.to_string())
    }

    /// A read of the open pane begins: whether its box is running is noted, and what it shows.
    pub fn begin_read(&mut self, running: bool) -> Option<(BoxRef, TaskTab)> {
        let pane = self.pane.as_mut()?;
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
        let pane = self.pane.as_ref()?;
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
        let Some(pane) = self.pane.as_mut().filter(|p| p.target == target) else { return false };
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Two reads of the same task's terminal answered out of order: the later one stays.
    #[test]
    fn an_older_terminal_reply_never_replaces_a_newer_one() {
        let target = BoxRef::new("demo", "demo-api");
        let mut rail = TaskRail::default();
        let mut pane = rail.new_pane(1, target.clone(), TaskTab::Terminal);
        pane.ticket = 7;
        rail.show_task(pane);
        let reply = |ticket, exec: &str| Update {
            target: target.clone(),
            generation: 1,
            ticket,
            content: PaneUpdate::Terminal(Ok(TerminalPreview {
                exec: Box::new(Exec { id: exec.into(), ..Exec::default() }),
                screen: None,
            })),
        };
        let shown = |rail: &TaskRail| match rail.pane().unwrap().terminal() {
            Some(Ok(preview)) => Some(preview.exec.id.clone()),
            _ => None,
        };
        rail.apply(0.0, reply(6, "older"));
        assert_eq!(shown(&rail), None, "the newer read is still awaited");
        rail.apply(0.0, reply(7, "newer"));
        rail.apply(0.0, reply(6, "older"));
        assert_eq!(shown(&rail).as_deref(), Some("newer"));
    }
}
