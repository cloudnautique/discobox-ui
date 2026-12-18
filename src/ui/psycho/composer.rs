//! A manager's message box (Act 6 slice 8, SPEC §3 "Sending", board 23), drawn by
//! `psycho/chat/composer.tsx` around Rust's text field (the `chat-input` slot), and the send
//! state each of your messages shows.

use super::boxes::BoxKey;
use crate::app::{BoxRef, Host, State};
use crate::features::chat::{Composer, Outgoing, SendState};
use crate::model::Sandbox;
use serde::Serialize;

/// What the message box shows.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ComposerModel {
    /// The manager it sends to: every press names it.
    pub manager: BoxKey,
    pub name: String,
    pub state: ComposerState,
    /// *About {name}*: the task open beside the chat, which goes first in the message.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// There is text to send, and the box may send it.
    pub can_send: bool,
    /// *Handling an update from {name}*: the update being handled, while it is.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handling: Option<String>,
    pub animate: bool,
}

/// SPEC §6 `Composer`.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ComposerState {
    /// It takes a message; while it works, *Stop* (disabled once pressed).
    Ready {
        working: bool,
        stopping: bool,
    },
    Unsent {},
    Stopped {},
    TerminalQuestion {},
    SignIn {},
    /// Stuck on something only its terminal shows, in the activity's words.
    Terminal {
        text: String,
    },
    ReadOnly {},
    NoChat {
        agent: String,
    },
}

/// A message's state, under its bubble.
#[derive(Clone, Copy, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Arrival {
    Sending,
    Sent,
    /// *Not confirmed*, *Check the terminal*, *Send again*.
    Unconfirmed,
    /// Not confirmed, and why: its terminal had ended, so the box is starting.
    Starting,
    /// *Not sent*, *Send again*.
    NotSent,
}

impl From<SendState> for Arrival {
    fn from(state: SendState) -> Arrival {
        match state {
            SendState::Sending => Arrival::Sending,
            SendState::Sent => Arrival::Sent,
            SendState::Unconfirmed => Arrival::Unconfirmed,
            SendState::Starting => Arrival::Starting,
            SendState::NotSent => Arrival::NotSent,
        }
    }
}

/// The message box of manager `b`.
pub fn model(s: &State, h: &Host, b: &Sandbox, handling: Option<String>, animate: bool) -> ComposerModel {
    let target = BoxRef::new(h.id(), &b.id);
    let outbox = s.chat_outbox(&target);
    let composer = s.chat_composer(h, b);
    let has_text = outbox.is_some_and(|o| !o.draft.text.trim().is_empty());
    let about = match outbox {
        Some(o) => o.about(s.chat_open_task(&target)),
        None => s.chat_open_task(&target),
    };
    let state = match composer.clone() {
        Composer::Ready { working } => ComposerState::Ready { working, stopping: outbox.is_some_and(|o| o.stopping) },
        Composer::Unsent => ComposerState::Unsent {},
        Composer::Stopped => ComposerState::Stopped {},
        Composer::Question => ComposerState::TerminalQuestion {},
        Composer::SignIn => ComposerState::SignIn {},
        Composer::Terminal(text) => ComposerState::Terminal { text },
        Composer::ReadOnly => ComposerState::ReadOnly {},
        Composer::NoChat(agent) => ComposerState::NoChat { agent },
    };
    ComposerModel {
        manager: BoxKey::of(h, b),
        name: b.title().into_owned(),
        state,
        about: about.map(|a| a.name),
        can_send: has_text && composer.sends(),
        handling,
        animate,
    }
}

/// One of your messages on its way, as a line of the chat.
pub fn outgoing(item: &Outgoing) -> super::chat::ChatItem {
    super::chat::ChatItem::Mine {
        key: format!("out-{}", item.id),
        text: item.text.clone(),
        when: super::chat::clock(item.second),
        about: item.about.as_ref().map(|a| a.name.clone()),
        sent: item.state.into(),
        send: u32::try_from(item.id).ok(),
        next: item.while_working && item.state == SendState::Sent,
    }
}
