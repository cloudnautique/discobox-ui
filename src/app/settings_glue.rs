//! `State`'s side of the Settings window: the snapshot it is handed.

use super::State;
use crate::settings::Snapshot;

impl State {
    pub fn settings_snapshot(&self) -> Snapshot {
        Snapshot::of(&self.hosts, &self.prefs, self.active_host().map(|h| h.id()))
    }
}
