use super::*;
use crate::cx::{Cx, Effect};
use crate::jobs::Scope;

impl Hosts {
    /// Bring the computers in line with the configured ones: add and connect new computers, rename
    /// or reconfigure known ones, and drop removed ones unless they are still connected (as in
    /// discobox-ui, removing a saved address leaves an active connection alone).
    pub fn sync(&mut self, cx: &mut Cx, configured: Vec<Host>, show_boxes_for: Option<&str>) {
        self.revision = self.revision.wrapping_add(1);
        let ids: Vec<String> = configured.iter().map(|h| h.id.clone()).collect();
        let mut added = Vec::new();
        for c in configured {
            match self.find_mut(&c.id) {
                Some(h) => {
                    h.name = c.name;
                    if h.config != c.config || h.editor_server != c.editor_server {
                        h.editor_server = c.editor_server;
                        h.config = c.config;
                        h.client = c.client;
                        added.push(h.id.clone());
                    }
                }
                None => {
                    let mut c = c;
                    c.generation = self.retired.get(&c.id).copied().unwrap_or(c.generation);
                    added.push(c.id.clone());
                    self.list.push(c);
                }
            }
        }
        for h in &self.list {
            if !(ids.contains(&h.id) || h.is_demo() || h.connection.is_connected()) {
                let newest = self.retired.entry(h.id.clone()).or_default();
                *newest = (*newest).max(h.generation);
            }
        }
        self.list.retain(|h| ids.contains(&h.id) || h.is_demo() || h.connection.is_connected());
        cx.emit(Effect::HostsDropped);
        if self.settings_connect.as_ref().is_some_and(|(id, _)| self.find(id).is_none()) {
            self.settings_connect = None;
        }
        for id in added {
            if show_boxes_for == Some(id.as_str()) {
                self.connect_from_settings(cx, &id);
            } else {
                self.connect(cx, &id);
            }
        }
    }

    /// The fallback demo ends: a real computer was added, so the demo computer goes.
    pub fn drop_demo(&mut self, cx: &mut Cx) {
        self.revision = self.revision.wrapping_add(1);
        self.list.retain(|h| !h.is_demo());
        cx.emit(Effect::HostsDropped);
    }

