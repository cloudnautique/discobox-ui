//! `State`'s side of the shell tabs (`features/shells`): what needs the open box's details, the
//! terminals and the server.

use super::{Msg, State};
use crate::features::details::Preview;
use crate::features::shells::{ShellDialog, ShellLayout, Update};
use crate::model::Exec;
use rune::TextEdit;

impl State {
    pub fn shell_layout(&self) -> Option<&ShellLayout> {
        self.shells.layout(self.selection.selected()?)
    }

    pub fn shell_title(&self, exec: &Exec) -> String {
        self.shell_layout()
            .zip(self.details.current())
            .map_or_else(|| exec.title(), |(layout, d)| layout.title(exec, d.execs()))
    }

    pub fn shell_busy(&self) -> bool {
        self.selection.selected().is_some_and(|target| self.shells.busy(target))
    }

    pub fn can_new_shell(&self) -> bool {
        !self.shell_busy()
            && self.selected_box().is_some_and(|(h, b)| h.connection().is_connected() && b.has_running_runtime())
    }

    pub fn open_shell_tab(&mut self, exec: &str) {
        let Some(target) = self.selection.selected().cloned() else { return };
        if self
            .details
            .current()
            .is_none_or(|d| d.target() != &target || !d.execs().iter().any(|e| e.id == exec && e.is_shell()))
        {
            return;
        }
        self.shells.open(&target, exec);
        self.show_terminal(exec);
    }

    /// Make a pane the live terminal: a shell's tab, or the agent. A pane already showing stays.
    pub fn bring_pane_forward(&mut self, exec: &str) {
        let Some(d) = self.details.current() else { return };
        if !d.execs().iter().any(|e| e.id == exec) {
            return;
        }
        // One click: the pane that was clicked also gets the keyboard once it is live.
        self.task_rail.want_terminal_focus();
        if d.exec().as_deref() == Some(exec) {
            return;
        }
        if d.execs().iter().any(|e| e.id == exec && e.is_shell()) {
            self.open_shell_tab(exec);
        } else if d.agent().is_some_and(|e| e.id == exec) {
            // Focus follows once the agent's terminal is live.
            self.request_agent_focus();
        }
    }

    pub fn focus_agent_pane(&mut self) {
        let id = self.details.current().and_then(|d| d.agent()).map(|e| e.id.clone());
        if let Some(id) = id {
            self.show_terminal(&id);
        }
    }

    pub fn hide_shells(&mut self) {
        if let Some(target) = self.selection.selected() {
            self.shells.hide(target);
        }
        self.focus_agent_pane();
    }

    pub fn toggle_shells(&mut self) {
        if self.shell_layout().is_some_and(|layout| layout.selected().is_some()) {
            self.hide_shells();
        } else if let Some(id) = self.shell_layout().and_then(|layout| layout.last().map(str::to_owned)).or_else(|| {
            self.details.current().and_then(|d| d.execs().iter().find(|e| e.is_shell())).map(|e| e.id.clone())
        }) {
            self.open_shell_tab(&id);
        } else {
            self.new_shell(false);
        }
    }

    pub fn move_shell_tab(&mut self, delta: isize) {
        let Some(d) = self.details.current() else { return };
        let ids: Vec<_> = d.execs().iter().filter(|e| e.is_shell()).map(|e| e.id.clone()).collect();
        let selected = self.shell_layout().and_then(|l| l.selected().map(str::to_owned));
        self.move_terminal_from(&ids, selected.as_deref(), delta);
    }

    pub fn move_shell_pane(&mut self, delta: isize) {
        let Some(d) = self.details.current() else { return };
        let mut ids: Vec<String> = d.agent().into_iter().map(|e| e.id.clone()).collect();
        if let Some(layout) = self.shell_layout() {
            ids.extend(layout.visible().into_iter().map(str::to_string));
        }
        self.move_terminal_from(&ids, d.exec().clone().as_deref(), delta);
    }

