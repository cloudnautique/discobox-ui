//! `State`'s side of the managers (`features/managers`): which managers' folders are on screen
//! (it takes the shell and Home to say), and the calls that read them.

use super::{BoxRef, State};
use crate::cx;
use crate::features::managers::{ManagerFiles, ManagersMsg};

impl State {
    pub fn manager_files(&self, target: &BoxRef) -> Option<&ManagerFiles> {
        self.managers.files(target)
    }

    /// The selected manager's folders are on screen: one of its pages, or the panel.
    fn manager_files_wanted(&self) -> bool {
        self.selected_manager().is_some_and(|(_, b)| b.has_running_runtime())
            && (self.manager_tab().is_page() || self.panel_showing())
    }

    /// The managers whose folders are on screen: the selected one's page or panel, and on Home
    /// every running manager in scope. A stopped manager isn't read.
    fn manager_files_targets(&self) -> Vec<BoxRef> {
        let mut out: Vec<BoxRef> =
            self.selection.selected().cloned().filter(|_| self.manager_files_wanted()).into_iter().collect();
        if self.home_showing() {
            let tree = crate::features::managers::derive(self.scoped_hosts().filter(|h| h.connection().is_connected()));
            for m in tree.managers.iter().filter(|m| m.b.has_running_runtime()) {
                let target = BoxRef::new(m.host.id(), &m.b.id);
                if !out.contains(&target) {
                    out.push(target);
                }
            }
        }
        out
    }

    /// Reads the managers' folders while they show, and again every few seconds.
    pub(super) fn tick_manager_files(&mut self, now: f64) -> bool {
        let targets = self.manager_files_targets();
        let mut cx = cx!(self);
        self.managers.tick(&mut cx, &targets, now);
        self.settle();
        false
    }

    /// When the shown managers' folders are next due.
    pub fn manager_files_wake(&self) -> Option<f64> {
        self.managers.wake(&self.manager_files_targets())
    }

    /// A report on the Reports page.
    pub fn select_manager_report(&mut self, path: &str) {
        let Some(target) = self.selection.selected().cloned().filter(|_| self.selected_manager().is_some()) else {
            return;
        };
        let targets = self.manager_files_targets();
        let now = self.now;
        let mut cx = cx!(self);
        self.managers.select_report(&mut cx, &target, path, &targets, now);
        self.settle();
    }

    /// How many managers Home asks about recognising.
    pub fn managers_to_recognise(&self) -> usize {
        self.managers.to_recognise(&self.view())
    }

    /// The answer to *Recognise existing managers*.
    pub fn recognise_managers(&mut self, all: bool) {
        let mut cx = cx!(self);
        self.managers.recognise(&mut cx, all);
        self.settle();
    }

    pub(super) fn update_managers(&mut self, msg: ManagersMsg) {
        let mut cx = cx!(self);
        self.managers.update(&mut cx, msg);
        self.settle();
    }

    /// Both folders read as empty, for tests.
    #[cfg(test)]
    pub fn set_manager_files_empty_for_test(&mut self, target: &BoxRef) {
        let generation = self.host(&target.host).map_or(0, |h| h.generation());
        self.managers.set_empty_for_test(target, generation);
    }

    #[cfg(test)]
    pub fn clear_manager_files_for_test(&mut self) {
        self.managers.clear_for_test();
    }
}
