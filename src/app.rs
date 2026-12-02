//! The app's state and what changes it. Views read this; handlers and landed jobs write it.
//! Nothing here draws, so it is tested without a window.

use crate::client::{BridgeRequest, ClientError, ErrorKind, Operation, SharedClient, decode};
use crate::jobs::Jobs;
use crate::model::{Indicator, Lifecycle, Sandbox, SandboxList};
use crate::theme::Appearance;
use rune::TextEdit;
use serde::Deserialize;

/// How often the box list refreshes while connected (discobox-ui's foreground cadence).
pub const REFRESH_SECONDS: f64 = 5.0;
/// Recovery waits, in seconds, between attempts after a transport failure.
const BACKOFF: [f64; 5] = [1.0, 2.0, 5.0, 10.0, 30.0];

#[derive(Clone, Debug, PartialEq)]
pub enum Connection {
    Connecting,
    Connected,
    /// A transport failure; recovery retries on its own after `retry_at`.
    Recovering { error: String, attempt: usize, retry_at: f64 },
    /// A failure recovery won't retry (refused, certificate, protocol).
    Failed(String),
}

impl Connection {
    pub fn is_connected(&self) -> bool {
        matches!(self, Connection::Connected)
    }
}

/// Which boxes the sidebar lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
            ActivityFilter::All => "All",
            ActivityFilter::Running => "Running",
            ActivityFilter::NeedsAttention => "Attention",
            ActivityFilter::Archived => "Archived",
        }
    }

    pub fn admits(self, b: &Sandbox) -> bool {
        match self {
            ActivityFilter::All => !b.is_archived(),
            ActivityFilter::Running => b.is_running(),
            ActivityFilter::NeedsAttention => !b.is_archived() && b.needs_attention(),
            ActivityFilter::Archived => b.is_archived(),
        }
    }
}

/// How the sidebar groups boxes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grouping {
    #[default]
    Repository,
    Parent,
    None,
}

impl Grouping {
    pub const ALL: [Grouping; 3] = [Grouping::Repository, Grouping::Parent, Grouping::None];

    pub fn title(self) -> &'static str {
        match self {
            Grouping::Repository => "Repository",
            Grouping::Parent => "Parent box",
            Grouping::None => "None",
        }
    }
}

/// One computer the app knows: today the local one (or the demo). Remote Iroh computers join
/// this list in the connections slice.
#[derive(Clone, Debug)]
pub struct Computer {
    pub id: String,
    pub name: String,
    pub local: bool,
}

#[derive(Deserialize)]
struct Project {
    id: String,
}

pub enum Msg {
    Project { generation: u64, result: Result<String, ClientError> },
    Boxes { generation: u64, result: Result<Vec<Sandbox>, ClientError> },
    ActionDone { box_id: String, action: String, result: Result<(), ClientError> },
}

pub struct State {
    pub client: SharedClient,
    pub appearance: Appearance,
    pub computer: Computer,
    pub connection: Connection,
    pub project_id: Option<String>,
    pub boxes: Vec<Sandbox>,
    pub loaded: bool,
    pub selected: Option<String>,
    pub search: TextEdit,
    pub filter: ActivityFilter,
    pub grouping: Grouping,
    pub collapsed_groups: Vec<String>,
    pub computers_expanded: bool,
    pub sidebar_width: f32,
    pub inspector_open: bool,
    /// A one-line notice under the toolbar: what the last command did or why it failed.
    pub notice: Option<(String, bool)>,
    pub pending_actions: Vec<(String, String)>,
    pub jobs: Jobs<Msg>,
    generation: u64,
    refreshing: bool,
    next_refresh: f64,
}

impl State {
    pub fn new(client: SharedClient, computer: Computer) -> State {
        State {
            client,
            appearance: Appearance::System,
            computer,
            connection: Connection::Connecting,
            project_id: None,
            boxes: Vec::new(),
            loaded: false,
            selected: None,
            search: TextEdit::new(""),
            filter: ActivityFilter::All,
            grouping: Grouping::Repository,
            collapsed_groups: Vec::new(),
            computers_expanded: true,
            sidebar_width: 280.0,
            inspector_open: true,
            notice: None,
            pending_actions: Vec::new(),
            jobs: Jobs::new(),
            generation: 0,
            refreshing: false,
            next_refresh: 0.0,
        }
    }

    pub fn is_demo(&self) -> bool {
        self.client.is_demo()
    }

