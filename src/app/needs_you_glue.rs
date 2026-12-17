//! The Needs you page's side of `State` (Act 6 SPEC §4): what is listed, on every connected
//! computer, and which manager each item goes under. The order is `features::needs_you::arrange`.

use super::State;
use crate::features::approvals::Key;
use crate::features::managers;
use crate::features::needs_you::{self, Entry, Group};

impl State {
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

    /// The sidebar's count: every item the page lists.
    pub fn needs_you_count(&self) -> usize {
        self.needs_you_groups().iter().map(|g| g.entries.len()).sum()
    }

    /// The Needs you page, on its first item.
    pub fn open_needs_you(&mut self) {
        self.shelling(|sh, cx| sh.open_needs_you(cx));
        self.next_need();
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
