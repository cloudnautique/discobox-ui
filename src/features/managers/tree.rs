//! Managers and what runs under them, derived from the inventory (docs/design/new-shell/SPEC.md
//! §1). A manager is a box tagged `manager`; its workers are the boxes under it by
//! `parentSandboxId`; every other box is the person's own, listed as a tree by parent.
//!
//! Nothing here is stored: the sidebar derives it again whenever the inventory changes.

use crate::app::{Host, natural_cmp};
use crate::model::Sandbox;
use std::collections::{HashMap, HashSet};

/// The tag that makes a box a manager.
pub const MANAGER_TAG: &str = "manager";

pub fn is_manager(b: &Sandbox) -> bool {
    b.tag(MANAGER_TAG).is_some()
}

/// The tag that holds a manager's hue. It is a server tag, so the hue follows the person across
/// computers and desktops; the views only read it.
pub const HUE_TAG: &str = "hue";

/// The manager hues of the Act 4 direction, in the order they are handed out.
pub const HUES: [&str; 4] = ["violet", "orchid", "teal", "ember"];

fn managers_in_order(hosts: &[Host]) -> Vec<(&str, &str)> {
    let mut all: Vec<(&str, &str, &str)> = hosts
        .iter()
        .flat_map(|h| {
            h.boxes()
                .iter()
                .filter(|b| is_manager(b) && !b.is_archived())
                .map(move |b| (b.created_at.as_deref().unwrap_or(""), h.id(), b.id.as_str()))
        })
        .collect();
    all.sort();
    all.into_iter().map(|(_, h, b)| (h, b)).collect()
}

/// The hue of the manager a box is, or works under: the one its tag names, else (a manager made
/// before hues, or by its agent) the next in order from its place among the managers. Nothing is
/// written to the box.
pub fn hue_of(hosts: &[Host], host: &str, b: &Sandbox) -> Option<(&'static str, bool)> {
    let h = hosts.iter().find(|h| h.id() == host)?;
    let (at, worker) = manager_above(h, b)?;
    let named = at.tag(HUE_TAG).and_then(|t| HUES.iter().find(|name| **name == t));
    let hue = named.copied().or_else(|| {
        let place = managers_in_order(hosts).iter().position(|(h, id)| *h == host && *id == at.id)?;
        Some(HUES[place % HUES.len()])
    })?;
    Some((hue, worker))
}

/// Whether this desktop made the manager `m` on `h`: it created it, or a Getting started box it
/// made did (`createdBySandboxId`). A box can tag itself `manager` and copy another's `hue`, so
/// the tags alone are not a trust cue next to an approval button (L9).
pub fn recorded(ledger: &crate::ledger::Ledger, h: &Host, m: &Sandbox) -> bool {
    use crate::ledger::Purpose;
    ledger.has(&h.server_key(), &m.id, Purpose::Manager)
        || m.created_by_sandbox_id.as_deref().is_some_and(|by| ledger.has(&h.server_key(), by, Purpose::Onboarding))
}

/// The managers on `h` that this desktop didn't make, so far as it knows.
pub fn unrecorded<'a>(ledger: &crate::ledger::Ledger, h: &'a Host) -> Vec<&'a Sandbox> {
    h.boxes().iter().filter(|b| !b.is_archived() && is_manager(b) && !recorded(ledger, h, b)).collect()
}

/// The manager a box is, or works under.
pub fn manager_of<'a>(hosts: &'a [Host], host: &str, b: &'a Sandbox) -> Option<&'a Sandbox> {
    let h = hosts.iter().find(|h| h.id() == host)?;
    manager_above(h, b).map(|(m, _)| m)
}

/// The manager `b` is or works under, and whether it works under it. The server's parents are
/// data a box wrote about itself, so the walk visits each box once: a parent cycle (a box its own
/// parent, or a→b→a) has no manager.
fn manager_above<'a>(h: &'a Host, b: &'a Sandbox) -> Option<(&'a Sandbox, bool)> {
    let mut at = b;
    let mut seen = HashSet::new();
    let mut worker = false;
    while !is_manager(at) {
        if !seen.insert(at.id.as_str()) {
            return None;
        }
        at = at.parent_sandbox_id.as_deref().and_then(|id| h.find(id))?;
        worker = true;
    }
    Some((at, worker))
}

