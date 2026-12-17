//! Which boxes the sidebar draws, in its order: the managers' tree and the person's own boxes, or
//! groups, narrowed by the search, the state and the tags. The view, the arrow keys, ranges and
//! Archived's *Select all* and *Purge* all start from this list, so none reaches a hidden box.

use super::{Sidebar, natural_cmp};
use crate::app::{BoxRef, Host};
use crate::cx::View;
use crate::features::managers::{self, Node};
use crate::model::{Lifecycle, Sandbox};
use crate::prefs::Grouping;
use std::collections::HashMap;

/// A manager the list shows: it matches, or one of its workers does.
pub struct Shown<'a> {
    pub host: &'a Host,
    pub b: &'a Sandbox,
    pub workers: Vec<Node<'a>>,
    pub open: bool,
}

pub struct Group<'a> {
    pub name: String,
    pub boxes: Vec<(&'a Host, &'a Sandbox)>,
    pub open: bool,
}

#[derive(Default)]
pub struct Listing<'a> {
    /// The selected box, when the filters hide it (the window still shows it), or while its place
    /// is held (`Sidebar::hold_pin`).
    pub current: Option<(&'a Host, &'a Sandbox)>,
    /// `current` is also a row below: it is one stop for the arrow keys, there.
    pub current_listed: bool,
    pub managers: Vec<Shown<'a>>,
    /// Boxes that aren't a manager's, as a tree; every box, flat, when grouped by *None*.
    pub boxes: Vec<Node<'a>>,
    /// Every box, managers and workers too, when grouped by anything else.
    pub groups: Vec<Group<'a>>,
    pub archived: Vec<(&'a Host, &'a Sandbox)>,
    pub managers_open: bool,
    pub boxes_open: bool,
}

impl Listing<'_> {
    /// The live boxes drawn, top to bottom, the pinned current box first: what the arrow keys
    /// walk. What is folded away is not there.
    pub fn drawn(&self) -> Vec<BoxRef> {
        let pin = self.current.iter().filter(|_| !self.current_listed);
        let mut rows: Vec<BoxRef> = pin.map(|(h, b)| BoxRef::new(h.id(), &b.id)).collect();
        rows.extend(self.matching());
        rows
    }

    /// `drawn` without the pin: the boxes the search and filters let through. Select All
    /// and a ⇧-click range start here: the pin only says which box is open, and may be one
    /// the person has just filtered out, or an archived one.
    pub fn matching(&self) -> Vec<BoxRef> {
        let mut rows = Vec::new();
        if self.managers_open {
            for m in &self.managers {
                rows.push(BoxRef::new(m.host.id(), &m.b.id));
                if m.open {
                    rows.extend(m.workers.iter().map(|n| BoxRef::new(n.host.id(), &n.b.id)));
                }
            }
        }
        if self.boxes_open {
            rows.extend(self.boxes.iter().map(|n| BoxRef::new(n.host.id(), &n.b.id)));
            let open = self.groups.iter().filter(|g| g.open).flat_map(|g| &g.boxes);
            rows.extend(open.map(|(h, b)| BoxRef::new(h.id(), &b.id)));
        }
        rows
    }

    fn has(&self, host: &str, id: &str) -> bool {
        let is = |h: &Host, b: &Sandbox| h.id() == host && b.id == id;
        self.managers.iter().any(|m| is(m.host, m.b) || m.workers.iter().any(|n| is(n.host, n.b)))
            || self.boxes.iter().any(|n| is(n.host, n.b))
            || self.groups.iter().flat_map(|g| &g.boxes).chain(&self.archived).any(|(h, b)| is(h, b))
    }

    /// Nothing to list (the pinned current box aside).
    pub fn is_empty(&self) -> bool {
        self.managers.is_empty() && self.boxes.is_empty() && self.groups.is_empty() && self.archived.is_empty()
    }
}

/// The grouping in force: by tag needs a key.
pub fn grouping(v: &View) -> Grouping {
    match v.prefs.box_grouping {
        Grouping::Tag if v.prefs.box_grouping_tag_key.as_deref().is_none_or(str::is_empty) => Grouping::Parent,
        g => g,
    }
}

fn state_order(l: Lifecycle) -> u8 {
    match l {
        Lifecycle::Failed => 0,
        Lifecycle::Running => 1,
        Lifecycle::Starting | Lifecycle::Provisioning => 2,
        Lifecycle::Stopping => 3,
        Lifecycle::Paused => 4,
        Lifecycle::Stopped => 5,
        Lifecycle::Unknown => 6,
        Lifecycle::Archived => 7,
    }
}

fn group_name(v: &View, grouping: Grouping, b: &Sandbox) -> String {
    match grouping {
        Grouping::Repository => b.repository().unwrap_or_else(|| "No repository".to_owned()),
        Grouping::Harness => {
            b.harness_name().or_else(|| b.config.name.clone()).unwrap_or_else(|| "Unknown harness".to_owned())
        }
        Grouping::State => b.lifecycle().title().to_owned(),
        Grouping::Tag => {
            let key = v.prefs.box_grouping_tag_key.as_deref().unwrap_or_default();
            match b.tag(key) {
                Some("") => key.to_owned(),
                Some(value) => value.to_owned(),
                None => format!("No {key}"),
            }
        }
        Grouping::Parent | Grouping::None => String::new(),
    }
}

