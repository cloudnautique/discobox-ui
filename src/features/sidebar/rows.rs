//! Which managers the sidebar draws, in its order. The arrow keys, ranges and *Select All* start
//! from this list, so none reaches a hidden row. Tasks are on the Tasks page, not here.

use super::Sidebar;
use crate::app::{BoxRef, Host};
use crate::cx::View;
use crate::features::managers;
use crate::model::Sandbox;

#[derive(Default)]
pub struct Listing<'a> {
    /// Every live manager in scope, in the order `managers::derive` has them.
    pub managers: Vec<(&'a Host, &'a Sandbox)>,
    /// MANAGERS is open (it folds, and the choice is kept in the preferences).
    pub managers_open: bool,
}

impl Listing<'_> {
    /// The rows drawn, top to bottom: what the arrow keys walk. A folded section draws none.
    pub fn drawn(&self) -> Vec<BoxRef> {
        if !self.managers_open {
            return Vec::new();
        }
        self.managers.iter().map(|(h, b)| BoxRef::new(h.id(), &b.id)).collect()
    }

    /// Nothing to list.
    pub fn is_empty(&self) -> bool {
        self.managers.is_empty()
    }
}

#[cfg(test)]
thread_local! {
    /// How many listings this thread has made, for the tests that count them.
    pub(crate) static LISTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Sidebar {
    /// What the sidebar lists now.
    pub fn listing<'a>(&self, v: &View<'a>) -> Listing<'a> {
        #[cfg(test)]
        LISTED.set(LISTED.get() + 1);
        let open = !v.prefs.sidebar_collapsed.iter().any(|k| k == "managers");
        let tree = managers::derive(v.scoped_hosts());
        Listing { managers: tree.managers.into_iter().map(|m| (m.host, m.b)).collect(), managers_open: open }
    }
}
