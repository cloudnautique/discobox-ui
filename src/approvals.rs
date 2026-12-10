//! Project approval queues and the captured review context for one request.

use crate::activity::Activity;
use crate::app::{Msg, Presence, State};
use crate::client::{ClientError, Operation, Request, Result, decode};
use crate::model::Sandbox;
use rune::TextEdit;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub host: String,
    pub kind: String,
    pub id: String,
}

#[derive(Clone, PartialEq)]
pub struct Item {
    pub key: Key,
    pub data: Value,
}

impl Item {
    pub fn kind(&self) -> &str {
        &self.key.kind
    }

    pub fn supported(&self) -> bool {
        matches!(self.kind(), "credential" | "trust" | "refresh" | "adoption" | "apiAccess")
            && self.data["id"].as_str().is_some_and(|id| !id.is_empty())
    }

    pub fn scoped(&self) -> bool {
        self.kind() == "credential" && (!self.data["use"].is_null() || !self.data["delegate"].is_null())
    }

    pub fn consent(&self) -> bool {
        matches!(self.kind(), "refresh" | "adoption" | "apiAccess")
            || self.kind() == "credential" && self.data["reason"] == "refresh"
    }

    pub fn refresh(&self) -> bool {
        self.kind() == "refresh" || self.kind() == "credential" && self.data["reason"] == "refresh"
    }

    pub fn sandbox(&self) -> &str {
        string(&self.data, "requesterSandboxId", string(&self.data, "sandboxId", ""))
    }

    pub fn title(&self) -> String {
        match self.kind() {
            "trust" => format!("Trust {}", string(&self.data, "host", "certificate")),
            "adoption" => "Allow this box to lead another box?".into(),
            "apiAccess" => "Allow Discobox API access?".into(),
            "refresh" => format!("Refresh {}", string(&self.data, "secretName", "credential")),
            "credential" => {
                let action = if self.refresh() { "Refresh" } else { "Approve" };
                let name = string(&self.data, "name", string(&self.data, "wellKnownId", "credential"));
                format!("{action} {name}")
            }
            other => format!("Review {other} request"),
        }
    }
}

