//! `State`'s side of the window feature (`features/window`): when the window comes forward, the
//! computers are asked to read sooner.

use super::State;

impl State {
    /// Working lights turn whenever the window is on screen, focused or not.
    pub fn animates_lights(&self, reduced_motion: bool) -> bool {
        self.window.animates_lights(reduced_motion)
    }

    pub fn set_window_focus(&mut self, focused: bool) {
        if self.window.set_focus(focused) {
            self.came_forward();
        }
    }

    pub fn set_window_visible(&mut self, visible: bool) {
        if self.window.set_visible(visible) {
            self.came_forward();
        }
    }

    /// A computer whose next read is further off than its new cadence reads sooner.
    fn came_forward(&mut self) {
        self.hosting(|h, cx| h.presence_forward(cx));
    }

    #[cfg(test)]
    pub(super) fn set_presence(&mut self, presence: super::Presence) {
        if self.window.force(presence) {
            self.came_forward();
        }
    }
}
