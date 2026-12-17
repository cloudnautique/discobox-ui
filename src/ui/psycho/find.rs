//! Finding boxes in the sidebar: what the list is narrowed to and how it is grouped, beside the
//! search field (a Rust slot, `ui::shell_sidebar`). Drawn by `psycho/shell/find.tsx`.

use super::boxes::{self, BoxItem};
use crate::app::State;
use crate::features::sidebar::{ActivityFilter, Group, grouping};
use crate::prefs::Grouping;
use serde::Serialize;
use std::hash::{DefaultHasher, Hash, Hasher};

/// What a group of boxes is (`Grouping`), for its icon and how its name reads.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/boxes.ts"))]
#[serde(rename_all = "camelCase")]
pub enum GroupKind {
    Repository,
    Harness,
    State,
    Tag,
}

/// A group of boxes: a repository, a harness, a state or a tag's value.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/boxes.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BoxGroup {
    pub name: String,
    pub kind: GroupKind,
    /// How many it has, shown or folded away.
    pub count: u32,
    pub open: bool,
    /// Something in it needs you: a dot on its header when it is folded.
    pub needs: bool,
    pub items: Vec<BoxItem>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/boxes.ts"))]
#[serde(rename_all = "camelCase")]
pub struct FindModel {
    /// Search, a state or tags hide boxes: every section is open and an empty one isn't drawn.
    pub narrowed: bool,
    /// The list is narrowed or grouped by the menu: its button is lit.
    pub active: bool,
    /// The state filter, as a chip: *Running*, *Needs attention*, *Archived*.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// `key` or `key=value`, a chip each.
    pub tags: Vec<String>,
    /// A box must have every tag (*All:*), or any of them (*Any:*).
    pub match_all: bool,
    /// Nothing matches.
    pub empty: bool,
    /// One of several computers is in scope: *Show all computers* may find more.
    pub scoped: bool,
    /// What the search field shows (text, caret, composition, focus), so typing renders again: the
    /// field is a Rust slot, and the script draws only when its model changes.
    #[cfg_attr(test, ts(skip))]
    #[serde(skip)]
    pub field: u64,
}

pub fn model(s: &State, empty: bool) -> FindModel {
    let side = &s.sidebar;
    let filter = side.filter();
    let mut field = DefaultHasher::new();
    side.search().hash(&mut field);
    FindModel {
        narrowed: side.narrowed(),
        active: filter != ActivityFilter::All
            || !side.tag_filters().is_empty()
            || grouping(&s.view()) != Grouping::default(),
        state: (filter != ActivityFilter::All).then(|| filter.title().to_owned()),
        tags: side.tag_filters().to_vec(),
        match_all: side.tag_match_all(),
        empty: side.narrowed() && empty && s.loaded(),
        scoped: s.prefs.scope.is_some() && s.hosts.len() > 1,
        field: field.finish(),
    }
}

pub fn group(s: &State, rows: &boxes::Rows, g: &Group, needs: impl Fn(&BoxItem) -> bool) -> BoxGroup {
    let items: Vec<BoxItem> = g.boxes.iter().map(|(h, b)| rows.item(h, b)).collect();
    BoxGroup {
        name: g.name.clone(),
        kind: match grouping(&s.view()) {
            Grouping::Harness => GroupKind::Harness,
            Grouping::State => GroupKind::State,
            Grouping::Tag => GroupKind::Tag,
            Grouping::Repository | Grouping::Parent | Grouping::None => GroupKind::Repository,
        },
        count: items.len() as u32,
        open: g.open,
        needs: items.iter().any(needs),
        items: if g.open { items } else { Vec::new() },
    }
}
