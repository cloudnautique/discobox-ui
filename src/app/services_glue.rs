//! `State`'s side of the services feature (`features/services`): what the window says about the two
//! slots, and each entry point lending a `Cx`.

use super::{BoxRef, State};
use crate::features::services::{Services, Session, Slot, Update, Wiring};
use rune::Tx;

impl State {
    pub fn service_target(&self, slot: Slot) -> Option<&BoxRef> {
        match slot {
            Slot::Workspace => self.selection.selected(),
            Slot::Task => self.active_task().map(|pane| pane.target()),
        }
    }

    pub fn services_visible(&self) -> bool {
        self.inspector_shown() && self.prefs.inspector_section == "services"
    }

    fn services_visible_in(&self, slot: Slot) -> bool {
        match slot {
            // The new shell's pill bar counts ports even while the panel is tucked.
            Slot::Workspace => self.services_visible() || self.network_pane_visible() || self.panel_available(),
            Slot::Task => self.task_target(crate::features::task_rail::Tab::Services).is_some(),
        }
    }

    fn service_wiring(&self) -> Wiring {
        Wiring::new(
            self.boxes.pending().iter().map(|(b, _)| b.clone()).collect(),
            self.details_interval(false),
            |slot| {
                (self.service_target(slot).cloned(), self.services_visible_in(slot), self.desktops.wants_listing(slot))
            },
        )
    }

    fn servicing<R>(&mut self, f: impl FnOnce(&mut Services, &mut crate::cx::Cx, &Wiring) -> R) -> R {
        let wiring = self.service_wiring();
        let mut cx = crate::cx!(self);
        let r = f(&mut self.services, &mut cx, &wiring);
        self.settle();
        r
    }

    pub fn services_in(&self, slot: Slot) -> &Session {
        self.services.session(slot)
    }

    pub fn services_wake(&self) -> Option<f64> {
        self.services.wake(&self.view(), &self.service_wiring())
    }

    pub fn set_inspector_section(&mut self, section: &str) {
        self.prefs.inspector_section = section.into();
        self.prefs_changed();
    }

    pub fn open_services(&mut self) {
        self.show_inspector();
        self.set_inspector_section("services");
    }

    pub fn refresh_services_in(&mut self, slot: Slot) {
        let wiring = self.service_wiring();
        let view = crate::view!(self);
        self.services.refresh(&view, &wiring, slot);
    }

    pub(crate) fn relist_services_in(&mut self, slot: Slot) {
        let wiring = self.service_wiring();
        let view = crate::view!(self);
        self.services.relist(&view, &wiring, slot);
    }

    pub fn reconnect_ports(&mut self) {
        self.reconnect_ports_in(Slot::Workspace);
    }

    pub fn reconnect_ports_in(&mut self, slot: Slot) {
        self.servicing(|s, cx, wiring| s.reconnect(cx, wiring, slot));
    }

    pub(crate) fn request_ports(&mut self) {
        self.services.request_ports();
    }

    #[cfg(test)]
    pub(crate) fn ports_wake(&self) -> Option<f64> {
        self.services.workspace_ports_wake(&self.view(), &self.service_wiring())
    }

    pub fn tick_services(&mut self, _now: f64) -> bool {
        self.servicing(|s, cx, wiring| s.tick(cx, wiring))
    }

    pub fn apply_services(&mut self, slot: Slot, epoch: u64, update: Update, now: f64) -> bool {
        self.servicing(|s, cx, wiring| s.apply(cx, wiring, slot, epoch, update, now))
    }

    pub fn open_service_port(&mut self, key: (u16, bool), scheme: &str, tx: &mut Tx) {
        if let Some(target) = self.selection.selected().cloned() {
            self.open_service_port_in(Slot::Workspace, &target, key, scheme, tx);
        }
    }

    pub fn open_service_port_in(&self, slot: Slot, target: &BoxRef, key: (u16, bool), scheme: &str, tx: &mut Tx) {
        if self.is_demo() || !self.service_is_current(slot, target) {
            return;
        }
        self.services.open_port(slot, key, scheme, tx);
    }

    pub fn service_is_current(&self, slot: Slot, target: &BoxRef) -> bool {
        self.services.is_current(&self.view(), &self.service_wiring(), slot, target)
    }

    pub fn open_terminal_url(&mut self, address: &str, tx: &mut Tx) {
        self.servicing(|s, cx, wiring| s.open_terminal_url(cx, wiring, address, tx));
    }

    pub fn dismiss_missing_link(&mut self) {
        self.services.dismiss_missing_link();
    }

    pub fn take_open_link(&mut self) -> Option<url::Url> {
        self.services.take_open_link()
    }
}
