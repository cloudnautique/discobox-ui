//! `State`'s side of the managers (`features/managers`): which managers' folders are on screen
//! (it takes the shell and Home to say), and the calls that read them.

use super::{BoxRef, State};
use crate::cx;
use crate::features::managers::{ManagerFiles, ManagersMsg};

impl State {
    pub fn manager_files(&self, target: &BoxRef) -> Option<&ManagerFiles> {
        self.managers.files(target)
    }

    /// The selected manager's folders are on screen: its reports, its chat, or the pane's Summary.
    fn manager_files_wanted(&self) -> bool {
        self.selected_manager().is_some_and(|(_, b)| b.has_running_runtime())
    }

    /// The managers whose folders are on screen: the selected one's page or panel, and on Home and
    /// the Tasks page (its *Next:*) every running manager in scope. A stopped manager isn't read.
    fn manager_files_targets(&self) -> Vec<BoxRef> {
        let mut out: Vec<BoxRef> =
            self.selection.selected().cloned().filter(|_| self.manager_files_wanted()).into_iter().collect();
        // Home's reads of every running manager are scheduled ones: Manual refresh and Pause
        // details switch them off (sec3:t7). The open manager's own page is the person looking.
        let policy = self.prefs.discobox_refresh_policy;
        if (self.home_showing() || self.taskboard_showing()) && !policy.manual && !policy.pause_details {
            for h in self.scoped_hosts().filter(|h| h.connection().is_connected()) {
                for m in crate::features::managers::live_managers(h).filter(|m| m.has_running_runtime()) {
                    let target = BoxRef::new(h.id(), &m.id);
                    if !out.contains(&target) {
                        out.push(target);
                    }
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

    /// The managers Home asks about recognising, as listed.
    pub fn managers_to_recognise(&self) -> Vec<crate::features::managers::Candidate> {
        self.managers.to_recognise(&self.view())
    }

    /// How many managers there are to ask about, listed or not.
    pub fn managers_unrecorded(&self) -> usize {
        self.managers.unrecorded_in_scope(&self.view())
    }

    /// A tick on the *Recognise existing managers* list.
    pub fn toggle_recognise_manager(&mut self, host: String, id: String) {
        self.managers.toggle_recognise(host, id);
    }

    /// The answer to *Recognise existing managers*: the ids it showed ticked (none is *Not now*).
    pub fn recognise_managers(&mut self, ids: Vec<(String, String)>) {
        let mut cx = cx!(self);
        self.managers.recognise(&mut cx, ids);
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
    pub fn set_manager_wakes_for_test(&mut self, target: &BoxRef, wakes: &[(&str, f64)]) {
        self.managers.set_wakes_for_test(target, wakes);
    }

    #[cfg(test)]
    pub fn clear_manager_files_for_test(&mut self) {
        self.managers.clear_for_test();
    }
}
