//! The sidebar's Archived section: whether it is open, and which archived boxes are ticked for
//! Purge. A tick is a person's deliberate choice and nothing here makes one for them.

use super::Boxes;
use crate::app::BoxRef;
use crate::cx::{Cx, View};
use crate::model::Sandbox;

impl Boxes {
    pub fn archived_open(&self) -> bool {
        self.archived_open
    }

    /// The ticked boxes, whether or not they are in view.
    pub fn picks(&self) -> &[BoxRef] {
        &self.picks
    }

    pub fn is_picked(&self, target: &BoxRef) -> bool {
        self.picks.contains(target)
    }

    /// What the preference said when the window opened.
    pub fn set_archived_open(&mut self, open: bool) {
        self.archived_open = open;
    }

    /// Opens or closes the section, and remembers it.
    pub fn toggle_archived(&mut self, cx: &mut Cx) {
        self.archived_open = !self.archived_open;
        let open = self.archived_open;
        cx.patch_prefs(|p| p.shell_archived_open = open);
    }

    /// Ticks or unticks one archived box.
    pub fn pick(&mut self, v: &View, target: BoxRef) {
        if v.find_box(&target).is_some_and(Sandbox::is_archived) {
            match self.picks.iter().position(|t| *t == target) {
                Some(at) => drop(self.picks.remove(at)),
                None => self.picks.push(target),
            }
        }
    }

    /// Ticks every archived box in view, or unticks them when they all are already. Ticks on a
    /// computer out of scope are not touched either way; they stay for when it is shown again.
    pub fn pick_all(&mut self, v: &View) {
        let all: Vec<BoxRef> = v
            .scoped_hosts()
            .flat_map(|h| h.boxes().iter().filter(|b| b.is_archived()).map(|b| BoxRef::new(h.id(), &b.id)))
            .collect();
        let all_ticked = all.iter().all(|t| self.picks.contains(t));
        self.picks.retain(|t| !all.contains(t));
        if !all_ticked {
            self.picks.extend(all);
        }
    }

    /// The ticks of boxes that are no longer archived are forgotten.
    pub fn forget_unarchived(&mut self, v: &View) {
        self.picks.retain(|t| v.find_box(t).is_some_and(Sandbox::is_archived));
    }

    /// The ticked archived boxes the person can see: those on the computers in scope. The Purge
    /// link and the purge itself both start from these, so they never act on a tick out of view.
    pub fn visible_picks(&self, v: &View) -> Vec<BoxRef> {
        self.picks
            .iter()
            .filter(|t| v.scoped_hosts().any(|h| h.id() == t.host) && v.find_box(t).is_some_and(Sandbox::is_archived))
            .cloned()
            .collect()
    }

    /// A box was archived: the section opens so it is easy to find, but it isn't ticked. A purge
    /// is permanent, and only a deliberate tick (or Purge on a row) starts one. Ticks made on other
    /// boxes, here or on another computer, are theirs and stay.
    pub(super) fn archived(&mut self, v: &View, target: &BoxRef) {
        if v.managers_shell() {
            self.archived_open = true;
            self.picks.retain(|t| t != target);
        }
    }

    /// Replaces the ticks (scenes and tests).
    pub fn set_picks(&mut self, picks: Vec<BoxRef>) {
        self.picks = picks;
    }
}
