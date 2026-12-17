//! The Needs you page (Act 6 SPEC §4, board 26): everything that waits on the person, on every
//! connected computer, grouped by the manager it is for. Its state is which item is selected; what
//! is listed comes from the approvals, the proposal and the boxes (`app/needs_you_glue.rs`), and
//! is put in order here.

use crate::features::approvals::Key;
use crate::model::Sandbox;

#[cfg(test)]
mod tests;

/// The kind of a listed box that needs the person, beside the request kinds and `proposal`.
pub const BOX: &str = "box";

/// Why a box needs the person, when no request of its own says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxNeed {
    /// It is in error, or needs repair: *{name} has a problem*.
    Problem,
    /// Its agent waits for input that isn't a request: *{name} is waiting for you*.
    Waiting,
}

/// Why `b` needs the person, if it does. `requests` is how many requests wait on it: a box with
/// one is listed by its request instead. Home and the Needs you page share this.
pub fn box_need(b: &Sandbox, requests: usize, wall: f64) -> Option<BoxNeed> {
    if b.is_archived() {
        None
    } else if b.needs_attention() || b.needs_repair() {
        Some(BoxNeed::Problem)
    } else if crate::features::home::agent_state(b, wall) == "waiting" && requests == 0 {
        Some(BoxNeed::Waiting)
    } else {
        None
    }
}

/// One thing that waits: a request, the agent's proposal or a box.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: Key,
    /// The box it is about.
    pub box_id: String,
    /// When it was asked (wall seconds), when known.
    pub at: Option<f64>,
}

/// The entries of one manager on one computer, or of the tasks without a manager there.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub host: String,
    /// The manager's box id. `None` is *Tasks without a manager*.
    pub manager: Option<String>,
    pub entries: Vec<Entry>,
}

impl Group {
    /// The longest wait: when its oldest entry was asked. Unknown times wait least.
    fn oldest(&self) -> f64 {
        self.entries.first().and_then(|e| e.at).unwrap_or(f64::INFINITY)
    }
}

/// Puts `listed` (each with the manager it is for) in the page's order: groups by their longest
/// wait, oldest first inside each. Ties keep the order they were listed in, so an entry that joins
/// takes its place without moving the others.
pub fn arrange(listed: Vec<(String, Option<String>, Entry)>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (host, manager, entry) in listed {
        match groups.iter_mut().find(|g| g.host == host && g.manager == manager) {
            Some(g) => g.entries.push(entry),
            None => groups.push(Group { host, manager, entries: vec![entry] }),
        }
    }
    let wait = |e: &Entry| e.at.unwrap_or(f64::INFINITY);
    for g in &mut groups {
        g.entries.sort_by(|a, b| wait(a).total_cmp(&wait(b)));
    }
    groups.sort_by(|a, b| a.oldest().total_cmp(&b.oldest()));
    groups
}

/// What the page shows on its right: the item the person picked. It never moves by itself: an
/// answered request stays selected, as answered, until the person picks another or *Next request*.
#[derive(Default)]
pub struct NeedsYou {
    selected: Option<Key>,
    /// Where the page was opened from to review one request, and that request: the page goes back
    /// there once it is answered or set aside (*Later*), and offers *Back to …* until then.
    origin: Option<(Origin, Option<Key>)>,
    /// *Review approvals* found nothing from this task waiting: its name.
    nothing_from: Option<String>,
    /// The answer (`Review::bound`) Enter last sent: a held Enter repeats the key, and must not send
    /// an answer the server refused again. The button is the way to try it again.
    entered: Option<String>,
}

/// Where the person was when a request sent them to the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// A step of onboarding (*Details…* on the agent's request).
    Onboarding(crate::features::onboarding::Step),
    /// A lead's workspace, with a task open in its rail when one was: `(host, id)` each, and the
    /// task's name for *Back to {task}*.
    Task { lead: (String, String), task: Option<(String, String)>, name: String },
}

impl Origin {
    /// *Back to Getting started*, *Back to {task}*.
    pub fn back(&self) -> String {
        match self {
            Origin::Onboarding(_) => "Back to Getting started".into(),
            Origin::Task { name, .. } => format!("Back to {name}"),
        }
    }
}

impl NeedsYou {
    pub fn selected(&self) -> Option<&Key> {
        self.selected.as_ref()
    }

    pub fn select(&mut self, key: Option<Key>) {
        self.selected = key;
        self.nothing_from = None;
    }

    /// The page was opened from `origin` to review `key` (or, with `None`, a task's requests).
    pub fn came_from(&mut self, origin: Option<Origin>, key: Option<Key>) {
        self.origin = origin.map(|o| (o, key));
    }

    pub fn origin(&self) -> Option<&Origin> {
        self.origin.as_ref().map(|(o, _)| o)
    }

    /// The origin, if the page was opened from it for `key`: an answer to, or *Later* on, that
    /// request goes back there.
    pub fn origin_for(&self, key: &Key) -> Option<&Origin> {
        self.origin.as_ref().filter(|(_, k)| k.as_ref() == Some(key)).map(|(o, _)| o)
    }

    pub fn take_origin(&mut self) -> Option<Origin> {
        self.origin.take().map(|(o, _)| o)
    }

    /// Nothing is selected because nothing from task `name` waits.
    pub fn nothing_from(&mut self, name: String) {
        self.selected = None;
        self.nothing_from = Some(name);
    }

    /// Enter is to send the answer keyed `bound`: whether it hasn't already.
    pub fn enter(&mut self, bound: String) -> bool {
        if self.entered.as_ref() == Some(&bound) {
            return false;
        }
        self.entered = Some(bound);
        true
    }

    pub fn nothing_from_name(&self) -> Option<&str> {
        self.nothing_from.as_deref()
    }
}
