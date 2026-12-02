//! Reconcile the event stream's box state with the richer inventory listing.

use crate::client::events::{BoxEvent, Update};
use crate::model::Sandbox;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct EventInventory {
    pub current: bool,
    pub task: Option<crate::jobs::Task>,
    metadata: Vec<Sandbox>,
    events: BTreeMap<String, Option<BoxEvent>>,
    overrides: BTreeSet<String>,
    during_list: Option<BTreeSet<String>>,
    complete: bool,
}

impl EventInventory {
    pub fn listing_started(&mut self) {
        self.during_list = Some(BTreeSet::new());
    }

    pub fn listed(&mut self, boxes: Vec<Sandbox>) -> Vec<Sandbox> {
        self.metadata = boxes;
        self.overrides = self.during_list.take().unwrap_or_default();
        if !self.current {
            self.complete = false;
            self.events.retain(|id, _| self.overrides.contains(id));
        }
        self.rows()
    }

    /// True when one or more new rows need metadata from the next listing.
    pub fn apply(&mut self, update: Update) -> bool {
        match update {
            Update::Offline => self.current = false,
            Update::Current => self.current = true,
            Update::Replace(events) => {
                self.complete = true;
                self.current = true;
                self.overrides = events.keys().cloned().collect();
                if let Some(during) = &mut self.during_list {
                    during.clone_from(&self.overrides);
                }
                self.events = events.into_iter().map(|(id, event)| (id, Some(event))).collect();
                let listed: BTreeSet<_> = self.metadata.iter().map(|row| &row.id).collect();
                return self.events.keys().any(|id| !listed.contains(id));
            }
            Update::Upsert(event) => {
                let id = event.sandbox_id.clone();
                let unlisted = !self.events.contains_key(&id) && !self.metadata.iter().any(|row| row.id == id);
                self.insert(id, Some(*event));
                return unlisted;
            }
            Update::Delete(id) => self.insert(id, None),
        }
        false
    }

    fn insert(&mut self, id: String, event: Option<BoxEvent>) {
        self.overrides.insert(id.clone());
        if let Some(during) = &mut self.during_list {
            during.insert(id.clone());
        }
        self.events.insert(id, event);
    }

    pub fn rows(&self) -> Vec<Sandbox> {
        let listed: BTreeSet<_> = self.metadata.iter().map(|row| &row.id).collect();
        let mut rows = Vec::new();
        for row in &self.metadata {
            match self.events.get(&row.id) {
                Some(Some(event)) if self.overrides.contains(&row.id) => rows.push(event.applying(Some(row))),
                Some(None) => {}
                None if self.complete || row.runtime.state == "deleted" => {}
                _ => rows.push(row.clone()),
            }
        }
        rows.extend(
            self.events
                .iter()
                .filter(|(id, _)| !listed.contains(id))
                .filter_map(|(_, event)| event.as_ref().map(|event| event.applying(None))),
        );
        rows
    }
}
