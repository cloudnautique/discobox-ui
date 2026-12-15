//! `State`'s side of the sidebar feature (`features/sidebar`): what the views ask of it, with the
//! computers and the selection lent to it read-only.

use super::{BoxRef, Host, SidebarRow, State};
use crate::model::Sandbox;
use crate::work::{self, WorkState};
use std::rc::Rc;

impl State {
    /// The boxes the sidebar shows, in its order: filtered, searched, then by name.
    pub fn visible_boxes(&self) -> Vec<(&Host, &Sandbox)> {
        self.sidebar.visible_boxes(&self.view())
    }

    /// The sidebar's rows: the selected box pinned when the filters hide it, then groups.
    pub fn sidebar_rows(&self) -> Vec<SidebarRow<'_>> {
        self.sidebar.rows(&self.view())
    }

    /// The persisted key of a collapsed group.
    pub fn group_key(&self, group: &str) -> String {
        self.sidebar.group_key(&self.view(), group)
    }

    pub fn toggle_group(&mut self, name: &str) {
        let mut cx = crate::cx!(self);
        self.sidebar.toggle_group(&mut cx, name);
        self.settle();
    }

    /// Every tag in scope, as `key` and `key=value` selectors, for the tag filter.
    pub fn tag_selectors(&self) -> Vec<String> {
        self.sidebar.tag_selectors(&self.view())
    }

    /// The tag keys in scope, for "Group by tag".
    pub fn tag_keys(&self) -> Vec<String> {
        self.sidebar.tag_keys(&self.view())
    }

    pub fn toggle_tag_filter(&mut self, selector: &str) {
        self.sidebar.toggle_tag_filter(selector);
    }

    /// The boxes in sidebar order, as the arrows and the previous/next commands walk them.
    pub fn box_order(&self) -> Vec<BoxRef> {
        self.sidebar.box_order(&self.view())
    }

    /// Boxes, running boxes and boxes needing attention, across the scope.
    pub fn counts(&self) -> (usize, usize, usize) {
        self.sidebar.counts(&self.view())
    }

    /// Hosts in scope that need the recovery banner: recovering or needing action.
    pub fn troubled_hosts(&self) -> Vec<&Host> {
        self.sidebar.troubled_hosts(&self.view())
    }

    pub fn toggle_inbox_section(&mut self, state: WorkState) {
        self.sidebar.toggle_inbox_section(state);
    }

    /// The families the inbox lists, after search and the state filter.
    pub fn inbox_families(&self) -> Vec<Rc<work::Family>> {
        let query = &self.sidebar.search().text;
        self.work_families()
            .iter()
            .filter(|f| self.sidebar.inbox_filter().admits(f.state()))
            .filter(|f| f.work.iter().any(|w| w.boxes.iter().any(|b| b.b.matches_search(query))))
            .cloned()
            .collect()
    }
}
