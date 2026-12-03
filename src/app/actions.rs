//! Box action availability, confirmation, and a sequential batch on one computer.

use super::{BoxRef, State};
use crate::client::ClientError;
use crate::model::Sandbox;
use rune::{Mods, TextEdit};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
    Restart,
    Archive,
    Restore,
    Upgrade,
    Repair,
    Purge,
    Rename,
}

impl Action {
    pub const ALL: [Self; 9] = [
        Self::Start,
        Self::Stop,
        Self::Restart,
        Self::Archive,
        Self::Restore,
        Self::Upgrade,
        Self::Repair,
        Self::Purge,
        Self::Rename,
    ];
    pub const BULK: [Self; 6] = [Self::Start, Self::Stop, Self::Archive, Self::Restore, Self::Upgrade, Self::Repair];

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Archive => "archive",
            Self::Restore => "unarchive",
            Self::Upgrade => "upgrade",
            Self::Repair => "repair",
            Self::Purge => "purge",
            Self::Rename => "rename",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Stop => "Stop",
            Self::Restart => "Restart",
            Self::Archive => "Archive",
            Self::Restore => "Restore",
            Self::Upgrade => "Upgrade",
            Self::Repair => "Repair",
            Self::Purge => "Purge",
            Self::Rename => "Rename",
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Self::Start => "Start this box and its harness.",
            Self::Stop => "Stop this box and its running processes. Workspace data is kept.",
            Self::Restart => "Restart this box and its harness.",
            Self::Archive => {
                "Remove the container and keep its workspace data. You can restore the box from Archived. Running processes will end."
            }
            Self::Restore => "Recreate the container using its retained data. The restored box is left stopped.",
            Self::Upgrade => {
                "Rebuild on the harness’s current image. Workspace data, sources, caches, and secrets are kept. Running processes end; packages and files elsewhere in the container are lost."
            }
            Self::Repair => {
                "Rebuild and start this box on the harness’s current image. Workspace data and uncommitted changes survive. Running processes and disposable container state are replaced."
            }
            Self::Purge => {
                "Permanently delete this box, its workspace, configuration, and secrets. This cannot be undone."
            }
            Self::Rename => {
                "Set a name for this box. Renaming a stopped box starts it so the name can be written into its workspace."
            }
        }
    }

    pub fn available(self, b: &Sandbox) -> bool {
        if b.is_transitioning() || b.is_deleted() {
            return false;
        }
        if b.is_archived() {
            return matches!(self, Self::Restore | Self::Purge);
        }
        match self {
            Self::Start => !b.has_running_runtime() && b.runtime.state == "ready",
            Self::Stop | Self::Restart => b.is_running(),
            Self::Archive | Self::Rename | Self::Upgrade | Self::Repair => true,
            Self::Restore | Self::Purge => false,
        }
    }
}

pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}

#[derive(Clone)]
pub struct Target {
    pub id: BoxRef,
    pub title: String,
    pub pool: Option<String>,
}

pub struct Summary {
    pub accepted: usize,
    pub failures: Vec<(String, String)>,
}

pub struct ActionSheet {
    pub id: u64,
    pub action: Action,
    pub targets: Vec<Target>,
    pub computer: String,
    generation: u64,
    pub input: TextEdit,
    pub started: Option<f64>,
    pub progress: usize,
    pub summary: Option<Summary>,
    pub failure: Option<String>,
}

impl ActionSheet {
    pub fn working(&self) -> bool {
        self.started.is_some() && self.summary.is_none() && self.failure.is_none()
    }

    pub fn unavailable(&self, s: &State) -> Option<&'static str> {
        let host = &self.targets[0].id.host;
        if s.host(host).is_none_or(|h| !h.connection.is_connected() || h.generation != self.generation) {
            return Some("This computer disconnected or reconnected. Cancel and choose the box again.");
        }
        if self.targets.len() == 1 {
            let target = &self.targets[0].id;
            if s.host(host).and_then(|h| h.find(&target.id)).is_none_or(|b| !self.action.available(b)) {
                return Some("The box’s state changed. This action is no longer available.");
            }
            if s.is_pending(target) {
                return Some("An action is already in progress for this box.");
            }
        } else if self.targets.iter().any(|t| !s.can_box_action(&t.id, self.action)) {
            return Some("The selection changed. Refresh the workspace and select again.");
        }
        if s.action_run.is_some() {
            return Some("Another action is already in progress.");
        }
        None
    }

    pub fn can_submit(&self, s: &State) -> bool {
        !self.working()
            && self.summary.is_none()
            && self.unavailable(s).is_none()
            && match self.action {
                Action::Purge => self.input.text == "DELETE",
                Action::Rename => valid_name(&self.input.text),
                _ => true,
            }
    }
}