pub fn string<'a>(value: &'a Value, key: &str, fallback: &'a str) -> &'a str {
    value[key].as_str().filter(|s| !s.is_empty()).unwrap_or(fallback)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Inbox {
    approval_requests: Vec<Value>,
}

#[derive(Default)]
struct Queue {
    generation: u64,
    reading: bool,
    read_at: Option<f64>,
    requested: bool,
    event_at: Option<f64>,
    failures: u32,
    answered_during_read: bool,
    items: Vec<Item>,
    counts: BTreeMap<String, usize>,
    error: Option<String>,
    /// The server said this sign-in may not list requests: ask again in minutes, not seconds.
    refused: bool,
}

/// How long a refused read of the requests waits before asking again.
const REFUSED_SECONDS: f64 = 300.0;

impl Queue {
    fn wake(&self, now: f64, manual: bool, presence: Presence, active: bool) -> Option<f64> {
        if self.reading {
            return None;
        }
        if self.requested {
            return Some(now);
        }
        if manual {
            return None;
        }
        let interval = match (presence, active) {
            (Presence::Focused, true) => 2.0,
            (Presence::Hidden, _) if self.items.is_empty() => 30.0,
            (Presence::Hidden, _) => 10.0,
            _ => 5.0,
        };
        let delay = if self.refused {
            REFUSED_SECONDS
        } else if self.failures > 0 {
            let backoff = 20.0 * 2_f64.powi(self.failures as i32 - 1);
            if presence == Presence::Focused && active { backoff.min(30.0) } else { backoff }
        } else {
            interval
        };
        let regular = self.read_at.map_or(now, |at| at + delay);
        Some(self.event_at.map_or(regular, |at| at.min(regular)))
    }

    fn index_items(&mut self) {
        self.counts.clear();
        for item in &self.items {
            *self.counts.entry(item.sandbox().to_owned()).or_default() += 1;
        }
    }
}

#[derive(Default)]
pub struct Approvals {
    queues: BTreeMap<String, Queue>,
    pub(crate) revision: u64,
    pub open: bool,
    pub selected: Option<Key>,
    pub review: Option<Review>,
    pub interruption: Option<&'static str>,
    pub box_scope: Option<(String, String)>,
    review_id: u64,
}

pub struct Review {
    id: u64,
    generation: u64,
    pub item: Item,
    pub context: Value,
    pub loading: bool,
    pub busy: bool,
    pub resolved: bool,
    pub receipt: Option<String>,
    pub error: Option<String>,
    pub secret_id: String,
    pub duration: String,
    pub duration_custom: TextEdit,
    pub certificate: usize,
    pub checked: bool,
    pub full: bool,
    pub advanced: bool,
    pub use_approved: bool,
    pub share_approved: bool,
    pub delivery: String,
    pub mode: String,
    pub scope: String,
    pub token: TextEdit,
    pub name: TextEdit,
    pub creating: bool,
    pub consent_read: bool,
    pub consent_end: f32,
    pub consent_bottom: f32,
}

impl Review {
    fn new(id: u64, generation: u64, item: Item) -> Self {
        let trust_seconds = item.data["grantTTLSeconds"].as_u64().filter(|s| *s > 0).unwrap_or(3600).to_string();
        Self {
            id,
            generation,
            loading: false,
            busy: false,
            resolved: false,
            receipt: None,
            error: None,
            context: Value::Null,
            secret_id: String::new(),
            duration: if item.kind() == "trust" { trust_seconds.clone() } else { "automatic".into() },
            duration_custom: TextEdit::new(trust_seconds),
            certificate: 0,
            checked: false,
            full: false,
            advanced: false,
            use_approved: true,
            share_approved: true,
            delivery: "sentinel".into(),
            mode: "replace".into(),
            scope: "routes".into(),
            token: TextEdit::default().secure(),
            name: TextEdit::default(),
            creating: false,
            consent_read: false,
            consent_end: f32::INFINITY,
            consent_bottom: f32::NEG_INFINITY,
            item,
        }
    }

    pub fn secrets(&self) -> impl Iterator<Item = &Value> {
        self.context["secrets"].as_array().into_iter().flatten()
    }

    pub fn selected_secret(&self) -> Option<&Value> {
        self.secrets().find(|secret| !self.secret_id.is_empty() && secret["id"] == self.secret_id)
    }

    fn matching_secret(&self) -> Option<&Value> {
        let well_known = self.item.data["wellKnownId"].as_str().filter(|s| !s.is_empty())?;
        let mut matches = self.secrets().filter(|secret| secret["wellKnownId"] == well_known);
        let only = matches.next()?;
        matches.next().is_none().then_some(only)
    }

    pub fn certificates(&self) -> &[Value] {
        self.item.data["certificates"].as_array().map(Vec::as_slice).unwrap_or_default()
    }

    pub fn consent_position(&mut self, position: f32, viewport: bool) {
        if viewport {
            self.consent_bottom = position
        } else {
            self.consent_end = position
        }
        self.consent_read |= self.consent_end <= self.consent_bottom + 2.0;
    }

    pub fn approve_label(&self) -> &str {
        match self.item.kind() {
            "adoption" => "Allow leadership",
            "apiAccess" => "Enable API access",
            _ if self.item.refresh() => "Update credential",
            _ if self.item.scoped() => match (
                self.use_approved && !self.item.data["use"].is_null(),
                self.share_approved && !self.item.data["delegate"].is_null(),
            ) {
                (true, true) => "Approve use & sharing",
                (true, false) => "Approve use only",
                (false, true) => "Approve sharing",
                _ => "Approve",
            },
            _ => "Approve",
        }
    }

    pub fn payload(&self) -> Result<(&'static str, Value)> {
        let request = &self.item.data;
        if self.item.consent() {
            if !self.consent_read {
                return Err(ClientError::new("Read to the end to enable approval."));
            }
            return if self.item.refresh() {
                let token = self.token.text.trim();
                if token.is_empty() || token.len() > 65536 {
                    return Err(ClientError::new("Enter a replacement token of at most 64 KiB."));
                }
                Ok(("refresh", json!({"value":token,"via":"entered"})))
            } else {
                Ok(("approve", json!({})))
            };
        }
        let duration = if self.duration == "custom" { self.duration_custom.text.as_str() } else { &self.duration };
        if self.item.kind() == "trust" {
            if !self.checked {
                return Err(ClientError::new("Review the certificate before allowing trust."));
            }
            let cert = self
                .certificates()
                .get(self.certificate)
                .ok_or_else(|| ClientError::new("Choose a certificate to trust."))?;
            let ca = cert["isCA"] == true;
            let pin = cert[if ca { "sha256" } else { "spkiSha256" }]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| ClientError::new("The selected certificate has no fingerprint."))?;
            let ttl = seconds(duration, true, None)?;
            return Ok((
                "approve",
                json!({"grantTTLSeconds":ttl,"pin":{"kind": if ca {"ca"} else {"leaf-spki"},"sha256":pin}}),
            ));
        }
        let secret = self.selected_secret();
        if !self.secret_id.is_empty() && secret.is_none() {
            return Err(ClientError::new("The selected credential is unavailable. Choose a credential again."));
        }
        if self.item.scoped() {
            let mut decision = json!({});
            let secret = secret.ok_or_else(|| ClientError::new("Choose a credential explicitly."))?;
            if (request["use"].is_null() || !self.use_approved)
                && (request["delegate"].is_null() || !self.share_approved)
            {
                return Err(ClientError::new("Choose Allow for at least one requested part."));
            }
            decision["secretId"] = secret["id"].clone();
            let ttl = seconds(duration, false, secret["maxBindingTTLSeconds"].as_u64())?;
            for (part, approve) in [("use", self.use_approved), ("delegate", self.share_approved)] {
                if request[part].is_null() {
                    continue;
                }
                decision[part] = json!({"decision": if approve { "approve" } else { "deny" }});
                if approve {
                    decision[part]["scope"] = json!(self.scope);
                    if let Some(ttl) = ttl {
                        decision[part]["ttlSeconds"] = json!(ttl);
                    }
                    if part == "use" {
                        decision[part]["as"] = json!(self.mode);
                        if self.delivery != "sentinel" {
                            if secret["allowRaw"] != true || self.mode == "add" {
                                return Err(ClientError::new(
                                    "Raw delivery requires a credential that allows it and a replacement grant.",
                                ));
                            }
                            decision[part]["raw"] = json!(self.delivery);
                        }
                    }
                }
            }
            if let Some(problem) = binding_conflict(&self.context, &decision) {
                return Err(ClientError::new(problem));
            }
            let fingerprint = self.context["fingerprint"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| ClientError::new("Review the request again before applying it."))?;
            return Ok(("approve", json!({"approval":decision,"contextFingerprint":fingerprint})));
        }
        let max = secret.and_then(|s| s["maxGrantTTLSeconds"].as_u64());
        let mut decision = json!({});
        if let Some(ttl) = seconds(duration, false, max)? {
            decision["grantTTLSeconds"] = json!(ttl);
        }
        if let Some(id) = secret.and_then(|s| s["id"].as_str()).filter(|id| !id.is_empty()) {
            decision["secretId"] = json!(id);
        }
        if !request["policy"].is_null() {
            decision["policy"] = request["policy"].clone();
        }
        Ok(("approve", decision))
    }
}

