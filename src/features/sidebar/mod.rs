//! The sidebar: which of its two views shows, what it is filtered and searched by, and the rows
//! it lists. It reads the computers through a `View`; nothing here changes them.

mod filters;
mod rows;

pub use filters::{ActivityFilter, InboxFilter, SidebarMode};
pub use rows::{SidebarRow, natural_cmp};

pub(crate) mod resize;

use crate::app::BoxRef;
use crate::cx::{Cx, View};
use crate::model::Sandbox;
use crate::work::WorkState;
use rune::TextEdit;
use std::cell::RefCell;

pub(super) struct SearchIndex {
    pub(super) revision: u64,
    pub(super) entries: Vec<IndexedBox>,
}

pub(super) struct IndexedBox {
    pub(super) target: BoxRef,
    pub(super) host: usize,
    pub(super) sandbox: usize,
    pub(super) fields: Vec<String>,
}

pub struct Sidebar {
    /// What the box search box holds.
    search: TextEdit,
    filter: ActivityFilter,
    mode: SidebarMode,
    inbox_filter: InboxFilter,
    /// Inbox sections folded shut; Stopped starts folded.
    inbox_collapsed: Vec<WorkState>,
    /// Tag selectors (`key` or `key=value`) and whether a box must match all of them.
    tag_filters: Vec<String>,
    tag_match_all: bool,
    width: f32,
    /// The width at the start of a drag of the new shell's resize handle.
    resize_origin: Option<f32>,
    /// The boxes' searchable text, rebuilt when what a computer lists changes.
    pub(super) index: RefCell<Option<SearchIndex>>,
}

impl Default for Sidebar {
    fn default() -> Sidebar {
        Sidebar {
            search: TextEdit::new(""),
            filter: ActivityFilter::All,
            mode: SidebarMode::Inbox,
            inbox_filter: InboxFilter::All,
            inbox_collapsed: vec![WorkState::Stopped],
            tag_filters: Vec::new(),
            tag_match_all: true,
            width: 282.0,
            resize_origin: None,
            index: RefCell::new(None),
        }
    }
}

impl Sidebar {
    pub fn search(&self) -> &TextEdit {
        &self.search
    }

    /// The search box, for the text input that edits it.
    pub fn search_mut(&mut self) -> &mut TextEdit {
        &mut self.search
    }

    pub fn filter(&self) -> ActivityFilter {
        self.filter
    }

    pub fn set_filter(&mut self, filter: ActivityFilter) {
        self.filter = filter;
    }

    pub fn mode(&self) -> SidebarMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: SidebarMode) {
        self.mode = mode;
    }

    pub fn inbox_filter(&self) -> InboxFilter {
        self.inbox_filter
    }

    pub fn set_inbox_filter(&mut self, filter: InboxFilter) {
        self.inbox_filter = filter;
    }

    pub fn inbox_collapsed(&self) -> &[WorkState] {
        &self.inbox_collapsed
    }

    pub fn tag_filters(&self) -> &[String] {
        &self.tag_filters
    }

    pub fn tag_match_all(&self) -> bool {
        self.tag_match_all
    }

    pub fn set_tag_match_all(&mut self, all: bool) {
        self.tag_match_all = all;
    }

    pub fn clear_tag_filters(&mut self) {
        self.tag_filters.clear();
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn resize_origin(&self) -> Option<f32> {
        self.resize_origin
    }

    pub fn set_resize_origin(&mut self, origin: Option<f32>) {
        self.resize_origin = origin;
    }

    pub fn toggle_inbox_section(&mut self, state: WorkState) {
        if let Some(i) = self.inbox_collapsed.iter().position(|s| *s == state) {
            self.inbox_collapsed.remove(i);
        } else {
            self.inbox_collapsed.push(state);
        }
    }

    pub fn toggle_tag_filter(&mut self, selector: &str) {
        if let Some(i) = self.tag_filters.iter().position(|t| t == selector) {
            self.tag_filters.remove(i);
        } else {
            self.tag_filters.push(selector.to_string());
        }
    }

    /// Folds a group of the sidebar shut, or opens it again (kept in the preferences).
    pub fn toggle_group(&self, cx: &mut Cx, name: &str) {
        let key = self.group_key(&cx.view(), name);
        cx.patch_prefs(|p| {
            let groups = &mut p.collapsed_computer_repository_groups;
            if let Some(i) = groups.iter().position(|g| *g == key) {
                groups.remove(i);
            } else {
                groups.push(key);
            }
        });
    }

    /// The inventory revision the search index was built at (tests).
    #[cfg(test)]
    pub(crate) fn index_revision(&self) -> Option<u64> {
        self.index.borrow().as_ref().map(|i| i.revision)
    }

    /// Fixtures put a filter in place.
    #[cfg(test)]
    pub(crate) fn add_tag_filter(&mut self, selector: &str) {
        self.tag_filters.push(selector.to_owned());
    }

    fn admits(&self, b: &Sandbox) -> bool {
        if !self.filter.admits(b) {
            return false;
        }
        if !self.tag_filters.is_empty() {
            let hit = |sel: &String| match sel.split_once('=') {
                Some((k, v)) => b.tag(k) == Some(v),
                None => b.tag(sel).is_some(),
            };
            let ok =
                if self.tag_match_all { self.tag_filters.iter().all(hit) } else { self.tag_filters.iter().any(hit) };
            if !ok {
                return false;
            }
        }
        true
    }
}
