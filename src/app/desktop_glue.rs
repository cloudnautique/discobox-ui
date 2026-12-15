//! `State`'s side of the desktop windows (`desktop/workspace.rs`).

use super::{BoxRef, State};
use crate::desktop::workspace::Surroundings;
use crate::features::services::Slot;

impl State {
    pub fn open_desktop(&mut self) {
        if let Some(target) = self.selection.selected().cloned() {
            self.open_desktop_in(Slot::Workspace, target);
        }
    }

    pub fn open_desktop_in(&mut self, slot: Slot, target: BoxRef) {
        let pending: Vec<BoxRef> = self.boxes.pending().iter().map(|(b, _)| b.clone()).collect();
        let view = crate::view!(self);
        if self.desktops.open(&view, &pending, slot, target) {
            // Always a fresh listing: a key is made at every boot, and one listed earlier may be stale.
            self.relist_services_in(slot);
            self.tick_desktop(self.now);
        }
    }

    pub fn tick_desktop(&mut self, now: f64) -> bool {
        let pending: Vec<BoxRef> = self.boxes.pending().iter().map(|(b, _)| b.clone()).collect();
        let targets = [Slot::Workspace, Slot::Task].map(|slot| self.service_target(slot).cloned());
        let tick = {
            let view = crate::view!(self);
            let target_of = |slot: Slot| targets[slot as usize].as_ref();
            let around =
                Surroundings { view: &view, pending: &pending, target_of: &target_of, services: &self.services };
            self.desktops.tick(&around, now)
        };
        if let Some(text) = tick.notice {
            self.notice = Some((text, true));
        }
        tick.changed
    }
}
