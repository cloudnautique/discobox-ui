use super::{Launch, Viewer};
use crate::app::{BoxRef, State};
use crate::features::services::Slot;
use std::collections::HashMap;

#[derive(Default)]
pub struct Desktops {
    waiting: Option<Opening>,
    windows: HashMap<BoxRef, Window>,
}

struct Opening {
    slot: Slot,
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

    /// A desktop opening in `slot` needs that slot's services listing, which carries its key.
    pub fn wants_listing(&self, slot: Slot) -> bool {
        self.waiting.as_ref().is_some_and(|opening| opening.slot == slot)
    }

    /// Tests: what the viewer for `target` was launched with.
    #[cfg(test)]
    pub(crate) fn launched(&self, target: &BoxRef) -> Option<&Launch> {
        self.windows.get(target).map(|window| &window.viewer.launch)
    }

    /// Tests: a desktop opening for `target`, without starting a viewer.
    #[cfg(test)]
    pub(crate) fn start_opening_for_test(&mut self, target: BoxRef) {
        self.waiting = Some(Opening { slot: Slot::Workspace, target, generation: 0, deadline: f64::INFINITY });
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
        if let Some(target) = self.selection.selected().cloned() {
            self.open_desktop_in(Slot::Workspace, target);
        }
    }

    pub fn open_desktop_in(&mut self, slot: Slot, target: BoxRef) {
        let Some(host) = self.host(&target.host) else { return };
        if !host.find(&target.id).is_some_and(crate::model::Sandbox::has_running_runtime)
            || !host.connection().is_connected()
            || self.is_pending(&target)
        {
            return;
        }
        let generation = host.generation();
        if let Some(window) = self.desktops.windows.get_mut(&target)
            && window.generation == generation
            && window.viewer.show().is_ok()
        {
            return;
        }
        self.desktops.waiting = Some(Opening { slot, target, generation, deadline: self.now + 10.0 });
        // Always a fresh listing: a key is made at every boot, and one listed earlier may be stale.
        self.relist_services_in(slot);
        self.tick_desktop(self.now);
    }

