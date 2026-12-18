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
    /// A fresh stream that still knows the last listing, so a reconnect's first snapshot keeps each
    /// box's name and details instead of showing raw handles until the next listing lands.
    pub fn seeded(metadata: Vec<Sandbox>) -> Self {
        Self { metadata, ..Self::default() }
    }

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

    /// The row [`rows`](Self::rows) makes for `id` when the listing has it and an event overrides
    /// it; None when its row is made any other way (not listed, deleted, no event).
    pub fn listed_row(&self, id: &str) -> Option<Sandbox> {
        let Some(Some(event)) = self.events.get(id) else { return None };
        if !self.overrides.contains(id) {
            return None;
        }
        self.metadata.iter().find(|row| row.id == id).map(|row| event.applying(Some(row)))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn event(id: &str, name: &str) -> BoxEvent {
        serde_json::from_value(serde_json::json!({
            "projectId": "p", "sandboxId": id, "name": name,
            "state": "running", "displayState": "Running",
        }))
        .unwrap()
    }

    #[test]
    fn a_reconnect_keeps_the_names_it_already_knew_until_the_next_listing() {
        let known = Sandbox { id: "sbx_1".into(), display_name: "test-factory-triage".into(), ..Default::default() };
        let mut events = EventInventory::seeded(vec![known]);
        events.apply(Update::Replace(BTreeMap::from([("sbx_1".to_string(), event("sbx_1", "box-e22b"))])));
        let rows = events.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title(), "test-factory-triage");

        let mut cold = EventInventory::default();
        cold.apply(Update::Replace(BTreeMap::from([("sbx_1".to_string(), event("sbx_1", "box-e22b"))])));
        assert_eq!(cold.rows()[0].title(), "box-e22b", "with nothing known, the handle is all there is");
    }
}
