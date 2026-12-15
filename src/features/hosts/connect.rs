use super::*;
use crate::app::Msg;
use crate::client::{ErrorKind, Operation, Request, decode};
use crate::cx::{Cx, Effect};
use crate::jobs::Scope;
use crate::model::SandboxList;
use serde::Deserialize;

#[derive(Deserialize)]
struct Project {
    id: String,
}

impl Hosts {
    pub fn connect_all(&mut self, cx: &mut Cx) {
        let ids: Vec<String> =
            self.list.iter().filter(|h| h.connection != Connection::Disconnected).map(|h| h.id.clone()).collect();
        for id in ids {
            self.connect(cx, &id);
        }
    }

    /// Start (or restart) a host: find its default project, then list its boxes. The boxes it
    /// showed stay until the new list lands.
    pub fn connect(&mut self, cx: &mut Cx, host_id: &str) {
        self.connect_host(cx, host_id, false);
    }

    pub fn connect_from_settings(&mut self, cx: &mut Cx, host_id: &str) {
        let Some(h) = self.find_mut(host_id) else { return };
        // A saved configuration starts its own attempt even if the old one was recovering.
        h.connection = Connection::Connecting;
        self.connect(cx, host_id);
        self.settings_connect = self.find(host_id).map(|h| (h.id.clone(), h.generation));
    }

    pub fn show_boxes_from_settings(&mut self, cx: &mut Cx, host_id: &str) {
        if self.find(host_id).is_some_and(|host| host.connection.is_connected()) {
            self.settings_connect = None;
            cx.emit(Effect::ScopeTo(host_id.to_owned()));
            self.settings_boxes_ready = true;
        }
    }

    pub(super) fn cancel_settings_connect(&mut self, host_id: &str) {
        if self.settings_connect.as_ref().is_some_and(|(id, _)| id == host_id) {
            self.settings_connect = None;
        }
    }

    fn connect_host(&mut self, cx: &mut Cx, host_id: &str, retire_transport: bool) {
        self.cancel_settings_connect(host_id);
        cx.emit(Effect::HostLink { host: host_id.to_owned(), disconnected: false });
        let Some(h) = self.edit_inventory(host_id) else { return };
        h.generation += 1;
        h.events = crate::event_inventory::EventInventory::seeded(h.boxes.clone());
        h.created_during_refresh.clear();
        h.reads.retire();
        // Answers to the old generation are dropped, so nothing is in flight for this one.
        h.refreshing = false;
        h.notifications.reconnect();
        if !matches!(h.connection, Connection::Recovering { .. }) {
            h.connection = Connection::Connecting;
        }
        let (client, generation, host) = (h.client.clone(), h.generation, h.id.clone());
        cx.spawn(move || {
            if retire_transport {
                client.retire_transport();
            }
            let result = client
                .perform(&Request::new(Operation::DefaultProject))
                .and_then(|body| decode::<Project>(Operation::DefaultProject, &body))
                .map(|p| p.id)
                // A client that may not read the project record (a box's own) still reaches it
                // as `default`, the name the CLI uses; a real refusal resurfaces on the list.
                .or_else(|e| if e.kind == ErrorKind::Unauthorized { Ok("default".to_string()) } else { Err(e) });
            Msg::Host(Scope::new(host, generation), HostMsg::Project(result))
        });
    }

    pub fn disconnect(&mut self, cx: &mut Cx, host_id: &str) {
        self.cancel_settings_connect(host_id);
        cx.emit(Effect::HostLink { host: host_id.to_owned(), disconnected: true });
        if let Some(h) = self.edit_inventory(host_id) {
            h.generation += 1;
            h.events = Default::default();
            h.created_during_refresh.clear();
            h.reads.retire();
            h.refreshing = false;
            h.connection = Connection::Disconnected;
        }
    }

    /// "Retry now": an interrupted host reconnects using a fresh path.
    pub fn retry(&mut self, cx: &mut Cx, host_id: &str) {
        self.retry_host(cx, host_id, false);
    }

    pub(super) fn retry_host(&mut self, cx: &mut Cx, host_id: &str, automatic: bool) {
        let Some(h) = self.find_mut(host_id) else { return };
        let retire = match &h.connection {
            Connection::Recovering { error, retry_at } if retry_at.is_finite() => {
                h.connection = Connection::Recovering { error: error.clone(), retry_at: f64::INFINITY };
                !automatic || h.failures >= 2
            }
            Connection::NeedsAction(_) | Connection::Disconnected if !automatic => false,
            _ => return,
        };
        self.connect_host(cx, host_id, retire);
    }

