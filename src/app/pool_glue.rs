//! `State`'s side of the Pool resources sheet (`features/pool_resources`).

use super::State;
use crate::cx::Cx;
use crate::features::pool_resources::{Followup, Reply, Resources, Target};
use crate::model::Sandbox;
use serde_json::Value;

impl State {
    /// Runs `f` on the open sheet, if there is one.
    fn pooling<R>(&mut self, f: impl FnOnce(&mut Resources, &mut Cx) -> R) -> Option<R> {
        let mut cx = crate::cx!(self);
        let r = self.pool_resources.as_mut().map(|sheet| f(sheet, &mut cx));
        self.settle();
        r
    }

    fn pool_followed(&mut self, host: &str, followup: Followup) {
        if let Some((pools, default_pool_id)) = followup.catalog
            && let Some(draft) = self.new_box.as_mut().filter(|d| d.host == host)
        {
            draft.catalog.pools = pools;
            draft.catalog.default_pool_id = default_pool_id;
            draft.catalog.pool_error = None;
        }
        if followup.refresh {
            self.refresh_host(host);
        }
    }

    pub fn open_pool_resources(&mut self, host: &str) {
        self.open_pool_resources_at(host, None);
    }

    pub fn open_new_box_resources(&mut self) {
        if let Some(draft) = &self.new_box {
            let (host, pool) = (draft.host.clone(), draft.destination().map(str::to_owned));
            self.open_pool_resources_at(&host, pool);
        }
    }

    pub(super) fn pool_change_pending(&self, host: &str) -> bool {
        self.pool_resources.as_ref().is_some_and(|r| r.change_pending(host))
    }

    fn open_pool_resources_at(&mut self, host: &str, pool: Option<String>) {
        if self.pool_resources.as_ref().is_some_and(|r| r.busy) {
            return;
        }
        let mut cx = crate::cx!(self);
        let sheet = Resources::open(&mut cx, host, pool);
        self.settle();
        if sheet.is_some() {
            self.pool_resources = sheet;
        }
    }

    pub fn close_pool_resources(&mut self) {
        if self.pool_resources.as_mut().is_some_and(|r| !r.step_back()) {
            return;
        }
        self.pool_resources = None;
    }

    pub fn pool_resources_current(&self) -> bool {
        self.pool_resources.as_ref().is_some_and(|r| r.is_current(&self.hosts))
    }

    pub fn resource_boxes(&self) -> Vec<&Sandbox> {
        self.pool_resources.as_ref().map_or_else(Vec::new, |r| r.boxes_on_pool(&self.hosts))
    }

    pub fn unplaced_resource_boxes(&self) -> usize {
        self.pool_resources.as_ref().map_or(0, |r| r.unplaced(&self.hosts))
    }

    /// Feeds the open sheet a stored inventory and project listing, as the worker's read would.
    pub fn answer_pool_read(&mut self, pools: Value, boxes: Value) {
        let Some(host) = self.pool_resources.as_ref().map(|r| r.asked_of().0.to_owned()) else { return };
        if let Some(followup) = self.pooling(|r, cx| r.answer_read(cx, pools, boxes)) {
            self.pool_followed(&host, followup);
        }
    }

    pub fn choose_resource_pool(&mut self, id: String) {
        if let Some(r) = self.pool_resources.as_mut() {
            r.choose(id);
        }
    }

    pub fn toggle_resource_box(&mut self, id: String) {
        if let Some(r) = self.pool_resources.as_mut() {
            r.toggle(&self.hosts, id);
        }
    }

    pub fn read_pool_resources(&mut self) {
        self.pooling(|r, cx| r.read(cx));
    }

    pub fn read_pool_network(&mut self) {
        self.pooling(|r, cx| r.read_network(cx));
    }

    pub fn change_pool_network(&mut self) {
        self.pooling(|r, cx| r.change_network(cx));
    }

    pub fn review_pool_action(&mut self, clear: bool) {
        self.pooling(|r, cx| r.review(cx, clear));
    }

    pub fn commit_pool_action(&mut self) {
        self.pooling(|r, cx| r.commit(cx));
    }

    pub fn apply_pool_reply(&mut self, target: Target, reply: Reply) {
        if !self.pool_resources.as_ref().is_some_and(|r| r.asked_of() == target.asked_of()) {
            return;
        }
        if let Some(followup) = self.pooling(|r, cx| r.apply(cx, reply)) {
            self.pool_followed(target.asked_of().0, followup);
        }
    }
}