fn seconds(value: &str, trust: bool, limit: Option<u64>) -> Result<Option<u64>> {
    if value == "automatic" && !trust {
        return Ok(None);
    }
    let ttl = value
        .trim()
        .parse::<u64>()
        .map_err(|_| ClientError::new("Enter a valid duration in seconds, or choose Automatic."))?;
    if trust && !(1..=2_592_000).contains(&ttl) {
        return Err(ClientError::new("Trust must expire within 30 days."));
    }
    if let Some(limit) = limit.filter(|limit| *limit > 0)
        && (ttl == 0 || ttl > limit)
    {
        return Err(ClientError::new(format!(
            "This credential allows grants of at most {}. Choose Automatic or a shorter duration.",
            duration_label(limit)
        )));
    }
    Ok(Some(ttl))
}

pub fn duration_label(mut seconds: u64) -> String {
    let mut label = Vec::new();
    for (unit, span) in [("day", 86_400), ("hour", 3600), ("minute", 60), ("second", 1)] {
        let count = seconds / span;
        seconds %= span;
        if count > 0 {
            label.push(format!("{count} {unit}{}", if count == 1 { "" } else { "s" }));
        }
    }
    label.join(", ")
}

pub fn binding_conflict(context: &Value, candidate: &Value) -> Option<&'static str> {
    let request = &context["request"];
    let secret = candidate["secretId"].as_str()?;
    let use_approved = candidate["use"]["decision"] == "approve";
    let add = candidate["use"]["as"] == "add";
    let share = candidate["delegate"]["decision"] == "approve";
    for holder in context["held"].as_array().into_iter().flatten() {
        if holder["envVar"] == request["envName"]
            && holder["use"] == true
            && holder["adds"] != true
            && string(holder, "notApplied", "").is_empty()
            && holder["secretId"] != secret
            && (holder["from"] == "sandbox" && holder["fromId"] == request["sandboxId"] || use_approved && add)
        {
            return Some(
                "This variable already holds another credential. An addition must use that credential; a box-level binding pins the choice.",
            );
        }
    }
    for binding in context["bindings"].as_array().into_iter().flatten() {
        if binding["secretId"] == secret
            && binding["targetId"] == request["sandboxId"]
            && !string(binding, "parentId", "").is_empty()
        {
            if share && binding["delegate"] == true {
                return Some(
                    "This box’s existing delegation came from another box. Denying sharing leaves it unchanged.",
                );
            }
            if use_approved && !add && binding["use"] == true && binding["envVar"] == request["envName"] {
                return Some(
                    "This box’s existing access was delegated by another box. This approval cannot replace that grant.",
                );
            }
        }
    }
    None
}

