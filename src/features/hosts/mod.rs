//! The computers the app talks to: which there are, how each is connected, and what each lists.
//! `Hosts` owns the list; every other feature reads it (through `Cx` and `View`, read-only) and
//! asks this one to connect, retry or re-read with an `Effect` or through `State`. What changing a
//! connection means for the rest of the app (box actions in flight, approvals, the selection) is
//! told to it with effects, never done from here.

mod answers;
mod connect;
mod model;
#[cfg(test)]
mod tests;

pub use model::{Connection, Host, HostEdit};

use crate::app::{BoxRef, Presence};
use crate::client::ClientError;
use crate::model::Sandbox;
use crate::prefs::Prefs;
use std::ops::Deref;

/// Recovery waits between attempts after a transport failure (§5.4), before jitter.
const BACKOFF: [f64; 5] = [2.0, 4.0, 8.0, 16.0, 30.0];
const MAX_FAILURES: u32 = 20;

/// What a job for one connection of a computer brings back (see `Msg::Host`).
pub enum HostMsg {
    Project(Result<String, ClientError>),
    Boxes(Result<Vec<Sandbox>, ClientError>),
    Events(crate::client::events::Update),
    /// The server's GitHub credentials, for naming the one a request would use on Home.
    HomeSecrets(Vec<crate::features::home::Credential>),
}

#[derive(Default)]
pub struct Hosts {
    list: Vec<Host>,
    /// The computer Settings is connecting to, and the connection it is waiting on.
    settings_connect: Option<(String, u64)>,
    settings_boxes_ready: bool,
    /// Counts changes to what any computer lists, so caches built from it know to rebuild.
    revision: u64,
    /// The reconnect countdowns last reported as a change, so an unchanged second isn't one.
    countdown_shown: Vec<(String, u64)>,
    /// The newest connection each removed computer had. A computer added again under the same id
    /// starts above it, so an answer meant for its earlier life can't pass as current.
    retired: std::collections::BTreeMap<String, u64>,
}

/// A read-only list of computers: what every reader wants.
impl Deref for Hosts {
    type Target = [Host];

    fn deref(&self) -> &[Host] {
        &self.list
    }
}

impl<'a> IntoIterator for &'a Hosts {
    type Item = &'a Host;
    type IntoIter = std::slice::Iter<'a, Host>;

    fn into_iter(self) -> Self::IntoIter {
        self.list.iter()
    }
}

/// Tests set up computers by reaching into them.
#[cfg(test)]
impl std::ops::DerefMut for Hosts {
    fn deref_mut(&mut self) -> &mut [Host] {
        &mut self.list
    }
}

impl Hosts {
    pub fn new(list: Vec<Host>) -> Hosts {
        Hosts { list, ..Hosts::default() }
    }

    pub fn find(&self, id: &str) -> Option<&Host> {
        self.list.iter().find(|h| h.id == id)
    }

    pub(crate) fn find_mut(&mut self, id: &str) -> Option<&mut Host> {
        self.list.iter_mut().find(|h| h.id == id)
    }

