//! `State`'s side of sending to a manager (Act 6 slice 8, `features/chat/send`): what its message
//! box offers, and the presses that send, send again, stop, or leave the task off.

use super::{BoxRef, Host, State};
use crate::activity::{Activity, ActivityState};
use crate::cx;
use crate::data::channel::Delivery;
use crate::features::chat::{About, Composer, Notice, Outbox, SendState};
use crate::features::shell::PaneShows;
use crate::model::Sandbox;

impl State {
    pub fn chat_outbox(&self, target: &BoxRef) -> Option<&Outbox> {
        self.chat.outbox(target)
    }

    /// The message box's text, for the field to edit.
    pub fn chat_draft_mut(&mut self, target: &BoxRef) -> &mut rune::TextEdit {
        &mut self.chat.outbox_mut(target).draft
    }

    /// What manager `b`'s message box offers now. It sends only to a running box, idle or
    /// working, and never over a question or sign-in only its terminal shows.
    pub fn chat_composer(&self, h: &Host, b: &Sandbox) -> Composer {
        let target = BoxRef::new(h.id(), &b.id);
        if !crate::features::chat::readable(b) {
            return Composer::NoChat(b.harness_name().unwrap_or_else(|| "this agent".to_owned()));
        }
        if !b.has_running_runtime() {
            return Composer::Stopped;
        }
        let outbox = self.chat.outbox(&target);
        if outbox.is_some_and(|o| o.notice == Some(crate::features::chat::Notice::ReadOnly)) {
            return Composer::ReadOnly;
        }
        let activity = Activity::of(b, 0, h.connection().is_connected(), crate::activity::now());
        match activity.state {
            ActivityState::Question => return Composer::Question,
            ActivityState::SignIn => return Composer::SignIn,
            ActivityState::Approval | ActivityState::Blocked | ActivityState::Failed => {
                return Composer::Terminal(activity.label.to_string());
            }
            _ => {}
        }
        if outbox.is_some_and(|o| o.notice == Some(crate::features::chat::Notice::Unsent)) {
            return Composer::Unsent;
        }
        let working =
            self.chat.conversation(&target).is_some_and(|c| c.working()) || activity.state == ActivityState::Working;
        Composer::Ready { working }
    }

    /// The task open beside `target`'s chat: what a message is about, before its chip is closed.
    pub fn chat_open_task(&self, target: &BoxRef) -> Option<About> {
        if self.pane_shows() != Some(PaneShows::Task) || self.selection.selected() != Some(target) {
            return None;
        }
        let task = self.active_task()?.target();
        // One of its tasks as the pane counts them (its tree): a task's own task too.
        let h = self.host(&target.host).filter(|h| h.id() == task.host)?;
        let tree = crate::features::managers::derive([h]);
        let b = tree.group(target)?.workers.iter().map(|w| w.b).find(|t| t.id == task.id)?;
        Some(About { name: b.title().into_owned(), id: b.id.clone() })
    }

    fn composer_of(&self, target: &BoxRef) -> Option<Composer> {
        let h = self.host(&target.host)?;
        Some(self.chat_composer(h, h.find(&target.id)?))
    }

    /// Enter in `target`'s message box, or its send button. Always to the manager's box, with the
    /// open task as its first line.
    pub fn send_chat(&mut self, target: &BoxRef) {
        let Some(composer) = self.composer_of(target).filter(Composer::sends) else { return };
        let working = matches!(composer, Composer::Ready { working: true });
        let about = self.chat_open_task(target);
        let second = crate::features::usage::unix_now();
        let mut cx = cx!(self);
        self.chat.send(&mut cx, target, about, working, second);
        self.settle();
    }

    /// *Send again* on message `id`.
    pub fn send_chat_again(&mut self, target: &BoxRef, id: u64) {
        let Some(composer) = self.composer_of(target).filter(Composer::sends) else { return };
        let working = matches!(composer, Composer::Ready { working: true });
        let mut cx = cx!(self);
        self.chat.send_again(&mut cx, target, id, working);
        self.settle();
    }

    /// *Stop*: Escape to its agent, once, while it works.
    pub fn stop_chat(&mut self, target: &BoxRef) {
        if !matches!(self.composer_of(target), Some(Composer::Ready { working: true })) {
            return;
        }
        let mut cx = cx!(self);
        self.chat.stop(&mut cx, target);
        self.settle();
    }

    /// ✕ on the chip: this task's name stays off the message.
    pub fn leave_task_off_chat(&mut self, target: &BoxRef) {
        let Some(about) = self.chat_open_task(target) else { return };
        let outbox = self.chat.outbox_mut(target);
        outbox.about_off = Some(about.id);
        outbox.revision += 1;
    }
}

/// For scenes: the message box and your messages in a given state, as if sent.
impl State {
    /// One of your messages, sent at `second` and left in `state`.
    pub fn show_sent_for_scene(&mut self, target: &BoxRef, text: &str, state: SendState, working: bool, second: i64) {
        let generation = self.host(&target.host).map_or(0, |h| h.generation());
        let outbox = self.chat.outbox_mut(target);
        let id = outbox.items.len() as u64 + 1;
        outbox.push(id, text.to_owned(), None, second, working, generation);
        let delivery = match state {
            SendState::Sending => return,
            SendState::Sent => {
                Delivery::Confirmed { id: format!("scene-{id}"), prompt: text.to_owned(), merged: false }
            }
            SendState::Unconfirmed => Delivery::Unconfirmed { after: None },
            SendState::Starting => Delivery::Closed,
            SendState::NotSent => Delivery::Unchecked("scene".into()),
        };
        outbox.delivered(id, generation, delivery);
    }

    /// What is in the message box, and the notice over it.
    pub fn show_composer_for_scene(&mut self, target: &BoxRef, draft: &str, notice: Option<Notice>) {
        let outbox = self.chat.outbox_mut(target);
        outbox.draft.replace_text(draft);
        outbox.notice = notice;
        outbox.revision += 1;
    }
}

#[cfg(test)]
impl State {
    /// As if the last send found text at the terminal's prompt.
    pub fn chat_outbox_notice_for_test(&mut self, target: &BoxRef) {
        let outbox = self.chat.outbox_mut(target);
        outbox.notice = Some(crate::features::chat::Notice::Unsent);
        outbox.revision += 1;
    }
}
