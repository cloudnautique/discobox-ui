//! Home's own state (docs/design/new-shell/SPEC.md §5): *Since you were here*, the feed of what
//! the app saw change between inventory reads, and the totals under *Your computers*.
//!
//! Nothing here asks the server anything about boxes. The feed starts empty and fills as the app
//! runs: a computer's first listing is only remembered, and each later listing is compared with
//! the last one. The time Home was last looked at is kept in `homeLastViewedAt`, so entries newer
//! than it are marked new on the next visit.

use crate::app::{BoxRef, Msg};
use crate::cx::{Cx, View};
use std::collections::{HashMap, VecDeque};

pub mod arrange;
mod feed;
mod fold;
#[cfg(test)]
mod fold_tests;
#[cfg(test)]
mod tests;

use feed::Seen;
pub use feed::{FeedEntry, FeedKind, agent_state, totals};
pub use fold::{FeedOutcome, Known, fold};

/// Raw entries kept. One box can use many entries for one row of the folded feed, and the
/// 24-hour bars and the briefing count them all.
pub const FEED_LIMIT: usize = 500;

#[derive(Clone, Debug, PartialEq)]
pub struct Credential {
    /// The server's id for it: what Allow once binds, and what the card was drawn for.
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) well_known: String,
    /// The hosts its routes reach.
    pub(crate) hosts: Vec<String>,
}

#[derive(Default)]
pub struct Home {
    /// The GitHub credentials each computer holds, read once per connection while a request that
    /// Home answers is showing.
    credentials: HashMap<String, Vec<Credential>>,
    asked_credentials: HashMap<String, u64>,
    /// Changes whenever the credentials a card names do, so what drew it is drawn again.
    credentials_revision: u64,
    /// Newest first, at most `FEED_LIMIT`.
    feed: VecDeque<FeedEntry>,
    /// Each computer's boxes at its last listing, by id.
    seen: HashMap<String, HashMap<String, Seen>>,
    /// Each manager's newest report, once its folder has been read.
    reports: HashMap<(String, String), Option<String>>,
    /// `homeLastViewedAt` as it was when this visit began: newer entries are new.
    since: Option<f64>,
    /// Home was showing at the last tick.
    showing: bool,
    /// *Show N more* was pressed: the whole folded feed shows until Home is left.
    feed_open: bool,
    /// *N more* under the computers was pressed: all of them show until Home is left.
    computers_open: bool,
    /// The managers' order and which are cards, decided when this visit began.
    managers: Option<arrange::Arrangement>,
}

/// What a box's agent is doing, in a word: *working*, *done*, *idle*, *waiting* or *stopped*, or
/// the box's own state (*starting*, *failed*, …) when it isn't running.
impl Home {
    pub fn feed(&self) -> &VecDeque<FeedEntry> {
        &self.feed
    }

    /// Credentials of a computer's GitHub secrets, as last read.
    pub fn credentials(&self, host: &str) -> Option<&Vec<Credential>> {
        self.credentials.get(host)
    }

    /// *Show N more* was pressed on this visit.
    pub fn feed_open(&self) -> bool {
        self.feed_open
    }

    pub fn open_feed(&mut self) {
        self.feed_open = true;
    }

    /// *N more* under the computers was pressed on this visit.
    pub fn computers_open(&self) -> bool {
        self.computers_open
    }

    pub fn open_computers(&mut self) {
        self.computers_open = true;
    }

    /// The managers' arrangement on this visit, once decided.
    pub fn managers(&self) -> Option<&arrange::Arrangement> {
        self.managers.as_ref()
    }

    /// Decides the managers' arrangement, or keeps this visit's (`arrange::arrange`). Whether it changed.
    pub fn arrange_managers(&mut self, facts: &[arrange::Facts]) -> bool {
        let next = arrange::arrange(self.managers.as_ref(), facts);
        let changed = self.managers.as_ref() != Some(&next);
        self.managers = Some(next);
        changed
    }

    /// The time Home was last looked at before this visit.
    pub fn since(&self) -> Option<f64> {
        self.since
    }

    /// Puts an entry where its time says, newest first, whatever order entries arrive in (a clock
    /// that stepped back, a report read late, seeded demo data). Equal times keep the later push first.
    fn push(&mut self, entry: FeedEntry) {
        let at = self.feed.iter().take_while(|e| e.at > entry.at).count();
        self.feed.insert(at, entry);
        self.feed.truncate(FEED_LIMIT);
    }

    /// Home is the page showing: chosen from the sidebar, or what is left when no box is open.
    pub fn showing(&self, v: &View) -> bool {
        use crate::features::shell::Page;
        matches!(v.page(), Page::Home | Page::Box) && v.selected_box().is_none()
    }

