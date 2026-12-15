//! Which box the window shows, whether it is attached live, and which boxes the sidebar has
//! picked (clicks, ranges, select-all).
//!
//! `Selection` owns the four behind private fields and lends them read-only. Selecting a box asks
//! the rest of the app for what follows (`Effect::BoxSelected`): close the shell dialog, forget the
//! tabs, hide the files, focus the agent. The shell, home and sidebar features read the selection
//! through `Cx` and `View` (placement decision: its own small feature, not part of the shell, since
//! the sidebar, details, terminals and onboarding all move it).

mod picks;

use crate::app::BoxRef;
use crate::cx::{Cx, Effect};

#[derive(Default)]
pub struct Selection {
    selected: Option<BoxRef>,
    /// The selected box is attached live (its terminal has the keyboard).
    live: Option<BoxRef>,
    picks: Vec<BoxRef>,
    anchor: Option<BoxRef>,
}

impl Selection {
    pub fn selected(&self) -> Option<&BoxRef> {
        self.selected.as_ref()
    }

    pub fn live(&self) -> Option<&BoxRef> {
        self.live.as_ref()
    }

    pub fn picks(&self) -> &[BoxRef] {
        &self.picks
    }

    /// Nothing is selected, and nothing is attached.
    pub fn deselect(&mut self) {
        self.selected = None;
        self.live = None;
    }

    /// Nothing is selected, attached or picked (a page that shows no box).
    pub fn clear(&mut self) {
        self.deselect();
        self.picks.clear();
    }

    pub fn end_live(&mut self) {
        self.live = None;
    }

    pub fn go_live(&mut self, target: BoxRef) {
        self.live = Some(target);
    }

    pub fn go_live_if_selected(&mut self, target: BoxRef) {
        if self.selected.as_ref() == Some(&target) {
            self.live = Some(target);
        }
    }

    pub fn clear_picks(&mut self) {
        self.picks.clear();
    }

    pub fn unpick(&mut self, target: &BoxRef) {
        self.picks.retain(|id| id != target);
    }

    /// The selected box left its computer's inventory.
    pub fn drop_if_gone(&mut self, host: &str, still_listed: impl FnOnce(&str) -> bool) {
        if let Some(sel) = &self.selected
            && sel.host == host
            && !still_listed(&sel.id)
        {
            // Attached to a box that is gone is attached to nothing.
            self.deselect();
        }
    }

    /// Nothing of this computer stays selected, attached, picked or anchored, and its last box is
    /// forgotten: an id the new project happens to share is not the box the person left (cx4:t9).
    pub fn forget_host(&mut self, cx: &mut Cx, host: &str) {
        cx.patch_prefs(|p| {
            p.last_box.remove(host);
        });
        if self.selected.as_ref().is_some_and(|b| b.host == host) {
            self.deselect();
        }
        self.picks.retain(|b| b.host != host);
        if self.anchor.as_ref().is_some_and(|b| b.host == host) {
            self.anchor = None;
        }
    }

    /// Restore the last box on this computer, else `fallback`.
    pub fn restore(&mut self, cx: &mut Cx, host: &str, fallback: Option<BoxRef>) {
        self.live = None;
        cx.emit(Effect::HideFiles);
        let last = cx.prefs().last_box.get(host).cloned();
        if let Some(id) = last
            && cx.host(host).and_then(|h| h.find(&id)).is_some()
            && cx.prefs().scope.as_ref().is_none_or(|s| s == host)
        {
            self.selected = Some(BoxRef::new(host, &id));
            return;
        }
        self.selected = fallback;
    }

    /// Select a box. `interactive` is a person choosing it (it goes live if it runs); otherwise
    /// it is only looked at.
    pub fn select(&mut self, cx: &mut Cx, target: BoxRef, interactive: bool) {
        let running = cx.view().find_box(&target).is_some_and(crate::model::Sandbox::has_running_runtime);
        self.live = (interactive && running).then(|| target.clone());
        if !self.picks.contains(&target) {
            self.picks.clear();
            self.anchor = None;
        }
        let changed = self.selected.as_ref() != Some(&target);
        if cx.prefs().last_box.get(&target.host) != Some(&target.id) {
            cx.patch_prefs(|p| {
                p.last_box.insert(target.host.clone(), target.id.clone());
            });
        }
        self.selected = Some(target.clone());
        cx.emit(Effect::BoxSelected { target, interactive, changed, running });
    }

    pub fn set_for_test(&mut self, target: Option<BoxRef>) {
        self.selected = target;
    }
}
