use super::{Action, Boxes, Summary, Target, valid_name};
use crate::cx::View;
use rune::TextEdit;

pub struct ActionSheet {
    pub(in crate::features::boxes) id: u64,
    pub(crate) action: Action,
    pub(super) targets: Vec<Target>,
    pub(crate) computer: String,
    pub(super) generation: u64,
    pub(crate) input: TextEdit,
    pub(crate) started: Option<f64>,
    pub(crate) progress: usize,
    pub(crate) summary: Option<Summary>,
    pub(crate) failure: Option<String>,
}

impl ActionSheet {
    /// The boxes the sheet is about.
    pub fn targets(&self) -> &[Target] {
        &self.targets
    }

    pub fn working(&self) -> bool {
        self.started.is_some() && self.summary.is_none() && self.failure.is_none()
    }
}

pub struct Run {
    pub(super) sheet: u64,
    pub(super) action: Action,
    pub(super) targets: Vec<Target>,
    pub(super) generation: u64,
    pub(super) next: usize,
    pub(super) accepted: usize,
    pub(super) failures: Vec<(String, String)>,
}

impl Boxes {
    /// Why the open sheet can't go ahead now, in words.
    pub fn unavailable(&self, v: &View) -> Option<&'static str> {
        let sheet = self.sheet.as_ref()?;
        let host = &sheet.targets()[0].id.host;
        if v.host(host).is_none_or(|h| !h.connection().is_connected() || h.generation() != sheet.generation) {
            return Some("This computer disconnected or reconnected. Cancel and choose the task again.");
        }
        if sheet.targets().len() == 1 {
            let target = &sheet.targets()[0].id;
            if v.host(host).and_then(|h| h.find(&target.id)).is_none_or(|b| !sheet.action.available(b)) {
                return Some("The task’s state changed. This action is no longer available.");
            }
            if self.is_pending(target) {
                return Some("An action is already in progress for this task.");
            }
        } else if sheet.targets().iter().any(|t| !self.can_act(v, &t.id, sheet.action)) {
            return Some("The selection changed. Refresh the workspace and select again.");
        }
        if self.run.is_some() {
            return Some("Another action is already in progress.");
        }
        None
    }

    pub fn can_submit(&self, v: &View) -> bool {
        self.sheet.as_ref().is_some_and(|sheet| {
            !sheet.working()
                && sheet.summary.is_none()
                && self.unavailable(v).is_none()
                && match sheet.action {
                    Action::Purge => sheet.input.text == "DELETE",
                    Action::Rename => valid_name(&sheet.input.text),
                    _ => true,
                }
        })
    }
}
