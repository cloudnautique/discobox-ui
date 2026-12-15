//! `State`'s side of the details feature (`features/details`): each entry point lends it a `Cx`
//! and what it needs from outside, then applies what it asked for.

use super::{Msg, State};
use crate::cx::Cx;
use crate::features::details::{Around, DetailsMsg, Following};

impl State {
    /// What the reads need to know that lives outside them.
    pub(super) fn details_around(&self) -> Around<'_> {
        Around {
            own_box: self.own_box.as_deref(),
            live_terminal: self.has_live_terminal(),
            files_cover: self.files_cover_terminal(),
        }
    }

    fn following<R>(&mut self, f: impl FnOnce(&mut Following, &mut Cx, Around) -> R) -> R {
        let (live_terminal, files_cover) = (self.has_live_terminal(), self.files_cover_terminal());
        let own = self.own_box.clone();
        let around = Around { own_box: own.as_deref(), live_terminal, files_cover };
        let mut cx = crate::cx!(self);
        let r = f(&mut self.details, &mut cx, around);
        self.settle();
        r
    }

    /// How often the box's terminal list (`screen` false) or the shown screen is re-read.
    pub fn details_interval(&self, screen: bool) -> Option<f64> {
        Following::interval(&self.prefs, self.window.presence(), screen)
    }

    pub(super) fn details_wake(&self) -> Vec<f64> {
        self.details.wake(&self.prefs, self.window.presence(), self.details_around())
    }

    /// Follow the selection, and read terminals and the screen when due.
    pub fn tick_details(&mut self, now: f64, poll: bool) -> bool {
        self.following(|d, cx, around| d.tick(cx, around, now, poll))
    }

    /// Read the selected box's terminals again after a failed or timed-out read (the pane's Retry).
    pub fn retry_details(&mut self) {
        self.following(|d, cx, around| d.retry(cx, around));
    }

    /// Show another terminal of the selected box.
    pub fn show_terminal(&mut self, exec: &str) {
        self.following(|d, cx, around| d.show_terminal(cx, around, exec));
    }

    /// Re-read the shown terminal now (its refresh button).
    pub fn reload_screen(&mut self) {
        self.following(|d, cx, around| d.reload_screen(cx, around));
    }

    #[cfg(test)]
    pub(super) fn cycle_terminal(&mut self, delta: isize) {
        let Some(d) = self.details.current() else { return };
        let ids: Vec<String> = d.terminals().iter().map(|e| e.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        let at = d.exec().as_ref().and_then(|x| ids.iter().position(|i| i == x)).unwrap_or(0) as isize;
        let next = (at + delta).rem_euclid(ids.len() as isize) as usize;
        self.show_terminal(&ids[next].clone());
    }

    /// A read the details asked for came back.
    pub(super) fn update_details(&mut self, message: DetailsMsg, now: f64) {
        let (execs, screen) = (
            self.details_interval(false).unwrap_or(f64::INFINITY),
            self.details_interval(true).unwrap_or(f64::INFINITY),
        );
        if self.details.update(message, now, execs, screen) {
            self.reconcile_shells();
            self.tick_details(now, false);
        }
    }
}

impl From<DetailsMsg> for Msg {
    fn from(m: DetailsMsg) -> Msg {
        Msg::Details(Box::new(m))
    }
}
