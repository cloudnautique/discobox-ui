//! `State`'s side of the chat (`features/chat`): which managers to read (the open chat often,
//! every other manager for its sidebar line), and the calls the chat's view makes.

use super::{BoxRef, State};
use crate::cx;
use crate::features::chat::{ChatMsg, Conversation, Target};
use crate::features::shell::ManagerTab;

impl State {
    pub fn chat_conversation(&self, target: &BoxRef) -> Option<&Conversation> {
        self.chat.conversation(target)
    }

    /// The open chat, and every manager in scope for its sidebar line.
    fn chat_targets(&self) -> Vec<Target> {
        let open = self
            .selected_manager()
            .filter(|_| self.manager_tab() == ManagerTab::Chat)
            .map(|(h, b)| BoxRef::new(h.id(), &b.id));
        let mut out = Vec::new();
        for h in self.scoped_hosts().filter(|h| h.connection().is_connected()) {
            for m in crate::features::managers::live_managers(h).filter(|m| crate::features::chat::readable(m)) {
                let key = BoxRef::new(h.id(), &m.id);
                let is_open = open.as_ref() == Some(&key);
                out.push(Target { key, open: is_open, running: m.has_running_runtime() });
            }
        }
        // The open one first: it is the one the person is looking at.
        out.sort_by_key(|t| !t.open);
        out
    }

    /// Manual refresh or a pause: only the open chat is read.
    fn chat_off(&self) -> bool {
        let policy = self.prefs.discobox_refresh_policy;
        policy.manual || policy.pause_details
    }

    pub(super) fn tick_chat(&mut self, now: f64) {
        let targets = self.chat_targets();
        let off = self.chat_off();
        let presence = self.window.presence();
        let mut cx = cx!(self);
        self.chat.tick(&mut cx, &targets, presence, off, now);
        self.settle();
    }

    pub(super) fn chat_wake(&self) -> Option<f64> {
        self.chat.wake(&self.chat_targets(), self.chat_off())
    }

    pub(super) fn update_chat(&mut self, msg: ChatMsg) {
        let mut cx = cx!(self);
        self.chat.update(&mut cx, msg);
        self.settle();
    }

    pub fn toggle_chat_item(&mut self, target: &BoxRef, key: &str) {
        self.chat.toggle(target, key);
    }

    pub fn show_earlier_updates(&mut self, target: &BoxRef, key: &str) {
        self.chat.show_earlier(target, key);
    }

    pub fn read_older_chat(&mut self, target: &BoxRef) {
        let now = self.now;
        let mut cx = cx!(self);
        self.chat.read_older(&mut cx, target, now);
        self.settle();
    }

    /// A conversation as if read, for a scene.
    pub fn show_chat_for_scene(&mut self, target: &BoxRef, records: Vec<crate::api::conversation::HookRecord>) {
        let generation = self.host(&target.host).map_or(0, |h| h.generation());
        self.chat.show_for_scene(target, generation, records);
    }
}