    fn move_terminal_from(&mut self, ids: &[String], selected: Option<&str>, delta: isize) {
        if ids.is_empty() {
            return;
        }
        let at = selected
            .and_then(|id| ids.iter().position(|s| s == id))
            .map_or(if delta < 0 { 0 } else { -1 }, |i| i as isize);
        let next = &ids[(at + delta).rem_euclid(ids.len() as isize) as usize];
        if self.details.current().and_then(|d| d.agent()).is_some_and(|e| &e.id == next) {
            self.focus_agent_pane();
        } else {
            self.open_shell_tab(next);
        }
    }

    pub fn shell_split(&mut self, a: &str, b: &str) {
        let Some(d) = self.details.current() else { return };
        if a != b && [a, b].iter().all(|id| d.execs().iter().any(|e| &e.id == id && e.is_shell())) {
            self.shells.split(d.target(), a, b);
            self.show_terminal(b);
        }
    }

    pub fn shell_orientation(&mut self, side_by_side: bool) {
        let Some(d) = self.details.current() else { return };
        self.shells.set_side_by_side(d.target(), side_by_side);
    }

    pub fn merge_shells(&mut self) {
        if let Some(target) = self.selection.selected() {
            self.shells.merge(target);
        }
    }

    pub fn set_pane_fraction(&mut self, key: &str, value: f32) {
        self.prefs.pane_fractions.insert(key.into(), f64::from(value));
        self.prefs_changed();
    }

    pub fn new_shell(&mut self, split: bool) {
        if !self.can_new_shell() {
            return;
        }
        let Some(target) = self.selection.selected().cloned() else { return };
        let Some(h) = self.host(&target.host) else { return };
        let Some(project) = h.project_id().map(str::to_owned) else { return };
        let (client, generation) = (h.transport().clone(), h.generation());
        let split_with = split.then(|| self.shell_layout().and_then(|l| l.selected().map(str::to_owned))).flatten();
        self.shells.begin(target.clone(), generation);
        self.jobs.spawn(move || {
            let result =
                crate::api::Api::new(client, project).new_shell(&target.id).map_err(crate::client::ClientError::from);
            Msg::Shell(Update::Created { target, generation, split_with, result })
        });
    }

    pub fn request_shell_rename(&mut self, id: &str) {
        let Some(d) = self.details.current() else { return };
        if let Some(e) = d.execs().iter().find(|e| e.id == id && e.is_shell()) {
            self.shells.set_dialog(ShellDialog::Rename {
                target: d.target().clone(),
                generation: d.generation(),
                exec: e.id.clone(),
                name: Box::new(TextEdit::new(self.shell_title(e))),
            });
        }
    }

    pub fn confirm_shell_rename(&mut self) {
        let Some(ShellDialog::Rename { target, generation, exec, name }) = self.shells.take_dialog() else { return };
        if self.selection.selected() != Some(&target)
            || self.host(&target.host).is_none_or(|h| h.generation() != generation)
        {
            return;
        }
        self.shells.rename(&target, exec, &name.text);
    }

    pub fn can_close_shell(&self, id: &str) -> bool {
        !self.shell_busy()
            && self.selected_box().is_some_and(|(h, b)| h.connection().is_connected() && b.has_running_runtime())
            && self
                .details
                .current()
                .is_some_and(|d| d.execs().iter().any(|e| e.id == id && e.is_shell() && e.observed_at.is_none()))
    }

    pub fn request_shell_close(&mut self, id: &str) {
        if !self.can_close_shell(id) {
            return;
        }
        let Some(d) = self.details.current() else { return };
        if let Some(e) = d.execs().iter().find(|e| e.id == id) {
            self.shells.set_dialog(ShellDialog::Close {
                target: d.target().clone(),
                generation: d.generation(),
                exec: e.id.clone(),
                title: self.shell_title(e),
                forget: false,
            });
            if !self.prefs.confirm_shell_close {
                self.confirm_shell_close();
            }
        }
    }

