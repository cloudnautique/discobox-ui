//! What a notification says and what is remembered about each one: per computer, the banners
//! showing, which are waiting to be retried, and what has been checked since it connected.

use crate::activity::{self, ActivityState, Power};
use crate::features::approvals::Item as PendingApproval;
use crate::features::hosts::Host;
use crate::model::Sandbox;
use crate::work::{self, WorkState};
use std::collections::{HashMap, HashSet};
#[cfg(target_os = "macos")]
use std::sync::mpsc::channel;

#[derive(Clone)]
pub struct Notice {
    pub(super) title: String,
    pub(super) body: String,
}

impl Notice {
    pub fn test() -> Self {
        Self {
            title: "Discobox notifications are working".into(),
            body: "Approval requests from your connected computers will appear here.".into(),
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn deliver(&self) -> Result<(), String> {
        self.show().map(drop)
    }

    /// Posts and waits for macOS's answer, which can include the permission prompt.
    #[cfg(target_os = "macos")]
    pub fn deliver(&self) -> Result<(), String> {
        let (sender, receiver) = channel();
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos());
        super::macos::post(&format!("discobox-test-{nanos}"), &self.title, &self.body, move |result| {
            let _ = sender.send(result);
        });
        receiver
            .recv_timeout(std::time::Duration::from_secs(120))
            .unwrap_or_else(|_| Err("macOS didn’t answer. Check System Settings › Notifications › Discobox.".into()))
    }

    #[cfg(windows)]
    pub(super) fn show(&self) -> Result<Box<dyn FnOnce()>, String> {
        super::windows::show(self).map_err(|error| error.to_string())
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    pub(super) fn show(&self) -> Result<Box<dyn FnOnce()>, String> {
        let mut native = notify_rust::Notification::new();
        native.summary(&self.title).appname("Discobox");
        #[cfg(target_os = "linux")]
        native.body(&self.body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"));
        #[cfg(not(target_os = "linux"))]
        native.body(&self.body);
        native
            .show()
            .map(|handle| Box::new(move || handle.close()) as Box<dyn FnOnce()>)
            .map_err(|error| error.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Approval { kind: String, id: String },
    Box(String),
}

#[derive(Default)]
pub(super) struct Changes {
    pub(super) post: Vec<(Key, Notice)>,
    pub(super) withdraw: Vec<Key>,
}

impl From<Vec<(Key, Notice)>> for Changes {
    fn from(post: Vec<(Key, Notice)>) -> Self {
        Changes { post, withdraw: Vec::new() }
    }
}

pub(super) struct Active {
    pub(super) notice: Notice,
    pub(super) retry_at: Option<f64>,
}

#[derive(Default)]
pub struct HostNotices {
    pub(super) active: HashMap<Key, Active>,
    pub(super) project: Option<String>,
    pub(super) approvals_checked: bool,
    pub(super) inventory_checked: bool,
}

impl HostNotices {
    pub(super) fn reconnect(&mut self) {
        self.approvals_checked = false;
        self.inventory_checked = false;
    }

    pub(super) fn add(&mut self, key: Key, notice: Notice, send: &mut Vec<(Key, Notice)>) {
        if self.active.get(&key).is_some_and(|old| old.notice.title == notice.title) {
            return;
        }
        self.active.insert(key.clone(), Active { notice: notice.clone(), retry_at: None });
        send.push((key, notice));
    }

    pub(super) fn update_approvals<'a>(
        &mut self,
        computer: &str,
        boxes: &[Sandbox],
        approvals: impl Iterator<Item = &'a PendingApproval>,
    ) -> Changes {
        let mut changes = Changes::default();
        let mut current = HashSet::new();
        for approval in approvals {
            let Some(id) = approval.data["id"].as_str().filter(|id| !id.is_empty()) else { continue };
            let key = Key::Approval { kind: approval.kind().into(), id: id.into() };
            let box_name =
                boxes.iter().find(|b| b.id == approval.sandbox()).map(|b| activity::clean_text(&b.title(), 100));
            let box_name = box_name.as_deref().filter(|name| !name.is_empty()).unwrap_or("Task");
            let title = activity::clean_text(&approval.title(), 120);
            current.insert(key.clone());
            self.add(
                key,
                Notice {
                    title: "Approval needed".into(),
                    body: format!("{computer} · {box_name}\n{title}\nOpen in Discobox to choose the approval details."),
                },
                &mut changes.post,
            );
        }
        changes.withdraw = self.withdraw_where(|key| matches!(key, Key::Approval { .. }) && !current.contains(key));
        changes
    }

    pub(super) fn withdraw_where(&mut self, mut matches: impl FnMut(&Key) -> bool) -> Vec<Key> {
        let mut withdrawn = Vec::new();
        self.active.retain(|key, _| {
            if matches(key) {
                withdrawn.push(key.clone());
                false
            } else {
                true
            }
        });
        withdrawn
    }

    pub(super) fn retries(&mut self, now: f64, boxes: bool, approvals: bool) -> Vec<(Key, Notice)> {
        let boxes = boxes && self.inventory_checked;
        let approvals = approvals && self.approvals_checked;
        self.active
            .iter_mut()
            .filter_map(|(key, active)| {
                if Self::enabled(key, boxes, approvals) && active.retry_at.is_some_and(|at| at <= now) {
                    active.retry_at = None;
                    Some((key.clone(), active.notice.clone()))
                } else {
                    None
                }
            })
            .collect()
    }

    pub(super) fn next_retry(&self, boxes: bool, approvals: bool) -> Option<f64> {
        let boxes = boxes && self.inventory_checked;
        let approvals = approvals && self.approvals_checked;
        self.active
            .iter()
            .filter(|(key, _)| Self::enabled(key, boxes, approvals))
            .filter_map(|(_, event)| event.retry_at)
            .reduce(f64::min)
    }

    pub(super) fn enabled(key: &Key, boxes: bool, approvals: bool) -> bool {
        match key {
            Key::Box(_) => boxes,
            Key::Approval { .. } => approvals,
        }
    }
}

pub(super) fn box_notices(
    notices: &mut HostNotices,
    host: &Host,
    activity_of: impl Fn(&Sandbox) -> activity::Activity,
    approval_alerts: bool,
    wall_time: f64,
) -> Changes {
    let computer = activity::clean_text(host.name(), 100);
    let boxes = host.boxes();
    let ids: HashSet<_> = boxes.iter().map(|b| b.id.as_str()).collect();
    let withdraw = notices.withdraw_where(|key| matches!(key, Key::Box(id) if !ids.contains(id.as_str())));
    let mut changes = Changes { withdraw, ..Changes::default() };
    for b in boxes {
        let power = Power::of(b, true, wall_time);
        if !power.current {
            continue;
        }
        let activity = activity_of(b);
        let title = if activity.needs_you() { activity.label.clone() } else { "Needs attention".into() };
        let duplicate_approval = approval_alerts
            && activity.state == ActivityState::Approval
            && (!notices.approvals_checked || activity.approvals > 0);
        let key = Key::Box(b.id.clone());
        if !b.is_archived() && !duplicate_approval && work::state_for(b, Some(&activity), &power) == WorkState::NeedsYou
        {
            let box_name = activity::clean_text(&b.title(), 100);
            notices.add(key, Notice { title, body: format!("{computer} · {box_name}") }, &mut changes.post);
        } else if notices.active.remove(&key).is_some() {
            changes.withdraw.push(key);
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::DemoClient;
    use crate::features::approvals::Approvals;
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn approval_banners_exclude_payloads_and_do_not_repeat_while_pending() {
        let approval = PendingApproval {
            key: crate::features::approvals::Key {
                host: "local".into(),
                kind: "credential".into(),
                id: "request-1".into(),
            },
            data: json!({
                "id": "request-1", "status": "pending", "sandboxId": "box-1", "name": "GitHub",
                "value": "never show this", "justification": "private details"
            }),
        };
        let b = Sandbox { id: "box-1".into(), display_name: "Example task".into(), ..Default::default() };
        let mut host = HostNotices::default();
        let first = host.update_approvals("Laptop", std::slice::from_ref(&b), std::iter::once(&approval));
        assert_eq!(first.post[0].1.title, "Approval needed");
        assert_eq!(
            first.post[0].1.body,
            "Laptop · Example task\nApprove GitHub\nOpen in Discobox to choose the approval details."
        );
        assert!(host.update_approvals("Laptop", &[], std::iter::once(&approval)).post.is_empty());
        let resolved = host.update_approvals("Laptop", &[], std::iter::empty());
        assert_eq!(resolved.withdraw, vec![Key::Approval { kind: "credential".into(), id: "request-1".into() }]);
        let unknown_box = host.update_approvals("Laptop", &[], std::iter::once(&approval));
        assert!(unknown_box.post[0].1.body.starts_with("Laptop · Task\n"));
    }

    #[test]
    fn box_banners_follow_activity_transitions_and_allow_pending_approval_checks() {
        let mut host = Host::new("another", "Laptop", "demo://", true, Arc::new(DemoClient::new(false)));
        let mut notices = HostNotices::default();
        let activity_of = |b: &Sandbox| Approvals::default().box_activity("another", b, true, 0.0);
        let b: Sandbox = serde_json::from_value(json!({
            "id": "box-1", "displayName": "Example task",
            "runtime": { "state": "ready", "runtimeState": "running", "agentStatus": {
                "sessions": [{"primary": true, "execStatus": "running", "programStatus": {"state": "blocked", "kind": "question"}}]
            }}
        })).unwrap();
        host.boxes_mut().push(b);
        let first = box_notices(&mut notices, &host, activity_of, true, 0.0);
        assert_eq!(first.post[0].1.title, "Needs an answer");
        assert!(box_notices(&mut notices, &host, activity_of, true, 0.0).post.is_empty());
        host.boxes_mut()[0].runtime.agent_status.as_mut().unwrap()["sessions"][0]["programStatus"]["kind"] =
            json!("permission");
        assert!(box_notices(&mut notices, &host, activity_of, true, 0.0).post.is_empty());
        notices.approvals_checked = true;
        assert_eq!(box_notices(&mut notices, &host, activity_of, true, 0.0).post[0].1.title, "Needs approval");
    }

    #[test]
    fn retries_wait_for_confirmation_after_reconnection() {
        let mut host = HostNotices { inventory_checked: true, ..Default::default() };
        let key = Key::Box("box-1".into());
        let mut send = Vec::new();
        host.add(key.clone(), Notice::test(), &mut send);
        host.active.get_mut(&key).unwrap().retry_at = Some(30.0);
        assert_eq!(host.next_retry(true, true), Some(30.0));
        host.reconnect();
        assert_eq!(host.next_retry(true, true), None);
        assert!(host.retries(30.0, true, true).is_empty());
        host.inventory_checked = true;
        assert_eq!(host.retries(30.0, true, true).len(), 1);
    }
}
