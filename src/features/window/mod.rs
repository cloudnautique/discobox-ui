//! How present the window is (§5.3): focused, visible or hidden. It sets how often computers are
//! polled and whether the working lights turn.
//!
//! `Window` owns the focus and presence behind private fields; moving to a new presence says
//! whether the window came forward, and the app then has the computers read sooner.

/// How present the window is, which sets how often hosts are polled (§5.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    #[default]
    Focused,
    Visible,
    Hidden,
}

impl Presence {
    /// Lower is more present.
    fn rank(self) -> u8 {
        match self {
            Presence::Focused => 0,
            Presence::Visible => 1,
            Presence::Hidden => 2,
        }
    }
}

pub struct Window {
    focused: bool,
    presence: Presence,
}

impl Default for Window {
    fn default() -> Window {
        Window { focused: true, presence: Presence::Focused }
    }
}

impl Window {
    pub fn presence(&self) -> Presence {
        self.presence
    }

    /// Working lights turn whenever the window is on screen, focused or not, and stop while it
    /// is minimised or hidden, or when the system asks for reduced motion.
    pub fn animates_lights(&self, reduced_motion: bool) -> bool {
        self.presence != Presence::Hidden && !reduced_motion
    }

    /// Whether the window came forward.
    pub fn set_focus(&mut self, focused: bool) -> bool {
        self.focused = focused;
        self.set_visible(self.presence != Presence::Hidden)
    }

    /// Whether the window came forward.
    pub fn set_visible(&mut self, visible: bool) -> bool {
        // A covered macOS window can become drawable again without a focus event.
        let presence = match (visible, self.focused) {
            (false, _) => Presence::Hidden,
            (true, false) => Presence::Visible,
            (true, true) => Presence::Focused,
        };
        self.move_to(presence)
    }

    fn move_to(&mut self, presence: Presence) -> bool {
        if self.presence == presence {
            return false;
        }
        let was = std::mem::replace(&mut self.presence, presence);
        presence.rank() < was.rank()
    }

    #[cfg(test)]
    pub(crate) fn force(&mut self, presence: Presence) -> bool {
        self.move_to(presence)
    }
}
