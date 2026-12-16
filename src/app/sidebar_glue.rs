//! `State`'s side of the sidebar feature (`features/sidebar`): what the views ask of it, with the
//! computers and the selection lent to it read-only.

use super::{BoxRef, State};
use crate::features::sidebar::{Listing, Sidebar};
use crate::prefs::Grouping;

impl State {
    /// The boxes the sidebar lists now: searched, filtered and grouped.
    pub fn sidebar_listing(&self) -> Listing<'_> {
        self.sidebar.listing(&self.view())
    }

    /// The archived boxes the sidebar lists now. Ticks and *Purge* act on these only.
    pub fn listed_archived(&self) -> Vec<BoxRef> {
        self.sidebar_listing().archived.iter().map(|(h, b)| BoxRef::new(h.id(), &b.id)).collect()
    }

    /// Groups the list; `tag_key` is the tag to group by, for `Grouping::Tag`.
    pub fn set_grouping(&mut self, grouping: Grouping, tag_key: Option<String>) {
        let mut cx = crate::cx!(self);
        Sidebar::set_grouping(&mut cx, grouping, tag_key);
        self.settle();
    }

    /// Folds a group of the list shut, or opens it again.
    pub fn toggle_group(&mut self, name: &str) {
        let mut cx = crate::cx!(self);
        Sidebar::toggle_group(&mut cx, name);
        self.settle();
    }
}