/// The persisted key of a collapsed group: `<computer|all>\n<grouping>\n<tagKey>\n<group>`. The tag
/// is empty unless it is what groups the list: the last one chosen stays in the preferences, and
/// must not change what the other groupings' folds are called.
pub(super) fn group_key(v: &View, group: &str) -> String {
    let tag = match v.prefs.box_grouping {
        Grouping::Tag => v.prefs.box_grouping_tag_key.as_deref().unwrap_or_default(),
        _ => "",
    };
    format!("{}\n{}\n{}\n{}", v.prefs.scope.as_deref().unwrap_or("all"), v.prefs.box_grouping.key(), tag, group)
}

/// The nodes of a tree (parents before children) that `keep` admits, each under its nearest
/// ancestor that stays, from `base` down.
fn prune<'a>(nodes: Vec<Node<'a>>, base: u32, keep: impl Fn(&Host, &Sandbox) -> bool) -> Vec<Node<'a>> {
    let mut above: Vec<(u32, u32)> = Vec::new();
    let mut out = Vec::new();
    for n in nodes {
        while above.last().is_some_and(|(was, _)| *was >= n.depth) {
            above.pop();
        }
        if keep(n.host, n.b) {
            let depth = above.last().map_or(base, |(_, now)| now + 1);
            above.push((n.depth, depth));
            out.push(Node { depth, ..n });
        }
    }
    out
}

#[cfg(test)]
thread_local! {
    /// How many listings this thread has made, for the tests that count them.
    pub(crate) static LISTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Sidebar {
    /// What the sidebar lists now. While it is narrowed every section, manager and group is open:
    /// a match folded away would read as no match.
    pub fn listing<'a>(&self, v: &View<'a>) -> Listing<'a> {
        #[cfg(test)]
        LISTED.set(LISTED.get() + 1);
        let narrowed = self.narrowed();
        let query = self.search.text.to_lowercase();
        let keep = |h: &Host, b: &Sandbox| self.admits(v, &query, h.id(), b);
        let open = |key: &str| narrowed || !v.prefs.sidebar_collapsed.iter().any(|k| k == key);
        let mut out = Listing { managers_open: open("managers"), boxes_open: open("boxes"), ..Default::default() };
        let grouping = grouping(v);
        if grouping == Grouping::Parent {
            let tree = managers::derive(v.scoped_hosts());
            for m in tree.managers {
                let workers = prune(m.workers, 1, keep);
                if !workers.is_empty() || keep(m.host, m.b) {
                    let open = open(&format!("workers:{}/{}", m.host.id(), m.b.id));
                    out.managers.push(Shown { host: m.host, b: m.b, workers, open });
                }
            }
            out.boxes = prune(tree.boxes, 0, keep);
        } else {
            let mut live: Vec<(&'a Host, &'a Sandbox)> = v
                .scoped_hosts()
                .flat_map(|h| h.boxes().iter().map(move |b| (h, b)))
                .filter(|(h, b)| !b.is_archived() && keep(h, b))
                .collect();
            live.sort_by(|(_, a), (_, b)| natural_cmp(a.title(), b.title()));
            if grouping == Grouping::None {
                out.boxes = live.into_iter().map(|(host, b)| Node { host, b, depth: 0 }).collect();
            } else {
                out.groups = groups(v, grouping, live, narrowed);
            }
        }
        out.archived = v
            .scoped_hosts()
            .flat_map(|h| h.boxes().iter().map(move |b| (h, b)))
            .filter(|(h, b)| b.is_archived() && keep(h, b))
            .collect();
        out.archived.sort_by_key(|(_, b)| (b.archived_at().unwrap_or(i64::MAX), b.title().to_owned()));
        if narrowed {
            let current = v.selected_box();
            out.current_listed = current.is_some_and(|(h, b)| out.has(h.id(), &b.id));
            out.current = current.filter(|_| !out.current_listed || self.pin_held());
        }
        out
    }

    /// Every tag in scope, as `key` and `key=value` selectors, for the tag filter.
    pub fn tag_selectors(&self, v: &View) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for b in v.scoped_hosts().flat_map(|h| h.boxes()) {
            for (k, value) in b.meta.as_ref().and_then(|m| m.tags.as_ref()).into_iter().flatten() {
                out.push(k.clone());
                if !value.is_empty() {
                    out.push(format!("{k}={value}"));
                }
            }
        }
        out.sort_by(|a, b| natural_cmp(a, b).then_with(|| a.cmp(b)));
        out.dedup();
        out
    }

    /// The tag keys in scope, for *Group by › Tag…*.
    pub fn tag_keys(&self, v: &View) -> Vec<String> {
        self.tag_selectors(v).into_iter().filter(|s| !s.contains('=')).collect()
    }
}

fn groups<'a>(v: &View, grouping: Grouping, live: Vec<(&'a Host, &'a Sandbox)>, all_open: bool) -> Vec<Group<'a>> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<Group<'a>> = Vec::new();
    for (h, b) in live {
        let name = group_name(v, grouping, b);
        let i = *at.entry(name.clone()).or_insert_with(|| {
            let open = all_open || !v.prefs.collapsed_computer_repository_groups.contains(&group_key(v, &name));
            groups.push(Group { name, boxes: Vec::new(), open });
            groups.len() - 1
        });
        groups[i].boxes.push((h, b));
    }
    if grouping == Grouping::State {
        groups.sort_by_key(|g| state_order(g.boxes[0].1.lifecycle()));
    } else {
        // "No …" groups go last.
        groups.sort_by(|a, b| {
            a.name.starts_with("No ").cmp(&b.name.starts_with("No ")).then(natural_cmp(&a.name, &b.name))
        });
    }
    groups
}
