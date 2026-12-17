use super::queue::Queue;
use super::*;
use crate::api::{Api, Subject};

/// What a review says when its request was listed again under its id with another shape.
pub const REQUEST_CHANGED: &str = "The request changed. Reload to review it again.";

impl Approvals {
    /// When the next read of any computer's requests is due.
    pub(crate) fn wake(&self, v: &View) -> Option<f64> {
        let active = v.active_host().map(|h| h.id());
        self.queues
            .iter()
            .filter_map(|(id, q)| q.wake(v.now, v.prefs.discobox_refresh_policy.manual, v.presence, active == Some(id)))
            .reduce(f64::min)
    }

    /// Leaves the request being reviewed (*Later*). An answer already sent is not undone: its
    /// reply is still recorded.
    pub fn close(&mut self) {
        self.review = None;
        // An inline answer lives in its review: with the review gone it has nothing to wait for.
        self.inline = None;
        self.interruption = None;
    }

    pub fn refresh(&mut self, cx: &mut Cx) {
        for q in self.queues.values_mut() {
            q.requested = true;
        }
        let now = cx.now;
        self.tick(cx, now);
    }

    /// An inventory change on `host` is a reason to read its requests soon.
    pub(crate) fn inventory_changed(&mut self, manual: bool, host: &str, now: f64) {
        if !manual && let Some(queue) = self.queues.get_mut(host) {
            queue.poll.forgive();
            queue.event_at = Some(now + 0.5);
        }
    }

