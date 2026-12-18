//! `State`'s side of Home (`features/home`): each entry point lends it a `Cx` and applies what it
//! asked for afterwards; the pieces that need more than one feature are composed here.

use super::{BoxRef, State};
use crate::features::home::arrange::Facts;
use crate::features::home::{Credential, agent_state, totals};

impl State {
    /// Home is the page showing: chosen from the sidebar, or what is left when no box is open.
    pub fn home_showing(&self) -> bool {
        self.home.showing(&self.view())
    }

    /// Compares a computer's new listing with the last one and adds what changed to the feed.
    pub fn observe_home_boxes(&mut self, host: &str, wall: f64) {
        let v = crate::view!(self);
        self.home.observe_boxes(&v, host, wall);
    }

    /// A manager's folder was read: a newest report it didn't have before goes in the feed.
    pub fn observe_home_report(&mut self, target: &BoxRef, newest: Option<(&str, &str)>, wall: f64) {
        self.home.observe_report(target, newest, wall);
    }

    pub(super) fn apply_home_secrets(&mut self, host: &str, secrets: Vec<Credential>) {
        self.home.apply_secrets(host, secrets);
    }

    /// Reads the credentials a card names, expires answered requests, and keeps `homeLastViewedAt`.
    /// Whether anything the person sees changed.
    pub(crate) fn tick_home(&mut self, wall: f64) -> bool {
        let wanted: Vec<String> =
            self.approvals.rows().filter(|r| r.answerable_inline()).map(|r| r.key.host.clone()).collect();
        let worker_page = self.worker_page();
        let mut cx = crate::cx!(self);
        self.home.read_credentials(&mut cx, worker_page, wanted);
        if self.approvals.expire_answered(wall) {
            self.settle();
            return true;
        }
        let mut cx = crate::cx!(self);
        let mut changed = self.home.track_visit(&mut cx, wall);
        self.settle();
        if self.home_showing() {
            let facts = self.manager_facts(wall);
            changed |= self.home.arrange_managers(&facts);
        }
        changed
    }

    /// What decides each manager's place on Home (`features::home::arrange`).
    pub fn manager_facts(&self, wall: f64) -> Vec<Facts> {
        self.manager_facts_in(&crate::features::managers::derive(self.scoped_hosts()), wall)
    }

    /// [`manager_facts`](Self::manager_facts) of a tree the caller has.
    pub(crate) fn manager_facts_in(&self, tree: &crate::features::managers::Tree, wall: f64) -> Vec<Facts> {
        let since = self.home.since();
        tree.managers
            .iter()
            .map(|m| {
                let host = m.host.id();
                let boxes = std::iter::once(m.b).chain(m.workers.iter().map(|w| w.b));
                let (mut needs, mut working) = (false, false);
                for b in boxes {
                    let state = agent_state(b, wall);
                    needs |= b.needs_attention() || state == "waiting" || self.approvals.count_for_box(host, &b.id) > 0;
                    working |= state == "working";
                }
                let newest = self
                    .manager_files(&BoxRef::new(host, &m.b.id))
                    .and_then(|f| f.reports.first())
                    .and_then(|r| r.modified);
                Facts {
                    key: (host.to_owned(), m.b.id.clone()),
                    name: crate::features::boxes::names::shown(&m.b.title()).name,
                    needs,
                    working,
                    reported: newest.zip(since).is_some_and(|(at, since)| at > since),
                }
            })
            .collect()
    }

    /// *Review* under a computer: selects its stopped boxes that hold a lot of disk, the biggest
    /// open. Selecting a stopped box starts nothing.
    pub fn review_held_boxes(&mut self, host: &str) {
        let Some(h) = self.host(host) else { return };
        let held = totals(h).held;
        let Some((first, rest)) = held.split_first() else { return };
        self.selection.clear_picks();
        self.select(BoxRef::new(host, first));
        for id in rest {
            self.click_box_row(BoxRef::new(host, id), rune::Mods { cmd: true, ..Default::default() });
        }
        // The biggest stays the one open.
        if !rest.is_empty() {
            self.select_preview(BoxRef::new(host, first));
        }
    }

    /// Adds a feed entry, for tests and snap scenes.
    pub fn push_home_feed_for_test(&mut self, host: &str, text: &str, at: f64) {
        self.home.push_entry(host, None, text, at);
    }

    /// Adds a feed entry about one box, for tests and snap scenes.
    pub fn push_home_feed_box_for_test(&mut self, host: &str, box_id: &str, text: &str, at: f64) {
        self.home.push_entry(host, Some(box_id), text, at);
    }
}
