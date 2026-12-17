//! Sending to a manager (Act 6 slice 8, SPEC §3 "Sending", board 23): your messages on their way,
//! the draft, and *Stop*.
//!
//! A message shows at once as *Sending…*, and is sent once: the channel checks the terminal for
//! text someone left at its prompt, types the message and Enter in one call, and waits 15 s for
//! its prompt. Nothing here sends again by itself: *Send again* is the person's. A new connection
//! retires what was in flight on the old one as *Not confirmed*, and a matching prompt read later
//! still turns one into sent.

use super::thread::{Kind, Turn};
use crate::app::BoxRef;
use crate::data::channel::{self, Delivery};
use rune::TextEdit;

/// What became of one of your messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SendState {
    Sending,
    Sent,
    /// It may have arrived: its prompt didn't come in 15 s, or the connection dropped.
    Unconfirmed,
    /// Its terminal had ended (409): the box is starting, and the text was not delivered.
    Starting,
    /// Not sent: its terminal couldn't be checked, or there was no connection.
    NotSent,
}

/// The task a message is about: the chip, and the first line it adds.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct About {
    pub name: String,
    /// Its box id.
    pub id: String,
}

impl About {
    /// The line that goes first (SPEC §3 "Sending" 3).
    pub fn line(&self) -> String {
        format!("About task \"{}\" (box {}):", self.name, self.id)
    }

    /// The chip's words, read back from a prompt's first line: `(name, rest)`.
    pub fn read(prompt: &str) -> Option<(String, String)> {
        let (first, rest) = prompt.split_once('\n').unwrap_or((prompt, ""));
        let inner = first.strip_prefix("About task \"")?.strip_suffix("):")?;
        let (name, id) = inner.rsplit_once("\" (box ")?;
        (!name.is_empty() && !id.is_empty()).then(|| (name.to_owned(), rest.to_owned()))
    }
}

/// One of your messages, from the press until its prompt is in the conversation.
#[derive(Clone, Debug)]
pub struct Outgoing {
    pub id: u64,
    /// What you wrote.
    pub text: String,
    pub about: Option<About>,
    /// What is typed: the about line, then the text, cleaned.
    pub wire: String,
    /// When you sent it (whole seconds).
    pub second: i64,
    pub state: SendState,
    /// Sent while the manager was working: *It'll read this at its next step*.
    pub while_working: bool,
    /// Where it went in, when the server said.
    after: Option<String>,
    /// The prompt record that confirmed it: once read, the conversation shows it instead.
    pub record: Option<String>,
    /// The connection it was sent on.
    generation: u64,
}

/// Something about the message box rather than one message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Notice {
    /// *Unsent text in its terminal*: the last send found it and sent nothing.
    Unsent,
    /// *You can read this manager but not message it.* (403).
    ReadOnly,
}

/// One manager's messages on their way, its draft, and its message box's notice.
#[derive(Default)]
pub struct Outbox {
    pub items: Vec<Outgoing>,
    pub draft: TextEdit,
    pub notice: Option<Notice>,
    /// *Stop* was pressed, and the turn it stops hasn't closed: Escape goes once.
    pub stopping: bool,
    /// The task whose chip was closed with ✕: the next one opened gets its chip.
    pub about_off: Option<String>,
    /// Prompts this window sent while the manager was working, once the conversation shows them.
    working: std::collections::BTreeSet<String>,
    /// Bumped whenever what is shown changes.
    pub revision: u64,
}

impl Outbox {
    /// The chip for the task open beside the chat, unless it was closed.
    pub fn about(&self, open: Option<About>) -> Option<About> {
        open.filter(|a| self.about_off.as_deref() != Some(a.id.as_str()))
    }

    /// A message leaves now: shown as *Sending…*. Returns its id.
    pub fn push(
        &mut self,
        id: u64,
        text: String,
        about: Option<About>,
        second: i64,
        working: bool,
        generation: u64,
    ) -> String {
        let wire = match &about {
            Some(a) => channel::clean(&format!("{}\n{}", a.line(), text)),
            None => channel::clean(&text),
        };
        self.items.push(Outgoing {
            id,
            text,
            about,
            wire: wire.clone(),
            second,
            state: SendState::Sending,
            while_working: working,
            after: None,
            record: None,
            generation,
        });
        self.notice = self.notice.filter(|n| *n == Notice::ReadOnly);
        self.revision += 1;
        wire
    }

