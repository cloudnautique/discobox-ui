//! Native banners for approvals and boxes that move into Needs you.

use crate::activity::{self, Activity, ActivityState, Power};
use crate::app::{Host, Msg, Presence, State};
use crate::client::{ClientError, Operation, Request, decode};
use crate::model::Sandbox;
use crate::work::{self, Item, WorkState};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Sender, channel};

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

    pub fn deliver(&self) -> Result<(), String> {
        self.show().map(drop)
    }

    #[cfg(windows)]
    fn show(&self) -> Result<Box<dyn FnOnce()>, String> {
        windows::show(self).map_err(|error| error.to_string())
    }

    #[cfg(not(windows))]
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
    approval_boxes: HashSet<String>,
    approvals_after: f64,
    reading_approvals: bool,
    approvals_unavailable: bool,
    approvals_checked: bool,
    inventory_checked: bool,
}

impl HostNotices {
    pub fn reconnect(&mut self) {
        self.approvals_after = 0.0;
        self.reading_approvals = false;
        self.approvals_unavailable = false;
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

    fn update_approvals(&mut self, computer: &str, boxes: &[Sandbox], approvals: Vec<Approval>) -> Changes {
        let mut changes = Changes::default();
        let mut current = HashSet::new();
        self.approval_boxes.clear();
        for approval in approvals {
            if !approval.box_id.is_empty() {
                self.approval_boxes.insert(approval.box_id.clone());
            }
            let box_name = boxes.iter().find(|b| b.id == approval.box_id).map(|b| activity::clean_text(b.title(), 100));
            let box_name = box_name.as_deref().filter(|name| !name.is_empty()).unwrap_or("Box");
            current.insert(approval.key.clone());
            self.add(
                approval.key,
                Notice {
                    title: "Approval needed".into(),
                    body: format!(
                        "{computer} · {box_name}\n{}\nOpen in Discobox to choose the approval details.",
                        approval.title
                    ),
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApprovalList {
    #[serde(default)]
    approval_requests: Vec<Value>,
}

struct Approval {
    key: Key,
    box_id: String,
    title: String,
}

impl Approval {
    fn from_row(row: Value) -> Option<Self> {
        let kind = row.get("kind")?.as_str()?;
        let request = row.get(kind)?;
        let id = request.get("id")?.as_str()?;
        if id.is_empty() || request.get("status").and_then(Value::as_str).is_some_and(|status| status != "pending") {
            return None;
        }
        let field = |key: &str| request.get(key).and_then(Value::as_str).filter(|value| !value.is_empty());
        let box_id = field("requesterSandboxId").or_else(|| field("sandboxId")).unwrap_or("").to_string();
        let title = match kind {
            "trust" => format!("Trust {}", field("host").unwrap_or("host")),
            "apiAccess" => "Allow Discobox API access?".into(),
            "adoption" => "Allow this box to lead another box?".into(),
            "refresh" => format!("Refresh {}", field("secretName").unwrap_or("credential")),
            "credential" => {
                let action = if field("reason") == Some("refresh") { "Refresh" } else { "Approve" };
                format!("{action} {}", field("name").or_else(|| field("wellKnownId")).unwrap_or("credential"))
            }
            _ => format!("Review {kind} request"),
        };
        Some(Self {
            key: Key::Approval { kind: kind.into(), id: id.into() },
            box_id,
            title: activity::clean_text(&title, 120),
        })
    }
}

pub struct Reply {
    host: String,
    generation: u64,
    outcome: Outcome,
}

enum Outcome {
    Approvals(Result<Vec<Approval>, ClientError>),
    DeliveryFailures(Vec<(Key, String)>),
}

fn approvals_interval(presence: Presence, active: bool) -> f64 {
    match (presence, active) {
        (Presence::Focused, true) => 2.0,
        (Presence::Hidden, _) => 10.0,
        _ => 5.0,
    }
}

fn ready(h: &Host) -> bool {
    !h.is_demo() && h.connection.is_connected() && h.project_id.is_some()
}

fn approval_due(h: &Host) -> bool {
    !h.notifications.reading_approvals && !h.notifications.approvals_unavailable
}

impl State {
    pub fn poll_notifications(&mut self, now: f64) {
        let approvals = self.prefs.approval_notifications_enabled;
        let boxes = self.prefs.box_attention_notifications_enabled;
        let read = approvals && !self.prefs.discobox_refresh_policy.manual;
        for h in self.hosts.iter_mut().filter(|h| ready(h)) {
            let notices = h.notifications.retries(now, boxes, read);
            if !notices.is_empty() {
                queue(&mut self.notification_worker, &self.jobs, h, notices.into());
            }
            if read && approval_due(h) && now >= h.notifications.approvals_after {
                let project = h.project_id.clone().expect("connected project");
                let client = h.client.clone();
                let host = h.id.clone();
                let generation = h.generation;
                h.notifications.reading_approvals = true;
                self.jobs.spawn(move || {
                    let req = Request::new(Operation::Approvals).project(project);
                    let result = client
                        .perform(&req)
                        .and_then(|bytes| decode::<ApprovalList>(Operation::Approvals, &bytes))
                        .map(|list| list.approval_requests.into_iter().filter_map(Approval::from_row).collect());
                    Msg::Notifications(Box::new(Reply { host, generation, outcome: Outcome::Approvals(result) }))
                });
            }
        }
    }

    pub fn next_notification_wake(&self) -> Option<f64> {
        let approvals = self.prefs.approval_notifications_enabled && !self.prefs.discobox_refresh_policy.manual;
        let boxes = self.prefs.box_attention_notifications_enabled;
        self.hosts
            .iter()
            .filter(|h| ready(h))
            .flat_map(|h| {
                [
                    (approvals && approval_due(h)).then_some(h.notifications.approvals_after),
                    h.notifications.next_retry(boxes, approvals),
                ]
                .into_iter()
                .flatten()
            })
            .reduce(f64::min)
    }

    pub fn apply_notification(&mut self, reply: Reply, now: f64) {
        let Reply { host, generation, outcome } = reply;
        let interval = approvals_interval(self.presence, self.active_host().is_some_and(|h| h.id == host));
        let approvals_enabled = self.prefs.approval_notifications_enabled;
        let manual = self.prefs.discobox_refresh_policy.manual;
        let Some(h) = self.hosts.iter_mut().find(|h| h.id == host && h.generation == generation && ready(h)) else {
            return;
        };
        let approvals_updated = matches!(&outcome, Outcome::Approvals(_));
        match outcome {
            Outcome::Approvals(result) => {
                h.notifications.reading_approvals = false;
                h.notifications.approvals_checked = true;
                h.notifications.approvals_after = now + interval;
                match result {
                    Ok(rows) if approvals_enabled && !manual => {
                        let computer = activity::clean_text(&h.name, 100);
                        let deliveries = h.notifications.update_approvals(&computer, &h.boxes, rows);
                        queue(&mut self.notification_worker, &self.jobs, h, deliveries);
                    }
                    Err(error) if matches!(error.http_status, Some(401 | 403 | 404 | 405)) => {
                        h.notifications.approvals_unavailable = true;
                        h.notifications.approval_boxes.clear();
                        let withdraw = h.notifications.withdraw_where(|key| matches!(key, Key::Approval { .. }));
                        queue(&mut self.notification_worker, &self.jobs, h, Changes { withdraw, ..Default::default() });
                    }
                    _ => {}
                }
            }
            Outcome::DeliveryFailures(failures) => {
                for (key, title) in failures {
                    if let Some(active) = h.notifications.active.get_mut(&key)
                        && active.notice.title == title
                    {
                        active.retry_at = Some(now + RETRY_DELAY);
                    }
                }
            }
        }
        if approvals_updated && h.notifications.inventory_checked {
            self.notify_about_boxes(&host, now);
        }
    }

    pub fn notify_about_boxes(&mut self, host: &str, now: f64) {
        if !self.prefs.box_attention_notifications_enabled {
            return;
        }
        let approval_alerts = self.prefs.approval_notifications_enabled && !self.prefs.discobox_refresh_policy.manual;
        let Some(h) = self.hosts.iter_mut().find(|h| h.id == host && ready(h)) else { return };
        h.notifications.inventory_checked = true;
        let mut changes = box_notices(h, approval_alerts, activity::now());
        changes.post.extend(h.notifications.retries(now, true, false));
        queue(&mut self.notification_worker, &self.jobs, h, changes);
    }

    pub fn sync_notification_preferences(&mut self) {
        let boxes = self.prefs.box_attention_notifications_enabled;
        let approvals = self.prefs.approval_notifications_enabled;
        if boxes && approvals {
            return;
        }
        for h in &mut self.hosts {
            let withdraw = h.notifications.withdraw_where(|key| !HostNotices::enabled(key, boxes, approvals));
            queue(&mut self.notification_worker, &self.jobs, h, Changes { withdraw, ..Default::default() });
        }
    }

    pub fn notification_project(&mut self, host: &str, project: &str) {
        if let Some(h) = self.hosts.iter_mut().find(|h| h.id == host)
            && h.notifications.project.as_deref() != Some(project)
        {
            let withdraw = h.notifications.withdraw_where(|_| true);
            h.notifications = HostNotices { project: Some(project.to_string()), ..Default::default() };
            queue(&mut self.notification_worker, &self.jobs, h, Changes { withdraw, ..Default::default() });
        }
    }

    pub fn clear_host_notifications(&mut self, host: &str) {
        if let Some(h) = self.hosts.iter_mut().find(|h| h.id == host) {
            let withdraw = h.notifications.withdraw_where(|_| true);
            queue(&mut self.notification_worker, &self.jobs, h, Changes { withdraw, ..Default::default() });
        }
    }
}

fn box_notices(h: &mut Host, approval_alerts: bool, wall_time: f64) -> Changes {
    let computer = activity::clean_text(&h.name, 100);
    let ids: HashSet<_> = h.boxes.iter().map(|b| b.id.as_str()).collect();
    let withdraw = h.notifications.withdraw_where(|key| matches!(key, Key::Box(id) if !ids.contains(id.as_str())));
    let mut changes = Changes { withdraw, ..Changes::default() };
    for b in &h.boxes {
        let power = Power::of(b, true, wall_time);
        if !power.current {
            continue;
        }
        let activity = Activity::of(b, 0, true, wall_time);
        let title = if activity.needs_you() { activity.label.clone() } else { "Needs attention".into() };
        let duplicate_approval = approval_alerts
            && activity.state == ActivityState::Approval
            && (!h.notifications.approvals_checked || h.notifications.approval_boxes.contains(&b.id));
        let item = Item { host: &h.id, computer: &h.name, b, power, activity: Some(activity) };
        let key = Key::Box(b.id.clone());
        if !b.is_archived() && !duplicate_approval && work::state_of(&item) == WorkState::NeedsYou {
            let box_name = activity::clean_text(b.title(), 100);
            h.notifications.add(key, Notice { title, body: format!("{computer} · {box_name}") }, &mut changes.post);
        } else if h.notifications.active.remove(&key).is_some() {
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

/// A single worker owns native handles and applies posts and withdrawals in order.
pub struct NativeWorker(Sender<Delivery>);

impl NativeWorker {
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
                    publish(Msg::Notifications(Box::new(Reply {
                        host,
                        generation,
                        outcome: Outcome::DeliveryFailures(failures),
                    })));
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
    let _ = worker.0.send(Delivery { host: host.id.clone(), generation: host.generation, changes });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::DemoClient;
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    fn approval_banners_exclude_payloads_and_do_not_repeat_while_pending() {
        let approval = || {
            Approval::from_row(json!({
                "kind": "credential",
                "credential": {
                    "id": "request-1", "status": "pending", "sandboxId": "box-1", "name": "GitHub",
                    "value": "never show this", "justification": "private details"
                }
            }))
            .unwrap()
        };
        let b = Sandbox { id: "box-1".into(), display_name: "Example box".into(), ..Default::default() };
        let mut host = HostNotices::default();
        let first = host.update_approvals("Laptop", std::slice::from_ref(&b), vec![approval()]);
        assert_eq!(first.post[0].1.title, "Approval needed");
        assert_eq!(
            first.post[0].1.body,
            "Laptop · Example box\nApprove GitHub\nOpen in Discobox to choose the approval details."
        );
        assert!(host.update_approvals("Laptop", &[], vec![approval()]).post.is_empty());
        let resolved = host.update_approvals("Laptop", &[], vec![]);
        assert_eq!(resolved.withdraw, vec![approval().key]);
        let unknown_box = host.update_approvals("Laptop", &[], vec![approval()]);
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
        host.boxes.push(b);
        let first = box_notices(&mut host, true, 0.0);
        assert_eq!(first.post[0].1.title, "Needs an answer");
        assert!(box_notices(&mut host, true, 0.0).post.is_empty());
        host.boxes[0].runtime.agent_status.as_mut().unwrap()["sessions"][0]["programStatus"]["kind"] =
            json!("permission");
        assert!(box_notices(&mut host, true, 0.0).post.is_empty());
        host.notifications.approvals_checked = true;
        assert_eq!(box_notices(&mut host, true, 0.0).post[0].1.title, "Needs approval");
    }

    #[test]
    fn turning_off_approvals_only_withdraws_approval_banners() {
        let mut host = Host::new("local", "Local", "demo://", true, Arc::new(DemoClient::new(false)));
        let mut send = Vec::new();
        let boxed = Key::Box("box-1".into());
        let approval = Key::Approval { kind: "credential".into(), id: "request-1".into() };
        host.notifications.add(boxed.clone(), Notice::test(), &mut send);
        host.notifications.add(approval.clone(), Notice::test(), &mut send);
        let mut state = State::new(vec![host], Default::default());
        state.prefs.approval_notifications_enabled = false;
        state.prefs_applied();
        assert!(!state.hosts[0].notifications.active.contains_key(&approval));
        assert!(state.hosts[0].notifications.active.contains_key(&boxed));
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
