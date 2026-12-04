use super::Viewer;
use crate::app::{BoxRef, State};
use std::collections::HashMap;

#[derive(Default)]
pub struct Desktops {
    waiting: Option<Opening>,
    windows: HashMap<BoxRef, Window>,
}

struct Opening {
    target: BoxRef,
    generation: u64,
    deadline: f64,
}

struct Window {
    viewer: Viewer,
    generation: u64,
}

impl Desktops {
    pub fn is_opening(&self) -> bool {
        self.waiting.is_some()
    }

    /// Tests: a desktop opening for `target`, without starting a viewer.
    #[cfg(test)]
    pub(crate) fn start_opening_for_test(&mut self, target: BoxRef) {
        self.waiting = Some(Opening { target, generation: 0, deadline: f64::INFINITY });
    }

    pub fn next_wake(&self, now: f64) -> Option<f64> {
        self.waiting
            .as_ref()
            .map(|opening| opening.deadline)
            .into_iter()
            .chain((!self.windows.is_empty()).then_some(now + 0.5))
            .reduce(f64::min)
    }

    pub fn close(&mut self, target: &BoxRef) {
        self.windows.remove(target);
        if self.waiting.as_ref().is_some_and(|opening| &opening.target == target) {
            self.waiting = None;
        }
    }
}

impl State {
    pub fn open_desktop(&mut self) {
        let Some((host, b)) = self.selected_box() else { return };
        let target = BoxRef::new(&host.id, &b.id);
        if !b.is_running() || !host.connection.is_connected() || self.is_pending(&target) {
            return;
        }
        let generation = host.generation;
        if let Some(window) = self.desktops.windows.get_mut(&target)
            && window.generation == generation
            && window.viewer.show().is_ok()
        {
            return;
        }
        self.desktops.waiting = Some(Opening { target, generation, deadline: self.now + 10.0 });
        self.tick_desktop(self.now);
    }

    pub fn tick_desktop(&mut self, now: f64) -> bool {
        let mut changed = false;
        let mut failed = false;
        let (hosts, pending) = (&self.hosts, &self.pending_actions);
        self.desktops.windows.retain(|target, window| {
            let running = hosts.iter().find(|h| h.id == target.host).is_some_and(|host| {
                host.generation == window.generation
                    && host.connection.is_connected()
                    && host.find(&target.id).is_some_and(|b| b.is_running())
            }) && !pending.iter().any(|(box_ref, _)| box_ref == target);
            if !running {
                changed = true;
                return false;
            }
            match window.viewer.exited() {
                Ok(None) => true,
                result => {
                    changed = true;
                    failed |=
                        result.is_err() || result.is_ok_and(|status| status.is_some_and(|status| !status.success()));
                    false
                }
            }
        });
        if failed {
            self.notice = Some(("Desktop viewer stopped. Use Reconnect to reload it.".into(), true));
        }

        let Some(opening) = &self.desktops.waiting else { return changed };
        let Some((host, b)) = self.selected_box().filter(|(host, b)| {
            host.id == opening.target.host
                && b.id == opening.target.id
                && b.is_running()
                && host.generation == opening.generation
                && host.connection.is_connected()
                && !self.is_pending(&opening.target)
        }) else {
            self.desktops.waiting = None;
            return true;
        };
        let demo = host.is_demo();
        let title = format!("{} › {}", host.name, b.title());
        let forward = self
            .services
            .is_for(&host.id, &b.id)
            .then(|| self.services.ports().find(|f| f.report.is_desktop() && f.report.protocol() == "http"))
            .flatten();
        if demo || (forward.is_some() && self.services.is_available()) {
            let port = forward.map(|f| f.local).filter(|_| !demo);
            let opening = self.desktops.waiting.take().unwrap();
            match Viewer::open(&title, port) {
                Ok(viewer) => {
                    self.desktops.windows.insert(opening.target, Window { viewer, generation: opening.generation });
                }
                Err(error) => self.notice = Some((format!("Couldn’t open Desktop: {error}"), true)),
            }
            return true;
        }
        if now >= opening.deadline || (self.services.is_for(&host.id, &b.id) && !self.services.finding) {
            let message = self.services.error().map(str::to_string).unwrap_or_else(|| {
                "No Desktop service is available for this box. Open Services to check its available ports.".into()
            });
            self.desktops.waiting = None;
            self.notice = Some((message, true));
            return true;
        }
        changed
    }
}