pub enum Update {
    Inbox(Result<Vec<Item>>),
    Context { id: u64, result: Result<Value> },
    Answer { id: u64, key: Key, action: String, result: Result<Value> },
    NewSecret { id: u64, result: Result<Value> },
}

impl Approvals {
    pub fn rows(&self) -> impl Iterator<Item = &Item> {
        self.queues.values().flat_map(|q| q.items.iter()).filter(|row| {
            self.box_scope.as_ref().is_none_or(|(host, box_id)| row.key.host == *host && row.sandbox() == box_id)
        })
    }

    pub fn count_for_box(&self, host: &str, box_id: &str) -> usize {
        self.queues.get(host).and_then(|q| q.counts.get(box_id)).copied().unwrap_or_default()
    }

    pub fn box_activity(&self, host: &str, box_: &Sandbox, reachable: bool, now: f64) -> Activity {
        Activity::of(box_, self.count_for_box(host, &box_.id), reachable, now)
    }

    pub(crate) fn host_items(&self, host: &str) -> impl Iterator<Item = &Item> {
        self.queues.get(host).into_iter().flat_map(|q| &q.items)
    }

    pub fn count(&self) -> usize {
        self.queues.values().map(|q| q.items.len()).sum()
    }

    pub fn error(&self) -> Option<&str> {
        self.queues.values().find_map(|q| q.error.as_deref())
    }

    /// Some computer hasn't answered yet: *Nothing needs you* would be a guess until it does.
    pub fn unread(&self) -> bool {
        self.queues.values().any(|q| q.read_at.is_none() && q.error.is_none())
    }
}

impl State {
    pub(crate) fn approvals_wake(&self) -> Option<f64> {
        let active = self.active_host().map(|h| h.id.as_str());
        self.approvals
            .queues
            .iter()
            .filter_map(|(id, q)| {
                q.wake(self.now, self.prefs.discobox_refresh_policy.manual, self.presence, active == Some(id))
            })
            .reduce(f64::min)
    }

    pub fn open_approvals(&mut self) {
        self.approvals.open = true;
        self.approvals.box_scope = None;
        self.refresh_approvals();
    }

    pub fn open_box_approvals(&mut self, host: String, box_id: String) {
        self.open_approvals();
        self.approvals.box_scope = Some((host, box_id));
    }

    pub fn close_approvals(&mut self) {
        self.approvals.open = false;
        self.approvals.review = None;
        self.approvals.interruption = None;
    }

    pub fn refresh_approvals(&mut self) {
        for q in self.approvals.queues.values_mut() {
            q.requested = true;
        }
        self.tick_approvals(self.now);
    }

    pub(crate) fn approval_inventory_changed(&mut self, host: &str, now: f64) {
        if !self.prefs.discobox_refresh_policy.manual
            && let Some(queue) = self.approvals.queues.get_mut(host)
        {
            queue.failures = 0;
            queue.event_at = Some(now + 0.5);
        }
    }

