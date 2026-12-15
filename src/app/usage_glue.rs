//! `State`'s side of the usage shelf (`features/usage`): each entry point lends it a `Cx`.

use super::State;
use crate::features::usage::{Reply, Usage};

impl State {
    fn usaging<R>(&mut self, f: impl FnOnce(&mut Usage, &mut crate::cx::Cx) -> R) -> R {
        let mut cx = crate::cx!(self);
        let r = f(&mut self.usage, &mut cx);
        self.settle();
        r
    }

    pub fn toggle_usage(&mut self) {
        self.usaging(|u, cx| u.toggle(cx));
    }

    pub fn refresh_usage(&mut self) {
        self.usaging(|u, cx| u.refresh(cx));
    }

    pub fn usage_wake(&self) -> Option<f64> {
        self.usage.wake(&self.view())
    }

    pub fn tick_usage(&mut self, now: f64, manual: bool) -> bool {
        self.usaging(|u, cx| u.tick(cx, now, manual))
    }

    pub(super) fn apply_usage(&mut self, reply: Reply, now: f64) {
        self.usaging(|u, cx| u.apply(cx, reply, now));
    }
}