    /// An answer for a connection that is still the current one (`Msg::Host` checked).
    pub fn update(&mut self, cx: &mut Cx, scope: Scope, message: HostMsg, now: f64) {
        let Scope { host, generation } = scope;
        match message {
            HostMsg::Project(result) => {
                let Some(mut h) = self.edit_inventory(&host) else { return };
                match result {
                    Ok(id) => {
                        // What was listed belongs to the project it was read from: another
                        // project starts empty, so nothing of the old one can be acted on, named
                        // from, or counted as loaded.
                        if h.project_id.as_deref().is_some_and(|old| old != id) {
                            h.boxes.clear();
                            h.loaded = false;
                            h.events = Default::default();
                            h.created_during_refresh.clear();
                            cx.emit(Effect::HostProjectChanged(host.clone()));
                        }
                        h.project_id = Some(id.clone());
                        h.connection = Connection::Connected;
                        h.failure = None;
                        cx.emit(Effect::HostProject { host: host.clone(), project: id });
                        self.refresh_host(cx, &host);
                        self.subscribe_to_project(cx, &host);
                    }
                    Err(e) => self.fail(&host, e, now),
                }
            }
            HostMsg::Boxes(result) => {
                let Some(h) = self.find_mut(&host) else { return };
                h.refreshing = false;
                match result {
                    Ok(mut boxes) => {
                        // The inventory may have been read before the demo accepted a new box.
                        let mut missing_created = false;
                        for created in h.created_during_refresh.drain(..) {
                            if !boxes.iter().any(|b| b.id == created.id) {
                                boxes.push(created);
                                missing_created = true;
                            }
                        }
                        let boxes = h.events.listed(boxes);
                        let inventory_changed = h.boxes != boxes || !h.loaded || !h.connection.is_connected();
                        h.boxes = boxes;
                        h.rows_from_events = true;
                        h.loaded = true;
                        h.connection = Connection::Connected;
                        h.failure = None;
                        h.failures = 0;
                        h.last_read = now;
                        if inventory_changed {
                            self.revision = self.revision.wrapping_add(1);
                        }
                        let interval = self
                            .inventory_interval(&host, cx.prefs(), cx.presence(), cx.selected())
                            .unwrap_or(f64::INFINITY);
                        if let Some(h) = self.find_mut(&host) {
                            h.next_refresh = now + interval;
                        }
                        if self.waiting_on(&host, generation) {
                            self.show_boxes_from_settings(cx, &host);
                        }
                        cx.emit(Effect::InventoryRead { host: host.clone(), now });
                        if missing_created {
                            self.refresh_host(cx, &host);
                        }
                    }
                    Err(e) => self.fail(&host, e, now),
                }
            }
            HostMsg::Events(update) => {
                use crate::client::events::Update;
                let Some(h) = self.find_mut(&host).filter(|h| h.connection.is_connected()) else {
                    return;
                };
                let rows_changed = !matches!(update, Update::Offline | Update::Current);
                // One listed box changed: only its row is made again, not every box's.
                let one = match &update {
                    Update::Upsert(event) if h.rows_from_events && h.loaded => Some(event.sandbox_id.clone()),
                    _ => None,
                };
                let was_current = h.events.current;
                let hydrate = h.events.apply(update);
                let current = h.events.current;
                let last_read = h.last_read;
                if rows_changed {
                    let in_place = one.filter(|_| !hydrate).and_then(|id| {
                        let at = h.boxes.iter().position(|b| b.id == id)?;
                        Some((at, h.events.listed_row(&id)?))
                    });
                    let inventory_changed = match in_place {
                        Some((at, row)) => {
                            let changed = h.boxes[at] != row;
                            if changed {
                                h.boxes[at] = row;
                            }
                            changed
                        }
                        None => {
                            let boxes = h.events.rows();
                            let changed = h.boxes != boxes || !h.loaded;
                            h.boxes = boxes;
                            changed
                        }
                    };
                    #[cfg(debug_assertions)]
                    debug_assert!(h.boxes == h.events.rows(), "a row changed in place is the row a rebuild makes");
                    h.rows_from_events = true;
                    h.loaded = true;
                    if inventory_changed {
                        self.revision = self.revision.wrapping_add(1);
                    }
                    cx.emit(Effect::InventoryRead { host: host.clone(), now });
                }
                if rows_changed || (!was_current && current) {
                    cx.emit(Effect::ApprovalsInventory { host: host.clone(), now });
                }
                let interval =
                    self.inventory_interval(&host, cx.prefs(), cx.presence(), cx.selected()).unwrap_or(f64::INFINITY);
                if let Some(h) = self.find_mut(&host) {
                    if was_current != current {
                        h.next_refresh = last_read + interval;
                    }
                    if hydrate && !h.refreshing && interval.is_finite() {
                        h.next_refresh = h.next_refresh.min(now + 0.25);
                    }
                }
            }
            // Home's, not this feature's: `State` routes it before it gets here.
            HostMsg::HomeSecrets(_) => {}
        }
    }

    fn fail(&mut self, host: &str, e: ClientError, now: f64) {
        self.cancel_settings_connect(host);
        let Some(mut h) = self.edit_inventory(host) else { return };
        h.refreshing = false;
        h.events = crate::event_inventory::EventInventory::seeded(h.boxes.clone());
        h.failure = Some(e.clone());
        if e.kind == crate::client::ErrorKind::Transport {
            let wait = BACKOFF[(h.failures as usize).min(BACKOFF.len() - 1)] * super::jitter(&h.id, h.failures);
            h.failures = (h.failures + 1).min(MAX_FAILURES);
            h.connection = Connection::Recovering { error: e.message, retry_at: now + wait.max(0.05) };
        } else {
            h.connection = Connection::NeedsAction(e.message);
        }
    }
}