    /// A computer whose box list is about to be edited: what caches built from it must rebuild.
    pub(crate) fn edit_inventory(&mut self, id: &str) -> Option<HostEdit<'_>> {
        self.revision = self.revision.wrapping_add(1);
        self.find_mut(id).map(HostEdit::new)
    }

    /// Changes whenever what a computer lists does.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Every computer, to change what is not part of what it lists (its notifications).
    pub fn each_mut(&mut self) -> impl Iterator<Item = &mut Host> {
        self.list.iter_mut()
    }

    /// Every computer, to edit what each lists (scenes).
    pub fn each_edit(&mut self) -> impl Iterator<Item = HostEdit<'_>> {
        self.revision = self.revision.wrapping_add(1);
        self.list.iter_mut().map(HostEdit::new)
    }

    /// Adds a computer (scenes and the first configuration).
    pub fn add(&mut self, host: Host) {
        self.revision = self.revision.wrapping_add(1);
        self.list.push(host);
    }

    /// Replaces the computers (scenes).
    pub fn replace(&mut self, list: Vec<Host>) {
        self.revision = self.revision.wrapping_add(1);
        self.list = list;
    }

    /// A scheduled read of `host` has begun.
    pub fn read_started(&mut self, host: &str) {
        if let Some(h) = self.find_mut(host) {
            h.reads.start();
        }
    }

    /// A box the server made on `host` while its connection was `generation`: it is listed from
    /// now on, and kept if a read already under way doesn't list it yet.
    pub fn box_made(&mut self, host: &str, generation: u64, sandbox: Sandbox) {
        if let Some(h) = self.list.iter_mut().find(|h| h.id == host && h.generation == generation)
            && !h.boxes.iter().any(|x| x.id == sandbox.id)
        {
            // What caches were built from the list must be rebuilt, and a read already under way
            // (it may not list the box yet) must not take it away again.
            self.revision = self.revision.wrapping_add(1);
            h.rows_from_events = false;
            if h.refreshing {
                h.created_during_refresh.push(sandbox.clone());
            }
            h.boxes.push(sandbox);
        }
    }

    /// A box the person asked for on `host` (any connection): it replaces what was listed under
    /// its id, and is kept if a read under way doesn't list it yet.
    pub fn box_created(&mut self, host: &str, sandbox: Sandbox) {
        if let Some(mut h) = self.edit_inventory(host) {
            h.boxes.retain(|b| b.id != sandbox.id);
            if h.refreshing {
                h.created_during_refresh.push(sandbox.clone());
            }
            h.boxes.push(sandbox);
        }
    }

    /// A box is gone from `host` (purged, or removed by whoever made it).
    pub fn box_gone(&mut self, host: &str, id: &str) {
        if let Some(mut h) = self.edit_inventory(host) {
            h.boxes.retain(|b| b.id != id);
        }
    }

    /// Settings asked for this computer's boxes and they have loaded: the window may close.
    pub fn take_settings_boxes_ready(&mut self) -> bool {
        std::mem::take(&mut self.settings_boxes_ready)
    }

    /// The computer the person works on: the selected box's, else the scoped one, else the first.
    pub fn active(&self, prefs: &Prefs, selected: Option<&BoxRef>) -> Option<&Host> {
        selected
            .and_then(|r| self.find(&r.host))
            .or_else(|| prefs.scope.as_ref().and_then(|s| self.find(s)))
            .or_else(|| self.list.first())
    }

    /// How long until a computer's inventory is read again (§5.3); None when nothing is scheduled.
    pub fn inventory_interval(
        &self,
        host_id: &str,
        prefs: &Prefs,
        presence: Presence,
        selected: Option<&BoxRef>,
    ) -> Option<f64> {
        if prefs.discobox_refresh_policy.manual {
            return None;
        }
        let active = self.active(prefs, selected).is_some_and(|h| h.id == host_id);
        if self.find(host_id).is_some_and(|h| h.events.current) {
            let shown = prefs.scope.as_deref().is_none_or(|id| id == host_id);
            return Some(match presence {
                Presence::Focused if shown => 15.0,
                Presence::Focused | Presence::Visible if shown || active => 60.0,
                _ => 300.0,
            });
        }
        Some(match (presence, active) {
            (Presence::Focused, true) => 3.0,
            (Presence::Focused, false) => 10.0,
            (Presence::Visible, _) => 15.0,
            (Presence::Hidden, _) => 60.0,
        })
    }

    /// When the next clock of any computer fires.
    pub fn next_wake(&self, prefs: &Prefs, now: f64) -> Vec<f64> {
        let mut at = Vec::new();
        for h in &self.list {
            match &h.connection {
                Connection::Connected if !prefs.discobox_refresh_policy.manual => at.push(h.next_refresh),
                Connection::Recovering { retry_at, .. } if retry_at.is_finite() => {
                    at.push(*retry_at);
                    at.push(now.floor() + 1.0);
                }
                _ => {}
            }
        }
        at
    }

    /// The recovery banner counts down each second: a change only when a shown second moves, or
    /// every frame would be redrawn for as long as a computer is reconnecting.
    pub fn countdown_moved(&mut self, now: f64) -> bool {
        let counts: Vec<(String, u64)> =
            self.list.iter().filter_map(|h| Some((h.id.clone(), h.retry_in(now)?))).collect();
        let moved = counts != self.countdown_shown;
        self.countdown_shown = counts;
        moved
    }

    /// A read the app scheduled has come back: it counts against the computer's reads, unless the
    /// connection it was made on has been replaced (then nothing is applied).
    pub fn read_finished(&mut self, host: &str, generation: u64, scheduled: bool) -> bool {
        let Some(h) = self.find_mut(host).filter(|h| h.generation == generation) else { return false };
        if scheduled {
            h.reads.finish();
        }
        true
    }

    /// An answer for this connection of this computer is still wanted.
    pub fn is_current(&self, host: &str, generation: u64) -> bool {
        self.find(host).is_some_and(|h| h.generation == generation)
    }

    /// Whether the settings window is waiting on this computer's connection.
    fn waiting_on(&self, host: &str, generation: u64) -> bool {
        self.settings_connect.as_ref().is_some_and(|(id, attempt)| id == host && *attempt == generation)
    }
}

/// ×0.85–1.15, fixed per host and attempt so tests can bound it and hosts don't retry in step.
fn jitter(host: &str, attempt: u32) -> f64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (host, attempt, std::process::id()).hash(&mut h);
    0.85 + (h.finish() % 10_000) as f64 / 10_000.0 * 0.30
}