    /// Start (or restart) a connection: find the default project, then list its boxes.
    pub fn connect(&mut self) {
        self.connection = Connection::Connecting;
        self.generation += 1;
        // Answers to the old generation are dropped, so nothing is in flight for this one.
        self.refreshing = false;
        let client = self.client.clone();
        let generation = self.generation;
        self.jobs.spawn(move || {
            let result = client
                .perform(&BridgeRequest::new(Operation::DefaultProject))
                .and_then(|body| decode::<Project>(Operation::DefaultProject, &body))
                .map(|p| p.id)
                // A client that may not read the project record (a box's own) still reaches it
                // as `default`, the name the CLI uses; a real refusal resurfaces on the list.
                .or_else(|e| if e.kind == ErrorKind::Unauthorized { Ok("default".to_string()) } else { Err(e) });
            Msg::Project { generation, result }
        });
    }

    pub fn refresh(&mut self) {
        let Some(project) = self.project_id.clone() else {
            self.connect();
            return;
        };
        if self.refreshing {
            return;
        }
        self.refreshing = true;
        let client = self.client.clone();
        let generation = self.generation;
        self.jobs.spawn(move || {
            let result = client
                .perform(&BridgeRequest::new(Operation::Sandboxes).project(project))
                .and_then(|body| decode::<SandboxList>(Operation::Sandboxes, &body))
                .map(|l| l.sandboxes);
            Msg::Boxes { generation, result }
        });
    }

    /// Land answers and run the clocks. True when anything a view reads changed.
    pub fn tick(&mut self, now: f64) -> bool {
        let mut changed = false;
        for msg in self.jobs.drain() {
            self.apply(msg, now);
            changed = true;
        }
        match &self.connection {
            Connection::Connected if now >= self.next_refresh && !self.refreshing => self.refresh(),
            Connection::Recovering { retry_at, .. } if now >= *retry_at => {
                let attempt = match &self.connection {
                    Connection::Recovering { attempt, .. } => *attempt,
                    _ => 0,
                };
                self.connect();
                self.connection = Connection::Recovering {
                    error: "Reconnecting…".into(),
                    attempt,
                    retry_at: f64::INFINITY,
                };
                changed = true;
            }
            _ => {}
        }
        changed
    }

    /// When the next clock fires, for `wake_at`.
    pub fn next_wake(&self) -> Option<f64> {
        match &self.connection {
            Connection::Connected => Some(self.next_refresh),
            Connection::Recovering { retry_at, .. } if retry_at.is_finite() => Some(*retry_at),
            _ => None,
        }
    }

    pub fn apply(&mut self, msg: Msg, now: f64) {
        match msg {
            Msg::Project { generation, .. } | Msg::Boxes { generation, .. } if generation != self.generation => {}
            Msg::Project { result: Ok(id), .. } => {
                self.project_id = Some(id);
                self.connection = Connection::Connected;
                self.refresh();
            }
            Msg::Project { result: Err(e), .. } | Msg::Boxes { result: Err(e), .. } => {
                self.refreshing = false;
                self.fail(e, now);
            }
            Msg::Boxes { result: Ok(boxes), .. } => {
                self.refreshing = false;
                self.boxes = boxes;
                self.loaded = true;
                self.connection = Connection::Connected;
                self.next_refresh = now + REFRESH_SECONDS;
                if let Some(id) = &self.selected
                    && !self.boxes.iter().any(|b| &b.id == id)
                {
                    self.selected = None;
                }
                if self.selected.is_none() {
                    self.selected = self.visible_boxes().first().map(|b| b.id.clone());
                }
            }
            Msg::ActionDone { box_id, action, result } => {
                self.pending_actions.retain(|(b, a)| !(b == &box_id && a == &action));
                match result {
                    Ok(()) => {
                        let title = self.box_title(&box_id);
                        self.notice = Some((format!("{} {}.", past_tense(&action), title), false));
                        self.next_refresh = now;
                        self.refresh();
                    }
                    Err(e) => self.notice = Some((e.message, true)),
                }
            }
        }
    }

    fn fail(&mut self, e: ClientError, now: f64) {
        if e.kind == ErrorKind::Transport {
            let attempt = match &self.connection {
                Connection::Recovering { attempt, .. } => attempt + 1,
                _ => 0,
            };
            let wait = BACKOFF[attempt.min(BACKOFF.len() - 1)];
            self.connection = Connection::Recovering { error: e.message, attempt, retry_at: now + wait };
        } else {
            self.connection = Connection::Failed(e.message);
        }
    }

    pub fn box_title(&self, id: &str) -> String {
        self.boxes.iter().find(|b| b.id == id).map(|b| b.title().to_string()).unwrap_or_else(|| id.to_string())
    }