    /// Wake and restored network paths probe previously connected computers.
    pub fn connection_hint(&mut self, cx: &mut Cx) {
        let manual = cx.prefs().discobox_refresh_policy.manual;
        let ids: Vec<_> = self.list.iter().filter(|h| !h.is_demo()).map(|h| h.id.clone()).collect();
        for id in ids {
            match self.find(&id).map(|h| &h.connection) {
                Some(Connection::Recovering { .. }) => self.retry_host(cx, &id, false),
                Some(Connection::Connected) if !manual => self.refresh_host(cx, &id),
                _ => {}
            }
        }
    }

    /// Refresh what the person sees: every scoped host, now.
    pub fn refresh(&mut self, cx: &mut Cx) {
        let ids: Vec<String> = crate::cx::scoped_hosts(&self.list, cx.prefs()).map(|h| h.id.clone()).collect();
        for id in ids {
            match self.find(&id).map(|h| h.connection.clone()) {
                Some(Connection::Connected) => self.refresh_host(cx, &id),
                Some(Connection::Disconnected) | None => {}
                Some(_) => self.retry(cx, &id),
            }
        }
    }

    pub fn refresh_host(&mut self, cx: &mut Cx, host_id: &str) {
        self.read_inventory(cx, host_id, false);
    }

    pub(super) fn read_inventory(&mut self, cx: &mut Cx, host_id: &str, scheduled: bool) {
        let Some(h) = self.find_mut(host_id) else { return };
        let Some(project) = h.project_id.clone() else {
            self.connect(cx, host_id);
            return;
        };
        if h.refreshing {
            return;
        }
        h.refreshing = true;
        h.events.listing_started();
        if scheduled {
            h.reads.start();
        }
        let (client, generation, host) = (h.client.clone(), h.generation, h.id.clone());
        cx.spawn(move || {
            let result = client
                .perform(&Request::new(Operation::Sandboxes).project(project))
                .and_then(|body| decode::<SandboxList>(Operation::Sandboxes, &body))
                .map(|l| l.sandboxes);
            let message = Msg::Host(Scope::new(host.clone(), generation), HostMsg::Boxes(result));
            Msg::ReadFinished { host, generation, scheduled, message: Box::new(message) }
        });
    }

    pub(super) fn subscribe_to_project(&mut self, cx: &mut Cx, host_id: &str) {
        let Some(h) = self.find(host_id) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (host, generation) = (h.id.clone(), h.generation);
        let send = cx.publisher();
        let publish =
            Box::new(move |update| send(Msg::Host(Scope::new(host.clone(), generation), HostMsg::Events(update))));
        if let Some(subscription) = h.client.clone().project_events(project, publish) {
            let task = cx.spawn_task(subscription);
            if let Some(h) = self.find_mut(host_id) {
                h.events.task = task;
            }
        }
    }

    /// Every clock that is due: inventories to read again and recoveries to retry. True when a
    /// retry started (the banner changes).
    pub fn tick(&mut self, cx: &mut Cx) -> bool {
        let now = cx.now;
        let manual = cx.prefs().discobox_refresh_policy.manual;
        let due: Vec<(String, bool)> = self
            .list
            .iter()
            .filter_map(|h| match &h.connection {
                Connection::Connected if now >= h.next_refresh && !h.refreshing && !manual => {
                    Some((h.id.clone(), false))
                }
                Connection::Recovering { retry_at, .. } if now >= *retry_at => Some((h.id.clone(), true)),
                _ => None,
            })
            .collect();
        let mut changed = false;
        for (id, recovering) in due {
            if recovering {
                self.retry_host(cx, &id, true);
                changed = true;
            } else {
                self.read_inventory(cx, &id, true);
            }
        }
        changed
    }

    /// The window came forward: a computer whose next read is further off than its new cadence
    /// reads sooner. `cx` already carries the new presence.
    pub fn presence_forward(&mut self, cx: &mut Cx) {
        let now = cx.now;
        let soon: Vec<(String, f64)> = self
            .list
            .iter()
            .filter_map(|h| {
                Some((h.id.clone(), self.inventory_interval(&h.id, cx.prefs(), cx.presence(), cx.selected())?))
            })
            .collect();
        for (id, interval) in soon {
            if let Some(h) = self.find_mut(&id) {
                h.next_refresh = h.next_refresh.min(h.last_read.max(now - interval) + interval);
            }
        }
    }
}

#[cfg(test)]
impl Hosts {
    pub(crate) fn retry_automatic(&mut self, cx: &mut Cx, host_id: &str, automatic: bool) {
        self.retry_host(cx, host_id, automatic);
    }

    pub(crate) fn read(&mut self, cx: &mut Cx, host_id: &str, scheduled: bool) {
        self.read_inventory(cx, host_id, scheduled);
    }
}
