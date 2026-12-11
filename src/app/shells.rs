//! Shell tabs and split layout. A preview fetches the stored screen without attaching.

use super::{BoxRef, Msg, State};
use crate::client::{ClientError, Operation, Request, decode};
use crate::model::{Exec, Screen};
use rune::TextEdit;
use std::collections::HashMap;

#[derive(Default)]
pub struct ShellLayout {
    pub selected: Option<String>,
    last: Option<String>,
    split: Option<[String; 2]>,
    pub side_by_side: bool,
    names: HashMap<String, String>,
}

impl ShellLayout {
    pub fn visible(&self) -> Vec<&str> {
        let Some(selected) = self.selected.as_deref() else { return Vec::new() };
        if let Some(split) = &self.split
            && split.iter().any(|id| id == selected)
        {
            return split.iter().map(String::as_str).collect();
        }
        vec![selected]
    }

    fn open(&mut self, id: &str) {
        self.selected = Some(id.into());
        self.last = self.selected.clone();
    }

    fn split(&mut self, a: &str, b: &str) {
        self.split = Some([a.into(), b.into()]);
        self.open(b);
    }

    pub fn title(&self, exec: &Exec, terminals: &[Exec]) -> String {
        if let Some(name) = self.names.get(&exec.id) {
            return name.clone();
        }
        let title = exec.title();
        let matches: Vec<_> = terminals.iter().filter(|other| other.is_shell() && other.title() == title).collect();
        if matches.len() > 1
            && let Some(index) = matches.iter().position(|e| e.id == exec.id)
        {
            return format!("{title} {}", index + 1);
        }
        title
    }

    fn reconcile(&mut self, execs: &[Exec]) {
        let exists = |id: &str| execs.iter().any(|e| e.id == id && e.is_shell());
        if self.selected.as_deref().is_some_and(|id| !exists(id)) {
            self.selected = self
                .split
                .as_ref()
                .and_then(|ids| ids.iter().find(|id| exists(id)).cloned())
                .or_else(|| execs.iter().find(|e| e.is_shell()).map(|e| e.id.clone()));
        }
        if self.split.as_ref().is_some_and(|ids| ids.iter().any(|id| !exists(id))) {
            self.split = None;
        }
        if self.last.as_deref().is_some_and(|id| !exists(id)) {
            self.last = self.selected.clone();
        }
        self.names.retain(|id, _| exists(id));
    }
}

#[derive(Default)]
pub struct Preview {
    pub screen: Option<Screen>,
    pub error: Option<String>,
    loading: bool,
    next: f64,
}

pub enum ShellDialog {
    Rename { target: BoxRef, generation: u64, exec: String, name: Box<TextEdit> },
    Close { target: BoxRef, generation: u64, exec: String, title: String, forget: bool },
}

pub enum Update {
    Created { target: BoxRef, generation: u64, split_with: Option<String>, result: Result<Exec, ClientError> },
    Closed { target: BoxRef, generation: u64, exec: String, result: Result<(), ClientError> },
    Preview { target: BoxRef, generation: u64, exec: String, result: Result<Screen, ClientError> },
}

impl State {
    pub fn shell_layout(&self) -> Option<&ShellLayout> {
        self.shell_layouts.get(self.selected.as_ref()?)
    }

    pub fn shell_title(&self, exec: &Exec) -> String {
        self.shell_layout()
            .zip(self.details.as_ref())
            .map_or_else(|| exec.title(), |(layout, d)| layout.title(exec, &d.execs))
    }

    pub fn shell_busy(&self) -> bool {
        self.selected.as_ref().is_some_and(|target| self.shell_operations.contains_key(target))
    }

    pub fn can_new_shell(&self) -> bool {
        !self.shell_busy()
            && self.selected_box().is_some_and(|(h, b)| h.connection.is_connected() && b.has_running_runtime())
    }

    pub fn open_shell_tab(&mut self, exec: &str) {
        let Some(target) = self.selected.clone() else { return };
        if self
            .details
            .as_ref()
            .is_none_or(|d| d.target != target || !d.execs.iter().any(|e| e.id == exec && e.is_shell()))
        {
            return;
        }
        self.shell_layouts.entry(target).or_default().open(exec);
        self.show_terminal(exec);
    }

    /// Make a pane the live terminal: a shell's tab, or the agent. A pane already showing stays.
    pub fn bring_pane_forward(&mut self, exec: &str) {
        let Some(d) = self.details.as_ref() else { return };
        if !d.execs.iter().any(|e| e.id == exec) {
            return;
        }
        // One click: the pane that was clicked also gets the keyboard once it is live.
        self.task_rail.focus_terminal = true;
        if d.exec.as_deref() == Some(exec) {
            return;
        }
        if d.execs.iter().any(|e| e.id == exec && e.is_shell()) {
            self.open_shell_tab(exec);
        } else if d.agent().is_some_and(|e| e.id == exec) {
            // Focus follows once the agent's terminal is live.
            self.request_agent_focus();
        }
    }