pub struct Run {
    sheet: u64,
    action: Action,
    targets: Vec<Target>,
    generation: u64,
    next: usize,
    accepted: usize,
    failures: Vec<(String, String)>,
}

impl State {
    pub fn can_box_action(&self, target: &BoxRef, action: Action) -> bool {
        self.can_dispatch_action(target, action)
            && self.action_run.as_ref().is_none_or(|run| !run.targets.iter().any(|t| &t.id == target))
    }

    pub(super) fn can_dispatch_action(&self, target: &BoxRef, action: Action) -> bool {
        !self.is_pending(target)
            && self.host(&target.host).is_some_and(|h| {
                h.connection.is_connected()
                    && h.project_id.is_some()
                    && h.find(&target.id).is_some_and(|b| action.available(b))
            })
    }

    pub fn click_box_row(&mut self, target: BoxRef, mods: Mods) {
        let add = mods.primary();
        let previous = self.selected.as_ref().filter(|id| id.host == target.host).cloned();
        if mods.shift
            && let Some(previous) = previous.as_ref()
        {
            let anchor = self.box_selection_anchor.as_ref().filter(|id| id.host == target.host).unwrap_or(previous);
            let rows: Vec<_> = self
                .sidebar_rows()
                .into_iter()
                .filter_map(|row| match row {
                    super::SidebarRow::Box { host, b, .. } if host.id == target.host => {
                        Some(BoxRef::new(&host.id, &b.id))
                    }
                    _ => None,
                })
                .collect();
            if let (Some(a), Some(b)) =
                (rows.iter().position(|id| id == anchor), rows.iter().position(|id| id == &target))
            {
                self.box_selection_anchor = Some(anchor.clone());
                self.box_selection = rows[a.min(b)..=a.max(b)].to_vec();
                self.select(target);
                return;
            }
        }
        if add {
            self.box_selection.retain(|id| id.host == target.host);
            if self.box_selection.is_empty()
                && let Some(previous) = previous
                && previous != target
            {
                self.box_selection.push(previous);
            }
            if let Some(i) = self.box_selection.iter().position(|id| id == &target) {
                self.box_selection.remove(i);
                if let Some(remaining) = self.box_selection.last().cloned() {
                    self.select_preview(remaining);
                    return;
                }
            } else {
                self.box_selection.push(target.clone());
            }
        } else {
            self.box_selection = vec![target.clone()];
        }
        self.box_selection_anchor = Some(target.clone());
        self.select(target);
    }

    pub fn context_click_box_row(&mut self, target: BoxRef) {
        if !self.box_selection.contains(&target) {
            self.box_selection = vec![target.clone()];
            self.box_selection_anchor = Some(target.clone());
            if self.selected.as_ref() != Some(&target) {
                self.select_preview(target);
            }
        }
    }

    pub fn visible_box_selection(&self) -> Vec<BoxRef> {
        let visible = self.visible_boxes();
        self.box_selection
            .iter()
            .filter(|id| visible.iter().any(|(h, b)| h.id == id.host && b.id == id.id))
            .cloned()
            .collect()
    }

    pub fn select_all_boxes(&mut self) {
        let host = self.active_host().map(|h| h.id.clone());
        let mut targets: Vec<_> = self
            .visible_boxes()
            .iter()
            .filter(|(h, _)| Some(&h.id) == host.as_ref())
            .map(|(h, b)| BoxRef::new(&h.id, &b.id))
            .collect();
        if targets.is_empty()
            && let Some((h, _)) = self.visible_boxes().first()
        {
            targets = self
                .visible_boxes()
                .iter()
                .filter(|(other, _)| other.id == h.id)
                .map(|(h, b)| BoxRef::new(&h.id, &b.id))
                .collect();
        }
        self.box_selection = targets;
        if let Some(first) = self.box_selection.first().cloned() {
            self.box_selection_anchor = Some(first.clone());
            self.select_preview(first);
        }
    }