/// The hue a new manager gets: the next in order, wrapping.
pub fn next_hue(hosts: &[Host]) -> &'static str {
    HUES[managers_in_order(hosts).len() % HUES.len()]
}

/// A box in a tree, with its depth below the tree's root (a manager, or a top-level box).
pub struct Node<'a> {
    pub(crate) host: &'a Host,
    pub(crate) b: &'a Sandbox,
    pub(crate) depth: u32,
}

/// A manager and the workers under it, in tree order. A worker's own children are workers too.
/// A manager under a manager is a manager of its own, with its own workers.
pub struct Manager<'a> {
    pub(crate) host: &'a Host,
    pub(crate) b: &'a Sandbox,
    pub(crate) workers: Vec<Node<'a>>,
}

#[derive(Default)]
pub struct Tree<'a> {
    pub(crate) managers: Vec<Manager<'a>>,
    /// Every box that is neither a manager nor under one, as a forest by parent.
    pub(crate) boxes: Vec<Node<'a>>,
}

/// The managers, workers and plain boxes of `hosts`, archived boxes left out. Parents are looked
/// up within a computer; a box whose parent isn't listed (archived, or never read) is a root.
pub fn derive<'a>(hosts: impl IntoIterator<Item = &'a Host>) -> Tree<'a> {
    let mut tree = Tree::default();
    for host in hosts {
        let live: Vec<&Sandbox> = host.boxes().iter().filter(|b| !b.is_archived()).collect();
        let by_id: HashMap<&str, &Sandbox> = live.iter().map(|b| (b.id.as_str(), *b)).collect();
        let mut children: HashMap<&str, Vec<&Sandbox>> = HashMap::new();
        let mut roots: Vec<&Sandbox> = Vec::new();
        for b in &live {
            match b.parent_sandbox_id.as_deref().filter(|p| *p != b.id && by_id.contains_key(p)) {
                Some(parent) => children.entry(parent).or_default().push(b),
                None => roots.push(b),
            }
        }
        // By the name shown (a spinner or a status in the stored name doesn't move a box).
        let by_title = |a: &&Sandbox, b: &&Sandbox| {
            natural_cmp(
                &crate::features::boxes::names::shown(a.title()).name,
                &crate::features::boxes::names::shown(b.title()).name,
            )
        };
        roots.sort_by(by_title);
        children.values_mut().for_each(|c| c.sort_by(by_title));

        let mut seen: HashSet<String> = HashSet::new();
        let mut managers: Vec<&Sandbox> = live.iter().copied().filter(|b| is_manager(b)).collect();
        managers.sort_by(by_title);
        for m in managers {
            let mut workers = Vec::new();
            let below = children.get(m.id.as_str()).map_or(&[][..], Vec::as_slice);
            visit(host, below, 1, &children, &mut seen, &mut workers);
            tree.managers.push(Manager { host, b: m, workers });
        }

        // Plain boxes: the forest of what no manager owns. A plain box can't sit under a manager,
        // so a root that is a manager's descendant (an orphaned worker) is already taken.
        for root in roots {
            visit(host, &[root], 0, &children, &mut seen, &mut tree.boxes);
        }
        // A parent cycle has no root; list what is left rather than hide it.
        let mut left: Vec<&Sandbox> =
            live.iter().copied().filter(|b| !seen.contains(&b.id) && !is_manager(b)).collect();
        left.sort_by(by_title);
        for b in left {
            visit(host, &[b], 0, &children, &mut seen, &mut tree.boxes);
        }
    }
    tree
}

