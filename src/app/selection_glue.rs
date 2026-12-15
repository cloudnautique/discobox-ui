//! `State`'s side of the selection feature (`features/selection`): each entry point lends it a
//! `Cx` (without the selection it owns) and applies what it asked for afterwards.

use super::{BoxRef, Host, State};
use crate::cx::Cx;
use crate::features::selection::Selection;
use rune::Mods;

impl State {
    pub(super) fn selecting<R>(&mut self, f: impl FnOnce(&mut Selection, &mut Cx) -> R) -> R {
        let mut cx = crate::cx!(self, without_selection);
        let r = f(&mut self.selection, &mut cx);
        self.settle();
        r
    }

    pub fn select(&mut self, target: BoxRef) {
        self.selecting(|s, cx| s.select(cx, target, true));
    }

    pub(crate) fn select_preview(&mut self, target: BoxRef) {
        self.selecting(|s, cx| s.select(cx, target, false));
    }

    /// Restore the last box on this computer. Demo fixtures select their first row by default.
    pub(super) fn restore_selection(&mut self, host: &str) {
        let fallback = if !self.terminals.live() || self.host(host).is_some_and(Host::is_demo) {
            self.shell_rows().first().cloned()
        } else {
            None
        };
        self.selecting(|s, cx| s.restore(cx, host, fallback));
    }

    pub(super) fn reconcile_inventory_selection(&mut self, host: &str) {
        let hosts = &self.hosts;
        self.selection.drop_if_gone(host, |id| hosts.find(host).and_then(|h| h.find(id)).is_some());
        // Home shows no box: a refresh doesn't pick one for it.
        let home = self.shell.page() != crate::features::shell::Page::Box;
        if self.selection.selected().is_none() && !home {
            self.restore_selection(host);
        }
    }

    /// The computer's project changed: its old boxes' ids mean nothing in the new one, so none of
    /// them stays selected, picked, attached or followed by the details (cc3:F5).
    pub(super) fn forget_host_selection(&mut self, host: &str) {
        self.selecting(|s, cx| s.forget_host(cx, host));
        if self.selection.selected().is_none() {
            self.details.clear();
        }
    }

    pub fn click_box_row(&mut self, target: BoxRef, mods: Mods) {
        let rows = if mods.shift { self.box_rows_for(&target.host) } else { Vec::new() };
        self.selecting(|s, cx| s.click_row(cx, target, mods, || rows));
    }

    pub fn context_click_box_row(&mut self, target: BoxRef) {
        self.selecting(|s, cx| s.context_click_row(cx, target));
    }

    /// The boxes of one computer the sidebar draws, top to bottom.
    fn box_rows_for(&self, host: &str) -> Vec<BoxRef> {
        self.shell_rows().into_iter().filter(|r| r.host == host).collect()
    }

    /// The boxes the sidebar draws right now, top to bottom: a collapsed section or a
    /// collapsed manager hides its rows, and a range or a bulk action must not reach them (cx:t69).
    pub(super) fn shell_rows(&self) -> Vec<BoxRef> {
        let tree = crate::features::managers::derive(self.scoped_hosts());
        let mut rows = Vec::new();
        if !self.sidebar_collapsed("managers") {
            for m in &tree.managers {
                rows.push(BoxRef::new(m.host.id(), &m.b.id));
                if !self.sidebar_collapsed(&format!("workers:{}/{}", m.host.id(), m.b.id)) {
                    rows.extend(m.workers.iter().map(|n| BoxRef::new(n.host.id(), &n.b.id)));
                }
            }
        }
        if !self.sidebar_collapsed("boxes") {
            rows.extend(tree.boxes.iter().map(|n| BoxRef::new(n.host.id(), &n.b.id)));
        }
        rows
    }
}