    pub fn open_box_action(&mut self, action: Action, ids: Vec<BoxRef>) {
        let mut seen = std::collections::HashSet::new();
        let ids: Vec<_> = ids.into_iter().filter(|id| seen.insert(id.clone())).collect();
        let Some(first) = ids.first() else { return };
        if self.action_sheet.is_some()
            || ids.iter().any(|id| id.host != first.host || !self.can_box_action(id, action))
            || (ids.len() > 1 && !Action::BULK.contains(&action) && action != Action::Purge)
        {
            return;
        }
        let Some(host) = self.host(&first.host) else { return };
        let targets: Vec<_> = ids
            .into_iter()
            .filter_map(|id| {
                let b = host.find(&id.id)?;
                Some(Target { id, title: b.title().into(), pool: b.pool_id.clone() })
            })
            .collect();
        if targets.is_empty() {
            return;
        }
        let generation = host.generation;
        let computer = host.name.clone();
        let input = TextEdit::new(if action == Action::Rename { targets[0].title.as_str() } else { "" });
        self.action_sheet_id += 1;
        self.action_sheet = Some(ActionSheet {
            id: self.action_sheet_id,
            action,
            targets,
            computer,
            generation,
            input,
            started: None,
            progress: 0,
            summary: None,
            failure: None,
        });
    }

    pub fn submit_action_sheet(&mut self) {
        let Some(sheet) = self.action_sheet.as_ref().filter(|sheet| sheet.can_submit(self)) else { return };
        let name = (sheet.action == Action::Rename).then(|| sheet.input.text.trim().to_string());
        self.action_run = Some(Run {
            sheet: sheet.id,
            action: sheet.action,
            targets: sheet.targets.clone(),
            generation: sheet.generation,
            next: 0,
            accepted: 0,
            failures: Vec::new(),
        });
        let sheet = self.action_sheet.as_mut().unwrap();
        sheet.started = Some(self.now);
        sheet.failure = None;
        self.advance_box_actions(name);
    }

    fn advance_box_actions(&mut self, name: Option<String>) {
        let Some(mut run) = self.action_run.take() else { return };
        while let Some(target) = run.targets.get(run.next) {
            let current = self.host(&target.id.host).is_some_and(|h| h.generation == run.generation);
            run.next += 1;
            if current && self.can_dispatch_action(&target.id, run.action) {
                let id = target.id.clone();
                let (action, sheet) = (run.action, run.sheet);
                self.action_run = Some(run);
                self.dispatch_box_action(&id, action, name, Some(sheet));
                return;
            }
            run.failures.push((target.title.clone(), "The box or connection changed. No request was sent.".into()));
        }
        self.finish_box_actions(run);
    }

    pub(super) fn apply_box_action_progress(&mut self, sheet: u64, target: &BoxRef, result: Result<(), ClientError>) {
        let Some(run) = self.action_run.as_mut().filter(|r| r.sheet == sheet) else { return };
        if let Err(error) = result {
            let title = run.targets[run.next - 1].title.clone();
            run.failures.push((title, error.message));
        } else {
            run.accepted += 1;
            self.box_selection.retain(|id| id != target);
        }
        if let Some(d) = self.action_sheet.as_mut().filter(|d| d.id == sheet) {
            d.progress = run.next;
        }
        self.advance_box_actions(None);
    }

    fn finish_box_actions(&mut self, run: Run) {
        let count = run.targets.len();
        let summary = Summary { accepted: run.accepted, failures: run.failures };
        let failure_message = |title: &str, error: &str| {
            format!("{} “{title}”: {error} Check the box’s current state before trying again.", run.action.title())
        };
        if let Some(sheet) = self.action_sheet.as_mut().filter(|d| d.id == run.sheet) {
            if count > 1 && (run.action != Action::Purge || !summary.failures.is_empty()) {
                sheet.summary = Some(summary);
            } else if let Some((title, error)) = summary.failures.first() {
                sheet.failure = Some(failure_message(title, error));
            } else {
                self.action_sheet = None;
            }
        } else if let Some((title, error)) = summary.failures.first() {
            self.notice = Some((failure_message(title, error), true));
        }
        let host = &run.targets[0].id.host;
        if self.host(host).is_some_and(|h| h.connection.is_connected() && h.generation == run.generation) {
            self.refresh_host(host);
        }
    }

    pub(super) fn invalidate_box_actions(&mut self, host: &str) {
        self.pending_actions.retain(|(b, _)| b.host != host);
        if self.action_run.as_ref().is_some_and(|run| run.targets[0].id.host == host)
            && let Some(mut run) = self.action_run.take()
        {
            for target in &run.targets[run.next.saturating_sub(1)..] {
                run.failures
                    .push((target.title.clone(), "The connection changed. Check the box’s current state.".into()));
            }
            self.finish_box_actions(run);
        }
    }

    pub(super) fn action_sheet_wake(&self) -> Option<f64> {
        let sheet = self.action_sheet.as_ref().filter(|s| s.working())?;
        sheet.started.map(|at| at + 10.0).filter(|at| *at > self.now)
    }
}
