//! `State`'s side of the sidebar feature (`features/sidebar`) and of the Tasks page's listing
//! (`features/taskboard`): what the views ask of them, with the computers lent read-only.

use super::{BoxRef, State};
use crate::features::sidebar::Listing;

impl State {
    /// The managers the sidebar lists now.
    pub fn sidebar_listing(&self) -> Listing<'_> {
        self.sidebar.listing(&self.view())
    }

    /// The Tasks page's listing now: its groups, archived boxes and counts. A task waits on you
    /// while a request it made, or one made for it, is pending.
    pub fn taskboard_listing(&self) -> crate::features::taskboard::Board<'_> {
        self.taskboard.board(&self.view(), |h, b| self.approvals.host_items(h.id()).any(|n| n.sandbox() == b.id))
    }

    /// The archived boxes the Tasks page lists now. Ticks, *Select all* and *Purge* act on these
    /// only.
    pub fn listed_archived(&self) -> Vec<BoxRef> {
        self.taskboard_listing().archived.iter().map(|(h, b)| BoxRef::new(h.id(), &b.id)).collect()
    }
}
