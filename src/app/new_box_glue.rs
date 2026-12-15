//! `State`'s side of the New box sheet (`features/new_box`): opening it, and what a created box
//! sets in motion elsewhere.

use super::{BoxRef, State};
use crate::client::Result;
use crate::features::new_box::{NewBox, Update, deliver_source, delivered, preparation_status};
use crate::model::Sandbox;

impl State {
    pub fn open_new_box(&mut self) {
        if self.new_box.is_some() {
            return;
        }
        let host = self
            .active_host()
            .filter(|h| h.connection().is_connected())
            .or_else(|| self.hosts.iter().find(|h| h.connection().is_connected()));
        let host = host.map(|h| h.id().to_owned()).unwrap_or_default();
        self.chooser.close();
        self.commands_open = false;
        self.leader.keys = None;
        self.choose_new_box_host(&host);
    }

    pub fn close_new_box(&mut self) {
        if self.new_box.as_ref().is_some_and(|d| !d.creating) {
            self.new_box = None;
        }
    }

    pub fn choose_new_box_host(&mut self, host: &str) {
        if self.new_box.as_ref().is_some_and(|d| d.creating) {
            return;
        }
        let old = self.new_box.take();
        self.new_box_ticket += 1;
        let ticket = self.new_box_ticket;
        let mut cx = crate::cx!(self);
        let draft = NewBox::begin(&mut cx, host, ticket, old.as_ref());
        self.settle();
        self.new_box = Some(draft);
    }

    pub(super) fn sync_new_box_host(&mut self) -> bool {
        let Some(d) = &self.new_box else { return false };
        let cx = crate::cx!(self);
        if !d.host_changed(&cx) {
            return false;
        }
        let host = d.host.clone();
        if let Some(d) = &mut self.new_box {
            d.creating = false;
        }
        self.choose_new_box_host(&host);
        true
    }

    /// Why the New box sheet cannot create yet, if it cannot.
    pub fn new_box_blocker(&self) -> Option<String> {
        let d = self.new_box.as_ref()?;
        d.create_blocker(&self.view(), self.pool_change_pending(&d.host))
    }

    /// The draft launches a manager box.
    pub fn new_box_manager(&self) -> bool {
        self.new_box.as_ref().is_some_and(|d| d.manager(&self.view()))
    }

    /// The harness's saved default for managers is on.
    pub fn new_box_default_manager(&self) -> bool {
        self.new_box.as_ref().is_some_and(|d| d.default_manager(&self.view()))
    }

    pub fn create_new_box(&mut self) {
        let Some(pending) = self.new_box.as_ref().map(|d| self.pool_change_pending(&d.host)) else { return };
        let mut cx = crate::cx!(self);
        if let Some(d) = self.new_box.as_mut() {
            d.create(&mut cx, pending);
        }
        self.settle();
    }

    fn deliver_source(&mut self, target: &BoxRef) {
        let mut cx = crate::cx!(self);
        deliver_source(&mut cx, &mut self.source_deliveries, target);
        self.settle();
    }

    pub(super) fn apply_source_delivery(&mut self, target: BoxRef, result: Result<()>) {
        let host = target.host.clone();
        let cx = crate::cx!(self);
        if delivered(&cx, &mut self.source_deliveries, target, result) {
            self.refresh_host(&host);
        }
    }

    /// Why a box that is not running yet is not: delivery trouble first, else what it waits on.
    pub fn preparation_status(&self, target: &BoxRef, b: &Sandbox) -> Option<String> {
        preparation_status(&self.source_deliveries, target, b)
    }

    pub(super) fn apply_new_box(&mut self, update: Update) {
        let (ticket, host) = match &update {
            Update::Catalog { ticket, host, .. } | Update::Created { ticket, host, .. } => (*ticket, host.clone()),
        };
        if !self.host(&host).is_some_and(|h| h.connection().is_connected()) {
            return;
        }
        let Some(d) = self.new_box.as_mut().filter(|d| d.ticket() == ticket) else { return };
        let Some((host, box_)) = d.apply(update) else { return };
        self.new_box = None;
        let target = BoxRef::new(&host, &box_.id);
        self.hosts.box_created(&host, *box_);
        if self.prefs.scope.as_ref().is_some_and(|scope| scope != &host) {
            self.set_scope(Some(host.clone()));
        }
        self.select_preview(target.clone());
        self.deliver_source(&target);
        self.refresh_host(&host);
    }
}
