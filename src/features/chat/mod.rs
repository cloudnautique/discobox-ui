//! A manager's chat (Act 6, SPEC §3): its conversation read from hooks, never the screen, and
//! kept in memory only (never stored on this computer).
//!
//! The open manager is read often: every 2 s while it works, every 15 s otherwise. Others that are
//! running are read every 15 s, for their sidebar line. A stopped manager is read once, and
//! reading never starts it. The first read is the newest page; then the open manager walks
//! `/wait` from there, which gives each second's records in their true order, and the others read
//! pages from their newest second. Repeats are dropped by id. A refused read waits five minutes.

pub mod fold;
pub mod send;
pub mod thread;

use crate::api::conversation::HookRecord;
use crate::app::{BoxRef, Msg};
use crate::client::ClientError;
use crate::cx::Cx;
use crate::data::channel::{self, Delivery, Followed, ManagerChannel};
use crate::data::poll::backoff;
use crate::data::{Every, Poll, Presence, REFUSED_SECONDS};
use crate::jobs::Scoped;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use thread::{IDLE, Rec, Turn};

pub use fold::{Item, ReportMark, TaskMark, UpdateRow};
pub use send::{About, Composer, Notice, Outbox, Outgoing, SendState};

/// The open manager while it works, and otherwise.
const OPEN_WORKING: Every = Every { focused: Some(2.0), visible: Some(2.0), hidden: Some(15.0) };
const OPEN: Every = Every { focused: Some(15.0), visible: Some(15.0), hidden: Some(60.0) };
/// Other running managers, for the sidebar.
const OTHERS: Every = Every { focused: Some(15.0), visible: Some(15.0), hidden: Some(60.0) };

/// How many update rows an opened fold shows at first, and adds on *Show N earlier*.
pub const UPDATES_SHOWN: usize = 5;

/// The agents whose conversation the chat can read from hooks: Claude Code and Codex. Any other
/// manager opens on its terminal.
pub fn readable(b: &crate::model::Sandbox) -> bool {
    use crate::features::harness::AgentKind;
    let id = b.config.harness_config_id.clone().unwrap_or_default();
    let name = b.harness_name().unwrap_or_default();
    matches!(AgentKind::named(&id, &name), AgentKind::Claude | AgentKind::Codex)
}

/// Which manager to read, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub key: BoxRef,
    /// It is the chat on screen.
    pub open: bool,
    /// Its box is running: a stopped one is read once, and never walked.
    pub running: bool,
}

/// What a read asked for.
#[derive(Clone, Debug)]
pub enum Ask {
    Newest,
    Older { until: String },
    Since { second: String },
    Follow { from: String },
}

pub enum Got {
    Page(Vec<HookRecord>),
    Walk(Followed),
}

pub struct Reply {
    target: BoxRef,
    ask: Ask,
    result: Result<Got, ClientError>,
}

pub enum ChatMsg {
    Read(Scoped<Reply>),
    Sent(Scoped<send::SendReply>),
    Stopped(Scoped<send::StopReply>),
}

impl ChatMsg {
    /// The connection a read, send or stop was asked of.
    pub fn asked_of(&self) -> Option<(&str, u64)> {
        match self {
            ChatMsg::Read(s) => Some((&s.scope.host, s.scope.generation)),
            ChatMsg::Sent(s) => Some((&s.scope.host, s.scope.generation)),
            ChatMsg::Stopped(s) => Some((&s.scope.host, s.scope.generation)),
        }
    }
}

/// One manager's conversation, as read so far.
#[derive(Default)]
pub struct Conversation {
    poll: Poll,
    recs: Vec<Rec>,
    ids: HashSet<String>,
    turns: Vec<Turn>,
    /// Where the next walk starts.
    cursor: Option<String>,
    /// The first read has landed.
    loaded: bool,
    /// There may be more above what was read.
    older: bool,
    reading_older: bool,
    /// Why the last read failed, when it did.
    error: Option<String>,
    /// Bumped whenever what is shown changes.
    revision: u64,
    /// The tool runs and update folds that are open, by key.
    open: BTreeSet<String>,
    /// How many rows an open fold shows, by key, past the first five.
    shown: BTreeMap<String, usize>,
    /// The tool run or fold the person last opened or showed more of: the chat stops following
    /// its newest line before that would push it out of sight.
    opened: Option<String>,
    /// The person read this conversation since it was last reset: answers carry it.
    epoch: u64,
}