    pub fn focus_agent_pane(&mut self) {
        let id = self.details.as_ref().and_then(|d| d.agent()).map(|e| e.id.clone());
        if let Some(id) = id {
            self.show_terminal(&id);
        }
    }

    pub fn hide_shells(&mut self) {
        if let Some(target) = &self.selected
            && let Some(layout) = self.shell_layouts.get_mut(target)
        {
            layout.selected = None;
        }
        self.focus_agent_pane();
    }

    pub fn toggle_shells(&mut self) {
        if self.shell_layout().is_some_and(|layout| layout.selected.is_some()) {
            self.hide_shells();
        } else if let Some(id) = self
            .shell_layout()
            .and_then(|layout| layout.last.clone())
            .or_else(|| self.details.as_ref().and_then(|d| d.execs.iter().find(|e| e.is_shell())).map(|e| e.id.clone()))
        {
            self.open_shell_tab(&id);
        } else {
            self.new_shell(false);
        }
    }

    pub fn move_shell_tab(&mut self, delta: isize) {
        let Some(d) = &self.details else { return };
        let ids: Vec<_> = d.execs.iter().filter(|e| e.is_shell()).map(|e| e.id.clone()).collect();
        let selected = self.shell_layout().and_then(|l| l.selected.clone());
        self.move_terminal_from(&ids, selected.as_deref(), delta);
    }

    pub fn move_shell_pane(&mut self, delta: isize) {
        let Some(d) = &self.details else { return };
        let mut ids: Vec<String> = d.agent().into_iter().map(|e| e.id.clone()).collect();
        if let Some(layout) = self.shell_layout() {
            ids.extend(layout.visible().into_iter().map(str::to_string));
        }
        self.move_terminal_from(&ids, d.exec.clone().as_deref(), delta);
    }

    fn move_terminal_from(&mut self, ids: &[String], selected: Option<&str>, delta: isize) {
        if ids.is_empty() {
            return;
        }
        let at = selected
            .and_then(|id| ids.iter().position(|s| s == id))
            .map_or(if delta < 0 { 0 } else { -1 }, |i| i as isize);
        let next = &ids[(at + delta).rem_euclid(ids.len() as isize) as usize];
        if self.details.as_ref().and_then(|d| d.agent()).is_some_and(|e| &e.id == next) {
            self.focus_agent_pane();
        } else {
            self.open_shell_tab(next);
        }
    }

    pub fn shell_split(&mut self, a: &str, b: &str) {
        let Some(d) = &self.details else { return };
        if a != b && [a, b].iter().all(|id| d.execs.iter().any(|e| &e.id == id && e.is_shell())) {
            self.shell_layouts.entry(d.target.clone()).or_default().split(a, b);
            self.show_terminal(b);
        }
    }

    pub fn shell_orientation(&mut self, side_by_side: bool) {
        let Some(d) = &self.details else { return };
        let layout = self.shell_layouts.entry(d.target.clone()).or_default();
        layout.side_by_side = side_by_side;
    }

