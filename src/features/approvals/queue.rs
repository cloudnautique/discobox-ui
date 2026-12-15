use super::{Item, Presence};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Inbox {
    pub(super) approval_requests: Vec<Value>,
}

#[derive(Default)]
pub(super) struct Queue {
    pub(super) generation: u64,
    pub(super) reading: bool,
    pub(super) read_at: Option<f64>,
    pub(super) requested: bool,
    pub(super) event_at: Option<f64>,
    pub(super) failures: u32,
    pub(super) answered_during_read: bool,
    pub(super) items: Vec<Item>,
    pub(super) counts: BTreeMap<String, usize>,
    pub(super) error: Option<String>,
    /// The server said this sign-in may not list requests: ask again in minutes, not seconds.
    pub(super) refused: bool,
}

/// How long a refused read of the requests waits before asking again.
pub(super) const REFUSED_SECONDS: f64 = 300.0;

impl Queue {
    pub(super) fn wake(&self, now: f64, manual: bool, presence: Presence, active: bool) -> Option<f64> {
        if self.reading {
            return None;
        }
        if self.requested {
            return Some(now);
        }
        if manual {
            return None;
        }
        let interval = match (presence, active) {
            (Presence::Focused, true) => 2.0,
            (Presence::Hidden, _) if self.items.is_empty() => 30.0,
            (Presence::Hidden, _) => 10.0,
            _ => 5.0,
        };
        let delay = if self.refused {
            REFUSED_SECONDS
        } else if self.failures > 0 {
            let backoff = 20.0 * 2_f64.powi(self.failures as i32 - 1);
            if presence == Presence::Focused && active { backoff.min(30.0) } else { backoff }
        } else {
            interval
        };
        let regular = self.read_at.map_or(now, |at| at + delay);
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
        self.read_at.is_some()
    }
}