    pub fn selected_box(&self) -> Option<&Sandbox> {
        let id = self.selected.as_ref()?;
        self.boxes.iter().find(|b| &b.id == id)
    }

    /// The boxes the sidebar shows, in its order: filtered, searched, then by name.
    pub fn visible_boxes(&self) -> Vec<&Sandbox> {
        let query = self.search.text.clone();
        let mut v: Vec<&Sandbox> = self
            .boxes
            .iter()
            .filter(|b| self.filter.admits(b) && b.matches_search(&query))
            .collect();
        v.sort_by(|a, b| natural_cmp(a.title(), b.title()));
        v
    }

    /// The sidebar's rows: groups (by the chosen grouping) of boxes, each with its depth.
    pub fn sidebar_rows(&self) -> Vec<SidebarRow<'_>> {
        let boxes = self.visible_boxes();
        let mut rows = Vec::new();
        match self.grouping {
            Grouping::None => rows.extend(boxes.into_iter().map(|b| SidebarRow::Box { b, depth: 0, has_children: false })),
            Grouping::Repository => {
                let mut groups: Vec<(String, Vec<&Sandbox>)> = Vec::new();
                for b in boxes {
                    let name = b.repository().unwrap_or_else(|| "No repository".to_string());
                    match groups.iter_mut().find(|(g, _)| *g == name) {
                        Some((_, list)) => list.push(b),
                        None => groups.push((name, vec![b])),
                    }
                }
                groups.sort_by(|a, b| natural_cmp(&a.0, &b.0));
                for (name, list) in groups {
                    let collapsed = self.collapsed_groups.contains(&name);
                    rows.push(SidebarRow::Group { name: name.clone(), count: list.len(), collapsed });
                    if !collapsed {
                        rows.extend(list.into_iter().map(|b| SidebarRow::Box { b, depth: 0, has_children: false }));
                    }
                }
            }
            Grouping::Parent => {
                let ids: Vec<&str> = boxes.iter().map(|b| b.id.as_str()).collect();
                let roots: Vec<&Sandbox> = boxes
                    .iter()
                    .copied()
                    .filter(|b| b.parent_sandbox_id.as_deref().is_none_or(|p| !ids.contains(&p)))
                    .collect();
                fn walk<'a>(b: &'a Sandbox, depth: usize, all: &[&'a Sandbox], rows: &mut Vec<SidebarRow<'a>>) {
                    let children: Vec<&Sandbox> =
                        all.iter().copied().filter(|c| c.parent_sandbox_id.as_deref() == Some(&b.id)).collect();
                    rows.push(SidebarRow::Box { b, depth, has_children: !children.is_empty() });
                    for c in children {
                        walk(c, depth + 1, all, rows);
                    }
                }
                for r in roots {
                    walk(r, 0, &boxes, &mut rows);
                }
            }
        }
        rows
    }

    pub fn toggle_group(&mut self, name: &str) {
        if let Some(i) = self.collapsed_groups.iter().position(|g| g == name) {
            self.collapsed_groups.remove(i);
        } else {
            self.collapsed_groups.push(name.to_string());
        }
    }

    pub fn select(&mut self, id: &str) {
        self.selected = Some(id.to_string());
    }

    /// Move the selection by `delta` rows among the visible boxes (↑/↓ in the sidebar).
    pub fn select_relative(&mut self, delta: isize) {
        let ids: Vec<String> = self
            .sidebar_rows()
            .iter()
            .filter_map(|r| match r {
                SidebarRow::Box { b, .. } => Some(b.id.clone()),
                _ => None,
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        let at = self.selected.as_ref().and_then(|s| ids.iter().position(|i| i == s));
        let next = match at {
            Some(i) => (i as isize + delta).clamp(0, ids.len() as isize - 1) as usize,
            None => 0,
        };
        self.selected = Some(ids[next].clone());
    }

    /// Run a box action (start, stop, restart, archive, unarchive, rename, purge).
    pub fn box_action(&mut self, box_id: &str, action: &str, name: Option<String>) {
        let Some(project) = self.project_id.clone() else { return };
        if self.pending_actions.iter().any(|(b, a)| b == box_id && a == action) {
            return;
        }
        self.pending_actions.push((box_id.to_string(), action.to_string()));
        self.notice = Some((format!("{} {}…", present_participle(action), self.box_title(box_id)), false));
        let client = self.client.clone();
        let (box_id, action) = (box_id.to_string(), action.to_string());
        self.jobs.spawn(move || {
            let mut req = BridgeRequest::new(Operation::BoxAction).project(project).sandbox(&box_id).action(&action);
            if let Some(n) = name {
                req = req.named(n);
            }
            let result = client.perform(&req).map(|_| ());
            Msg::ActionDone { box_id, action, result }
        });
    }

    pub fn is_pending(&self, box_id: &str) -> bool {
        self.pending_actions.iter().any(|(b, _)| b == box_id)
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let live: Vec<&Sandbox> = self.boxes.iter().filter(|b| !b.is_archived()).collect();
        let running = live.iter().filter(|b| b.lifecycle() == Lifecycle::Running).count();
        let attention = live.iter().filter(|b| b.needs_attention()).count();
        (live.len(), running, attention)
    }
}

pub enum SidebarRow<'a> {
    Group { name: String, count: usize, collapsed: bool },
    Box { b: &'a Sandbox, depth: usize, has_children: bool },
}

fn past_tense(action: &str) -> &'static str {
    match action {
        "start" => "Started",
        "stop" => "Stopped",
        "restart" => "Restarted",
        "archive" => "Archived",
        "unarchive" => "Restored",
        "rename" => "Renamed",
        "purge" => "Purged",
        _ => "Updated",
    }
}

