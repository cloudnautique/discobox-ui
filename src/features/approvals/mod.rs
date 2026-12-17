//! Project approval queues, the captured review context for one request, and answering a request
//! from Home's card. The state is private: views read it through accessors and ask for changes
//! through `ApprovalsAction`; what a job brings back is an `ApprovalsMsg`.

use crate::activity::Activity;
use crate::app::{Msg, Presence};
use crate::client::{ClientError, Result};
use crate::cx::{Cx, Effect, View};
use crate::model::Sandbox;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

mod describe;
mod flow;
mod inline;
mod item;
mod queue;
mod review;
#[cfg(test)]
mod tests;

pub use describe::{RequestFacts, describe};
pub(crate) use describe::{WHO_LIMIT, clip};
pub use inline::{Answered, InlineAnswer};
pub use item::*;
use queue::Queue;
pub use review::*;

/// What a person can do to the approval queue (from the views).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/approvals.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ApprovalsAction {
    /// *All* beside Needs you: every pending request.
    Inbox {},
    /// *Review approvals* on a box: its pending requests.
    ReviewBox { host: String, id: String },
    /// *Allow once* (`deny` false) or *Deny* on Home's card, for a repository-scoped GitHub request.
    /// `shown` is what the card showed (`RequestFacts::shown`): the answer is made only if that is still
    /// what would be drawn for the request.
    AnswerInline { host: String, kind: String, id: String, deny: bool, shown: String },
}

/// What a job of this feature brings back, and the connection it was asked of.
pub struct ApprovalsMsg {
    pub(crate) host: String,
    pub(crate) generation: u64,
    pub(crate) update: Update,
}

impl ApprovalsMsg {
    /// The connection a read was asked of. An answer to a request, or a credential made for one,
    /// reports a change the server already made: those are for the feature to record first.
    pub fn asked_of(&self) -> Option<(&str, u64)> {
        match self.update {
            Update::Inbox(_) | Update::Context { .. } => Some((&self.host, self.generation)),
            Update::Answer { .. } | Update::NewSecret { .. } => None,
        }
    }
}

impl From<ApprovalsMsg> for Msg {
    fn from(m: ApprovalsMsg) -> Msg {
        Msg::Approvals(Box::new(m))
    }
}

pub enum Update {
    Inbox(Result<Vec<Item>>),
    Context { id: u64, result: Result<Value> },
    Answer { id: u64, key: Key, action: String, result: Result<Value> },
    NewSecret { id: u64, result: Result<Value> },
}

#[derive(Default)]
pub struct Approvals {
    queues: BTreeMap<String, Queue>,
    revision: u64,
    open: bool,
    selected: Option<Key>,
    review: Option<Review>,
    interruption: Option<&'static str>,
    box_scope: Option<(String, String)>,
    review_id: u64,
    /// A request being answered from Home's card, until the server replies.
    inline: Option<InlineAnswer>,
    /// The result of an inline answer, shown in the card's place for a moment.
    answered: Option<Answered>,
    /// Why the last inline answer didn't go through: *Open Review to choose a credential.*
    inline_error: Option<(Key, String)>,
    /// An inline answer whose connection changed while it was out: the server may have done it, and
    /// a late reply that says so is recorded (it is never dropped as stale).
    interrupted: Option<InlineAnswer>,
    /// The last request this window answered, and what the answer was (`receipt`): the Needs you
    /// page says so in its place instead of moving on by itself.
    last_answer: Option<(Key, &'static str)>,
}

impl Approvals {
    pub fn rows(&self) -> impl Iterator<Item = &Item> {
        self.queues.values().flat_map(|q| q.items().iter()).filter(|row| {
            self.box_scope.as_ref().is_none_or(|(host, box_id)| row.key.host == *host && row.sandbox() == box_id)
        })
    }

    /// Rewrites the queued requests, as a box could word them (tests).
    #[cfg(test)]
    pub(crate) fn items_mut_for_test(&mut self, mut change: impl FnMut(&mut Item)) {
        for queue in self.queues.values_mut() {
            queue.items.iter_mut().for_each(&mut change);
        }
    }

    /// Drops queued requests, as another surface answering them would (tests).
    /// A computer's reply refusing to list its requests (403), as `Update::Inbox` carries it.
    #[cfg(test)]
    pub(crate) fn refused_inbox_for_test() -> Update {
        Update::Inbox(Err(crate::client::ClientError::from_status(403, "forbidden")))
    }

    #[cfg(test)]
    pub(crate) fn retain_for_test(&mut self, mut keep: impl FnMut(&Item) -> bool) {
        for queue in self.queues.values_mut() {
            queue.items.retain(&mut keep);
            queue.index_items();
        }
    }

