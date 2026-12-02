use super::{BoxRef, State};
use crate::model::{Exec, Lifecycle};
use crate::terminal::Terminal;

impl State {
    fn demo_terminal(&self) -> Option<(&BoxRef, &Exec)> {
        let (host, sandbox) = self.selected_box()?;
        let details = self.details.as_ref()?;
        if !host.is_demo()
            || sandbox.lifecycle() != Lifecycle::Running
            || Some(&details.target) != self.selected.as_ref()
        {
            return None;
        }
        let exec = details.shown().filter(|exec| exec.id != "primary" && exec.tty && exec.is_running())?;
        Some((&details.target, exec))
    }

    pub(super) fn sync_terminal(&mut self) -> bool {
        if self.terminal().is_some() {
            return false;
        }
        let previous_size = self.terminal.as_ref().map(|(_, _, term)| term.size());
        self.terminal = self.demo_terminal().map(|(target, exec)| {
            let mut terminal = Terminal::demo(exec.is_harness());
            if let Some(size) = previous_size {
                terminal.resize(size);
            }
            (target.clone(), exec.id.clone(), terminal)
        });
        previous_size.is_some() || self.terminal.is_some()
    }

    pub fn terminal(&self) -> Option<&Terminal> {
        let (target, exec) = self.demo_terminal()?;
        self.terminal.as_ref().filter(|(t, e, _)| t == target && e == &exec.id).map(|(_, _, term)| term)
    }

    pub fn terminal_scope(&self) -> Option<(BoxRef, String)> {
        let (target, exec) = self.demo_terminal()?;
        Some((target.clone(), exec.id.clone()))
    }

    pub fn terminal_mut(&mut self) -> Option<&mut Terminal> {
        self.terminal()?;
        self.terminal.as_mut().map(|(_, _, term)| term)
    }
}