    pub fn tick_approvals(&mut self, now: f64) -> bool {
        let manual = self.prefs.discobox_refresh_policy.manual;
        let mut changed = false;
        self.approvals.queues.retain(|id, q| {
            let keep =
                self.hosts.iter().any(|h| h.id == *id && h.connection.is_connected() && h.generation == q.generation);
            changed |= !keep && (!q.items.is_empty() || q.error.is_some());
            keep
        });
        if changed {
            self.approvals.revision = self.approvals.revision.wrapping_add(1);
        }
        let active = self.active_host().map(|h| h.id.clone());
        for host in self.hosts.iter().filter(|h| h.connection.is_connected()) {
            let Some(project) = host.project_id.as_ref() else { continue };
            let q = self.approvals.queues.entry(host.id.clone()).or_insert_with(|| Queue {
                requested: true,
                generation: host.generation,
                ..Queue::default()
            });
            if q.wake(now, manual, self.presence, active.as_ref() == Some(&host.id)).is_none_or(|at| at > now) {
                continue;
            }
            q.reading = true;
            q.requested = false;
            q.event_at = None;
            let (client, project, id, generation) =
                (host.client.clone(), project.clone(), host.id.clone(), host.generation);
            self.jobs.spawn(move || {
                let result = client
                    .perform(&Request::new(Operation::Approvals).project(project))
                    .and_then(|body| decode::<Inbox>(Operation::Approvals, &body))
                    .map(|inbox| {
                        inbox
                            .approval_requests
                            .into_iter()
                            .enumerate()
                            .filter_map(|(i, row)| {
                                let kind = row["kind"].as_str()?.to_string();
                                let data = row.get(&kind)?;
                                if data["status"] != "pending" {
                                    return None;
                                }
                                let data = data.clone();
                                let request_id =
                                    data["id"].as_str().map(str::to_string).unwrap_or_else(|| format!("unknown-{i}"));
                                Some(Item { key: Key { host: id.clone(), kind, id: request_id }, data })
                            })
                            .collect()
                    });
                Msg::Approvals { host: id, generation, update: Update::Inbox(result) }
            });
        }
        changed
    }

    pub(super) fn close_interrupted_approval(&mut self, host: &str) {
        self.approvals.queues.remove(host);
        if let Some(review) = self.approvals.review.take_if(|review| review.item.key.host == host) {
            let message = if review.busy {
                "The connection changed before the approval action could be confirmed. Check the inbox before trying again."
            } else {
                "The connection changed. Reopen the request from the approval inbox."
            };
            self.approvals.interruption = Some(message);
        }
    }

    pub fn review_approval(&mut self, key: Key) {
        let Some(item) = self.approvals.rows().find(|row| row.key == key).cloned() else { return };
        let Some(generation) = self.host(&key.host).map(|h| h.generation) else { return };
        self.approvals.interruption = None;
        self.approvals.review_id = self.approvals.review_id.wrapping_add(1);
        self.approvals.review = Some(Review::new(self.approvals.review_id, generation, item));
        self.reload_approval();
    }

    pub fn reload_approval(&mut self) {
        let Some(review) = self.approvals.review.as_ref() else { return };
        if !review.item.supported() || review.item.kind() != "credential" || review.item.refresh() || review.busy {
            return;
        }
        let item = review.item.clone();
        let operation = if item.scoped() { Operation::ApprovalContext } else { Operation::Secrets };
        self.approval_job(operation, None, None, |id, result| Update::Context { id, result });
    }

    pub fn answer_approval(&mut self, deny: bool) {
        let Some(review) = self.approvals.review.as_mut() else { return };
        if review.busy || review.loading || review.resolved || !review.item.supported() {
            return;
        }
        let key = review.item.key.clone();
        let (action, payload) = if deny {
            ("deny", json!({}))
        } else {
            match review.payload() {
                Ok(answer) => answer,
                Err(e) => {
                    review.error = Some(e.message);
                    return;
                }
            }
        };
        self.approval_job(Operation::Answer, Some((action.into(), payload)), None, move |id, result| Update::Answer {
            id,
            key,
            action: action.into(),
            result,
        });
    }

    pub fn create_approval_secret(&mut self) {
        let Some(review) = self.approvals.review.as_mut() else { return };
        if review.item.scoped() {
            return;
        }
        let (name, token) = (review.name.text.trim(), review.token.text.trim());
        if name.is_empty() || name.chars().count() > 200 || token.is_empty() || token.len() > 65536 {
            review.error = Some("Enter a credential name and a token of at most 64 KiB.".into());
            return;
        }
        let host = review.item.data["hosts"]
            .as_array()
            .and_then(|hosts| hosts.first())
            .and_then(Value::as_str)
            .unwrap_or_default();
        let value = zeroize::Zeroizing::new(token.to_owned());
        let payload = json!({"name":name,"type":"token","host":host,"maxGrantTTLSeconds":3600});
        review.token.replace_text("");
        self.approval_job(Operation::CreateSecret, Some((String::new(), payload)), Some(value), |id, result| {
            Update::NewSecret { id, result }
        });
    }

