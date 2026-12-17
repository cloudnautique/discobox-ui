//! The sidebar's own state: what its box list is narrowed to (search, a state, tags), and the drag
//! of its resize handle (how wide it may be is `resize`). `rows` says which boxes it draws, and
//! `order` how they sort. It reads the computers through a `View`; nothing here changes them.

mod filters;
mod order;
pub(crate) mod resize;
mod rows;

pub use filters::ActivityFilter;
pub use order::natural_cmp;
#[cfg(test)]
pub(crate) use rows::LISTED;
pub use rows::{Group, Listing, grouping};

use crate::cx::{Cx, View};
use crate::model::Sandbox;
use crate::prefs::Grouping;
use rune::TextEdit;

/// The search's words, the state, the tags and whether any of them will do.
type Narrowing = (String, ActivityFilter, Vec<String>, bool);

#[derive(Default)]
pub struct Sidebar {
    /// What the box search field holds.
    search: TextEdit,
    filter: ActivityFilter,
    /// Tag selectors (`key` or `key=value`). A box must match all of them, or any.
    tag_filters: Vec<String>,
    tag_match_any: bool,
    index: filters::SearchIndex,
    /// What the list was narrowed to when a person left a pinned box for another: the pin keeps
    /// its place until that changes.
    held_pin: Option<Narrowing>,
    /// The width at the start of a drag of the resize handle.
    resize_origin: Option<f32>,
}

impl Sidebar {
    pub fn search(&self) -> &TextEdit {
        &self.search
    }

    /// The search field, for the text input that edits it.
    pub fn search_mut(&mut self) -> &mut TextEdit {
        // Lent for every key, before it changes anything: the last one moved on from the held pin.
        if !self.pin_held() {
            self.release_pin();
        }
        &mut self.search
    }

    pub fn filter(&self) -> ActivityFilter {
        self.filter
    }

    pub fn set_filter(&mut self, filter: ActivityFilter) {
        self.release_pin();
        self.filter = filter;
    }

    pub fn tag_filters(&self) -> &[String] {
        &self.tag_filters
    }

    pub fn tag_match_all(&self) -> bool {
        !self.tag_match_any
    }

    pub fn set_tag_match_all(&mut self, all: bool) {
        self.release_pin();
        self.tag_match_any = !all;
    }

    pub fn clear_tag_filters(&mut self) {
        self.release_pin();
        self.tag_filters.clear();
    }

    pub fn toggle_tag_filter(&mut self, selector: &str) {
        self.release_pin();
        match self.tag_filters.iter().position(|t| t == selector) {
            Some(at) => drop(self.tag_filters.remove(at)),
            None => self.tag_filters.push(selector.to_owned()),
        }
    }

    /// Every box again: no words, no state, no tags.
    pub fn clear_filters(&mut self) {
        self.release_pin();
        self.search.replace_text("");
        self.filter = ActivityFilter::All;
        self.tag_filters.clear();
    }

    /// Something hides boxes from the list.
    pub fn narrowed(&self) -> bool {
        self.filter != ActivityFilter::All || !self.tag_filters.is_empty() || !self.search.text.trim().is_empty()
    }

    fn narrowing(&self) -> Narrowing {
        (self.search.text.clone(), self.filter, self.tag_filters.clone(), self.tag_match_any)
    }

    /// The selection moves off the pinned box. *Current box* stays, with whatever is selected now,
    /// until the list is narrowed differently: without it every row would jump up under the
    /// pointer, and a double click's second press would open another box.
    pub fn hold_pin(&mut self) {
        self.held_pin = Some(self.narrowing());
    }

    pub fn release_pin(&mut self) {
        self.held_pin = None;
    }

    fn pin_held(&self) -> bool {
        self.held_pin.as_ref().is_some_and(|held| *held == self.narrowing())
    }

    fn admits(&self, v: &View, query: &str, host: &str, b: &Sandbox) -> bool {
        let tagged = |sel: &String| match sel.split_once('=') {
            Some((k, v)) => b.tag(k) == Some(v),
            None => b.tag(sel).is_some(),
        };
        self.filter.admits(v, host, b)
            && (self.tag_filters.is_empty()
                || if self.tag_match_any {
                    self.tag_filters.iter().any(tagged)
                } else {
                    self.tag_filters.iter().all(tagged)
                })
            && self.index.matches(v, query, host, b)
    }

    /// Groups the list (kept in the preferences).
    pub fn set_grouping(cx: &mut Cx, grouping: Grouping, tag_key: Option<String>) {
        cx.patch_prefs(|p| {
            p.box_grouping = grouping;
            p.box_grouping_chosen = true;
            if tag_key.is_some() {
                p.box_grouping_tag_key = tag_key;
            }
        });
    }

    /// Folds a group shut, or opens it again (kept in the preferences).
    pub fn toggle_group(cx: &mut Cx, name: &str) {
        let key = rows::group_key(&cx.view(), name);
        cx.patch_prefs(|p| {
            let groups = &mut p.collapsed_computer_repository_groups;
            match groups.iter().position(|g| *g == key) {
                Some(at) => drop(groups.remove(at)),
                None => groups.push(key),
            }
        });
    }

    /// The inventory revision the search index was built at.
    #[cfg(test)]
    pub(crate) fn index_revision(&self) -> Option<u64> {
        self.index.revision()
    }

    pub fn resize_origin(&self) -> Option<f32> {
        self.resize_origin
    }

    pub fn set_resize_origin(&mut self, origin: Option<f32>) {
        self.resize_origin = origin;
    }
}
