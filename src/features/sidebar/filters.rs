//! What the sidebar's box list is narrowed to: the words in the search field, a state, and tags.

use crate::cx::View;
use crate::model::{Indicator, IndicatorState, Sandbox};
use std::cell::RefCell;
use std::collections::HashMap;

/// Which boxes the list shows by state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActivityFilter {
    #[default]
    All,
    Running,
    NeedsAttention,
    Archived,
}

impl ActivityFilter {
    pub const ALL: [ActivityFilter; 4] =
        [ActivityFilter::All, ActivityFilter::Running, ActivityFilter::NeedsAttention, ActivityFilter::Archived];

    pub fn title(self) -> &'static str {
        match self {
            ActivityFilter::All => "All boxes",
            ActivityFilter::Running => "Running",
            ActivityFilter::NeedsAttention => "Needs attention",
            ActivityFilter::Archived => "Archived",
        }
    }

    /// `All` takes archived boxes too: the sidebar lists them in a section of their own.
    pub(super) fn admits(self, v: &View, host: &str, b: &Sandbox) -> bool {
        match self {
            ActivityFilter::All => true,
            ActivityFilter::Running => b.is_running(),
            ActivityFilter::NeedsAttention => !b.is_archived() && needs_attention(v, host, b),
            ActivityFilter::Archived => b.is_archived(),
        }
    }
}

/// Failed or in error, a request waits on it, or its light says it waits for you: the filter
/// agrees with the row's light and the section's dot.
fn needs_attention(v: &View, host: &str, b: &Sandbox) -> bool {
    let requests = v.approvals_for_box(host, &b.id);
    if b.needs_attention() || requests > 0 {
        return true;
    }
    let now = crate::activity::now();
    let reachable = v.host(host).is_some_and(|h| h.connection().is_connected());
    let activity = crate::activity::Activity::of(b, requests, reachable, now);
    let power = crate::activity::Power::of(b, reachable, now);
    matches!(Indicator::of(b, &activity, reachable, &power).state, IndicatorState::Attention | IndicatorState::Error)
}

/// The boxes' searchable text, built again when what a computer lists changes.
#[derive(Default)]
pub(super) struct SearchIndex(RefCell<Option<Indexed>>);

struct Indexed {
    revision: u64,
    /// By computer, then box: an entry is found by identity, so a list that moved still matches.
    fields: HashMap<String, HashMap<String, Vec<String>>>,
}

fn fields_of(computer: &str, b: &Sandbox) -> Vec<String> {
    let mut fields = b.search_fields();
    fields.push(computer.to_lowercase());
    fields
}

impl SearchIndex {
    /// Every word of `query` (lower case) is in the box's text or its computer's name.
    pub(super) fn matches(&self, v: &View, query: &str, host: &str, b: &Sandbox) -> bool {
        if query.trim().is_empty() {
            return true;
        }
        let mut cache = self.0.borrow_mut();
        if cache.as_ref().is_none_or(|i| i.revision != v.hosts_revision) {
            let fields = v
                .hosts
                .iter()
                .map(|h| {
                    let boxes = h.boxes().iter().map(|b| (b.id.clone(), fields_of(h.name(), b))).collect();
                    (h.id().to_owned(), boxes)
                })
                .collect();
            *cache = Some(Indexed { revision: v.hosts_revision, fields });
        }
        let found = cache.as_ref().and_then(|i| i.fields.get(host)?.get(&b.id));
        let hit = |fields: &[String]| query.split_whitespace().all(|term| fields.iter().any(|f| f.contains(term)));
        match found {
            Some(fields) => hit(fields),
            None => hit(&fields_of(v.host(host).map_or("", |h| h.name()), b)),
        }
    }

    /// The inventory revision the index was built at.
    #[cfg(test)]
    pub(super) fn revision(&self) -> Option<u64> {
        self.0.borrow().as_ref().map(|i| i.revision)
    }
}