    fn approval_job(
        &mut self,
        operation: Operation,
        body: Option<(String, Value)>,
        sensitive_value: Option<zeroize::Zeroizing<String>>,
        answer: impl FnOnce(u64, Result<Value>) -> Update + Send + 'static,
    ) {
        let Some(review) = self.approvals.review.as_ref() else { return };
        let key = &review.item.key;
        let Some(h) = self.host(&key.host).filter(|h| h.generation == review.generation && h.connection.is_connected())
        else {
            return;
        };
        let Some(project) = h.project_id.clone() else { return };
        let mut request = Request::new(operation).project(project);
        request.request_id = Some(key.id.clone());
        request.kind = Some(key.kind.clone());
        request.sensitive_value = sensitive_value;
        if let Some((action, payload)) = body {
            request.action = Some(action);
            request.payload = Some(payload);
        }
        let (client, host, generation, id) = (h.client.clone(), h.id.clone(), h.generation, review.id);
        let review = self.approvals.review.as_mut().unwrap();
        review.error = None;
        review.loading = matches!(operation, Operation::ApprovalContext | Operation::Secrets);
        review.busy = !review.loading;
        self.jobs.spawn(move || {
            let result = client
                .perform(&request)
                .and_then(|body| if body.is_empty() { Ok(json!({})) } else { decode(operation, &body) });
            Msg::Approvals { host, generation, update: answer(id, result) }
        });
    }