    pub fn merge_shells(&mut self) {
        if let Some(target) = &self.selected
            && let Some(layout) = self.shell_layouts.get_mut(target)
        {
            layout.split = None;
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
        let Some(target) = self.selected.clone() else { return };
        let Some(h) = self.host(&target.host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        let split_with = split.then(|| self.shell_layout().and_then(|l| l.selected.clone())).flatten();
        self.shell_operations.insert(target.clone(), generation);
        self.jobs.spawn(move || {
            let req = Request::new(Operation::NewShell).project(project).sandbox(&target.id);
            let result = client.perform(&req).and_then(|body| decode(Operation::NewShell, &body));
            Msg::Shell(Update::Created { target, generation, split_with, result })
        });
    }

    pub fn request_shell_rename(&mut self, id: &str) {
        let Some(d) = &self.details else { return };
        if let Some(e) = d.execs.iter().find(|e| e.id == id && e.is_shell()) {
            self.shell_dialog = Some(ShellDialog::Rename {
                target: d.target.clone(),
                generation: d.generation,
                exec: e.id.clone(),
                name: Box::new(TextEdit::new(self.shell_title(e))),
            });
        }
    }

    pub fn confirm_shell_rename(&mut self) {
        let Some(ShellDialog::Rename { target, generation, exec, name }) = self.shell_dialog.take() else { return };
        if self.selected.as_ref() != Some(&target) || self.host(&target.host).is_none_or(|h| h.generation != generation)
        {
            return;
        }
        let layout = self.shell_layouts.entry(target).or_default();
        let name: String = name.text.trim().chars().take(60).collect();
        if name.is_empty() {
            layout.names.remove(&exec);
        } else {
            layout.names.insert(exec, name);
        }
    }

    pub fn can_close_shell(&self, id: &str) -> bool {
        !self.shell_busy()
            && self.selected_box().is_some_and(|(h, b)| h.connection.is_connected() && b.has_running_runtime())
            && self
                .details
                .as_ref()
                .is_some_and(|d| d.execs.iter().any(|e| e.id == id && e.is_shell() && e.observed_at.is_none()))
    }

    pub fn request_shell_close(&mut self, id: &str) {
        if !self.can_close_shell(id) {
            return;
        }
        let Some(d) = &self.details else { return };
        if let Some(e) = d.execs.iter().find(|e| e.id == id) {
            self.shell_dialog = Some(ShellDialog::Close {
                target: d.target.clone(),
                generation: d.generation,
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
        let Some(ShellDialog::Close { target, generation, exec, forget, .. }) = self.shell_dialog.take() else {
            return;
        };
        if self.selected.as_ref() != Some(&target)
            || self.host(&target.host).is_none_or(|h| h.generation != generation)
            || !self.can_close_shell(&exec)
        {
            return;
        }
        let Some(h) = self.host(&target.host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        if forget {
            self.prefs.confirm_shell_close = false;
            self.prefs_changed();
        }
        self.shell_operations.insert(target.clone(), generation);
        self.jobs.spawn(move || {
            let req = Request::new(Operation::CloseShell).project(project).sandbox(&target.id).exec(&exec);
            let result = client.perform(&req).map(|_| ());
            Msg::Shell(Update::Closed { target, generation, exec, result })
        });
    }

    pub(super) fn reconcile_shells(&mut self) {
        let Some(d) = &mut self.details else { return };
        if d.loaded {
            self.shell_layouts.entry(d.target.clone()).or_default().reconcile(&d.execs);
        }
        d.previews.retain(|id, _| d.execs.iter().any(|e| &e.id == id));
    }

    fn passive_terminals(&self) -> Vec<String> {
        let (Some(d), Some(layout)) = (&self.details, self.shell_layout()) else { return Vec::new() };
        if layout.selected.is_none() {
            return Vec::new();
        }
        layout
            .visible()
            .into_iter()
            .chain(d.agent().map(|e| e.id.as_str()))
            .filter(|id| d.exec.as_deref() != Some(*id))
            .map(str::to_string)
            .collect()
    }

    pub(super) fn shell_preview_wake(&self) -> Option<f64> {
        self.details_interval(true)?;
        let d = self.details.as_ref()?;
        self.passive_terminals()
            .iter()
            .filter_map(|id| d.previews.get(id))
            .filter(|p| !p.loading && p.next.is_finite())
            .map(|p| p.next)
            .reduce(f64::min)
    }

    pub(super) fn tick_shell_previews(&mut self) {
        let ids = self.passive_terminals();
        if ids.is_empty() {
            return;
        }
        let Some(d) = &self.details else { return };
        let target = d.target.clone();
        let Some(h) = self.host(&target.host).filter(|h| h.connection.is_connected()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        let polling = self.details_interval(true).is_some();
        let Some(d) = &mut self.details else { return };
        for exec in ids {
            let preview = d.previews.entry(exec.clone()).or_default();
            let first = preview.screen.is_none() && preview.error.is_none();
            if preview.loading || !first && (!polling || self.now < preview.next) {
                continue;
            }
            preview.loading = true;
            let (client, project, target) = (client.clone(), project.clone(), target.clone());
            self.jobs.spawn(move || {
                let result = client
                    .perform(&Request::new(Operation::Screen).project(project).sandbox(&target.id).exec(&exec))
                    .and_then(|body| decode(Operation::Screen, &body));
                Msg::Shell(Update::Preview { target, generation, exec, result })
            });
        }
    }

    pub(super) fn apply_shell(&mut self, update: Update, now: f64) {
        let (target, generation) = match &update {
            Update::Created { target, generation, .. }
            | Update::Closed { target, generation, .. }
            | Update::Preview { target, generation, .. } => (target, *generation),
        };
        if !matches!(update, Update::Preview { .. }) && self.shell_operations.get(target) == Some(&generation) {
            self.shell_operations.remove(target);
        }
        if self.host(&target.host).is_none_or(|h| h.generation != generation) || self.selected.as_ref() != Some(target)
        {
            return;
        }
        match update {
            Update::Created { split_with, result, .. } => match result {
                Ok(exec) if exec.is_shell() && !exec.id.is_empty() => {
                    let id = exec.id.clone();
                    if let Some(d) = &mut self.details {
                        d.exec_revision += 1;
                        d.loading_execs = false;
                        d.execs.retain(|e| e.id != id);
                        d.execs.push(exec);
                    }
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
                    if let Some(d) = &mut self.details {
                        d.exec_revision += 1;
                        d.loading_execs = false;
                        d.execs.retain(|e| e.id != exec);
                    }
                    self.reconcile_shells();
                    if self.details.as_ref().is_some_and(|d| d.exec.as_deref() == Some(&exec)) {
                        if let Some(id) = self.shell_layout().and_then(|layout| layout.selected.clone()) {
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
                let Some(d) = &mut self.details else { return };
                let running = d.running && d.execs.iter().any(|e| e.id == exec && e.is_running());
                if let Some(p) = d.previews.get_mut(&exec) {
                    p.loading = false;
                    p.next = if running { now + interval } else { f64::INFINITY };
                    match result {
                        Ok(screen) => {
                            p.screen = Some(screen);
                            p.error = None;
                        }
                        Err(e) => p.error = Some(e.message),
                    }
                }
            }
        }
    }
}
