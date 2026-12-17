use super::{Item, Presence};
use crate::data::{Every, Poll, REFUSED_SECONDS, poll::backoff};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Queue {
    /// The reads of this computer's requests. A refused one (this sign-in may not list requests)
    /// asks again in minutes, not seconds.
    pub(super) poll: Poll,
    pub(super) requested: bool,
    pub(super) event_at: Option<f64>,
    pub(super) answered_during_read: bool,
    pub(super) items: Vec<Item>,
    pub(super) counts: BTreeMap<String, usize>,
    pub(super) error: Option<String>,
}

impl Queue {
    /// When the requests are next read. Unlike the other reads, the wait is measured from the last
    /// answer at the window's presence *now*, so coming forward shortens it at once.
    pub(super) fn wake(&self, now: f64, manual: bool, presence: Presence, active: bool) -> Option<f64> {
        if self.poll.reading() {
            return None;
        }
        if self.requested {
            return Some(now);
        }
        if manual {
            return None;
        }
        let every = Every {
            focused: Some(if active { 2.0 } else { 5.0 }),
            visible: Some(5.0),
            hidden: Some(if self.items.is_empty() { 30.0 } else { 10.0 }),
        };
        let interval = every.at(presence, false).expect("requests are read at every presence");
        let delay = if self.poll.refused() {
            REFUSED_SECONDS
        } else if self.poll.failures() > 0 {
            let backoff = backoff(self.poll.failures());
            if presence == Presence::Focused && active { backoff.min(30.0) } else { backoff }
        } else {
            interval
        };
        let regular = self.poll.read_at().map_or(now, |at| at + delay);
        Some(self.event_at.map_or(regular, |at| at.min(regular)))
    }

    pub(super) fn index_items(&mut self) {
        self.counts.clear();
        for item in &self.items {
            *self.counts.entry(item.sandbox().to_owned()).or_default() += 1;
        }
    }
}

impl Queue {
    pub(super) fn items(&self) -> &[Item] {
        &self.items
    }

    pub(super) fn count_for(&self, box_id: &str) -> usize {
        self.counts.get(box_id).copied().unwrap_or_default()
    }

    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The computer has answered at least once.
    pub(super) fn read(&self) -> bool {
        self.poll.read_at().is_some()
    }
}