    pub fn confirm_shell_close(&mut self) {
        let Some(ShellDialog::Close { target, generation, exec, forget, .. }) = self.shells.take_dialog() else {
            return;
        };
        if self.selection.selected() != Some(&target)
            || self.host(&target.host).is_none_or(|h| h.generation() != generation)
            || !self.can_close_shell(&exec)
        {
            return;
        }
        let Some(h) = self.host(&target.host) else { return };
        let Some(project) = h.project_id().map(str::to_owned) else { return };
        let (client, generation) = (h.transport().clone(), h.generation());
        if forget {
            self.prefs.confirm_shell_close = false;
            self.prefs_changed();
        }
        self.shells.begin(target.clone(), generation);
        self.jobs.spawn(move || {
            let result = crate::api::Api::new(client, project)
                .close_shell(&target.id, &exec)
                .map_err(crate::client::ClientError::from);
            Msg::Shell(Update::Closed { target, generation, exec, result })
        });
    }

    pub(super) fn reconcile_shells(&mut self) {
        if let Some(d) = self.details.current().filter(|d| d.loaded()) {
            self.shells.reconcile(d.target(), d.execs());
        }
        self.details.prune_previews();
    }

    fn passive_terminals(&self) -> Vec<String> {
        let (Some(d), Some(layout)) = (self.details.current(), self.shell_layout()) else { return Vec::new() };
        if layout.selected().is_none() {
            return Vec::new();
        }
        layout
            .visible()
            .into_iter()
            .chain(d.agent().map(|e| e.id.as_str()))
            .filter(|id| d.exec().as_deref() != Some(*id))
            .map(str::to_string)
            .collect()
    }

    pub(super) fn shell_preview_wake(&self) -> Option<f64> {
        self.details_interval(true)?;
        let d = self.details.current()?;
        self.passive_terminals().iter().filter_map(|id| d.previews().get(id)).filter_map(Preview::due).reduce(f64::min)
    }

    pub(super) fn tick_shell_previews(&mut self) {
        let ids = self.passive_terminals();
        if ids.is_empty() {
            return;
        }
        let polling = self.details_interval(true).is_some();
        let mut cx = crate::cx!(self);
        self.details.tick_previews(&mut cx, ids, polling);
        self.settle();
    }

    pub(super) fn apply_shell(&mut self, update: Update, now: f64) {
        let (target, generation) = match &update {
            Update::Created { target, generation, .. }
            | Update::Closed { target, generation, .. }
            | Update::Preview { target, generation, .. } => (target.clone(), *generation),
        };
        if !matches!(update, Update::Preview { .. }) {
            self.shells.finish(&target, generation);
        }
        if self.host(&target.host).is_none_or(|h| h.generation() != generation)
            || self.selection.selected() != Some(&target)
            // The pane may still follow the box that was selected a moment ago (details are
            // re-pointed on the tick): the new shell shows up in the next read of this one.
            || !self.details.current().is_some_and(|d| d.target() == &target && d.generation() == generation)
        {
            return;
        }
        match update {
            Update::Created { split_with, result, .. } => match result {
                Ok(exec) if exec.is_shell() && !exec.id.is_empty() => {
                    let id = exec.id.clone();
                    self.details.shell_made(&target, generation, exec);
                    self.open_shell_tab(&id);
                    if let Some(other) = split_with {
                        self.shell_split(&other, &id);
                    }
                    self.reload_screen();
                }
                Ok(_) => self.notice = Some(("The server returned an invalid shell.".into(), true)),
                Err(e) => {
                    self.notice = Some((e.message, true));
                    self.reload_screen();
                }
            },
            Update::Closed { exec, result, .. } => match result {
                Ok(()) => {
                    self.details.shell_closed(&target, generation, &exec);
                    self.reconcile_shells();
                    if self.details.current().is_some_and(|d| d.exec().as_deref() == Some(&exec)) {
                        if let Some(id) = self.shell_layout().and_then(|layout| layout.selected().map(str::to_owned)) {
                            self.open_shell_tab(&id);
                        } else {
                            self.focus_agent_pane();
                        }
                    }
                    self.reload_screen();
                }
                Err(e) => self.notice = Some((e.message, true)),
            },
            Update::Preview { exec, result, .. } => {
                let interval = self.details_interval(true).unwrap_or(f64::INFINITY);
                self.details.preview_arrived(&exec, result, now, interval);
            }
        }
    }
}