    /// *Send again*: the same message, as a new attempt. `None` unless it is one that may.
    pub fn again(&mut self, id: u64, working: bool, generation: u64) -> Option<String> {
        let item = self.items.iter_mut().find(|i| i.id == id)?;
        if !matches!(item.state, SendState::Unconfirmed | SendState::Starting | SendState::NotSent) {
            return None;
        }
        item.state = SendState::Sending;
        item.while_working = working;
        item.after = None;
        item.generation = generation;
        self.notice = self.notice.filter(|n| *n == Notice::ReadOnly);
        self.revision += 1;
        Some(item.wire.clone())
    }

    /// What the channel said about message `id`, asked on `generation`.
    pub fn delivered(&mut self, id: u64, generation: u64, delivery: Delivery) {
        let Some(at) = self.items.iter().position(|i| i.id == id && i.generation == generation) else { return };
        let unsent = delivery == Delivery::Unsent;
        let item = &mut self.items[at];
        match delivery {
            Delivery::Confirmed { id, .. } => {
                item.state = SendState::Sent;
                item.record = Some(id);
            }
            Delivery::Unconfirmed { after } => {
                item.state = SendState::Unconfirmed;
                item.after = after;
            }
            Delivery::Closed => item.state = SendState::Starting,
            Delivery::Unchecked(_) => item.state = SendState::NotSent,
            // Nothing was sent: the text goes back to the box, and the box says why.
            Delivery::Unsent | Delivery::Refused => {
                let item = self.items.remove(at);
                if self.draft.text.trim().is_empty() {
                    self.draft.replace_text(&item.text);
                }
                self.notice = Some(if unsent { Notice::Unsent } else { Notice::ReadOnly });
            }
        }
        self.revision += 1;
    }

    /// A new connection: what was in flight on another is no longer known.
    pub fn retire(&mut self, generation: u64) {
        let mut changed = false;
        for item in self.items.iter_mut().filter(|i| i.generation != generation && i.state == SendState::Sending) {
            item.state = SendState::Unconfirmed;
            changed = true;
        }
        if changed {
            self.stopping = false;
            self.revision += 1;
        }
    }

    /// The conversation as read: a message not confirmed whose prompt is there after it went in
    /// is sent after all; one confirmed whose prompt is there is shown by the conversation.
    pub fn reconcile(&mut self, turns: &[Turn]) {
        let mut changed = false;
        for item in self.items.iter_mut().filter(|i| i.state == SendState::Unconfirmed) {
            let from = item.after.as_deref().and_then(seconds).unwrap_or(item.second);
            let sent = item.wire.trim_end();
            let found = turns.iter().find(|t| {
                t.kind == Kind::Mine && t.second >= from && !sent.is_empty() && t.prompt.trim_end().ends_with(sent)
            });
            if let Some(turn) = found {
                item.state = SendState::Sent;
                item.record = Some(turn.key.clone());
                changed = true;
            }
        }
        let before = self.items.len();
        let working = &mut self.working;
        self.items.retain(|i| {
            let shown = i.record.as_ref().is_some_and(|r| turns.iter().any(|t| t.key == *r));
            if shown && i.while_working {
                working.insert(i.record.clone().unwrap_or_default());
            }
            !shown
        });
        if changed || self.items.len() != before {
            self.revision += 1;
        }
    }

    /// Whether `record` is a prompt this window sent while the manager was working.
    pub fn sent_while_working(&self, record: &str) -> bool {
        self.working.contains(record)
            || self.items.iter().any(|i| i.while_working && i.record.as_deref() == Some(record))
    }
}

/// Whole seconds from a `resumeAfter`.
fn seconds(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text).ok().map(|t| t.timestamp())
}

/// What a send was for, carried by its answer.
pub struct SendReply {
    pub target: BoxRef,
    pub id: u64,
    pub delivery: Delivery,
}

pub struct StopReply {
    pub target: BoxRef,
    /// Escape reached its terminal.
    pub typed: bool,
}

/// What the message box offers (SPEC §6 `Composer`, board 23).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Composer {
    /// It can take a message; `working` while it answers one.
    Ready { working: bool },
    /// *Unsent text in its terminal*: the box still sends, and checks again.
    Unsent,
    /// *{name} is stopped*, *Start*; the box reads *Start it to send a message*.
    Stopped,
    /// `blocked`, kind `question`: *It has a question for you*, *Answer in terminal*.
    Question,
    /// `blocked`, kind `auth`: *Its sign-in has ended*, *Sign in again*.
    SignIn,
    /// Stuck on something else only its terminal shows (a permission, an error): its words.
    Terminal(String),
    /// *You can read this manager but not message it.*
    ReadOnly,
    /// An agent whose hooks the chat can't read: *No chat for {agent} yet*.
    NoChat(String),
}

impl Composer {
    /// The box sends from this state.
    pub fn sends(&self) -> bool {
        matches!(self, Composer::Ready { .. } | Composer::Unsent)
    }
}