impl Conversation {
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn older(&self) -> bool {
        self.older
    }

    pub fn reading_older(&self) -> bool {
        self.reading_older
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The server refused this sign-in the conversation.
    pub fn refused(&self) -> bool {
        self.poll.refused()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The tool run or fold the person last opened, while it is open.
    pub fn opened(&self) -> Option<&str> {
        self.opened.as_deref().filter(|k| self.open.contains(*k))
    }

    pub fn turns(&self) -> &[Turn] {
        &self.turns
    }

    pub fn is_open(&self, key: &str) -> bool {
        self.open.contains(key)
    }

    /// How many of a fold's rows show.
    pub fn shown(&self, key: &str) -> usize {
        UPDATES_SHOWN + self.shown.get(key).copied().unwrap_or(0)
    }

    pub fn working(&self) -> bool {
        fold::working(&self.turns)
    }

    /// The newest second read, as the server wrote it.
    fn newest(&self) -> Option<String> {
        self.recs.iter().filter(|r| r.event != IDLE).max_by_key(|r| r.second).map(|r| stamp(r.second))
    }

    fn oldest(&self) -> Option<String> {
        self.recs.iter().filter(|r| r.event != IDLE).min_by_key(|r| r.second).map(|r| stamp(r.second))
    }

    /// Takes in what a read found. Records already held are dropped by id, except that a walk
    /// says where one came in the true order. Returns how many were new.
    fn merge(&mut self, records: Vec<(HookRecord, Option<String>)>, seq: &mut u64) -> usize {
        let mut new = 0;
        for (record, at) in records {
            let Some(second) = seconds(&record.created_at) else { continue };
            let nanos = at.as_deref().and_then(instant).filter(|(s, _)| *s == second).map(|(_, n)| n);
            if self.ids.contains(&record.id) {
                if let Some(nanos) = nanos
                    && let Some(held) = self.recs.iter_mut().find(|r| r.id == record.id)
                {
                    held.nanos = Some(nanos);
                }
                continue;
            }
            *seq += 1;
            self.ids.insert(record.id.clone());
            let event = record.canonical_event.clone().unwrap_or(record.event.clone());
            self.recs.push(Rec { id: record.id, event, second, nanos, seq: *seq, payload: record.payload });
            new += 1;
        }
        new
    }

    fn settle(&mut self) {
        thread::order(&mut self.recs);
        self.turns = thread::turns(&self.recs);
        self.revision += 1;
    }
}

/// Whole seconds from an RFC 3339 time.
fn seconds(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text).ok().map(|t| t.timestamp())
}

/// Seconds and nanoseconds from a `resumeAfter`.
fn instant(text: &str) -> Option<(i64, u32)> {
    let at = chrono::DateTime::parse_from_rfc3339(text).ok()?;
    Some((at.timestamp(), at.timestamp_subsec_nanos()))
}

/// A second as the server writes `createdAt`.
fn stamp(second: i64) -> String {
    chrono::DateTime::from_timestamp(second, 0)
        .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

#[derive(Default)]
pub struct Chat {
    by_box: BTreeMap<(String, String), Conversation>,
    /// Each manager's messages on their way and its draft: kept across connections, until the
    /// app quits.
    outboxes: BTreeMap<(String, String), Outbox>,
    /// The order records arrived in, across conversations.
    seq: u64,
    /// The last message id given.
    sends: u64,
}

fn key(target: &BoxRef) -> (String, String) {
    (target.host.clone(), target.id.clone())
}

impl Chat {
    pub fn conversation(&self, target: &BoxRef) -> Option<&Conversation> {
        self.by_box.get(&key(target))
    }

    pub fn outbox(&self, target: &BoxRef) -> Option<&Outbox> {
        self.outboxes.get(&key(target))
    }

    pub fn outbox_mut(&mut self, target: &BoxRef) -> &mut Outbox {
        self.outboxes.entry(key(target)).or_default()
    }

    /// Sends what is in `target`'s message box, about the task open beside it unless its chip
    /// was closed. The caller has checked the manager can take a message now.
    pub fn send(&mut self, cx: &mut Cx, target: &BoxRef, open: Option<About>, working: bool, second: i64) {
        let outbox = self.outboxes.entry(key(target)).or_default();
        let text = outbox.draft.text.trim_end().to_owned();
        if text.trim().is_empty() {
            return;
        }
        let about = outbox.about(open);
        self.sends += 1;
        let id = self.sends;
        let generation = cx.host(&target.host).map_or(0, |h| h.generation());
        let wire = outbox.push(id, text, about, second, working, generation);
        outbox.draft.replace_text("");
        self.deliver(cx, target, id, wire, generation);
    }

    /// *Send again*: the person's choice, for a message that may not have arrived.
    pub fn send_again(&mut self, cx: &mut Cx, target: &BoxRef, id: u64, working: bool) {
        let generation = cx.host(&target.host).map_or(0, |h| h.generation());
        let Some(wire) = self.outboxes.get_mut(&key(target)).and_then(|o| o.again(id, working, generation)) else {
            return;
        };
        self.deliver(cx, target, id, wire, generation);
    }

    fn deliver(&mut self, cx: &mut Cx, target: &BoxRef, id: u64, wire: String, generation: u64) {
        let Some((api, scope)) = cx.api(&target.host) else {
            // No connection: nothing was sent.
            let detail = Delivery::Unchecked("Not connected".into());
            self.outbox_mut(target).delivered(id, generation, detail);
            return;
        };
        let chat = ManagerChannel::new(api, target.id.clone());
        let target = target.clone();
        cx.spawn_scoped(
            scope,
            id,
            move || send::SendReply { delivery: chat.send(&wire), target, id },
            |s| Msg::Chat(Box::new(ChatMsg::Sent(s))),
        );
    }

    /// *Stop*: Escape, once. The turn closes when the program goes idle.
    pub fn stop(&mut self, cx: &mut Cx, target: &BoxRef) {
        let outbox = self.outboxes.entry(key(target)).or_default();
        if outbox.stopping {
            return;
        }
        let Some((api, scope)) = cx.api(&target.host) else { return };
        outbox.stopping = true;
        outbox.revision += 1;
        let chat = ManagerChannel::new(api, target.id.clone());
        let target = target.clone();
        cx.spawn_scoped(
            scope,
            0,
            move || send::StopReply { typed: chat.stop().is_ok(), target },
            |s| Msg::Chat(Box::new(ChatMsg::Stopped(s))),
        );
    }

    /// Reads the managers on screen and those the sidebar lines need, when each is due. `off`
    /// is Manual refresh or a pause: only the open chat is read then.
    pub fn tick(&mut self, cx: &mut Cx, targets: &[Target], presence: Presence, off: bool, now: f64) {
        // What was in flight on a connection since replaced is no longer known.
        for ((host, _), outbox) in self.outboxes.iter_mut() {
            if let Some(generation) = cx.host(host).map(|h| h.generation()) {
                outbox.retire(generation);
            }
        }
        for target in targets {
            if !target.open && off {
                continue;
            }
            self.tick_one(cx, target, presence, now);
        }
    }

    fn tick_one(&mut self, cx: &mut Cx, target: &Target, presence: Presence, now: f64) {
        let Some(generation) = cx.host(&target.key.host).map(|h| h.generation()) else { return };
        let conversation = self.by_box.entry(key(&target.key)).or_default();
        // A new connection starts over: what was in flight belongs to the old one.
        if !conversation.poll.is_for(generation) {
            let epoch = conversation.epoch + 1;
            *conversation = Conversation { poll: Poll::new(generation, 0.0), epoch, ..Conversation::default() };
        }
        if !conversation.poll.due(now) {
            return;
        }
        // A stopped manager is read once; reading never starts it.
        if conversation.loaded && !target.running {
            conversation.poll.schedule(f64::INFINITY);
            return;
        }
        let ask = match (conversation.loaded, conversation.cursor.clone(), conversation.newest()) {
            (false, _, _) | (true, _, None) => Ask::Newest,
            (true, Some(from), _) if target.open => Ask::Follow { from },
            (true, None, Some(newest)) if target.open => match channel::before_second(&newest) {
                Some(from) => Ask::Follow { from },
                None => Ask::Since { second: newest },
            },
            (true, _, Some(second)) => Ask::Since { second },
        };
        let every = match (target.open, conversation.working()) {
            (true, true) => OPEN_WORKING,
            (true, false) => OPEN,
            (false, _) => OTHERS,
        };
        let interval = every.at(presence, false).unwrap_or(f64::INFINITY);
        self.read(cx, &target.key, ask, interval, now);
    }

    fn read(&mut self, cx: &mut Cx, target: &BoxRef, ask: Ask, interval: f64, now: f64) {
        let Some((api, scope)) = cx.api(&target.host) else { return };
        let Some(conversation) = self.by_box.get_mut(&key(target)) else { return };
        if matches!(ask, Ask::Older { .. }) {
            conversation.reading_older = true;
        } else {
            conversation.poll.start();
            conversation.poll.schedule(now + interval);
        }
        let epoch = conversation.epoch;
        let target = target.clone();
        let chat = ManagerChannel::new(api, target.id.clone());
        cx.spawn_scoped(
            scope,
            epoch,
            move || {
                let result = match &ask {
                    Ask::Newest => chat.newest(channel::PAGE).map(Got::Page),
                    Ask::Older { until } => chat.older(until, channel::PAGE).map(Got::Page),
                    Ask::Since { second } => chat.since(second).map(Got::Page),
                    Ask::Follow { from } => chat.follow(from).map(Got::Walk),
                };
                Reply { target, ask, result: result.map_err(ClientError::from) }
            },
            |s| Msg::Chat(Box::new(ChatMsg::Read(s))),
        );
    }

    /// *Load earlier messages*: the page before the oldest read.
    pub fn read_older(&mut self, cx: &mut Cx, target: &BoxRef, now: f64) {
        let Some(conversation) = self.by_box.get(&key(target)) else { return };
        if !conversation.older || conversation.reading_older {
            return;
        }
        let Some(until) = conversation.oldest() else { return };
        self.read(cx, target, Ask::Older { until }, 0.0, now);
    }

    /// When the next of `targets` is due.
    pub fn wake(&self, targets: &[Target], off: bool) -> Option<f64> {
        targets
            .iter()
            .filter(|t| t.open || !off)
            .filter_map(|t| self.conversation(&t.key).map_or(Some(0.0), |c| c.poll.wake()))
            .reduce(f64::min)
    }

    /// Opens or closes a tool run or a fold, by the key it was drawn with.
    pub fn toggle(&mut self, target: &BoxRef, item: &str) {
        let Some(c) = self.by_box.get_mut(&key(target)) else { return };
        if c.open.remove(item) {
            if c.opened.as_deref() == Some(item) {
                c.opened = None;
            }
        } else {
            c.open.insert(item.to_owned());
            c.opened = Some(item.to_owned());
        }
        c.revision += 1;
    }

    /// *Show N earlier* in an open fold.
    pub fn show_earlier(&mut self, target: &BoxRef, item: &str) {
        let Some(c) = self.by_box.get_mut(&key(target)) else { return };
        *c.shown.entry(item.to_owned()).or_default() += UPDATES_SHOWN;
        c.opened = Some(item.to_owned());
        c.revision += 1;
    }

    pub fn update(&mut self, cx: &mut Cx, msg: ChatMsg) {
        let answer = match msg {
            ChatMsg::Read(answer) => answer,
            ChatMsg::Sent(answer) => {
                let send::SendReply { target, id, delivery } = answer.value;
                let confirmed = matches!(delivery, Delivery::Confirmed { .. });
                self.outbox_mut(&target).delivered(id, answer.scope.generation, delivery);
                // Its prompt is there: read it, and what answers it, soon.
                if confirmed && let Some(c) = self.by_box.get_mut(&key(&target)) {
                    c.poll.soon();
                }
                return;
            }
            ChatMsg::Stopped(answer) => {
                // It stays stopping until the turn closes, unless Escape never reached it.
                if !answer.value.typed {
                    let outbox = self.outbox_mut(&answer.value.target);
                    outbox.stopping = false;
                    outbox.revision += 1;
                }
                if let Some(c) = self.by_box.get_mut(&key(&answer.value.target)) {
                    c.poll.soon();
                }
                return;
            }
        };
        let Some(c) = self.by_box.get_mut(&key(&answer.value.target)) else { return };
        // An answer for a conversation since started over (a new connection) is not this one's.
        if answer.attempt != c.epoch || !c.poll.is_for(answer.scope.generation) {
            return;
        }
        let Reply { ask, result, .. } = answer.value;
        if let Ask::Older { .. } = ask {
            c.reading_older = false;
        } else {
            c.poll.finish(cx.now, &result);
            let wait = match &result {
                Err(_) if c.poll.refused() => REFUSED_SECONDS,
                Err(_) => backoff(c.poll.failures()),
                Ok(_) => c.poll.next() - cx.now,
            };
            c.poll.schedule(cx.now + wait.max(0.0));
        }
        let got = match result {
            Ok(got) => got,
            Err(error) => {
                c.error = Some(error.message);
                c.revision += 1;
                return;
            }
        };
        c.error = None;
        let first = !c.loaded;
        c.loaded = true;
        let new = match got {
            Got::Page(records) => {
                let full = records.len() as u32 >= channel::PAGE;
                let new = c.merge(records.into_iter().map(|r| (r, None)).collect(), &mut self.seq);
                match ask {
                    Ask::Newest if first => c.older = full,
                    Ask::Older { .. } => c.older = full && new > 0,
                    _ => {}
                }
                // Pages that keep coming full while following mean the follow fell behind.
                if matches!(ask, Ask::Since { .. }) && full {
                    c.poll.soon();
                }
                new
            }
            Got::Walk(walk) => {
                let mut new = c.merge(walk.records.into_iter().map(|(r, at)| (r, Some(at))).collect(), &mut self.seq);
                for (state, at) in walk.states.into_iter().filter(|(s, _)| s == "idle") {
                    let Some((second, nanos)) = instant(&at) else { continue };
                    let id = format!("idle-{at}");
                    if c.ids.insert(id.clone()) {
                        self.seq += 1;
                        let payload = serde_json::json!({ "state": state });
                        c.recs.push(Rec { id, event: IDLE.into(), second, nanos: Some(nanos), seq: self.seq, payload });
                        new += 1;
                    }
                }
                c.cursor = Some(walk.cursor);
                if walk.more {
                    c.poll.soon();
                }
                new
            }
        };
        if new > 0 || first {
            c.settle();
            if let Some(outbox) = self.outboxes.get_mut(&key(&answer.value.target)) {
                outbox.reconcile(&c.turns);
                if outbox.stopping && !c.working() {
                    outbox.stopping = false;
                    outbox.revision += 1;
                }
            }
        }
    }

    /// A conversation as if read, for scenes: these records, oldest first, and nothing more to read.
    pub fn show_for_scene(&mut self, target: &BoxRef, generation: u64, records: Vec<HookRecord>) {
        let mut c =
            Conversation { poll: Poll::new(generation, f64::INFINITY), loaded: true, ..Conversation::default() };
        c.merge(records.into_iter().map(|r| (r, None)).collect(), &mut self.seq);
        c.settle();
        self.by_box.insert(key(target), c);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod send_tests;
