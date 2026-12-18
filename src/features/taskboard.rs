//! The Tasks page (Act 6, board 32; `Page::Taskboard`): every task in scope, grouped under the
//! manager that runs it, then *Tasks without a manager*, then the archived ones. A manager is never
//! one of the tasks. This holds the page's search and works out its groups and counts from the
//! inventory, through a `View`; nothing here changes a box.

use crate::app::{Host, natural_cmp};
use crate::cx::View;
use crate::features::managers::{self, Node};
use crate::model::Sandbox;
use rune::TextEdit;

#[derive(Default)]
pub struct Taskboard {
    /// What the page's *Search tasks* field holds. It matches names.
    search: TextEdit,
}

impl Taskboard {
    pub fn search(&self) -> &TextEdit {
        &self.search
    }

    pub fn search_mut(&mut self) -> &mut TextEdit {
        &mut self.search
    }

    /// The search hides some tasks.
    pub fn narrowed(&self) -> bool {
        !self.search.text.trim().is_empty()
    }

    /// *Clear filters*: every task again.
    pub fn clear(&mut self) {
        self.search.replace_text("");
    }

    /// What the page lists now. `waiting` says a request waits on a box.
    pub fn board<'a>(&self, v: &View<'a>, waiting: impl Fn(&Host, &Sandbox) -> bool) -> Board<'a> {
        board(v, &self.search.text, waiting)
    }
}

/// Where a task stands, for the order of the page: waiting on you, running, then the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Waiting,
    Running,
    Rest,
}

fn rank(b: &Sandbox, waiting: bool) -> Rank {
    if waiting {
        Rank::Waiting
    } else if b.has_running_runtime() {
        Rank::Running
    } else {
        Rank::Rest
    }
}

/// One task as the page lists it: its depth below the group (a task another task started sits
/// one deeper than its parent), and whether a request waits on it.
pub struct Line<'a> {
    pub host: &'a Host,
    pub b: &'a Sandbox,
    pub name: String,
    pub depth: u32,
    pub waiting: bool,
}

impl Line<'_> {
    pub fn rank(&self) -> Rank {
        rank(self.b, self.waiting)
    }
}

/// A manager's tasks, or (no manager) every task without one.
pub struct Group<'a> {
    pub manager: Option<(&'a Host, &'a Sandbox)>,
    pub tasks: Vec<Line<'a>>,
}

impl Group<'_> {
    fn rank(&self) -> Rank {
        self.tasks.iter().map(Line::rank).min().unwrap_or(Rank::Rest)
    }
}

#[derive(Default)]
pub struct Board<'a> {
    /// The managers with a task the search lets through, then *Tasks without a manager*.
    pub groups: Vec<Group<'a>>,
    /// Archived boxes the search lets through, oldest archived first. Archived managers are here
    /// too: this is the only place left to restore or purge one.
    pub archived: Vec<(&'a Host, &'a Sandbox)>,
    /// Every task in scope that isn't archived, whatever the search: the page's sentence.
    pub total: usize,
    /// Running and not waiting on you.
    pub running: usize,
    pub waiting: usize,
}

fn board<'a>(v: &View<'a>, query: &str, waiting: impl Fn(&Host, &Sandbox) -> bool) -> Board<'a> {
    let query = query.trim().to_lowercase();
    let tree = managers::derive(v.scoped_hosts());
    let line = |n: Node<'a>, lift: u32| {
        let waits = waiting(n.host, n.b);
        Line {
            host: n.host,
            b: n.b,
            name: crate::features::boxes::names::shown(&n.b.title()).name,
            depth: n.depth.saturating_sub(lift),
            waiting: waits,
        }
    };
    let mut out = Board::default();
    let mut groups = Vec::new();
    let mut unmanaged = Vec::new();
    for m in tree.managers {
        let all: Vec<Line> = m.workers.into_iter().map(|n| line(n, 1)).collect();
        out.count(&all);
        let tasks = order(matching(all, &query));
        if !tasks.is_empty() {
            groups.push(Group { manager: Some((m.host, m.b)), tasks });
        }
    }
    let all: Vec<Line> = tree.boxes.into_iter().map(|n| line(n, 0)).collect();
    out.count(&all);
    unmanaged.extend(order(matching(all, &query)));
    groups.sort_by(|a, b| {
        let name = |g: &Group| g.manager.map(|(_, m)| crate::features::boxes::names::shown(&m.title()).name);
        a.rank().cmp(&b.rank()).then_with(|| natural_cmp(&name(a).unwrap_or_default(), &name(b).unwrap_or_default()))
    });
    if !unmanaged.is_empty() {
        groups.push(Group { manager: None, tasks: unmanaged });
    }
    out.groups = groups;
    out.archived = v
        .scoped_hosts()
        .flat_map(|h| h.boxes().iter().map(move |b| (h, b)))
        .filter(|(_, b)| b.is_archived() && names(b, &query))
        .collect();
    out.archived.sort_by_key(|(_, b)| (b.archived_at().unwrap_or(i64::MAX), b.title().into_owned()));
    out
}

