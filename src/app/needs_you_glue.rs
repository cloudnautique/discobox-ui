//! The Needs you page's side of `State` (Act 6 SPEC §4): what is listed, on every connected
//! computer, and which manager each item goes under. The order is `features::needs_you::arrange`.

use super::State;
use crate::features::approvals::Key;
use crate::features::managers;
use crate::features::needs_you::{self, Entry, Group, Origin};
use crate::features::shell::Page;

impl State {
    /// The Needs you page is showing.
    pub fn needs_you_shown(&self) -> bool {
        self.shell.page() == Page::NeedsYou && self.selected_box().is_none()
    }

    /// The request being reviewed on the Needs you page, when the page shows it.
    pub fn needs_you_reviewing(&self) -> Option<&crate::features::approvals::Review> {
        let review = self.approvals.review().as_ref()?;
        let shows = self.needs_you_shown()
            && self.approvals.inline().is_none()
            && self.needs_you.selected() == Some(&review.item().key);
        shows.then_some(review)
    }

    /// Everything that waits on the person, grouped and in the page's order: requests, the agent's
    /// proposal, and boxes with a problem or waiting for input. Every connected computer counts,
    /// whatever the sidebar is scoped to.
    pub fn needs_you_groups(&self) -> Vec<Group> {
        let wall = crate::activity::now();
        let mut listed = Vec::new();
        for h in self.hosts.iter().filter(|h| h.connection().is_connected()) {
            // Under its manager only if this desktop made that manager: a box can tag itself
            // `manager` (L9). It is the rule Home's card names a manager by.
            let manager_of = |box_id: &str| {
                h.find(box_id)
                    .and_then(|b| managers::manager_or_self(h, b))
                    .filter(|m| managers::recorded(&self.ledger, h, m))
                    .map(|m| m.id.clone())
            };
            for item in self.approvals.host_items(h.id()) {
                let at = item.data["createdAt"]
                    .as_str()
                    .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
                    .map(|t| t.timestamp() as f64);
                let entry = Entry { key: item.key.clone(), box_id: item.sandbox().to_owned(), at };
                listed.push((h.id().to_owned(), manager_of(item.sandbox()), entry));
            }
            for b in h.boxes() {
                if needs_you::box_need(b, self.approvals.count_for_box(h.id(), &b.id), wall).is_some() {
                    let key = Key { host: h.id().to_owned(), kind: needs_you::BOX.into(), id: b.id.clone() };
                    listed.push((h.id().to_owned(), manager_of(&b.id), Entry { key, box_id: b.id.clone(), at: None }));
                }
            }
        }
        if let Some((agent, _)) = self.proposal_waiting() {
            let key = Key { host: agent.host.clone(), kind: "proposal".into(), id: agent.id.clone() };
            listed.push((agent.host, None, Entry { key, box_id: agent.id, at: None }));
        }
        needs_you::arrange(listed)
    }

    /// The one count of what needs you, wherever it is shown (the sidebar, Home's briefing and
    /// *N more need you*, the page): every item the page lists.
    pub fn needs_you_count(&self) -> usize {
        self.needs_you_groups().iter().map(|g| g.entries.len()).sum()
    }

    /// How many of those are requests (the agent's proposal among them), and how many are tasks
    /// with a problem or waiting for input.
    pub fn needs_you_parts(&self) -> (usize, usize) {
        let groups = self.needs_you_groups();
        let entries = groups.iter().flat_map(|g| &g.entries);
        let tasks = entries.clone().filter(|e| e.key.kind == needs_you::BOX).count();
        (entries.count() - tasks, tasks)
    }

    /// The Needs you page, on its first item.
    pub fn open_needs_you(&mut self) {
        self.show_needs_you();
        self.needs_you.came_from(None, None);
        self.next_need();
    }

    /// The Needs you page, its selection as it was: for an entry point that picks the item itself.
    pub(crate) fn show_needs_you(&mut self) {
        self.shelling(|sh, cx| sh.open_needs_you(cx));
    }

    /// Where the person is, for a request that sends them to the page: a step of onboarding, or a
    /// lead's workspace and the task open in its rail. Anywhere else the page stays after an answer.
    pub(crate) fn review_origin(&self) -> Option<Origin> {
        let name = |r: &crate::app::BoxRef| {
            self.find_box(r).map_or_else(|| r.id.clone(), |b| crate::features::boxes::names::shown(&b.title()).name)
        };
        match self.shell.page() {
            Page::Onboarding(step) => Some(Origin::Onboarding(step)),
            Page::Box => {
                let lead = self.selection.selected()?.clone();
                let task = self.active_task().map(|pane| pane.target().clone());
                let shown = name(task.as_ref().unwrap_or(&lead));
                Some(Origin::Task { lead: (lead.host, lead.id), task: task.map(|t| (t.host, t.id)), name: shown })
            }
            _ => None,
        }
    }

