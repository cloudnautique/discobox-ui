//! `State`'s side of the banners (`features/notifications`): each entry point lends it a `Cx`.

use super::State;
use crate::features::notifications::{Notifications, Reply};

impl State {
    fn notifying<R>(&mut self, f: impl FnOnce(&mut Notifications, &mut crate::cx::Cx) -> R) -> R {
        let mut cx = crate::cx!(self);
        let r = f(&mut self.notifications, &mut cx);
        self.settle();
        r
    }

    pub fn poll_notifications(&mut self, now: f64) {
        self.notifying(|n, cx| n.poll(cx, now));
    }

    pub fn next_notification_wake(&self) -> Option<f64> {
        self.notifications.next_wake(&self.view())
    }

    pub(super) fn apply_notification(&mut self, reply: Reply, now: f64) {
        self.notifying(|n, cx| n.apply(cx, reply, now));
    }

    pub(crate) fn approval_notices_changed(&mut self, host: &str, now: f64) {
        self.notifying(|n, cx| n.approvals_changed(cx, host, now));
    }

    pub fn notify_about_boxes(&mut self, host: &str, now: f64) {
        self.notifying(|n, cx| n.boxes_changed(cx, host, now));
    }

    pub fn sync_notification_preferences(&mut self) {
        self.notifying(|n, cx| n.sync_preferences(cx));
    }

    pub fn notification_project(&mut self, host: &str, project: &str) {
        self.notifying(|n, cx| n.project(cx, host, project));
    }

    pub fn clear_host_notifications(&mut self, host: &str) {
        self.notifying(|n, cx| n.clear_host(cx, host));
    }

    pub fn host_reconnected_notifications(&mut self, host: &str) {
        self.notifications.reconnected(host);
    }
}
