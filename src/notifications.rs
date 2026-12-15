//! Native banners for approvals and boxes that move into Needs you.

use crate::activity::{self, ActivityState, Power};
use crate::app::{Host, Msg, State};
use crate::features::approvals::{Approvals, Item as PendingApproval};
use crate::model::Sandbox;
use crate::work::{self, WorkState};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Sender, channel};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

const RETRY_DELAY: f64 = 30.0;

#[derive(Clone)]
pub struct Notice {
    title: String,
    body: String,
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
        macos::post(&format!("discobox-test-{nanos}"), &self.title, &self.body, move |result| {
            let _ = sender.send(result);
        });
        receiver
            .recv_timeout(std::time::Duration::from_secs(120))
            .unwrap_or_else(|_| Err("macOS didn’t answer. Check System Settings › Notifications › Discobox.".into()))
    }

    #[cfg(windows)]
    fn show(&self) -> Result<Box<dyn FnOnce()>, String> {
        windows::show(self).map_err(|error| error.to_string())
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    fn show(&self) -> Result<Box<dyn FnOnce()>, String> {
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
enum Key {
    Approval { kind: String, id: String },
    Box(String),
}

#[derive(Default)]
struct Changes {
    post: Vec<(Key, Notice)>,
    withdraw: Vec<Key>,
}

impl From<Vec<(Key, Notice)>> for Changes {
    fn from(post: Vec<(Key, Notice)>) -> Self {
        Changes { post, withdraw: Vec::new() }
    }
}

struct Active {
    notice: Notice,
    retry_at: Option<f64>,
}

#[derive(Default)]
pub struct HostNotices {
    active: HashMap<Key, Active>,
    project: Option<String>,
    approvals_checked: bool,
    inventory_checked: bool,
}

impl HostNotices {
    pub fn reconnect(&mut self) {
        self.approvals_checked = false;
        self.inventory_checked = false;
    }

    fn add(&mut self, key: Key, notice: Notice, send: &mut Vec<(Key, Notice)>) {
        if self.active.get(&key).is_some_and(|old| old.notice.title == notice.title) {
            return;
        }
        self.active.insert(key.clone(), Active { notice: notice.clone(), retry_at: None });
        send.push((key, notice));
    }

    fn update_approvals<'a>(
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
                boxes.iter().find(|b| b.id == approval.sandbox()).map(|b| activity::clean_text(b.title(), 100));
            let box_name = box_name.as_deref().filter(|name| !name.is_empty()).unwrap_or("Box");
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

    fn withdraw_where(&mut self, mut matches: impl FnMut(&Key) -> bool) -> Vec<Key> {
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

    fn retries(&mut self, now: f64, boxes: bool, approvals: bool) -> Vec<(Key, Notice)> {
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

    fn next_retry(&self, boxes: bool, approvals: bool) -> Option<f64> {
        let boxes = boxes && self.inventory_checked;
        let approvals = approvals && self.approvals_checked;
        self.active
            .iter()
            .filter(|(key, _)| Self::enabled(key, boxes, approvals))
            .filter_map(|(_, event)| event.retry_at)
            .reduce(f64::min)
    }

    fn enabled(key: &Key, boxes: bool, approvals: bool) -> bool {
        match key {
            Key::Box(_) => boxes,
            Key::Approval { .. } => approvals,
        }
    }
}

impl Reply {
    /// The connection it was asked of.
    pub fn asked_of(&self) -> (&str, u64) {
        (&self.host, self.generation)
    }
}

pub struct Reply {
    host: String,
    generation: u64,
    failures: Vec<(Key, String)>,
}

fn ready(h: &Host) -> bool {
    !h.is_demo() && h.connection().is_connected() && h.project_id().is_some()
}

impl State {
    pub fn poll_notifications(&mut self, now: f64) {
        let approvals = self.prefs.approval_notifications_enabled && !self.prefs.discobox_refresh_policy.manual;
        let boxes = self.prefs.box_attention_notifications_enabled;
        for h in self.hosts.each_mut().filter(|h| ready(h)) {
            let notices = h.notifications_mut().retries(now, boxes, approvals);
            if !notices.is_empty() {
                queue(&mut self.notification_worker, &self.jobs, h, notices.into());
            }
        }
    }

    pub fn next_notification_wake(&self) -> Option<f64> {
        let approvals = self.prefs.approval_notifications_enabled && !self.prefs.discobox_refresh_policy.manual;
        let boxes = self.prefs.box_attention_notifications_enabled;
        self.hosts
            .iter()
            .filter(|h| ready(h))
            .filter_map(|h| h.notifications().next_retry(boxes, approvals))
            .reduce(f64::min)
    }

    pub fn apply_notification(&mut self, reply: Reply, now: f64) {
        let Reply { host, failures, .. } = reply;
        let Some(h) = self.hosts.each_mut().find(|h| h.id() == host && ready(h)) else {
            return;
        };
        for (key, title) in failures {
            if let Some(active) = h.notifications_mut().active.get_mut(&key)
                && active.notice.title == title
            {
                active.retry_at = Some(now + RETRY_DELAY);
            }
        }
    }

    pub(crate) fn approval_notices_changed(&mut self, host: &str, now: f64) {
        let Some(h) = self.hosts.each_mut().find(|h| h.id() == host && ready(h)) else { return };
        h.notifications_mut().approvals_checked = true;
        if self.prefs.approval_notifications_enabled && !self.prefs.discobox_refresh_policy.manual {
            let computer = activity::clean_text(h.name(), 100);
            let (notices, boxes) = h.notices_and_boxes();
            let changes = notices.update_approvals(&computer, boxes, self.approvals.host_items(host));
            queue(&mut self.notification_worker, &self.jobs, h, changes);
        }
        if h.notifications().inventory_checked {
            self.notify_about_boxes(host, now);
        }
    }

    pub fn notify_about_boxes(&mut self, host: &str, now: f64) {
        if !self.prefs.box_attention_notifications_enabled {
            return;
        }
        let approval_alerts = self.prefs.approval_notifications_enabled && !self.prefs.discobox_refresh_policy.manual;
        let Some(h) = self.hosts.each_mut().find(|h| h.id() == host && ready(h)) else { return };
        h.notifications_mut().inventory_checked = true;
        let mut changes = box_notices(h, &self.approvals, approval_alerts, activity::now());
        changes.post.extend(h.notifications_mut().retries(now, true, false));
        queue(&mut self.notification_worker, &self.jobs, h, changes);
    }

    pub fn sync_notification_preferences(&mut self) {
        let boxes = self.prefs.box_attention_notifications_enabled;
        let approvals = self.prefs.approval_notifications_enabled;
        if boxes && approvals {
            return;
        }
        for h in self.hosts.each_mut() {
            let withdraw = h.notifications_mut().withdraw_where(|key| !HostNotices::enabled(key, boxes, approvals));
            queue(&mut self.notification_worker, &self.jobs, h, Changes { withdraw, ..Default::default() });
        }
    }

    pub fn notification_project(&mut self, host: &str, project: &str) {
        if let Some(h) = self.hosts.each_mut().find(|h| h.id() == host)
            && h.notifications().project.as_deref() != Some(project)
        {
            let withdraw = h.notifications_mut().withdraw_where(|_| true);
            *h.notifications_mut() = HostNotices { project: Some(project.to_string()), ..Default::default() };
            queue(&mut self.notification_worker, &self.jobs, h, Changes { withdraw, ..Default::default() });
        }
    }

    pub fn clear_host_notifications(&mut self, host: &str) {
        if let Some(h) = self.hosts.each_mut().find(|h| h.id() == host) {
            let withdraw = h.notifications_mut().withdraw_where(|_| true);
            queue(&mut self.notification_worker, &self.jobs, h, Changes { withdraw, ..Default::default() });
        }
    }
}

fn box_notices(h: &mut Host, approvals: &Approvals, approval_alerts: bool, wall_time: f64) -> Changes {
    let computer = activity::clean_text(h.name(), 100);
    let host_id = h.id().to_owned();
    let (notices, boxes) = h.notices_and_boxes();
    let ids: HashSet<_> = boxes.iter().map(|b| b.id.as_str()).collect();
    let withdraw = notices.withdraw_where(|key| matches!(key, Key::Box(id) if !ids.contains(id.as_str())));
    let mut changes = Changes { withdraw, ..Changes::default() };
    for b in boxes {
        let power = Power::of(b, true, wall_time);
        if !power.current {
            continue;
        }
        let activity = approvals.box_activity(&host_id, b, true, wall_time);
        let title = if activity.needs_you() { activity.label.clone() } else { "Needs attention".into() };
        let duplicate_approval = approval_alerts
            && activity.state == ActivityState::Approval
            && (!notices.approvals_checked || activity.approvals > 0);
        let key = Key::Box(b.id.clone());
        if !b.is_archived() && !duplicate_approval && work::state_for(b, Some(&activity), &power) == WorkState::NeedsYou
        {
            let box_name = activity::clean_text(b.title(), 100);
            notices.add(key, Notice { title, body: format!("{computer} · {box_name}") }, &mut changes.post);
        } else if notices.active.remove(&key).is_some() {
            changes.withdraw.push(key);
        }
    }
    changes
}

struct Delivery {
    host: String,
    generation: u64,
    changes: Changes,
}

#[cfg(target_os = "macos")]
fn identifier(host: &str, key: &Key) -> String {
    match key {
        Key::Approval { kind, id } => format!("discobox:{host}:approval:{kind}:{id}"),
        Key::Box(id) => format!("discobox:{host}:box:{id}"),
    }
}

/// A single worker owns native handles and applies posts and withdrawals in order.
pub struct NativeWorker(Sender<Delivery>);

impl NativeWorker {
    #[cfg(target_os = "macos")]
    fn new(publish: impl Fn(Msg) + Send + 'static) -> Self {
        let publish = std::sync::Arc::new(std::sync::Mutex::new(publish));
        let (sender, receiver) = channel::<Delivery>();
        std::thread::spawn(move || {
            let mut visible: HashMap<(String, Key), String> = HashMap::new();
            for Delivery { host, generation, changes } in receiver {
                for key in changes.withdraw {
                    if let Some(id) = visible.remove(&(host.clone(), key)) {
                        macos::withdraw(&id);
                    }
                }
                for (key, notice) in changes.post {
                    let id = identifier(&host, &key);
                    visible.insert((host.clone(), key.clone()), id.clone());
                    let (publish, host, title) = (publish.clone(), host.clone(), notice.title.clone());
                    // The answer arrives on a system queue; a refusal comes back as a failure to retry.
                    macos::post(&id, &notice.title, &notice.body, move |result| {
                        if let Err(error) = result {
                            eprintln!("Couldn’t deliver a Discobox notification: {error}");
                            let reply = Reply { host, generation, failures: vec![(key, title)] };
                            if let Ok(publish) = publish.lock() {
                                publish(Msg::Notifications(Box::new(reply)));
                            }
                        }
                    });
                }
            }
            for id in visible.into_values() {
                macos::withdraw(&id);
            }
        });
        Self(sender)
    }

    #[cfg(not(target_os = "macos"))]
    fn new(publish: impl Fn(Msg) + Send + 'static) -> Self {
        let (sender, receiver) = channel::<Delivery>();
        std::thread::spawn(move || {
            let mut visible: HashMap<(String, Key), Box<dyn FnOnce()>> = HashMap::new();
            for Delivery { host, generation, changes } in receiver {
                for key in changes.withdraw {
                    if let Some(dismiss) = visible.remove(&(host.clone(), key)) {
                        dismiss();
                    }
                }
                let mut failures = Vec::new();
                for (key, notice) in changes.post {
                    match notice.show() {
                        Ok(dismiss) => {
                            if let Some(old) = visible.insert((host.clone(), key), dismiss) {
                                old();
                            }
                        }
                        Err(error) => {
                            eprintln!("Couldn’t deliver a Discobox notification: {error}");
                            failures.push((key, notice.title));
                        }
                    }
                }
                if !failures.is_empty() {
                    publish(Msg::Notifications(Box::new(Reply { host, generation, failures })));
                }
            }
            for dismiss in visible.into_values() {
                dismiss();
            }
        });
        Self(sender)
    }
}

fn queue(worker: &mut Option<NativeWorker>, jobs: &crate::jobs::Jobs<Msg>, host: &Host, changes: Changes) {
    if cfg!(test) || (changes.post.is_empty() && changes.withdraw.is_empty()) {
        return;
    }
    let worker = worker.get_or_insert_with(|| NativeWorker::new(jobs.publisher()));
    let _ = worker.0.send(Delivery { host: host.id().to_owned(), generation: host.generation(), changes });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::DemoClient;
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
        let b = Sandbox { id: "box-1".into(), display_name: "Example box".into(), ..Default::default() };
        let mut host = HostNotices::default();
        let first = host.update_approvals("Laptop", std::slice::from_ref(&b), std::iter::once(&approval));
        assert_eq!(first.post[0].1.title, "Approval needed");
        assert_eq!(
            first.post[0].1.body,
            "Laptop · Example box\nApprove GitHub\nOpen in Discobox to choose the approval details."
        );
        assert!(host.update_approvals("Laptop", &[], std::iter::once(&approval)).post.is_empty());
        let resolved = host.update_approvals("Laptop", &[], std::iter::empty());
        assert_eq!(resolved.withdraw, vec![Key::Approval { kind: "credential".into(), id: "request-1".into() }]);
        let unknown_box = host.update_approvals("Laptop", &[], std::iter::once(&approval));
        assert!(unknown_box.post[0].1.body.starts_with("Laptop · Box\n"));
    }

    #[test]
    fn box_banners_follow_activity_transitions_and_allow_pending_approval_checks() {
        let mut host = Host::new("another", "Laptop", "demo://", true, Arc::new(DemoClient::new(false)));
        let b: Sandbox = serde_json::from_value(json!({
            "id": "box-1", "displayName": "Example box",
            "runtime": { "state": "ready", "runtimeState": "running", "agentStatus": {
                "sessions": [{"primary": true, "execStatus": "running", "programStatus": {"state": "blocked", "kind": "question"}}]
            }}
        })).unwrap();
        host.boxes_mut().push(b);
        let first = box_notices(&mut host, &Approvals::default(), true, 0.0);
        assert_eq!(first.post[0].1.title, "Needs an answer");
        assert!(box_notices(&mut host, &Approvals::default(), true, 0.0).post.is_empty());
        host.boxes_mut()[0].runtime.agent_status.as_mut().unwrap()["sessions"][0]["programStatus"]["kind"] =
            json!("permission");
        assert!(box_notices(&mut host, &Approvals::default(), true, 0.0).post.is_empty());
        host.notifications_mut().approvals_checked = true;
        assert_eq!(box_notices(&mut host, &Approvals::default(), true, 0.0).post[0].1.title, "Needs approval");
    }

    #[test]
    fn turning_off_approvals_only_withdraws_approval_banners() {
        let mut host = Host::new("local", "Local", "demo://", true, Arc::new(DemoClient::new(false)));
        let mut send = Vec::new();
        let boxed = Key::Box("box-1".into());
        let approval = Key::Approval { kind: "credential".into(), id: "request-1".into() };
        host.notifications_mut().add(boxed.clone(), Notice::test(), &mut send);
        host.notifications_mut().add(approval.clone(), Notice::test(), &mut send);
        let mut state = State::new(vec![host], Default::default());
        state.prefs.approval_notifications_enabled = false;
        state.prefs_applied();
        assert!(!state.hosts[0].notifications().active.contains_key(&approval));
        assert!(state.hosts[0].notifications().active.contains_key(&boxed));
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

    #[test]
    #[ignore = "requires a running desktop notification service"]
    fn native_test_notification() {
        Notice::test().deliver().unwrap();
    }
}
