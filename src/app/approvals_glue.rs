//! `State`'s side of the approvals feature (`features/approvals`): each entry point lends it a `Cx`
//! (without the feature itself in it) and applies what it asked for afterwards. A request is
//! described here, where the computers and credentials are at hand.

use super::State;
use crate::cx::Cx;
use crate::features::approvals::{Approvals, ApprovalsAction, ApprovalsMsg, Item, Key, RequestFacts, describe};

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
        let (key, deny, shown) = match action {
            ApprovalsAction::Inbox {} => return self.open_approvals(),
            ApprovalsAction::ReviewBox { host, id } => return self.open_box_approvals(host, id),
            ApprovalsAction::AnswerInline { host, kind, id, deny, shown } => (Key { host, kind, id }, deny, shown),
        };
        // The card was drawn for one request, one recipient and one credential: the answer goes
        // only if what would be drawn now is the same (P1). It looks nothing up afresh.
        let item = self.approvals.rows().find(|row| row.key == key);
        let facts = item.map(|item| self.describe_request(item)).filter(|f| f.inline && f.shown == shown);
        if facts.is_none() {
            self.approvals.refuse_inline(key);
            return;
        }
        self.approving(|a, cx| a.act_inline(cx, key, deny, facts));
    }

    /// What a request says, from the computers and credentials as they are now.
    pub(crate) fn describe_request(&self, item: &Item) -> RequestFacts {
        let known = self.home.credentials(&item.key.host).map(Vec::as_slice).unwrap_or_default();
        describe(&self.view(), known, item)
    }

    /// What one of the feature's jobs brought back. Whether what is on screen changed.
    pub(crate) fn update_approvals(&mut self, message: ApprovalsMsg, now: f64) -> bool {
        let before = self.approvals.last_answer().map(|(k, _)| k.clone());
        let changed = self.approving(|a, cx| a.apply_at(cx, message.host, message.generation, message.update, now));
        self.back_after_answer(before);
        changed
    }

    pub(crate) fn approvals_wake(&self) -> Option<f64> {
        self.approvals.wake(&self.view())
    }

    /// ⌘! and the status bar's *Approvals*: the Needs you page, read again, on its first item.
    pub fn open_approvals(&mut self) {
        self.refresh_approvals();
        self.open_needs_you();
    }

    /// *Review approvals* on a task: the Needs you page, on the task's longest-waiting request.
    /// Only that task's: with none listed, nothing is selected and the page says so; it never
    /// falls back to another task's request (P1).
    pub fn open_box_approvals(&mut self, host: String, box_id: String) {
        self.refresh_approvals();
        let origin = self.review_origin();
        self.show_needs_you();
        let first = self
            .needs_you_groups()
            .into_iter()
            .flat_map(|g| g.entries)
            .find(|e| e.key.host == host && e.box_id == box_id && e.key.kind != crate::features::needs_you::BOX);
        match first {
            Some(entry) => {
                self.needs_you.came_from(origin, Some(entry.key.clone()));
                self.select_need(entry.key);
            }
            None => {
                let name = self
                    .host(&host)
                    .and_then(|h| h.find(&box_id))
                    .map_or_else(|| box_id.clone(), |b| crate::features::boxes::names::shown(&b.title()).name);
                self.approvals.close();
                self.needs_you.nothing_from(name);
                self.needs_you.came_from(origin, None);
            }
        }
    }

    /// Sets the request being reviewed aside, without answering it.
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

    /// The review's context read again, choosing the login connected from it if it fits.
    pub(crate) fn reload_approval_preferring(&mut self, secret: Option<String>) {
        self.approving(|a, cx| a.reload_preferring(cx, secret));
    }

    pub fn answer_approval(&mut self, deny: bool) {
        self.approving(|a, cx| a.answer(cx, deny));
    }

    pub fn create_approval_secret(&mut self) {
        self.approving(|a, cx| a.create_secret(cx));
    }

    /// *Allow once* or *Deny* on Home's card.
    ///
    /// Scenes and tests only: the window answers through `Action::Approvals`, whose card carries
    /// the fingerprint it was drawn with. (`--snap` scenes need it outside `cfg(test)`.)
    pub(crate) fn answer_inline(&mut self, key: Key, deny: bool) {
        let shown = self
            .approvals
            .rows()
            .find(|row| row.key == key)
            .map(|item| self.describe_request(item).shown)
            .unwrap_or_default();
        self.act_approvals(ApprovalsAction::AnswerInline { host: key.host, kind: key.kind, id: key.id, deny, shown });
    }
}