impl Board<'_> {
    fn count(&mut self, lines: &[Line]) {
        self.total += lines.len();
        self.running += lines.iter().filter(|l| l.rank() == Rank::Running).count();
        self.waiting += lines.iter().filter(|l| l.waiting).count();
    }

    /// The search left nothing, live or archived.
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.archived.is_empty()
    }
}

/// The name shown matches the search (an empty search matches everything).
fn names(b: &Sandbox, query: &str) -> bool {
    query.is_empty() || crate::features::boxes::names::shown(&b.title()).name.to_lowercase().contains(query)
}

/// The lines whose name matches, each under its nearest ancestor that does.
fn matching<'a>(lines: Vec<Line<'a>>, query: &str) -> Vec<Line<'a>> {
    if query.is_empty() {
        return lines;
    }
    let mut above: Vec<(u32, u32)> = Vec::new();
    let mut out = Vec::new();
    for l in lines {
        while above.last().is_some_and(|(was, _)| *was >= l.depth) {
            above.pop();
        }
        if l.name.to_lowercase().contains(query) {
            let depth = above.last().map_or(0, |(_, now)| now + 1);
            above.push((l.depth, depth));
            out.push(Line { depth, ..l });
        }
    }
    out
}

/// A tree in pre-order, its siblings put in the page's order (waiting, running, the rest; by name
/// inside each), each keeping its own tasks below it.
fn order(lines: Vec<Line<'_>>) -> Vec<Line<'_>> {
    let Some(base) = lines.iter().map(|l| l.depth).min() else { return lines };
    let mut trees: Vec<Vec<Line>> = Vec::new();
    for l in lines {
        match trees.last_mut() {
            Some(tree) if l.depth > base => tree.push(l),
            _ => trees.push(vec![l]),
        }
    }
    trees.sort_by(|a, b| a[0].rank().cmp(&b[0].rank()).then_with(|| natural_cmp(&a[0].name, &b[0].name)));
    trees
        .into_iter()
        .flat_map(|mut tree| {
            let rest = order(tree.split_off(1));
            tree.into_iter().chain(rest)
        })
        .collect()
}

/// *9 tasks. 5 are running and one is waiting on you.* A zero count is left out.
pub fn sentence(total: usize, running: usize, waiting: usize) -> String {
    let tasks = if total == 1 { "1 task.".to_owned() } else { format!("{total} tasks.") };
    let part = |n: usize, what: &str| match n {
        0 => None,
        1 => Some(format!("one is {what}")),
        n => Some(format!("{n} are {what}")),
    };
    let parts: Vec<String> =
        [part(running, "running"), part(waiting, "waiting on you")].into_iter().flatten().collect();
    if parts.is_empty() {
        return tasks;
    }
    let mut rest = parts.join(" and ");
    if let Some(first) = rest.get(..1) {
        rest = first.to_uppercase() + &rest[1..];
    }
    format!("{tasks} {rest}.")
}

#[cfg(test)]
mod tests {
    use super::sentence;

    #[test]
    fn the_sentence_leaves_out_a_zero_count() {
        assert_eq!(sentence(9, 5, 1), "9 tasks. 5 are running and one is waiting on you.");
        assert_eq!(sentence(3, 0, 2), "3 tasks. 2 are waiting on you.");
        assert_eq!(sentence(1, 1, 0), "1 task. One is running.");
        assert_eq!(sentence(4, 0, 0), "4 tasks.");
        assert_eq!(sentence(0, 0, 0), "0 tasks.");
    }
}