fn present_participle(action: &str) -> &'static str {
    match action {
        "start" => "Starting",
        "stop" => "Stopping",
        "restart" => "Restarting",
        "archive" => "Archiving",
        "unarchive" => "Restoring",
        "rename" => "Renaming",
        "purge" => "Purging",
        _ => "Updating",
    }
}

/// Finder-style ordering: case-insensitive, with runs of digits compared by value.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    x.next();
                }
                let mut m = String::new();
                while let Some(d) = y.peek().copied().filter(char::is_ascii_digit) {
                    m.push(d);
                    y.next();
                }
                let o = n.trim_start_matches('0').len().cmp(&m.trim_start_matches('0').len()).then(n.cmp(&m));
                if o.is_ne() {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o.is_ne() {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::DemoClient;
    use std::sync::Arc;

    fn demo() -> State {
        let mut s = State::new(
            Arc::new(DemoClient::new(false)),
            Computer { id: "local".into(), name: "This Computer".into(), local: true },
        );
        s.jobs.set_inline(true);
        s.connect();
        s.tick(0.0);
        s.tick(0.0);
        s
    }

    #[test]
    fn connecting_lists_boxes_and_selects_the_first() {
        let s = demo();
        assert!(s.connection.is_connected());
        assert_eq!(s.boxes.len(), 3);
        assert!(s.selected.is_some());
    }

    #[test]
    fn archive_moves_a_box_to_the_archived_filter() {
        let mut s = demo();
        s.box_action("demo-api", "archive", None);
        for _ in 0..3 {
            s.tick(1.0);
        }
        assert!(!s.visible_boxes().iter().any(|b| b.id == "demo-api"));
        s.filter = ActivityFilter::Archived;
        assert!(s.visible_boxes().iter().any(|b| b.id == "demo-api"));
        assert_eq!(s.notice.as_ref().unwrap().0, "Archived Review API pagination.");
    }

    #[test]
    fn parent_grouping_nests_children() {
        let mut s = demo();
        s.grouping = Grouping::Parent;
        let depths: Vec<(String, usize)> = s
            .sidebar_rows()
            .iter()
            .filter_map(|r| match r {
                SidebarRow::Box { b, depth, .. } => Some((b.id.clone(), *depth)),
                _ => None,
            })
            .collect();
        let ui = depths.iter().position(|(id, _)| id == "demo-ui").unwrap();
        assert_eq!(depths[ui + 1], ("demo-api".to_string(), 1));
    }

    #[test]
    fn transport_failure_backs_off_and_retries() {
        struct Down;
        impl crate::client::Client for Down {
            fn perform(&self, _: &BridgeRequest) -> crate::client::Result<Vec<u8>> {
                Err(ClientError::new("dial: refused").kind(ErrorKind::Transport))
            }
        }
        let mut s = State::new(Arc::new(Down), Computer { id: "l".into(), name: "L".into(), local: true });
        s.jobs.set_inline(true);
        s.connect();
        s.tick(10.0);
        assert!(matches!(s.connection, Connection::Recovering { retry_at, .. } if retry_at == 11.0));
        s.tick(11.0);
        s.tick(11.0);
        assert!(matches!(s.connection, Connection::Recovering { attempt: 1, retry_at, .. } if retry_at == 13.0));
    }

    #[test]
    fn natural_order() {
        let mut v = vec!["box 10", "Box 2", "box 1"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["box 1", "Box 2", "box 10"]);
    }
}