    /// *Back to …*, and what an answer to or *Later* on the request the page was opened for does:
    /// back where the person was. An answer on its way keeps the page.
    pub fn back_from_needs_you(&mut self) {
        if self.approvals.review().as_ref().is_some_and(|r| r.busy()) {
            return;
        }
        let Some(origin) = self.needs_you.take_origin() else { return };
        self.approvals.close();
        match origin {
            Origin::Onboarding(step) => self.shell.set_page(Page::Onboarding(step)),
            Origin::Task { lead, task, .. } => {
                self.open_lead(crate::app::BoxRef { host: lead.0, id: lead.1 });
                if let Some((host, id)) = task {
                    self.open_task(crate::app::BoxRef { host, id });
                }
            }
        }
    }

    /// An answer to the request the page was opened for, from elsewhere, goes back there.
    pub(crate) fn back_after_answer(&mut self, before: Option<Key>) {
        let Some(key) = self.approvals.last_answer().map(|(k, _)| k.clone()) else { return };
        if Some(&key) != before.as_ref()
            && self.shell.page() == Page::NeedsYou
            && self.needs_you.origin_for(&key).is_some()
        {
            self.back_from_needs_you();
        }
    }

    /// A review that isn't on screen any more (another page, another item) is set aside, and any
    /// token typed into it wiped. An answer on its way, or *Allow once* from a card, finishes first.
    pub(crate) fn leave_idle_review(&mut self) -> bool {
        let Some(review) = self.approvals.review() else { return false };
        if review.busy() || self.approvals.inline().is_some() {
            return false;
        }
        let shown = self.shell.page() == Page::NeedsYou && self.needs_you.selected() == Some(&review.item().key);
        if shown {
            return false;
        }
        self.approvals.close();
        true
    }

    /// The person picked `key` on the page: its review opens on the right. Only an item the page
    /// lists can be picked.
    pub fn select_need(&mut self, key: Key) {
        if self.needs_you_groups().iter().flat_map(|g| &g.entries).any(|e| e.key == key) {
            self.needs_you.select(Some(key));
            self.review_need();
        }
    }

    /// *Next request*: the first item still waiting. Asked for, never done by itself.
    pub fn next_need(&mut self) {
        let first = self.needs_you_groups().into_iter().flat_map(|g| g.entries).next().map(|e| e.key);
        self.needs_you.select(first);
        self.review_need();
    }

    /// *Later* (and Esc): the request stays waiting, and the page goes on to the item after it.
    /// With nothing else waiting, nothing is selected.
    pub fn review_later(&mut self) {
        if self.approvals.review().as_ref().is_some_and(|r| r.busy()) {
            return;
        }
        self.approvals.close();
        let Some(current) = self.needs_you.selected().cloned() else { return };
        // Opened from a step of onboarding or a task for this request: *Later* goes back there.
        if self.needs_you.origin_for(&current).is_some() {
            self.back_from_needs_you();
            return;
        }
        let entries: Vec<Key> = self.needs_you_groups().into_iter().flat_map(|g| g.entries).map(|e| e.key).collect();
        let at = entries.iter().position(|k| *k == current);
        let next = match at {
            Some(i) => entries.iter().cycle().skip(i + 1).take(entries.len() - 1).next().cloned(),
            None => entries.first().cloned(),
        };
        self.needs_you.select(next);
        self.review_need();
    }

    /// The review on the right follows the selection: a request selected is reviewed, and
    /// anything else sets an idle review aside. An answer on its way, or *Allow once* from a
    /// card, is left to finish.
    fn review_need(&mut self) {
        if self.approvals.inline().is_some() || self.approvals.review().as_ref().is_some_and(|r| r.busy()) {
            return;
        }
        let request = self.needs_you.selected().filter(|k| is_request(k)).cloned();
        match request {
            Some(key) if self.approvals.review().as_ref().is_some_and(|r| r.item().key == key) => {}
            Some(key) => self.review_approval(key),
            None => self.approvals.close(),
        }
    }
}

/// A server's request, as opposed to a task that needs you or the agent's proposal.
pub(crate) fn is_request(key: &Key) -> bool {
    key.kind != needs_you::BOX && key.kind != "proposal"
}