    pub fn tick(&mut self, cx: &mut Cx, now: f64) -> bool {
        let v = cx.view();
        let manual = v.prefs.discobox_refresh_policy.manual;
        let presence = v.presence;
        let active = v.active_host().map(|h| h.id().to_owned());
        let mut changed = false;
        self.queues.retain(|id, q| {
            let keep =
                v.hosts.iter().any(|h| h.id() == *id && h.connection().is_connected() && q.poll.is_for(h.generation()));
            changed |= !keep && (!q.items.is_empty() || q.error.is_some());
            keep
        });
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        let mut reads = Vec::new();
        for host in v.hosts.iter().filter(|h| h.connection().is_connected()) {
            let Some(api) = host.api() else { continue };
            let q = self.queues.entry(host.id().to_owned()).or_insert_with(|| Queue {
                requested: true,
                poll: crate::data::Poll::new(host.generation(), now),
                ..Queue::default()
            });
            if q.wake(now, manual, presence, active.as_deref() == Some(host.id())).is_none_or(|at| at > now) {
                continue;
            }
            q.poll.start();
            q.requested = false;
            q.event_at = None;
            reads.push((api, host.id().to_owned(), host.generation()));
        }
        for (api, id, generation) in reads {
            cx.spawn(move || {
                let result = api.approvals().inbox().map_err(ClientError::from).map(|rows| {
                    rows.into_iter()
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
                ApprovalsMsg { host: id, generation, update: Update::Inbox(result) }.into()
            });
        }
        changed
    }

    /// A computer's connection changed: what was open on it can't be trusted to have gone through.
    pub(crate) fn close_interrupted(&mut self, host: &str) {
        self.queues.remove(host);
        // An inline answer on that computer ends here: its reply will be dropped as the stale one
        // it is, so waiting for it would leave every later inline answer refused.
        if let Some(inline) = self.inline.take_if(|inline| inline.key.host == host) {
            let sent = self.review.as_ref().is_some_and(|review| review.busy);
            let message = if sent {
                "The connection changed before the answer could be confirmed. Check Needs you before trying again."
            } else {
                "The connection changed. Open Review."
            };
            self.inline_error = Some((inline.key.clone(), message.into()));
            self.interrupted = sent.then_some(inline);
        }
        if let Some(review) = self.review.take_if(|review| review.item.key.host == host) {
            let message = if review.busy {
                "The connection changed before the approval action could be confirmed. Check Needs you before trying again."
            } else {
                "The connection changed. Select the request on Needs you to review it again."
            };
            self.interruption = Some(message);
        }
    }

    pub fn review_request(&mut self, cx: &mut Cx, key: Key) {
        let Some(item) = self.rows().find(|row| row.key == key).cloned() else { return };
        let Some(generation) = cx.host(&key.host).map(|h| h.generation()) else { return };
        self.interruption = None;
        self.review_id = self.review_id.wrapping_add(1);
        self.review = Some(Review::new(self.review_id, generation, item));
        self.reload(cx);
    }

    pub fn reload(&mut self, cx: &mut Cx) {
        let Some(review) = self.review.as_ref() else { return };
        // A request that changed under its id is reviewed again from the start, as it is now.
        if review.changed && !review.busy {
            let key = review.item.key.clone();
            self.review_request(cx, key);
            return;
        }
        if !review.item.supported() || review.item.kind() != "credential" || review.item.refresh() || review.busy {
            return;
        }
        let (scoped, subject) = (review.item.scoped(), subject(&review.item.key));
        self.job(
            cx,
            true,
            move |api| {
                let mut context = api.approvals().context(scoped, &subject)?;
                // The logins the server refused or couldn't refresh, so the review never calls one
                // of them working or chooses it (S1). Kept beside the context, outside its
                // fingerprint; a computer that can't say has refused none the review can tell.
                if let Ok(rejections) = api.secrets().rejections() {
                    context["rejections"] = Value::Array(rejections);
                }
                Ok(context)
            },
            |id, result| Update::Context { id, result },
        );
    }

    /// Reads the review's context again after a login was connected from it, choosing that login
    /// (`secret`, the id it was saved as) if it fits. A request that changed meanwhile is left
    /// saying so: it is reviewed again only when the person asks.
    pub fn reload_preferring(&mut self, cx: &mut Cx, secret: Option<String>) {
        let Some(review) = self.review.as_mut() else { return };
        if review.changed || review.resolved || review.busy {
            return;
        }
        review.prefer = secret;
        self.reload(cx);
    }

    pub fn answer(&mut self, cx: &mut Cx, deny: bool) {
        let Some(review) = self.review.as_mut() else { return };
        if review.busy || review.loading || review.resolved || !review.item.supported() {
            return;
        }
        if review.changed && !deny {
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
        let subject = subject(&key);
        // A credential request is read again at the answer, Deny as well as Allow, and must still
        // be what this review showed (cx3:t3, t4; cx4:t1). Allowing a delegating or `use` request
        // is held to its context fingerprint instead; denying one has no context to compare, so it
        // carries the reviewed shape like any other.
        let shown = crate::client::approval_contract::carries_shown(review.item.kind(), action, &review.item.data)
            .then(|| request_shape(&review.item.data));
        self.job(
            cx,
            false,
            move |api| api.approvals().answer(&subject, action, payload, shown),
            move |id, result| Update::Answer { id, key, action: action.into(), result },
        );
    }

    pub fn create_secret(&mut self, cx: &mut Cx) {
        let Some(review) = self.review.as_mut() else { return };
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
        let subject = subject(&review.item.key);
        self.job(
            cx,
            false,
            move |api| api.approvals().create_secret(&subject, payload, value),
            |id, result| Update::NewSecret { id, result },
        );
    }

    /// The reply to an inline answer that was out when its connection changed says the server took
    /// it: the card shows what happened, and the request leaves any queue that still lists it.
    fn record_late_answer(&mut self, host: &str, key: &Key, action: &str) -> bool {
        let mut changed = false;
        self.last_answer = Some((key.clone(), receipt(action)));
        if let Some(q) = self.queues.get_mut(host) {
            let before = q.items.len();
            q.items.retain(|item| item.key != *key);
            if before != q.items.len() {
                q.index_items();
                self.revision = self.revision.wrapping_add(1);
                changed = true;
            }
        }
        if let Some(inline) = self.interrupted.take_if(|inline| inline.key == *key) {
            self.inline_error = self.inline_error.take().filter(|(k, _)| k != key);
            self.answered = Some(Answered {
                title: inline.title,
                result: if action == "deny" { "Denied" } else { "Allowed once" }.into(),
                until: crate::activity::now() + inline::ANSWERED_FOR,
            });
            changed = true;
        }
        changed
    }

    fn job(
        &mut self,
        cx: &mut Cx,
        loading: bool,
        call: impl FnOnce(Api) -> crate::api::Result<Value> + Send + 'static,
        answer: impl FnOnce(u64, Result<Value>) -> Update + Send + 'static,
    ) {
        let Some(review) = self.review.as_ref() else { return };
        let key = &review.item.key;
        let Some(h) =
            cx.host(&key.host).filter(|h| h.generation() == review.generation && h.connection().is_connected())
        else {
            return;
        };
        let Some(api) = h.api() else { return };
        let (host, generation, id) = (h.id().to_owned(), h.generation(), review.id);
        let review = self.review.as_mut().unwrap();
        review.error = None;
        review.loading = loading;
        review.busy = !loading;
        cx.spawn(move || {
            let result = call(api).map_err(ClientError::from);
            ApprovalsMsg { host, generation, update: answer(id, result) }.into()
        });
    }

    pub(super) fn apply(&mut self, cx: &mut Cx, host: String, generation: u64, update: Update) -> bool {
        let now = cx.now;
        self.apply_at(cx, host, generation, update, now)
    }

    pub fn apply_at(&mut self, cx: &mut Cx, host: String, generation: u64, update: Update, now: f64) -> bool {
        if !cx.host(&host).is_some_and(|h| h.generation() == generation && h.connection().is_connected()) {
            // An answer the server already took is recorded, whichever connection brings the news.
            if let Update::Answer { key, action, result: Ok(_), .. } = &update {
                return self.record_late_answer(&host, key, action);
            }
            return false;
        }
        match update {
            Update::Inbox(result) => {
                let Some(q) = self.queues.get_mut(&host) else { return false };
                q.poll.landed(now, &result);
                // An inbox reply already in flight could still contain an answered request.
                if std::mem::take(&mut q.answered_during_read) {
                    return false;
                }
                q.poll.judge(&result);
                let old_error = q.error.take();
                let mut review_changed = false;
                let items_changed = match result {
                    Ok(items) => {
                        if let Some(review) = self.review.as_mut().filter(|r| r.item.key.host == host)
                            && !review.busy
                            && !review.resolved
                            && !items.iter().any(|item| item.key == review.item.key)
                        {
                            review.resolved = true;
                            review_changed = true;
                        }
                        // The same id listed with another request: the review shows the old one.
                        if let Some(review) = self.review.as_mut().filter(|r| r.item.key.host == host)
                            && !review.busy
                            && !review.resolved
                            && !review.changed
                            && items
                                .iter()
                                .find(|item| item.key == review.item.key)
                                .is_some_and(|item| item.review_shape() != review.item.review_shape())
                        {
                            review.changed = true;
                            review.error = Some(REQUEST_CHANGED.into());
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
                        q.error = Some(error.message);
                        matches!(error.http_status, Some(401 | 403 | 404 | 405))
                            && !std::mem::take(&mut q.items).is_empty()
                    }
                };
                let changed = items_changed || review_changed || old_error != q.error;
                if items_changed {
                    q.index_items();
                    self.revision = self.revision.wrapping_add(1);
                }
                // Even an empty, unchanged queue confirms whether box notifications can
                // fall back to the agent's reported approval state.
                cx.emit(Effect::ApprovalNotices { host, now });
                return changed;
            }
            Update::Context { id, result } => {
                let Some(review) = self.review.as_mut().filter(|r| r.id == id) else { return false };
                review.loading = false;
                match result {
                    Ok(context) => {
                        let prefer = review.prefer.take();
                        let mut moved = false;
                        if review.item.scoped() && context["request"]["id"] == review.item.key.id {
                            let read = Item { key: review.item.key.clone(), data: context["request"].clone() };
                            // The request read again isn't the one this review showed: nothing
                            // is chosen for it, and it is reviewed again only when asked (G6).
                            moved = read.review_shape() != review.item.review_shape();
                            if moved {
                                review.changed = true;
                                // Allow once from Home says it its own way (`continue_inline`).
                                if !review.auto {
                                    review.error = Some(REQUEST_CHANGED.into());
                                }
                            } else {
                                review.item.data = read.data;
                            }
                        }
                        if !moved {
                            let initial_load = review.context.is_null();
                            review.context = context;
                            // A login connected from this review is chosen only if it may be
                            // chosen unasked, as one the review found itself would be; nothing is
                            // approved.
                            if let Some(id) = prefer
                                .as_deref()
                                .and_then(|id| review.preferred_secret(id))
                                .filter(|s| review.fits_unasked(s))
                                .and_then(|s| s["id"].as_str())
                            {
                                review.secret_id = id.to_string();
                                review.creating = false;
                                review.list_open = false;
                            }
                            if initial_load
                                && review.secret_id.is_empty()
                                && let Some(id) = review.matching_secret(cx.prefs()).and_then(|s| s["id"].as_str())
                            {
                                review.secret_id = id.to_string();
                                review.list_open = false;
                            }
                        }
                    }
                    Err(error) => review.error = Some(error.message),
                }
                self.continue_inline(cx);
                self.settle_inline(false);
            }
            Update::Answer { id, key, action, result } => {
                if result.is_ok() {
                    self.last_answer = Some((key.clone(), receipt(&action)));
                }
                if result.is_ok()
                    && let Some(q) = self.queues.get_mut(&host)
                {
                    let before = q.items.len();
                    q.items.retain(|item| item.key != key);
                    if before != q.items.len() {
                        q.index_items();
                        self.revision = self.revision.wrapping_add(1);
                    }
                    q.answered_during_read = q.poll.reading();
                    q.requested = true;
                    cx.emit(Effect::ApprovalNotices { host: host.clone(), now });
                }
                if let Some(review) = self.review.as_mut().filter(|r| r.id == id) {
                    review.busy = false;
                    match result {
                        Ok(_) => {
                            review.resolved = true;
                            review.token.replace_text("");
                            review.receipt = Some(receipt(&action).into());
                        }
                        Err(error) => review.error = Some(error.message),
                    }
                }
                self.settle_inline(true);
            }
            Update::NewSecret { id, result } => {
                let Some(review) = self.review.as_mut().filter(|r| r.id == id) else { return false };
                review.busy = false;
                match result {
                    Ok(created) => {
                        review.creating = false;
                        review.secret_id = string(&created, "id", "").into();
                        review.token.replace_text("");
                        self.reload(cx);
                    }
                    Err(error) => review.error = Some(error.message),
                }
            }
        }
        true
    }
}

/// What an answer did, in the words the Needs you page says after it.
fn receipt(action: &str) -> &'static str {
    match action {
        "deny" => "Request denied",
        "refresh" => "Credential updated",
        _ => "Request approved",
    }
}

fn subject(key: &Key) -> Subject {
    Subject { id: key.id.clone(), kind: key.kind.clone() }
}
