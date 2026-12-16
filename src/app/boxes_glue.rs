//! `State`'s side of the boxes feature (`features/boxes`): each entry point lends it a `Cx` and
//! applies what it asked for afterwards.

use super::{BoxRef, State};
use crate::cx::Cx;
use crate::features::boxes::{Action, ActionSheet, Boxes, BoxesMsg};

impl State {
    pub(super) fn boxing<R>(&mut self, f: impl FnOnce(&mut Boxes, &mut Cx) -> R) -> R {
        let mut cx = crate::cx!(self);
        let r = f(&mut self.boxes, &mut cx);
        self.settle();
        r
    }

    /// Opens or closes the sidebar's Archived section.
    pub fn toggle_archived(&mut self) {
        self.boxing(|b, cx| b.toggle_archived(cx));
    }

    /// Ticks or unticks an archived box for Purge.
    pub fn pick_archived(&mut self, target: BoxRef) {
        let v = crate::view!(self);
        self.boxes.pick(&v, target);
    }

    pub fn pick_all_archived(&mut self) {
        let shown = self.listed_archived();
        self.boxes.pick_all(shown);
    }

    pub fn can_box_action(&self, target: &BoxRef, action: Action) -> bool {
        self.boxes.can_act(&self.view(), target, action)
    }

    pub fn is_pending(&self, target: &BoxRef) -> bool {
        self.boxes.is_pending(target)
    }

    /// Run an explicit box action from the workspace or start prompt.
    pub fn box_action(&mut self, target: &BoxRef, action: &str, name: Option<String>) {
        self.boxing(|b, cx| b.act(cx, target, action, name));
    }

    /// Archives one box the way the person does it: the sheet opens and its button is pressed.
    /// For the offline scenes and the tests; nothing else archives without the sheet.
    pub fn archive_via_sheet(&mut self, targets: &[BoxRef]) {
        let mut hosts: Vec<&str> = targets.iter().map(|t| t.host.as_str()).collect();
        hosts.dedup();
        for host in hosts {
            let same: Vec<BoxRef> = targets.iter().filter(|t| t.host == host).cloned().collect();
            self.open_box_action(Action::Archive, same);
            self.submit_action_sheet();
            // The sheet closes when the server has answered (one sheet at a time).
            for _ in 0..4 {
                if self.action_sheet().is_none() {
                    break;
                }
                self.tick(self.now);
            }
            // A bulk archive leaves its summary open until it is dismissed.
            self.boxes.close_sheet();
        }
    }

    pub fn open_box_action(&mut self, action: Action, ids: Vec<BoxRef>) {
        let v = crate::view!(self);
        self.boxes.open_sheet(&v, action, ids);
    }

    pub fn submit_action_sheet(&mut self) {
        self.boxing(|b, cx| b.submit(cx));
    }

    pub fn action_sheet(&self) -> Option<&ActionSheet> {
        self.boxes.sheet()
    }

    pub fn action_sheet_unavailable(&self) -> Option<&'static str> {
        self.boxes.unavailable(&self.view())
    }

    pub fn action_sheet_can_submit(&self) -> bool {
        self.boxes.can_submit(&self.view())
    }

    pub(super) fn invalidate_box_actions(&mut self, host: &str) {
        self.boxing(|b, cx| b.invalidate(cx, host));
    }

    pub(super) fn action_sheet_wake(&self) -> Option<f64> {
        self.boxes.wake(self.now)
    }

    pub(crate) fn update_boxes(&mut self, message: BoxesMsg) {
        self.boxing(|b, cx| b.update(cx, message));
    }
}