    /// Compares a computer's new listing with the last one and adds what changed to the feed.
    /// The first listing is only remembered.
    pub fn observe_boxes(&mut self, v: &View, host: &str, wall: f64) {
        let Some(h) = v.host(host) else { return };
        let before = self.seen.get(host);
        let after: HashMap<String, Seen> = h
            .boxes()
            .iter()
            .map(|b| (b.id.clone(), feed::carry(before.and_then(|m| m.get(&b.id)), feed::seen(b, wall))))
            .collect();
        let lines = match self.seen.get(host) {
            Some(before) => feed::changes(before, h.boxes(), wall),
            None => Vec::new(),
        };
        self.seen.insert(host.to_owned(), after);
        for (box_id, kind, title) in lines {
            self.push(FeedEntry::new(wall, host, Some(box_id), kind, &title));
        }
    }

    /// A manager's folder was read: a newest report it didn't have before goes in the feed.
    pub fn observe_report(&mut self, target: &BoxRef, newest: Option<(&str, &str)>, wall: f64) {
        let key = (target.host.clone(), target.id.clone());
        let path = newest.map(|(path, _)| path.to_owned());
        let known = self.reports.insert(key, path.clone());
        if let (Some(Some(before)), Some((path, title))) = (known.as_ref(), newest)
            && before != path
        {
            self.push(FeedEntry::new(wall, &target.host, Some(target.id.clone()), FeedKind::Report, title));
        }
        if let (Some(None), Some((_, title))) = (known, newest) {
            self.push(FeedEntry::new(wall, &target.host, Some(target.id.clone()), FeedKind::Report, title));
        }
    }

    /// Reads a computer's GitHub credentials, once per connection, while Home or a worker's
    /// Activity shows a request that can be answered in place: the card names the credential.
    /// `wanted` are the computers with such a request.
    pub fn read_credentials(&mut self, cx: &mut Cx, worker_page: bool, wanted: Vec<String>) {
        if !(self.showing(&cx.view()) || worker_page) {
            return;
        }
        for host in wanted {
            let Some((api, scope)) = cx.api(&host) else { continue };
            if self.asked_credentials.get(&host) == Some(&scope.generation) {
                continue;
            }
            self.asked_credentials.insert(host.clone(), scope.generation);
            cx.spawn(move || {
                let secrets = api
                    .secrets()
                    .list()
                    .map(|all| {
                        all.iter()
                            .filter(|s| crate::features::github::is_github(s.json()))
                            .map(|s| Credential {
                                id: s.id().to_owned(),
                                name: s.name().to_owned(),
                                well_known: s.well_known().to_owned(),
                                hosts: crate::features::approvals::secret_hosts(s.json()),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Msg::Host(scope, crate::app::HostMsg::HomeSecrets(secrets))
            });
        }
    }

    /// Changes whenever the credentials known for any computer do.
    pub fn credentials_revision(&self) -> u64 {
        self.credentials_revision
    }

    pub fn apply_secrets(&mut self, host: &str, secrets: Vec<Credential>) {
        self.credentials_revision = self.credentials_revision.wrapping_add(1);
        self.credentials.insert(host.to_owned(), secrets);
    }

    /// Keeps `homeLastViewedAt`: the visit that begins remembers the last one, and leaving Home
    /// records when it was last seen. Whether anything the person sees changed.
    pub fn track_visit(&mut self, cx: &mut Cx, wall: f64) -> bool {
        let v = cx.view();
        let showing = self.showing(&v);
        if showing == self.showing {
            return false;
        }
        self.showing = showing;
        self.feed_open = false;
        self.computers_open = false;
        self.managers = None;
        if showing {
            self.since = v.prefs.home_last_viewed_at;
        }
        cx.patch_prefs(|p| p.home_last_viewed_at = Some(wall));
        true
    }

    /// Adds a feed entry, for tests and snap scenes.
    pub fn push_entry(&mut self, host: &str, box_id: Option<&str>, text: &str, at: f64) {
        self.push(FeedEntry::from_text(at, host, box_id.map(str::to_owned), text));
    }

    /// Replaces what is known of a computer's credentials (tests).
    #[cfg(test)]
    pub(crate) fn credentials_mut(&mut self) -> &mut HashMap<String, Vec<Credential>> {
        self.credentials_revision = self.credentials_revision.wrapping_add(1);
        &mut self.credentials
    }

    /// Sets when Home was last viewed (tests).
    #[cfg(test)]
    pub(crate) fn set_since(&mut self, since: Option<f64>) {
        self.since = since;
    }
}
