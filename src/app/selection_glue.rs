//! `State`'s side of the selection feature (`features/selection`): each entry point lends it a
//! `Cx` (without the selection it owns) and applies what it asked for afterwards.

use super::{BoxRef, Host, State};
use crate::cx::Cx;
use crate::features::selection::Selection;
use rune::Mods;

impl State {
    pub(super) fn selecting<R>(&mut self, f: impl FnOnce(&mut Selection, &mut Cx) -> R) -> R {
        let pinned = self.sidebar.narrowed() && self.sidebar_listing().current.is_some();
        if pinned {
            self.sidebar.hold_pin();
        } else {
            self.sidebar.release_pin();
        }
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

    /// The picked boxes the sidebar still draws: a collapsed section or manager hides its rows, and
    /// a bulk action must never reach what the person can't see.
    pub fn visible_box_selection(&self) -> Vec<BoxRef> {
        let shown = self.shell_rows();
        self.selection.picks().iter().filter(|p| shown.contains(p)).cloned().collect()
    }

    /// Select All: every box the sidebar draws on one computer, because a bulk action runs against
    /// one computer at a time. That is the computer of the picks the bar was drawn for, else the
    /// active one, else the first shown.
    pub fn select_all_boxes(&mut self) {
        // The drawn rows WITHOUT a pinned "Current box" row (#103 pins the selected box when
        // search or filters hide it, archived or not). Classic left the pin out of Select All and
        // ranges; once #103 lands, read its list of drawn rows without the pin here and in
        // `box_rows_for` (#103 review, t7).
        let shown = self.shell_rows();
        let host = self
            .visible_box_selection()
            .first()
            .map(|r| r.host.clone())
            .or_else(|| self.active_host().map(|h| h.id().to_owned()))
            .or_else(|| shown.first().map(|r| r.host.clone()));
        let targets: Vec<_> = shown.into_iter().filter(|r| Some(&r.host) == host.as_ref()).collect();
        self.selecting(|s, cx| s.pick_all(cx, targets));
    }

    /// The boxes of one computer the sidebar draws, top to bottom, for a ⇧-click range. Like
    /// Select All, a range must leave out a pinned "Current box" row (see `select_all_boxes`).
    fn box_rows_for(&self, host: &str) -> Vec<BoxRef> {
        self.shell_rows().into_iter().filter(|r| r.host == host).collect()
    }

    /// The boxes the sidebar draws right now, top to bottom: a collapsed section, a collapsed
    /// manager or a filter hides rows, and a range or a bulk action must not reach them (cx:t69).
    pub(super) fn shell_rows(&self) -> Vec<BoxRef> {
        self.sidebar_listing().drawn()
    }
}