    pub fn apply_approvals(&mut self, host: String, generation: u64, update: Update, now: f64) -> bool {
        if !self.host(&host).is_some_and(|h| h.generation == generation && h.connection.is_connected()) {
            return false;
        }
        match update {
            Update::Inbox(result) => {
                let Some(q) = self.approvals.queues.get_mut(&host) else { return false };
                q.reading = false;
                q.read_at = Some(now);
                q.failures = if result.is_ok() { 0 } else { (q.failures + 1).min(5) };
                // An inbox reply already in flight could still contain an answered request.
                if std::mem::take(&mut q.answered_during_read) {
                    return false;
                }
                let old_error = q.error.take();
                let mut review_changed = false;
                let items_changed = match result {
                    Ok(items) => {
                        q.refused = false;
                        if let Some(review) = self.approvals.review.as_mut().filter(|r| r.item.key.host == host)
                            && !review.busy
                            && !review.resolved
                            && !items.iter().any(|item| item.key == review.item.key)
                        {
                            review.resolved = true;
                            review_changed = true;
                        }
                        if q.items == items {
                            false
                        } else {
                            q.items = items;
                            true
                        }
                    }
                    Err(error) => {
                        q.refused = matches!(error.http_status, Some(401 | 403));
                        q.error = Some(error.message);
                        matches!(error.http_status, Some(401 | 403 | 404 | 405))
                            && !std::mem::take(&mut q.items).is_empty()
                    }
                };
                let changed = items_changed || review_changed || old_error != q.error;
                if items_changed {
                    q.index_items();
                    self.approvals.revision = self.approvals.revision.wrapping_add(1);
                }
                // Even an empty, unchanged queue confirms whether box notifications can
                // fall back to the agent's reported approval state.
                self.approval_notices_changed(&host, now);
                return changed;
            }
            Update::Context { id, result } => {
                let Some(review) = self.approvals.review.as_mut().filter(|r| r.id == id) else { return false };
                review.loading = false;
                match result {
                    Ok(context) => {
                        if review.item.scoped() && context["request"]["id"] == review.item.key.id {
                            review.item.data = context["request"].clone();
                        }
                        let initial_load = review.context.is_null();
                        review.context = context;
                        if initial_load
                            && review.secret_id.is_empty()
                            && let Some(id) = review.matching_secret().and_then(|s| s["id"].as_str())
                        {
                            review.secret_id = id.to_string();
                        }
                    }
                    Err(error) => review.error = Some(error.message),
                }
            }
            Update::Answer { id, key, action, result } => {
                if result.is_ok()
                    && let Some(q) = self.approvals.queues.get_mut(&host)
                {
                    let before = q.items.len();
                    q.items.retain(|item| item.key != key);
                    if before != q.items.len() {
                        q.index_items();
                        self.approvals.revision = self.approvals.revision.wrapping_add(1);
                    }
                    q.answered_during_read = q.reading;
                    q.requested = true;
                    self.approval_notices_changed(&host, now);
                }
                if let Some(review) = self.approvals.review.as_mut().filter(|r| r.id == id) {
                    review.busy = false;
                    match result {
                        Ok(_) => {
                            review.resolved = true;
                            review.token.replace_text("");
                            review.receipt = Some(
                                match action.as_str() {
                                    "deny" => "Request denied",
                                    "refresh" => "Credential updated",
                                    _ => "Request approved",
                                }
                                .into(),
                            );
                        }
                        Err(error) => review.error = Some(error.message),
                    }
                }
            }
            Update::NewSecret { id, result } => {
                let Some(review) = self.approvals.review.as_mut().filter(|r| r.id == id) else { return false };
                review.busy = false;
                match result {
                    Ok(created) => {
                        review.creating = false;
                        review.secret_id = string(&created, "id", "").into();
                        review.token.replace_text("");
                        self.reload_approval();
                    }
                    Err(error) => review.error = Some(error.message),
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn requests_are_unread_until_the_computer_answers_either_way() {
        use crate::app::Host;
        use crate::client::DemoClient;
        use std::sync::Arc;

        let host = Host::new("demo", "Demo", "demo://", true, Arc::new(DemoClient::new(false)));
        let mut state = State::new(vec![host], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..5 {
            state.tick(0.0);
        }
        state.approvals.queues.clear();
        state.tick_approvals(0.0);
        assert!(state.approvals.unread(), "asked, not answered: Nothing needs you would be a guess");
        let generation = state.host("demo").unwrap().generation;
        state.apply(Msg::Approvals { host: "demo".into(), generation, update: Update::Inbox(Ok(vec![])) }, 1.0);
        assert!(!state.approvals.unread());
        state.apply(
            Msg::Approvals { host: "demo".into(), generation, update: Update::Inbox(Err(ClientError::new("nope"))) },
            2.0,
        );
        assert!(!state.approvals.unread(), "a refusal is an answer: it says it couldn't read");
    }

    #[test]
    fn inbox_poll_debounces_events_backs_off_and_reports_only_changes() {
        use crate::app::Host;
        use crate::client::DemoClient;
        use std::sync::Arc;

        let host = Host::new("demo", "Demo", "demo://", true, Arc::new(DemoClient::new(false)));
        let mut state = State::new(vec![host], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..5 {
            state.tick(0.0);
        }
        let generation = state.host("demo").unwrap().generation;
        let inbox = |state: &mut State, now, result| {
            state.apply(Msg::Approvals { host: "demo".into(), generation, update: Update::Inbox(result) }, now)
        };
        state.set_window_visible(false);
        assert_eq!(state.approvals_wake(), Some(30.0));
        state.approval_inventory_changed("demo", 0.25);
        state.approval_inventory_changed("demo", 0.5);
        assert_eq!(state.approvals_wake(), Some(1.0));
        state.tick_approvals(0.75);
        assert!(state.jobs.drain().is_empty());
        state.tick_approvals(1.0);
        assert_eq!(state.jobs.drain().len(), 1);
        state.approval_inventory_changed("demo", 1.125);
        assert_eq!(state.approvals_wake(), None);
        assert!(!inbox(&mut state, 1.25, Ok(vec![])));
        assert_eq!(state.approvals_wake(), Some(1.625));
        state.tick_approvals(1.625);
        assert_eq!(state.jobs.drain().len(), 1);
        let error = || Err(ClientError::new("temporary failure"));
        assert!(inbox(&mut state, 2.0, error()));
        assert_eq!(state.approvals_wake(), Some(22.0));
        state.tick_approvals(22.0);
        assert_eq!(state.jobs.drain().len(), 1);
        assert!(!inbox(&mut state, 22.0, error()));
        assert_eq!(state.approvals_wake(), Some(62.0));
        state.set_window_visible(true);
        assert_eq!(state.approvals_wake(), Some(52.0));
        state.set_window_visible(false);

        state.approval_inventory_changed("demo", 23.0);
        assert_eq!(state.approvals.queues["demo"].failures, 0);
        assert_eq!(state.approvals_wake(), Some(23.5));
        state.tick_approvals(23.5);
        assert_eq!(state.jobs.drain().len(), 1);
        state.approval_inventory_changed("demo", 24.0);
        assert!(!inbox(&mut state, 24.25, error()));
        assert_eq!(state.approvals_wake(), Some(24.5));

        let pending = Item {
            key: Key { host: "demo".into(), kind: "apiAccess".into(), id: "pending".into() },
            data: json!({"id":"pending","sandboxId":"demo-ui"}),
        };
        state.tick_approvals(24.5);
        assert_eq!(state.jobs.drain().len(), 1);
        assert!(inbox(&mut state, 25.0, Ok(vec![pending.clone()])));
        assert_eq!(state.approvals.count_for_box("demo", "demo-ui"), 1);
        assert_eq!(state.approvals_wake(), Some(35.0));
        let revision = state.approvals.revision;
        state.tick_approvals(35.0);
        assert_eq!(state.jobs.drain().len(), 1);
        assert!(!inbox(&mut state, 35.0, Ok(vec![pending])));
        assert_eq!(state.approvals.revision, revision);
    }

    #[test]
    fn long_backoff_is_capped_only_for_the_focused_host() {
        let q = Queue { failures: 5, read_at: Some(10.0), ..Queue::default() };
        assert_eq!(q.wake(20.0, false, Presence::Focused, true), Some(40.0));
        assert_eq!(q.wake(20.0, false, Presence::Focused, false), Some(330.0));
        assert_eq!(q.wake(20.0, false, Presence::Hidden, true), Some(330.0));
    }

    use super::*;

    #[test]
    fn durations_distinguish_automatic_zero_and_the_grant_limit() {
        assert_eq!(seconds("automatic", false, Some(3600)).unwrap(), None);
        assert_eq!(seconds("0", false, None).unwrap(), Some(0));
        assert!(seconds("0", false, Some(3600)).is_err());
        assert!(seconds("3601", false, Some(3600)).is_err());
        assert!(seconds("0", true, None).is_err());
        assert!(seconds("2592001", true, None).is_err());
    }

    #[test]
    fn reconnect_closes_an_approval_with_an_answer_in_flight() {
        let mut state = State::new(vec![crate::hosts::demo()], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..5 {
            state.tick(0.0);
        }
        state.open_approvals();
        let key = state.approvals.rows().find(|item| item.key.id == "demo-request").unwrap().key.clone();
        state.review_approval(key.clone());
        state.tick(0.0);
        state.answer_approval(false);
        assert!(state.approvals.review.as_ref().unwrap().busy);
        state.connect(&key.host);
        for _ in 0..5 {
            state.tick(1.0);
        }
        assert!(state.approvals.open);
        assert!(state.approvals.review.is_none());
        assert!(state.approvals.interruption.unwrap().contains("could be confirmed"));
        assert!(state.approvals.count() > 0);
        assert!(!state.approvals.rows().any(|item| item.key == key));
    }

    #[test]
    fn demo_approval_records_a_receipt_and_keeps_other_requests() {
        let mut state = State::new(vec![crate::hosts::demo()], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..5 {
            state.tick(0.0);
        }
        assert_eq!(state.approvals.count(), 4);
        state.open_approvals();
        let key = state.approvals.rows().find(|item| item.key.id == "demo-request").unwrap().key.clone();
        state.review_approval(key);
        state.tick(0.0);
        let review = state.approvals.review.as_mut().unwrap();
        assert_eq!(review.secret_id, "demo-token");
        assert_eq!(review.payload().unwrap().1["secretId"], "demo-token");
        review.secret_id = "already-deleted".into();
        assert!(review.payload().is_err());
        review.secret_id.clear();
        assert!(review.selected_secret().is_none());
        assert!(review.payload().unwrap().1.get("secretId").is_none());
        review.secret_id = "demo-token".into();
        let trust = state.approvals.rows().find(|item| item.kind() == "trust").unwrap().clone();
        assert_eq!(Review::new(1, 0, trust).duration, "7200");
        assert_eq!(duration_label(90061), "1 day, 1 hour, 1 minute, 1 second");
        state.answer_approval(false);
        state.tick(0.0);
        assert_eq!(state.approvals.count(), 3);
        assert_eq!(state.approvals.review.as_ref().unwrap().receipt.as_deref(), Some("Request approved"));
    }
}
