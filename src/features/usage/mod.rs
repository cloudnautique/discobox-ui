//! The usage shelf reads previously recorded quota data by computer and harness.

mod read;

use crate::app::{Msg, Presence};
use crate::cx::{Cx, View};
pub use read::{Page, Record, Snapshot, Window, unix_now};
use read::{REFUSED_SECONDS, collect};
use std::collections::BTreeMap;

/// What one computer's usage read brought back, and the connection it was asked of.
pub struct Reply {
    host: String,
    generation: u64,
    result: crate::client::Result<Snapshot>,
}

impl Reply {
    /// The connection it was asked of.
    pub fn asked_of(&self) -> (&str, u64) {
        (&self.host, self.generation)
    }
}

pub struct Computer {
    pub(crate) name: String,
    pub(crate) reading: bool,
    pub(crate) snapshot: Snapshot,
    pub(crate) error: Option<String>,
    generation: u64,
    next: f64,
}

#[derive(Default)]
pub struct Usage {
    computers: BTreeMap<String, Computer>,
}

impl Usage {
    pub fn computers(&self) -> &BTreeMap<String, Computer> {
        &self.computers
    }

    /// What tests arrange on the computers' readings.
    #[cfg(test)]
    pub fn computers_mut(&mut self) -> &mut BTreeMap<String, Computer> {
        &mut self.computers
    }

    /// Any computer is being read.
    pub fn reading(&self) -> bool {
        self.computers.values().any(|c| c.reading)
    }

    fn next_wake(&self) -> Option<f64> {
        self.computers.values().filter(|h| !h.reading && h.next.is_finite()).map(|h| h.next).reduce(f64::min)
    }

    fn interval(&self, v: &View) -> Option<f64> {
        let policy = v.prefs.discobox_refresh_policy;
        // The pill bar and panel show the reading on every box, so it is read always.
        if policy.manual || policy.pause_usage {
            return None;
        }
        match v.presence {
            Presence::Focused => Some(20.0),
            Presence::Visible => Some(60.0),
            Presence::Hidden => None,
        }
    }

    /// When the next read is due.
    pub fn wake(&self, v: &View) -> Option<f64> {
        self.interval(v)?;
        self.next_wake()
    }

    /// Starts the reads that are due (all of them if `manual`). Whether anything the person sees
    /// changed.
    pub fn tick(&mut self, cx: &mut Cx, now: f64, manual: bool) -> bool {
        let prior = self.computers.len();
        let hosts = cx.hosts();
        self.computers.retain(|id, state| {
            hosts.iter().any(|host| {
                host.id() == *id && host.connection().is_connected() && state.generation == host.generation()
            })
        });
        let mut changed = prior != self.computers.len();
        if self.interval(&cx.view()).is_none() && !manual {
            return changed;
        }
        let mut reads = Vec::new();
        for host in cx.hosts().iter().filter(|h| h.connection().is_connected() && h.loaded()) {
            let Some(api) = host.api() else { continue };
            let state = self.computers.entry(host.id().to_owned()).or_insert_with(|| Computer {
                name: host.name().to_owned(),
                reading: false,
                snapshot: Snapshot::default(),
                generation: host.generation(),
                next: now,
                error: None,
            });
            state.name = host.name().to_owned();
            if state.reading || state.next > now {
                continue;
            }
            let boxes: BTreeMap<_, _> = host
                .boxes()
                .iter()
                .filter_map(|b| Some((b.id.clone(), (b.config.harness_config_id.clone()?, b.pool_id.clone()))))
                .collect();
            state.reading = true;
            changed = true;
            reads.push((api, boxes, host.id().to_owned(), host.generation(), state.snapshot.clone()));
        }
        for (api, boxes, host, generation, snapshot) in reads {
            cx.spawn(move || {
                let result = collect(&api, &boxes, snapshot, now);
                Msg::Usage(Reply { host, generation, result })
            });
        }
        changed
    }

    /// What a read brought back.
    pub fn apply(&mut self, cx: &mut Cx, reply: Reply, now: f64) {
        let interval = self.interval(&cx.view()).unwrap_or(20.0);
        let Some(computer) = self.computers.get_mut(&reply.host).filter(|c| c.generation == reply.generation) else {
            return;
        };
        computer.reading = false;
        computer.next = now + interval;
        match reply.result {
            Ok(snapshot) => {
                computer.snapshot = snapshot;
                computer.error = None;
            }
            Err(error) => {
                // A sign-in that is refused isn't let in a few seconds later: ask again in five minutes.
                if matches!(error.http_status, Some(401 | 403)) {
                    computer.next = now + REFUSED_SECONDS;
                }
                computer.error = Some(format!("Usage unavailable: {}", error.message));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::app::State;

    #[test]
    fn demo_usage_stays_attached_to_the_recording_harness() {
        let mut state = State::new(vec![crate::hosts::demo()], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..6 {
            state.tick(0.0);
        }
        let c = &state.usage.computers["demo"];
        let reading = &c.snapshot.readings["demo-harness"];
        assert_eq!(reading.windows.iter().map(|w| w.used).collect::<Vec<_>>(), vec![38.0, 62.0]);
    }

    /// The only gate on usage reads: the window is shown (not hidden) and reads are neither manual
    /// nor paused for usage. A closed sidebar or a tucked panel doesn't stop them.
    #[test]
    fn usage_is_read_whenever_the_window_shows_unless_reads_are_manual_or_paused() {
        let mut state = State::new(vec![crate::hosts::demo()], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..6 {
            state.tick(0.0);
        }
        assert!(state.usage_wake().is_some(), "a normal window reads usage");
        state.prefs.sidebar_visible = false;
        assert!(state.usage_wake().is_some(), "a hidden sidebar doesn't pause it");
        state.prefs.discobox_refresh_policy.pause_usage = true;
        assert!(state.usage_wake().is_none(), "pause usage stops the reads");
        state.prefs.discobox_refresh_policy.pause_usage = false;
        state.prefs.discobox_refresh_policy.manual = true;
        assert!(state.usage_wake().is_none(), "manual refresh stops the scheduled reads");
        state.prefs.discobox_refresh_policy.manual = false;
        assert!(state.usage_wake().is_some());
        state.prefs.discobox_refresh_policy.pause_details = true;
        assert!(state.usage_wake().is_some(), "pausing details leaves usage alone");
    }
}
