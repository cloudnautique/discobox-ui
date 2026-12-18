//! `State`'s side of the work inbox (`crate::work`, `features/work_inbox`): the leads and their
//! families, read from every computer in scope, and opening one.

use super::{BoxRef, State};
use crate::features::shell::{Page, WorkerTab};
use crate::work::{self, Family};
use std::rc::Rc;

/// The families, until an inventory, an approval or an activity report changes.
pub(super) struct WorkCache {
    revision: (u64, u64, u64),
    scope: Option<String>,
    families: Rc<[Rc<Family>]>,
}

impl State {
    pub fn work_families(&self) -> Rc<[Rc<Family>]> {
        let revision = self.inventory_view_revision();
        let mut cache = self.work_cache.borrow_mut();
        if let Some(cached) = cache.as_ref().filter(|c| c.revision == revision && c.scope == self.prefs.scope) {
            return cached.families.clone();
        }
        let now = crate::activity::now();
        let mut items = Vec::new();
        for h in self.scoped_hosts() {
            let reachable = h.connection().is_connected();
            let host: Rc<str> = h.id().into();
            let computer: Rc<str> = h.name().into();
            for b in h.boxes() {
                items.push(Rc::new(work::Item {
                    host: host.clone(),
                    computer: computer.clone(),
                    b: b.clone(),
                    activity: Some(self.approvals.box_activity(h.id(), b, reachable, now)),
                    power: crate::activity::Power::of(b, reachable, now),
                }));
            }
        }
        let families: Rc<[_]> = work::families(&items).into_iter().map(Rc::new).collect();
        *cache = Some(WorkCache { revision, scope: self.prefs.scope.clone(), families: families.clone() });
        families
    }

    /// The family the selected box belongs to, if any.
    pub fn selected_family(&self) -> Option<Rc<Family>> {
        let r = self.selection.selected()?;
        self.work_families().iter().find(|f| f.contains(&r.host, &r.id)).cloned()
    }

    /// The families the Work page lists, after its state filter.
    pub fn inbox_families(&self) -> Vec<Rc<Family>> {
        let filter = self.work_inbox.filter();
        self.work_families().iter().filter(|f| filter.admits(f.state())).cloned().collect()
    }

    /// Open a lead from the Work page: its agent, with its tasks beside it.
    pub fn open_lead(&mut self, target: BoxRef) {
        self.close_files();
        self.task_rail.open();
        self.task_rail.close_pane();
        self.show_lead(target, true);
        self.shell.set_page(Page::Box);
        self.show_terminal_tab();
    }

    /// The box's Terminal tab, with Files closed.
    pub(super) fn show_terminal_tab(&mut self) {
        if self.selected_manager().is_some() {
            self.shelling(|sh, cx| sh.show_terminals(cx));
            return;
        }
        self.close_files();
        if self.worker_page() {
            self.set_worker_tab(WorkerTab::Terminal);
        }
    }
}