    pub fn count_for_box(&self, host: &str, box_id: &str) -> usize {
        self.queues.get(host).map_or(0, |q| q.count_for(box_id))
    }

    pub fn box_activity(&self, host: &str, box_: &Sandbox, reachable: bool, now: f64) -> Activity {
        Activity::of(box_, self.count_for_box(host, &box_.id), reachable, now)
    }

    pub(crate) fn host_items(&self, host: &str) -> impl Iterator<Item = &Item> {
        self.queues.get(host).into_iter().flat_map(|q| q.items())
    }

    pub fn count(&self) -> usize {
        self.queues.values().map(|q| q.items().len()).sum()
    }

    pub fn error(&self) -> Option<&str> {
        self.queues.values().find_map(|q| q.error())
    }

    /// Why computer `host`'s requests couldn't be read, when they couldn't.
    pub fn host_error(&self, host: &str) -> Option<&str> {
        self.queues.get(host).and_then(|q| q.error())
    }

    /// Some computer hasn't answered yet: *Nothing needs you* would be a guess until it does.
    pub fn unread(&self) -> bool {
        self.queues.values().any(|q| !q.read() && q.error().is_none())
    }

    /// Changes whenever the rows do.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The inbox sheet is open.
    pub fn open(&self) -> bool {
        self.open
    }

    pub fn selected(&self) -> &Option<Key> {
        &self.selected
    }

    pub fn review(&self) -> &Option<Review> {
        &self.review
    }

    /// Makes a change the person asked for in the review sheet; none if no sheet is open.
    pub fn edit(&mut self, edit: ReviewEdit) {
        if let Some(review) = &mut self.review {
            review.apply(edit);
        }
    }

    /// The text box `field` of the open sheet, for the text input that edits it in place.
    pub fn field(&mut self, field: Field) -> Option<&mut rune::TextEdit> {
        self.review.as_mut().map(|r| r.field(field))
    }

    /// The request the inbox has highlighted.
    pub fn select(&mut self, key: Key) {
        self.selected = Some(key);
    }

    /// Leaves the request being reviewed, back to the inbox.
    pub fn leave_review(&mut self) {
        self.review = None;
    }

    /// Why the review closed under the person: the connection changed.
    pub fn interruption(&self) -> Option<&'static str> {
        self.interruption
    }

    /// The box whose requests the inbox is limited to.
    pub fn box_scope(&self) -> &Option<(String, String)> {
        &self.box_scope
    }

    /// The request being answered from Home's card.
    pub fn inline(&self) -> &Option<InlineAnswer> {
        &self.inline
    }

    /// The last request this window answered, and its receipt: *Request approved*.
    pub fn last_answer(&self) -> Option<&(Key, &'static str)> {
        self.last_answer.as_ref()
    }

    /// The result of an inline answer, for a moment.
    pub fn answered(&self) -> &Option<Answered> {
        &self.answered
    }

    /// Why the last inline answer didn't go through, and for which request.
    pub fn inline_error(&self) -> &Option<(Key, String)> {
        &self.inline_error
    }

    /// The answered card goes once its time is up. Whether something changed.
    pub fn expire_answered(&mut self, wall: f64) -> bool {
        if self.answered.as_ref().is_some_and(|a| wall >= a.until) {
            self.answered = None;
            return true;
        }
        false
    }

    /// An inline answer the card no longer matches: nothing is answered, and the card says so.
    pub fn refuse_inline(&mut self, key: Key) {
        self.inline_error = Some((key, "The request changed. Open Review.".into()));
        self.revision = self.revision.wrapping_add(1);
    }

    /// What a person asked for. `facts` is what the card showed for the request an inline answer
    /// is about (see `Review::shown`).
    pub fn act(&mut self, cx: &mut Cx, action: ApprovalsAction, facts: Option<RequestFacts>) {
        match action {
            ApprovalsAction::Inbox {} => self.open_inbox(cx),
            ApprovalsAction::ReviewBox { host, id } => self.open_box_inbox(cx, host, id),
            ApprovalsAction::AnswerInline { host, kind, id, deny, .. } => {
                self.answer_inline(cx, Key { host, kind, id }, deny, facts)
            }
        }
    }

    /// What a job brought back. Whether the rows on screen changed.
    pub fn update(&mut self, cx: &mut Cx, message: ApprovalsMsg) -> bool {
        self.apply(cx, message.host, message.generation, message.update)
    }
}

#[cfg(test)]
impl Approvals {
    pub(crate) fn bump_revision(&mut self) {
        self.revision += 1;
    }

    /// A review the tests drive.
    pub(crate) fn put_review(&mut self, review: Option<Review>) {
        self.review = review;
    }
}
