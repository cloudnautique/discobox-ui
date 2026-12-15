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
            self.visible_boxes().first().map(|(h, b)| BoxRef::new(h.id(), &b.id))
        } else {
            None
        };
        self.selecting(|s, cx| s.restore(cx, host, fallback));
    }

    pub(super) fn reconcile_inventory_selection(&mut self, host: &str) {
        let hosts = &self.hosts;
        self.selection.drop_if_gone(host, |id| hosts.find(host).and_then(|h| h.find(id)).is_some());
        // Home shows no box: a refresh doesn't pick one for it.
        let home = self.managers_shell() && self.shell.page() != crate::features::shell::Page::Box;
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

    /// The boxes of one computer the sidebar lists, top to bottom.
    fn box_rows_for(&self, host: &str) -> Vec<BoxRef> {
        if self.managers_shell() {
            return self.shell_rows().into_iter().filter(|r| r.host == host).collect();
        }
        self.sidebar_rows()
            .into_iter()
            .filter_map(|row| match row {
                super::SidebarRow::Box { host: h, b, .. } if h.id() == host => Some(BoxRef::new(h.id(), &b.id)),
                _ => None,
            })
            .collect()
    }

    /// The boxes the new shell's sidebar draws right now, top to bottom: a collapsed section or a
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

    pub fn visible_box_selection(&self) -> Vec<BoxRef> {
        if self.managers_shell() {
            let shown = self.shell_rows();
            return self.selection.picks().iter().filter(|p| shown.contains(p)).cloned().collect();
        }
        let visible = self.visible_boxes();
        self.selection
            .picks()
            .iter()
            .filter(|id| visible.iter().any(|(h, b)| h.id() == id.host && b.id == id.id))
            .cloned()
            .collect()
    }

    pub fn select_all_boxes(&mut self) {
        if self.managers_shell() {
            let host = self.active_host().map(|h| h.id().to_owned());
            let shown = self.shell_rows();
            let host = host.or_else(|| shown.first().map(|r| r.host.clone()));
            let targets: Vec<_> = shown.into_iter().filter(|r| Some(&r.host) == host.as_ref()).collect();
            self.selecting(|s, cx| s.pick_all(cx, targets));
            return;
        }
        let host = self.active_host().map(|h| h.id().to_owned());
        let mut targets: Vec<_> = self
            .visible_boxes()
            .iter()
            .filter(|(h, _)| Some(h.id()) == host.as_deref())
            .map(|(h, b)| BoxRef::new(h.id(), &b.id))
            .collect();
        if targets.is_empty()
            && let Some((h, _)) = self.visible_boxes().first()
        {
            targets = self
                .visible_boxes()
                .iter()
                .filter(|(other, _)| other.id() == h.id())
                .map(|(h, b)| BoxRef::new(h.id(), &b.id))
                .collect();
        }
        self.selecting(|s, cx| s.pick_all(cx, targets));
    }
}
