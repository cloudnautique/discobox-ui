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

    pub fn click_box_row(&mut self, target: BoxRef, mods: Mods) {
        let rows = if mods.shift { self.box_rows_for(&target.host) } else { Vec::new() };
        self.selecting(|s, cx| s.click_row(cx, target, mods, || rows));
    }

    pub fn context_click_box_row(&mut self, target: BoxRef) {
        self.selecting(|s, cx| s.context_click_row(cx, target));
    }

    /// The boxes of one computer the sidebar lists, top to bottom.
    fn box_rows_for(&self, host: &str) -> Vec<BoxRef> {
        self.sidebar_rows()
            .into_iter()
            .filter_map(|row| match row {
                super::SidebarRow::Box { host: h, b, .. } if h.id() == host => Some(BoxRef::new(h.id(), &b.id)),
                _ => None,
            })
            .collect()
    }

    pub fn visible_box_selection(&self) -> Vec<BoxRef> {
        let visible = self.visible_boxes();
        self.selection
            .picks()
            .iter()
            .filter(|id| visible.iter().any(|(h, b)| h.id() == id.host && b.id == id.id))
            .cloned()
            .collect()
    }

    pub fn select_all_boxes(&mut self) {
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
