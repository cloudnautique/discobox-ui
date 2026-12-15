//! Shell tabs and split layout. A preview fetches the stored screen without attaching.

use crate::app::BoxRef;
use crate::client::ClientError;
use crate::model::{Exec, Screen};
use rune::TextEdit;
use std::collections::HashMap;

#[derive(Default)]
pub struct ShellLayout {
    selected: Option<String>,
    last: Option<String>,
    split: Option<[String; 2]>,
    side_by_side: bool,
    names: HashMap<String, String>,
}

impl ShellLayout {
    /// The shell tab in front, if any.
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// The shell tab last in front.
    pub fn last(&self) -> Option<&str> {
        self.last.as_deref()
    }

    pub fn side_by_side(&self) -> bool {
        self.side_by_side
    }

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

pub enum ShellDialog {
    Rename { target: BoxRef, generation: u64, exec: String, name: Box<TextEdit> },
    Close { target: BoxRef, generation: u64, exec: String, title: String, forget: bool },
}

pub enum Update {
    Created { target: BoxRef, generation: u64, split_with: Option<String>, result: Result<Exec, ClientError> },
    Closed { target: BoxRef, generation: u64, exec: String, result: Result<(), ClientError> },
    Preview { target: BoxRef, generation: u64, exec: String, result: Result<Screen, ClientError> },
}

/// The shell tabs and splits of each box, and the shell operations in flight.
#[derive(Default)]
pub struct Shells {
    layouts: HashMap<BoxRef, ShellLayout>,
    /// A new or closing shell is on its way: the host generation it was asked of.
    operations: HashMap<BoxRef, u64>,
    dialog: Option<ShellDialog>,
}

impl Shells {
    pub fn layout(&self, target: &BoxRef) -> Option<&ShellLayout> {
        self.layouts.get(target)
    }

    pub fn open(&mut self, target: &BoxRef, exec: &str) {
        self.layouts.entry(target.clone()).or_default().open(exec);
    }

    /// Puts the shell tabs away; their layout is kept.
    pub fn hide(&mut self, target: &BoxRef) {
        if let Some(layout) = self.layouts.get_mut(target) {
            layout.selected = None;
        }
    }

    pub fn split(&mut self, target: &BoxRef, a: &str, b: &str) {
        self.layouts.entry(target.clone()).or_default().split(a, b);
    }

    pub fn merge(&mut self, target: &BoxRef) {
        if let Some(layout) = self.layouts.get_mut(target) {
            layout.split = None;
        }
    }

    pub fn set_side_by_side(&mut self, target: &BoxRef, side_by_side: bool) {
        self.layouts.entry(target.clone()).or_default().side_by_side = side_by_side;
    }

    /// Names a shell (at most 60 characters); an empty name goes back to its own title.
    pub fn rename(&mut self, target: &BoxRef, exec: String, name: &str) {
        let layout = self.layouts.entry(target.clone()).or_default();
        let name: String = name.trim().chars().take(60).collect();
        if name.is_empty() {
            layout.names.remove(&exec);
        } else {
            layout.names.insert(exec, name);
        }
    }

    pub fn reconcile(&mut self, target: &BoxRef, execs: &[Exec]) {
        self.layouts.entry(target.clone()).or_default().reconcile(execs);
    }

    pub fn busy(&self, target: &BoxRef) -> bool {
        self.operations.contains_key(target)
    }

    /// A shell operation on `target` begins, asked of connection `generation`.
    pub fn begin(&mut self, target: BoxRef, generation: u64) {
        self.operations.insert(target, generation);
    }

    /// Its answer arrived: the operation ends, if it is still the one begun.
    pub fn finish(&mut self, target: &BoxRef, generation: u64) {
        if self.operations.get(target) == Some(&generation) {
            self.operations.remove(target);
        }
    }

    pub fn forget_host(&mut self, host: &str) {
        self.operations.retain(|target, _| target.host != host);
    }

    pub fn dialog(&self) -> Option<&ShellDialog> {
        self.dialog.as_ref()
    }

    pub fn dialog_mut(&mut self) -> Option<&mut ShellDialog> {
        self.dialog.as_mut()
    }

    pub fn set_dialog(&mut self, dialog: ShellDialog) {
        self.dialog = Some(dialog);
    }

    pub fn take_dialog(&mut self) -> Option<ShellDialog> {
        self.dialog.take()
    }

    pub fn close_dialog(&mut self) {
        self.dialog = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_for_an_older_connection_leaves_the_operation_in_flight() {
        let target = BoxRef::new("h", "b");
        let mut shells = Shells::default();
        shells.begin(target.clone(), 2);
        shells.finish(&target, 1);
        assert!(shells.busy(&target));
        shells.finish(&target, 2);
        assert!(!shells.busy(&target));
    }

    #[test]
    fn a_blank_name_goes_back_to_the_shells_own_title() {
        let target = BoxRef::new("h", "b");
        let mut shells = Shells::default();
        shells.rename(&target, "e1".into(), &format!("  {}  ", "x".repeat(80)));
        assert_eq!(shells.layout(&target).unwrap().names["e1"].len(), 60);
        shells.rename(&target, "e1".into(), "   ");
        assert!(shells.layout(&target).unwrap().names.is_empty());
    }
}
