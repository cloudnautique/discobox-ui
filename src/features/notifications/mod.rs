//! Native banners for approvals and boxes that move into Needs you.

mod notices;
mod worker;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use crate::activity;
use crate::cx::{Cx, View};
use crate::features::hosts::Host;
pub use notices::Notice;
use notices::{Changes, HostNotices, box_notices};
use std::collections::HashMap;
pub use worker::NativeWorker;
use worker::queue;

const RETRY_DELAY: f64 = 30.0;

/// A banner that couldn't be delivered, and the connection it was for.
pub struct Reply {
    host: String,
    generation: u64,
    failures: Vec<(notices::Key, String)>,
}

impl Reply {
    /// The connection it was asked of.
    pub fn asked_of(&self) -> (&str, u64) {
        (&self.host, self.generation)
    }
}

fn ready(h: &Host) -> bool {
    !h.is_demo() && h.connection().is_connected() && h.project_id().is_some()
}

/// What each computer has told the person, and the worker that tells it.
#[derive(Default)]
pub struct Notifications {
    worker: Option<NativeWorker>,
    by_host: HashMap<String, HostNotices>,
}

fn approvals_wanted(v: &View) -> bool {
    v.prefs.approval_notifications_enabled && !v.prefs.discobox_refresh_policy.manual
}

impl Notifications {
    /// Sends the banners whose retry is due.
    pub fn poll(&mut self, cx: &mut Cx, now: f64) {
        let approvals = approvals_wanted(&cx.view());
        let boxes = cx.prefs().box_attention_notifications_enabled;
        for h in cx.hosts().iter().filter(|h| ready(h)) {
            let notices = self.by_host.entry(h.id().to_owned()).or_default().retries(now, boxes, approvals);
            if !notices.is_empty() {
                queue(&mut self.worker, cx, h, notices.into());
            }
        }
    }

    pub fn next_wake(&self, v: &View) -> Option<f64> {
        let approvals = approvals_wanted(v);
        let boxes = v.prefs.box_attention_notifications_enabled;
        v.hosts
            .iter()
            .filter(|h| ready(h))
            .filter_map(|h| self.by_host.get(h.id())?.next_retry(boxes, approvals))
            .reduce(f64::min)
    }

    /// A banner failed to show: try again later, if it is still the one showing.
    pub fn apply(&mut self, cx: &mut Cx, reply: Reply, now: f64) {
        let Reply { host, failures, .. } = reply;
        if !cx.host(&host).is_some_and(ready) {
            return;
        }
        let notices = self.by_host.entry(host).or_default();
        for (key, title) in failures {
            if let Some(active) = notices.active.get_mut(&key)
                && active.notice.title == title
            {
                active.retry_at = Some(now + RETRY_DELAY);
            }
        }
    }

    /// The computer's approvals were read.
    pub fn approvals_changed(&mut self, cx: &mut Cx, host: &str, now: f64) {
        let v = cx.view();
        let Some(h) = v.host(host).filter(|h| ready(h)) else { return };
        let notices = self.by_host.entry(host.to_owned()).or_default();
        notices.approvals_checked = true;
        if approvals_wanted(&v) {
            let computer = activity::clean_text(h.name(), 100);
            let changes = notices.update_approvals(&computer, h.boxes(), v.approval_items(host));
            queue(&mut self.worker, cx, h, changes);
        }
        if notices.inventory_checked {
            self.boxes_changed(cx, host, now);
        }
    }

    /// The computer's boxes were read.
    pub fn boxes_changed(&mut self, cx: &mut Cx, host: &str, now: f64) {
        if !cx.prefs().box_attention_notifications_enabled {
            return;
        }
        let v = cx.view();
        let approval_alerts = approvals_wanted(&v);
        let Some(h) = v.host(host).filter(|h| ready(h)) else { return };
        let notices = self.by_host.entry(host.to_owned()).or_default();
        notices.inventory_checked = true;
        let wall = activity::now();
        let mut changes = box_notices(notices, h, |b| v.box_activity(h.id(), b, true, wall), approval_alerts, wall);
        changes.post.extend(notices.retries(now, true, false));
        queue(&mut self.worker, cx, h, changes);
    }

    /// Preferences changed: what is no longer wanted is withdrawn.
    pub fn sync_preferences(&mut self, cx: &mut Cx) {
        let boxes = cx.prefs().box_attention_notifications_enabled;
        let approvals = cx.prefs().approval_notifications_enabled;
        if boxes && approvals {
            return;
        }
        for h in cx.hosts() {
            let Some(notices) = self.by_host.get_mut(h.id()) else { continue };
            let withdraw = notices.withdraw_where(|key| !HostNotices::enabled(key, boxes, approvals));
            queue(&mut self.worker, cx, h, Changes { withdraw, ..Default::default() });
        }
    }

    /// The server's project is now `project`: what was shown for another one is withdrawn.
    pub fn project(&mut self, cx: &mut Cx, host: &str, project: &str) {
        let Some(h) = cx.host(host) else { return };
        let notices = self.by_host.entry(host.to_owned()).or_default();
        if notices.project.as_deref() != Some(project) {
            let withdraw = notices.withdraw_where(|_| true);
            *notices = HostNotices { project: Some(project.to_string()), ..Default::default() };
            queue(&mut self.worker, cx, h, Changes { withdraw, ..Default::default() });
        }
    }

    /// The computer went away: everything it showed is withdrawn.
    pub fn clear_host(&mut self, cx: &mut Cx, host: &str) {
        let Some(h) = cx.host(host) else { return };
        if let Some(notices) = self.by_host.get_mut(host) {
            let withdraw = notices.withdraw_where(|_| true);
            queue(&mut self.worker, cx, h, Changes { withdraw, ..Default::default() });
        }
    }

    /// The computer's connection was replaced: what was checked is unconfirmed again.
    pub fn reconnected(&mut self, host: &str) {
        if let Some(notices) = self.by_host.get_mut(host) {
            notices.reconnect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::notices::{Key, Notice};
    use super::*;
    use crate::app::State;
    use crate::client::DemoClient;
    use std::sync::Arc;

    #[test]
    fn turning_off_approvals_only_withdraws_approval_banners() {
        let host = Host::new("local", "Local", "demo://", true, Arc::new(DemoClient::new(false)));
        let mut state = State::new(vec![host], Default::default());
        let mut send = Vec::new();
        let boxed = Key::Box("box-1".into());
        let approval = Key::Approval { kind: "credential".into(), id: "request-1".into() };
        let notices = state.notifications.by_host.entry("local".into()).or_default();
        notices.add(boxed.clone(), Notice::test(), &mut send);
        notices.add(approval.clone(), Notice::test(), &mut send);
        state.prefs.approval_notifications_enabled = false;
        state.prefs_applied();
        let notices = &state.notifications.by_host["local"];
        assert!(!notices.active.contains_key(&approval));
        assert!(notices.active.contains_key(&boxed));
    }

    #[test]
    #[ignore = "requires a running desktop notification service"]
    fn native_test_notification() {
        Notice::test().deliver().unwrap();
    }
}
