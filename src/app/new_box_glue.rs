//! `State`'s side of the New box sheet (`features/new_box`): opening it, and what a created box
//! sets in motion elsewhere.

use super::{BoxRef, State};
use crate::client::Result;
use crate::features::new_box::{
    Delivery, NewBox, Receipt, SourceDelivery, Update, deliver_source, delivered, forget_settled, preparation_status,
};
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
        // A create the server hasn't answered keeps its draft, and with it Create stays blocked:
        // starting a fresh draft would let a second press make a second box (cc3:F1). Its answer
        // is recorded and listed whichever connection brings it, and the draft is renewed then.
        if d.creating {
            return false;
        }
        let cx = crate::cx!(self);
        if !d.host_changed(&cx) {
            return false;
        }
        let host = d.host.clone();
        // What the last create said stays with the sheet that is renewed for the new connection
        // (a failed create answered across a reconnect, sec3:t1).
        let error = d.error.clone();
        self.choose_new_box_host(&host);
        if let Some(d) = self.new_box.as_mut() {
            d.error = error;
        }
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

    /// Delivers a made box's repository now, or once its computer and project are connected again
    /// (the receipt waits in `pending_deliveries`), or says it can't be.
    pub(super) fn deliver_source(&mut self, receipt: Receipt) {
        let mut cx = crate::cx!(self);
        let outcome = deliver_source(&mut cx, &mut self.source_deliveries, &receipt);
        self.settle();
        match outcome {
            Delivery::Started => {}
            Delivery::Later => {
                if !self.pending_deliveries.iter().any(|p| p.target == receipt.target) {
                    self.pending_deliveries.push(receipt);
                }
            }
            Delivery::Dropped { changed } => {
                self.pending_deliveries.retain(|p| p.target != receipt.target);
                if changed && receipt.cache {
                    self.notice = Some((
                        format!(
                            "The task {} was made, but its computer or project has changed, so its repository wasn’t delivered. Refresh to find it.",
                            receipt.target.id
                        ),
                        true,
                    ));
                }
            }
        }
    }

    /// A computer's inventory landed: receipts that waited for it are delivered, and failures its
    /// boxes got past are dropped.
    pub(super) fn flush_deliveries(&mut self, host: &str) {
        if let Some(h) = self.hosts.find(host) {
            forget_settled(&mut self.source_deliveries, host, h.boxes());
        }
        let waiting: Vec<Receipt> = self.pending_deliveries.iter().filter(|r| r.target.host == host).cloned().collect();
        for r in waiting {
            self.pending_deliveries.retain(|p| p.target != r.target);
            self.deliver_source(r);
        }
    }

    pub(super) fn apply_source_delivery(&mut self, target: BoxRef, result: Result<()>) {
        let host = target.host.clone();
        // Its header says why it can't start; anywhere else, the notice does.
        let shown =
            self.shell.page() == crate::features::shell::Page::Box && self.selection.selected() == Some(&target);
        if let Err(e) = &result
            && !shown
        {
            self.notice = Some((e.message.clone(), true));
        }
        let cx = crate::cx!(self);
        if delivered(&cx, &mut self.source_deliveries, target, result) {
            self.refresh_host(&host);
        }
    }

    /// This window is getting `target` its repository, will once its computer is back, or did. It
    /// doesn't know of a delivery from before it was opened, or another program's.
    pub fn is_delivering_source(&self, target: &BoxRef) -> bool {
        self.pending_deliveries.iter().any(|r| r.target == *target)
            || matches!(
                self.source_deliveries.get(target),
                Some(SourceDelivery::Delivering | SourceDelivery::Delivered)
            )
    }

    /// Why a box that is not running yet is not: delivery trouble first, else what it waits on.
    pub fn preparation_status(&self, target: &BoxRef, b: &Sandbox) -> Option<String> {
        preparation_status(&self.source_deliveries, target, b)
    }

    pub(super) fn apply_new_box(&mut self, update: Update) {
        let (ticket, host) = match &update {
            Update::Catalog { ticket, host, .. } | Update::Created { ticket, host, .. } => (*ticket, host.clone()),
        };
        // The server made the box, so it is recorded first, whichever connection brings the news
        // (rule 1); only then is it decided what to show.
        if let Update::Created { server, manager: true, result: Ok(b), .. } = &update {
            let mut cx = crate::cx!(self);
            cx.record_made(server.clone(), b.id.clone(), crate::ledger::Purpose::Manager);
            self.settle();
        }
        let created_on = match &update {
            Update::Created { server, .. } => Some(server.clone()),
            Update::Catalog { .. } => None,
        };
        let connected = self.host(&host).is_some_and(|h| h.connection().is_connected());
        if created_on.is_none() && !connected {
            return;
        }
        let draft = self.new_box.as_mut().filter(|d| d.ticket() == ticket);
        let ours = draft.is_some();
        let made = match draft {
            Some(d) => d.apply(update).inspect(|_| self.new_box = None),
            // The sheet was closed or replaced while the server worked: the box is still there.
            None => match update {
                Update::Created { host, result: Ok(b), .. } => Some((host, b)),
                _ => None,
            },
        };
        let Some((host, box_)) = made else { return };
        let target = BoxRef::new(&host, &box_.id);
        // On the same server the box is listed, whichever connection made it; on a replaced one
        // (another server answering to the name) it isn't ours to show.
        // And only in the project it was made in: a peer can switch its default project without
        // changing its key (cx3:t18).
        let same = self.host(&host).is_some_and(|h| {
            created_on.as_deref() == Some(h.server_key().as_str())
                && h.project_id().is_none_or(|p| p == box_.project_id)
        });
        if !same {
            self.notice = Some((
                format!("The task {} was made, but its computer has changed. Refresh to find it.", box_.id),
                true,
            ));
            return;
        }
        let receipt = Receipt::of(&host, created_on.as_deref().unwrap_or_default(), &box_);
        self.hosts.box_created(&host, *box_);
        // Not connected (or still Connecting): the box is listed, and its repository is delivered
        // when the computer and project are connected again (cc3:F2).
        let connected = self.host(&host).is_some_and(|h| h.connection().is_connected());
        if ours && connected {
            // Only the draft that made the box may move the window to its computer (cx3:t19).
            if self.prefs.scope.as_ref().is_some_and(|scope| scope != &host) {
                self.set_scope(Some(host.clone()));
            }
            self.select_preview(target.clone());
        }
        self.deliver_source(receipt);
        if connected {
            self.refresh_host(&host);
        }
    }
}