/// Lists `start` and, under each, the boxes that hang from it, in order, down to (not through) a
/// nested manager. Each box is listed once. Iterative: a chain of any depth, however a server
/// answers, can't overflow the stack (sec2:t38).
fn visit<'a>(
    host: &'a Host,
    start: &[&'a Sandbox],
    depth: u32,
    children: &HashMap<&str, Vec<&'a Sandbox>>,
    seen: &mut HashSet<String>,
    out: &mut Vec<Node<'a>>,
) {
    let mut stack: Vec<(std::slice::Iter<'_, &'a Sandbox>, u32)> = vec![(start.iter(), depth)];
    while let Some((level, depth)) = stack.last_mut() {
        let depth = *depth;
        let Some(&b) = level.next() else {
            stack.pop();
            continue;
        };
        if is_manager(b) || !seen.insert(b.id.clone()) {
            continue;
        }
        out.push(Node { host, b, depth });
        let below = children.get(b.id.as_str()).map_or(&[][..], Vec::as_slice);
        stack.push((below.iter(), depth + 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manager_wears_its_tag_else_its_place_and_a_worker_wears_its_managers() {
        let mut s = crate::app::State::new(vec![crate::hosts::demo()], crate::prefs::Prefs::default());
        s.jobs.set_inline(true);
        s.connect_all();
        for _ in 0..4 {
            s.tick(0.0);
        }
        let (host, manager) = {
            let (h, b) = s.hosts.iter().find_map(|h| h.boxes().iter().find(|b| is_manager(b)).map(|b| (h, b))).unwrap();
            (h.id().to_owned(), b.id.clone())
        };
        let hue = |s: &crate::app::State, id: &str| {
            let h = s.host(&host).unwrap();
            hue_of(&s.hosts, &host, h.find(id).unwrap())
        };
        let (derived, worker) = hue(&s, &manager).unwrap();
        assert!(!worker && HUES.contains(&derived));
        assert_eq!(next_hue(&s.hosts), HUES[managers_in_order(&s.hosts).len() % HUES.len()]);
        // A tag wins over position.
        let want = HUES.iter().find(|h| **h != derived).unwrap();
        for h in s.hosts.iter_mut() {
            for b in h.boxes_mut().iter_mut().filter(|b| b.id == manager) {
                let meta = b.meta.get_or_insert_with(Default::default);
                meta.tags.get_or_insert_with(Default::default).insert(HUE_TAG.into(), (*want).into());
            }
        }
        assert_eq!(hue(&s, &manager), Some((*want, false)));
    }

    fn host(boxes: &[serde_json::Value]) -> Host {
        let mut h = crate::hosts::demo();
        *h.boxes_mut() = boxes
            .iter()
            .map(|b| {
                let mut b = b.clone();
                b["projectId"] = "p".into();
                b["runtime"] = serde_json::json!({"state":"ready","runtimeState":"running"});
                serde_json::from_value(b).unwrap()
            })
            .collect();
        h
    }

    fn b(id: &str, parent: Option<&str>, manager: bool) -> serde_json::Value {
        let tags = if manager { serde_json::json!({"manager": ""}) } else { serde_json::json!({}) };
        serde_json::json!({"id":id,"displayName":id,"parentSandboxId":parent,"meta":{"tags":tags}})
    }

    fn ids<'a>(nodes: &'a [Node]) -> Vec<(&'a str, u32)> {
        nodes.iter().map(|n| (n.b.id.as_str(), n.depth)).collect()
    }

    /// sec2:t38. The parents are what boxes wrote about themselves: a chain of any depth, under a
    /// manager or among plain boxes, is listed without recursion (a recursive walk overflowed).
    #[test]
    fn a_very_deep_chain_is_listed_without_recursion() {
        const DEPTH: usize = 50_000;
        let chain = |first: &str, parent: Option<&str>, tag: &str| -> Vec<serde_json::Value> {
            let mut boxes = Vec::new();
            let mut parent = parent.map(str::to_owned);
            for i in 0..DEPTH {
                let id = format!("{tag}{i}");
                boxes.push(b(&id, parent.as_deref(), i == 0 && first == "manager"));
                parent = Some(id);
            }
            boxes
        };
        let mut boxes = chain("manager", None, "m");
        boxes.extend(chain("plain", None, "p"));
        let h = host(&boxes);
        let t = derive([&h]);
        assert_eq!(t.managers.len(), 1);
        assert_eq!(t.managers[0].workers.len(), DEPTH - 1);
        assert_eq!(t.managers[0].workers.last().map(|n| n.depth), Some(DEPTH as u32 - 1));
        assert_eq!(t.boxes.len(), DEPTH);
        assert_eq!(t.boxes.last().map(|n| n.depth), Some(DEPTH as u32 - 1));
    }

    #[test]
    fn a_tagged_box_is_a_manager_with_its_children_under_it_and_not_in_boxes() {
        let h =
            host(&[b("m", None, true), b("w2", Some("m"), false), b("w1", Some("m"), false), b("own", None, false)]);
        let t = derive([&h]);
        assert_eq!(t.managers.len(), 1);
        assert_eq!(t.managers[0].b.id, "m");
        assert_eq!(ids(&t.managers[0].workers), [("w1", 1), ("w2", 1)], "workers in name order");
        assert_eq!(ids(&t.boxes), [("own", 0)], "neither the manager nor its workers are plain boxes");
    }

    #[test]
    fn an_untagged_box_with_children_is_a_tree_under_boxes() {
        let h =
            host(&[b("a", None, false), b("a1", Some("a"), false), b("a1x", Some("a1"), false), b("z", None, false)]);
        let t = derive([&h]);
        assert!(t.managers.is_empty());
        assert_eq!(ids(&t.boxes), [("a", 0), ("a1", 1), ("a1x", 2), ("z", 0)]);
    }

    #[test]
    fn a_workers_children_are_workers_too() {
        let h = host(&[b("m", None, true), b("w", Some("m"), false), b("sub", Some("w"), false)]);
        let t = derive([&h]);
        assert_eq!(ids(&t.managers[0].workers), [("w", 1), ("sub", 2)]);
        assert!(t.boxes.is_empty());
    }

    #[test]
    fn a_manager_under_a_manager_is_a_manager_of_its_own_with_its_own_workers() {
        let h = host(&[b("outer", None, true), b("inner", Some("outer"), true), b("w", Some("inner"), false)]);
        let t = derive([&h]);
        let names: Vec<_> = t.managers.iter().map(|m| m.b.id.as_str()).collect();
        assert_eq!(names, ["inner", "outer"]);
        assert!(t.managers.iter().find(|m| m.b.id == "outer").unwrap().workers.is_empty());
        assert_eq!(ids(&t.managers.iter().find(|m| m.b.id == "inner").unwrap().workers), [("w", 1)]);
        assert!(t.boxes.is_empty());
    }

    #[test]
    fn a_box_whose_parent_is_missing_is_a_root() {
        let h = host(&[b("orphan", Some("gone"), false), b("lost-worker", Some("gone-too"), false)]);
        let t = derive([&h]);
        assert_eq!(ids(&t.boxes), [("lost-worker", 0), ("orphan", 0)]);
    }

    #[test]
    fn a_parent_cycle_lists_each_box_once() {
        let h = host(&[b("a", Some("b"), false), b("b", Some("a"), false), b("self", Some("self"), false)]);
        let t = derive([&h]);
        assert_eq!(ids(&t.boxes), [("self", 0), ("a", 0), ("b", 1)], "a cycle is listed, once, from its first name");
    }

    /// A box that names itself, or two that name each other, as parent hangs nothing: the avatar's
    /// walk up to a manager ends, with no manager (sec:M-a/t52, cx:t70).
    #[test]
    fn a_parent_cycle_has_no_manager_and_the_walk_ends() {
        let h = host(&[b("a", Some("b"), false), b("b", Some("a"), false), b("self", Some("self"), false)]);
        let hosts = [h];
        let id_of_host = hosts[0].id().to_owned();
        for id in ["a", "b", "self"] {
            let bx = hosts[0].find(id).unwrap();
            assert!(manager_of(&hosts, &id_of_host, bx).is_none(), "{id}");
            assert!(hue_of(&hosts, &id_of_host, bx).is_none(), "{id}");
        }
    }

    #[test]
    fn a_worker_still_finds_its_manager_and_hue() {
        let hosts = [host(&[b("m", None, true), b("w", Some("m"), false)])];
        let (id, w) = (hosts[0].id().to_owned(), hosts[0].find("w").unwrap());
        assert_eq!(manager_of(&hosts, &id, w).map(|m| m.id.as_str()), Some("m"));
        assert_eq!(hue_of(&hosts, &id, w).map(|(_, worker)| worker), Some(true));
    }

    #[test]
    fn archived_boxes_are_left_out() {
        let mut archived = b("old", None, true);
        archived["runtime"] = serde_json::json!({"state":"archived"});
        let mut h = host(&[b("m", None, true), b("w", Some("m"), false)]);
        let mut old: Sandbox = serde_json::from_value(archived).unwrap();
        old.runtime.state = "archived".into();
        h.boxes_mut().push(old);
        let t = derive([&h]);
        assert_eq!(t.managers.len(), 1);
    }
}
