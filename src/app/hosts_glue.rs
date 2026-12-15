//! `State`'s side of the hosts feature (`features/hosts`): each entry point lends it a `Cx`
//! (without the list it owns) and applies what it asked for afterwards, and the effects it asks
//! of the rest of the app are carried out here.

use super::{Host, State};
use crate::cx::Cx;
use crate::features::hosts::{HostMsg, Hosts};
use crate::jobs::Scope;

impl State {
    /// Runs `f` on the hosts with a `Cx` over the rest of the app, then applies its effects.
    pub(super) fn hosting<R>(&mut self, f: impl FnOnce(&mut Hosts, &mut Cx) -> R) -> R {
        let mut cx = crate::cx!(self, without_hosts);
        let r = f(&mut self.hosts, &mut cx);
        self.settle();
        r
    }

    pub(crate) fn host_mut(&mut self, id: &str) -> Option<&mut Host> {
        self.hosts.find_mut(id)
    }

    pub(crate) fn edit_host_inventory(&mut self, id: &str) -> Option<crate::features::hosts::HostEdit<'_>> {
        self.hosts.edit_inventory(id)
    }

    /// The host the person works on: the selected box's, else the scoped one, else the first.
    pub fn active_host(&self) -> Option<&Host> {
        self.hosts.active(&self.prefs, self.selection.selected())
    }

    pub fn connect_all(&mut self) {
        self.hosting(|h, cx| h.connect_all(cx));
    }

    /// Start (or restart) a host: find its default project, then list its boxes.
    pub fn connect(&mut self, host_id: &str) {
        self.hosting(|h, cx| h.connect(cx, host_id));
    }

    pub fn connect_from_settings(&mut self, host_id: &str) {
        self.hosting(|h, cx| h.connect_from_settings(cx, host_id));
    }

    pub fn show_boxes_from_settings(&mut self, host_id: &str) {
        self.hosting(|h, cx| h.show_boxes_from_settings(cx, host_id));
    }

    pub fn take_settings_boxes_ready(&mut self) -> bool {
        self.hosts.take_settings_boxes_ready()
    }

    pub fn disconnect(&mut self, host_id: &str) {
        self.hosting(|h, cx| h.disconnect(cx, host_id));
    }

    /// "Retry now": an interrupted host reconnects using a fresh path.
    pub fn retry(&mut self, host_id: &str) {
        self.hosting(|h, cx| h.retry(cx, host_id));
    }

    /// Wake and restored network paths probe previously connected computers.
    pub fn connection_hint(&mut self) {
        self.hosting(|h, cx| h.connection_hint(cx));
    }

    /// Refresh what the person sees: every scoped host, now.
    pub fn refresh(&mut self) {
        self.request_ports();
        self.hosting(|h, cx| h.refresh(cx));
    }

    pub(crate) fn refresh_host(&mut self, host_id: &str) {
        self.hosting(|h, cx| h.refresh_host(cx, host_id));
    }

    /// Hosts in scope that need the recovery banner: recovering or needing action.
    pub fn troubled_hosts(&self) -> Vec<&super::Host> {
        self.scoped_hosts()
            .filter(|h| {
                matches!(h.connection(), super::Connection::Recovering { .. } | super::Connection::NeedsAction(_))
            })
            .collect()
    }

    /// Bring the hosts in line with the configured ones.
    pub fn sync_hosts(&mut self, configured: Vec<Host>, show_boxes_for: Option<&str>) {
        self.hosting(|h, cx| h.sync(cx, configured, show_boxes_for));
    }

    /// Settings › Connections changed while the first-run fallback demo runs. The connections are
    /// saved to the real preferences file and nothing else of the demo's (its selection, scope and
    /// panes never are), and once they yield a real computer the demo ends. True when it did.
    pub(crate) fn leave_fallback_demo(&mut self) -> bool {
        let Some(path) = self.fallback_prefs.clone() else { return false };
        let mut real = match crate::prefs::Prefs::load_from(&path) {
            Ok(real) => real,
            Err(e) => {
                self.notice = Some((format!("Couldn’t save the computer: {e}"), true));
                return false;
            }
        };
        real.saved_connections = self.prefs.saved_connections.clone();
        if let Err(e) = real.save_to(&path) {
            self.notice = Some((format!("Couldn’t save the computer: {e}"), true));
            return false;
        }
        if crate::hosts::configured(&real).0.is_empty() {
            return false;
        }
        self.prefs = real;
        self.prefs_path = Some(path);
        self.fallback_prefs = None;
        self.ledger = crate::ledger::Ledger::open();
        self.selection.deselect();
        self.details.clear();
        self.hosting(|h, cx| h.drop_demo(cx));
        true
    }

    /// How long until a host's inventory is read again (§5.3); None when nothing is scheduled.
    pub fn inventory_interval(&self, host_id: &str) -> Option<f64> {
        self.hosts.inventory_interval(host_id, &self.prefs, self.window.presence(), self.selection.selected())
    }

    pub(super) fn update_host(&mut self, scope: Scope, message: HostMsg, now: f64) {
        self.hosting(|h, cx| h.update(cx, scope, message, now));
    }

    /// A computer's connection was replaced or ended: what hung on the old one is let go.
    pub(super) fn host_link(&mut self, host: &str, disconnected: bool) {
        if disconnected {
            self.clear_host_notifications(host);
        } else {
            self.host_reconnected_notifications(host);
        }
        self.invalidate_box_actions(host);
        self.shells.forget_host(host);
        if self.host(host).is_some() {
            self.close_interrupted_approval(host);
            if !disconnected {
                self.details.connection_replaced(host);
            }
        }
    }

    /// Computers were dropped from the list: the selection, details and scope that named one go.
    pub(super) fn forget_missing_hosts(&mut self) {
        if self.selection.selected().is_some_and(|r| self.host(&r.host).is_none()) {
            self.selection.deselect();
            self.details.clear();
        }
        if self.prefs.scope.as_ref().is_some_and(|id| self.host(id).is_none()) {
            self.prefs.scope = None;
        }
        // A delivery that waited for a computer that is gone has nowhere to go.
        let hosts = &self.hosts;
        self.pending_deliveries.retain(|r| hosts.find(&r.target.host).is_some());
    }
}

/// What the connection tests drive.
#[cfg(test)]
impl State {
    pub(crate) fn retry_host(&mut self, host_id: &str, automatic: bool) {
        self.hosting(|h, cx| h.retry_automatic(cx, host_id, automatic));
    }

    pub(crate) fn read_inventory(&mut self, host_id: &str, scheduled: bool) {
        self.hosting(|h, cx| h.read(cx, host_id, scheduled));
    }
}