    pub fn tick_desktop(&mut self, now: f64) -> bool {
        let mut changed = false;
        let mut failed = false;
        let (hosts, pending) = (&self.hosts, &self.boxes.pending());
        self.desktops.windows.retain(|target, window| {
            let running = hosts.iter().find(|h| h.id() == target.host).is_some_and(|host| {
                host.generation() == window.generation
                    && host.connection().is_connected()
                    && host.find(&target.id).is_some_and(crate::model::Sandbox::has_running_runtime)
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
        let Some((host, b)) = self
            .service_target(opening.slot)
            .filter(|target| *target == &opening.target)
            .and_then(|target| {
                let host = self.host(&target.host)?;
                Some((host, host.find(&target.id)?))
            })
            .filter(|(host, b)| {
                b.has_running_runtime()
                    && host.generation() == opening.generation
                    && host.connection().is_connected()
                    && !self.is_pending(&opening.target)
            })
        else {
            self.desktops.waiting = None;
            return true;
        };
        let demo = host.is_demo();
        let title = format!("{} › {}", host.name(), b.title());
        let services = self.services_in(opening.slot);
        let forward = services
            .is_for(host.id(), &b.id)
            .then(|| services.ports().find(|f| f.report.is_desktop() && f.report.protocol() == "http"))
            .flatten();
        // No link without the key: wait for the listing, which reports it (or reports none, from an
        // agent that predates it).
        let access = services.desktop_access();
        if demo || (forward.is_some() && services.is_available() && access.is_some()) {
            let launch = Launch {
                title,
                port: forward.map(|f| f.local).filter(|_| !demo),
                token: access.flatten().filter(|_| !demo).map(str::to_string),
            };
            let opening = self.desktops.waiting.take().unwrap();
            match Viewer::open(launch) {
                Ok(viewer) => {
                    self.desktops.windows.insert(opening.target, Window { viewer, generation: opening.generation });
                }
                Err(error) => self.notice = Some((format!("Couldn’t open Desktop: {error}"), true)),
            }
            return true;
        }
        let no_forward = forward.is_none() && services.is_for(host.id(), &b.id) && !services.finding();
        if now >= opening.deadline || no_forward {
            let message = services.error().or(services.read_error()).map(str::to_string).unwrap_or_else(|| {
                "No Desktop service is available for this box. Open Services to check its available ports.".into()
            });
            self.desktops.waiting = None;
            self.notice = Some((message, true));
            return true;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use crate::app::{BoxRef, State};
    use crate::client::{Client, ClientError, DemoClient, Operation, Request, Result};
    use std::sync::Arc;

    const KEY: &str = "k3y/with+symbols&=";

    /// The demo fixture as a live server whose services listing reports the desktop's key, or
    /// fails when `listing` is false.
    struct KeyedDesktop {
        demo: DemoClient,
        listing: bool,
    }

    impl Client for KeyedDesktop {
        fn perform(&self, request: &Request) -> Result<Vec<u8>> {
            if request.operation == Operation::Services {
                if !self.listing {
                    return Err(ClientError::new("services unavailable"));
                }
                return Ok(serde_json::to_vec(&serde_json::json!({"services": [
                    {"id": "web", "name": "Development server", "status": "running", "ports": [5173]},
                    {"id": "ai.discobox.desktop", "name": "Desktop", "status": "stopped", "accessToken": KEY},
                ]}))
                .unwrap());
            }
            self.demo.perform(request)
        }
    }

    /// A running box with its desktop forward bound (the demo binds no listeners), served by a
    /// non-demo client, with the Services inspector closed so nothing has read the listing yet.
    fn keyed(listing: bool) -> (State, BoxRef) {
        let mut s = State::new(vec![crate::hosts::demo()], Default::default());
        s.prefs.inspector_open = false;
        s.jobs.set_inline(true);
        s.connect_all();
        for _ in 0..4 {
            s.tick(0.0);
        }
        let target = BoxRef::new("demo", "demo-ui");
        s.select(target.clone());
        for _ in 0..4 {
            s.tick(0.0);
        }
        *s.hosts[0].client_mut() = Arc::new(KeyedDesktop { demo: DemoClient::new(true), listing });
        assert!(!s.is_demo() && s.services.workspace().is_available());
        assert!(s.services.workspace().ports().any(|f| f.report.is_desktop()));
        assert_eq!(
            s.services.workspace().desktop_access(),
            None,
            "the listing was read before the desktop asked for it"
        );
        (s, target)
    }

    #[test]
    fn the_desktop_waits_for_the_listing_and_opens_with_its_key() {
        let (mut s, target) = keyed(true);
        s.open_desktop();
        assert!(s.desktops.is_opening());
        assert!(s.desktops.launched(&target).is_none(), "opened before the listing reported the key");

        // The listing is read for the desktop even though Services isn't on screen.
        for _ in 0..4 {
            s.tick(0.1);
        }
        assert!(!s.desktops.is_opening());
        assert_eq!(s.notice, None);
        let launch = s.desktops.launched(&target).expect("the desktop opened");
        let local = s.services.workspace().ports().find(|f| f.report.is_desktop()).unwrap().local;
        assert_eq!(launch.port, Some(local));
        assert_eq!(launch.token.as_deref(), Some(KEY));
        let url = super::super::viewer_url(&format!("http://127.0.0.1:{local}"), launch.token.as_deref()).unwrap();
        assert_eq!(url.as_str(), format!("http://127.0.0.1:{local}/?token=k3y%2Fwith%2Bsymbols%26%3D"));
    }

    #[test]
    fn the_desktop_never_opens_without_a_listing() {
        let (mut s, target) = keyed(false);
        s.open_desktop();
        for _ in 0..4 {
            s.tick(0.1);
        }
        assert!(s.desktops.is_opening(), "gave up before the deadline");
        s.tick(10.5);
        assert!(!s.desktops.is_opening());
        assert!(s.desktops.launched(&target).is_none(), "opened a desktop without its key");
        assert_eq!(s.notice, Some(("services unavailable".into(), true)));
    }

    /// A fixture server that makes a new desktop key at every start, like a box does at boot,
    /// and whose services listing can stop answering.
    struct Rebooting {
        demo: DemoClient,
        boots: std::sync::atomic::AtomicUsize,
        listing: std::sync::atomic::AtomicBool,
    }

    impl Client for Rebooting {
        fn perform(&self, request: &Request) -> Result<Vec<u8>> {
            use std::sync::atomic::Ordering::Relaxed;
            if request.operation == Operation::BoxAction && request.action.as_deref() == Some("start") {
                self.boots.fetch_add(1, Relaxed);
            }
            if request.operation == Operation::Services {
                if !self.listing.load(Relaxed) {
                    return Err(ClientError::new("services unavailable"));
                }
                let key = format!("boot-{}", self.boots.load(Relaxed));
                return Ok(serde_json::to_vec(&serde_json::json!({"services": [
                    {"id": "ai.discobox.desktop", "name": "Desktop", "status": "stopped", "accessToken": key},
                ]}))
                .unwrap());
            }
            self.demo.perform(request)
        }
    }

    /// A worker's desktop opened from its task pane after the worker restarts never uses the
    /// previous boot's key, even though the pane keeps showing the services it last listed.
    #[test]
    fn a_restarted_task_never_opens_with_the_previous_boots_key() {
        use crate::app::task_rail::Tab;
        use crate::features::services::Slot;
        use std::sync::atomic::Ordering::Relaxed;

        let client = Arc::new(Rebooting {
            demo: DemoClient::new(false),
            boots: Default::default(),
            listing: std::sync::atomic::AtomicBool::new(true),
        });
        let host = crate::app::Host::new("local", "Fixture", "fixture", true, client.clone());
        let mut s = State::new(vec![host], Default::default());
        s.jobs.set_inline(true);
        s.connect_all();
        let settle = |s: &mut State, at: f64| {
            for _ in 0..4 {
                s.tick(at);
            }
        };
        settle(&mut s, 1.0);
        let (lead, child) = (BoxRef::new("local", "demo-ui"), BoxRef::new("local", "demo-api"));
        s.open_lead(lead);
        s.open_task(child.clone());
        s.pick_task_tab(Tab::Services);
        s.box_action(&child, "start", None);
        settle(&mut s, 1.0);
        s.open_desktop_in(Slot::Task, child.clone());
        settle(&mut s, 1.0);
        assert_eq!(s.desktops.launched(&child).and_then(|l| l.token.as_deref()), Some("boot-1"));
        s.desktops.close(&child);

        s.box_action(&child, "stop", None);
        settle(&mut s, 2.0);
        // The box comes back with a new key, and this time the listing doesn't answer.
        client.listing.store(false, Relaxed);
        s.box_action(&child, "start", None);
        settle(&mut s, 3.0);
        assert!(s.find_box(&child).unwrap().has_running_runtime());
        s.open_desktop_in(Slot::Task, child.clone());
        settle(&mut s, 3.0);
        assert!(s.desktops.launched(&child).is_none(), "opened with the previous boot's key");

        // A fresh listing opens it with this boot's key.
        s.tick(14.0);
        client.listing.store(true, Relaxed);
        s.open_desktop_in(Slot::Task, child.clone());
        settle(&mut s, 14.0);
        assert_eq!(s.desktops.launched(&child).and_then(|l| l.token.as_deref()), Some("boot-2"));
    }
}
