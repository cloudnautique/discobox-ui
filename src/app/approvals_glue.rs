//! `State`'s side of the approvals feature (`features/approvals`): each entry point lends it a `Cx`
//! (without the feature itself in it) and applies what it asked for afterwards. The words Home's
//! card shows for a request are worked out here, where the computers and credentials are at hand.

use super::State;
use crate::cx::Cx;
use crate::features::approvals::{Approvals, ApprovalsAction, ApprovalsMsg, Item, Key};

impl State {
    /// Runs `f` on the approvals with a `Cx` over the rest of the app, then applies its effects.
    fn approving<R>(&mut self, f: impl FnOnce(&mut Approvals, &mut Cx) -> R) -> R {
        let mut cx = crate::cx!(self, without_approvals);
        let r = f(&mut self.approvals, &mut cx);
        self.settle();
        r
    }

    /// What a person asked of the approval queue.
    pub fn act_approvals(&mut self, action: ApprovalsAction) {
        let shown = match &action {
            ApprovalsAction::AnswerInline { host, kind, id, .. } => {
                let key = Key { host: host.clone(), kind: kind.clone(), id: id.clone() };
                let item = self.approvals.rows().find(|row| row.key == key && row.answerable_inline()).cloned();
                item.map(|item| self.inline_words(&item))
            }
            _ => None,
        };
        self.approving(|a, cx| a.act(cx, action, shown));
    }

    /// The title Home's card shows for a request, and the credential it names, if any.
    fn inline_words(&self, item: &Item) -> (String, Option<String>) {
        let v = self.view();
        (crate::ui::psycho::home::request_title(&v, item), crate::ui::psycho::home::credential_name(&self.home, item))
    }

    /// What one of the feature's jobs brought back. Whether what is on screen changed.
    pub(crate) fn update_approvals(&mut self, message: ApprovalsMsg, now: f64) -> bool {
        self.approving(|a, cx| a.apply_at(cx, message.host, message.generation, message.update, now))
    }

    pub(crate) fn approvals_wake(&self) -> Option<f64> {
        self.approvals.wake(&self.view())
    }

    pub fn open_approvals(&mut self) {
        self.approving(|a, cx| a.open_all(cx));
    }

    pub fn open_box_approvals(&mut self, host: String, box_id: String) {
        self.act_approvals(ApprovalsAction::ReviewBox { host, id: box_id });
    }

    pub fn close_approvals(&mut self) {
        self.approvals.close();
    }

    pub fn refresh_approvals(&mut self) {
        self.approving(|a, cx| a.refresh(cx));
    }

    pub(crate) fn approval_inventory_changed(&mut self, host: &str, now: f64) {
        let manual = self.prefs.discobox_refresh_policy.manual;
        self.approvals.inventory_changed(manual, host, now);
    }

    pub fn tick_approvals(&mut self, now: f64) -> bool {
        self.approving(|a, cx| a.tick(cx, now))
    }

    pub(super) fn close_interrupted_approval(&mut self, host: &str) {
        self.approvals.close_interrupted(host);
    }

    pub fn review_approval(&mut self, key: Key) {
        self.approving(|a, cx| a.review_request(cx, key));
    }

    pub fn reload_approval(&mut self) {
        self.approving(|a, cx| a.reload(cx));
    }

    pub fn answer_approval(&mut self, deny: bool) {
        self.approving(|a, cx| a.answer(cx, deny));
    }

    pub fn create_approval_secret(&mut self) {
        self.approving(|a, cx| a.create_secret(cx));
    }

    /// *Allow once* or *Deny* on Home's card.
    pub fn answer_inline(&mut self, key: Key, deny: bool) {
        self.act_approvals(ApprovalsAction::AnswerInline { host: key.host, kind: key.kind, id: key.id, deny });
    }
}
