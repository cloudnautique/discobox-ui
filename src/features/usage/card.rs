//! Which agents the sidebar's usage card shows, which window each shows and in what order
//! (docs/design/act5/SPEC.md §1). Words are the view's (`ui::psycho::usage_card`); this keeps the
//! numbers and the order, which must not swap as numbers tick.

use super::{Computer, Window};
use crate::cx::View;
use crate::features::harness::AgentKind;
use std::collections::{BTreeMap, BTreeSet};

/// The 5-hour window closes at 75% and every other at 90%: the limits the Usage tab uses.
pub const FIVE_HOUR: &str = "5-hour window";

pub fn limit(title: &str) -> f64 {
    if title == FIVE_HOUR { 75.0 } else { 90.0 }
}

/// Whether a window of this title at `used` percent is close to its limit: the one rule the side
/// panel and the Harnesses page share.
pub fn is_close(title: &str, used: f64) -> bool {
    used >= limit(title)
}

/// One agent the card can show: every window of the reading it was given, for its help, and
/// the one it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub agent: AgentKind,
    pub name: String,
    pub windows: Vec<Window>,
    /// The window with the highest pressure, the 5-hour one on a tie; `None` when every window's
    /// reset has passed (*Awaiting update*).
    pub shown: Option<usize>,
    /// `used / limit` of the shown window; 0 when awaiting an update.
    pub pressure: f64,
    /// At or over its limit.
    pub close: bool,
}

impl Agent {
    fn key(&self) -> (AgentKind, String) {
        (self.agent, self.name.clone())
    }

    pub fn of(agent: AgentKind, name: &str, windows: &[Window], now: i64) -> Self {
        let mut shown: Option<(usize, f64)> = None;
        for (i, w) in windows.iter().enumerate() {
            // A window whose reset has passed has no pressure and is never close.
            if w.reset.is_some_and(|at| at <= now) {
                continue;
            }
            let p = w.used / limit(&w.title);
            let better = match shown {
                None => true,
                Some((j, q)) => p > q || (p == q && w.title == FIVE_HOUR && windows[j].title != FIVE_HOUR),
            };
            if better {
                shown = Some((i, p));
            }
        }
        let close = shown.is_some_and(|(i, _)| is_close(&windows[i].title, windows[i].used));
        Agent {
            agent,
            name: name.to_owned(),
            windows: windows.to_vec(),
            shown: shown.map(|(i, _)| i),
            pressure: shown.map_or(0.0, |(_, p)| p),
            close,
        }
    }
}

/// A config's reading, and whether it is in use.
pub struct Candidate {
    pub agent: Agent,
    /// A running box on its computer runs it.
    pub running: bool,
    /// It is its computer's default harness.
    pub default: bool,
}

/// Every config in scope with a reading of at least one window.
pub fn candidates(v: &View, computers: &BTreeMap<String, Computer>, now: i64) -> Vec<Candidate> {
    let mut out = Vec::new();
    for h in v.scoped_hosts().filter(|h| h.connection().is_connected()) {
        let Some(computer) = computers.get(h.id()) else { continue };
        let Some(state) = v.configs(h.id()) else { continue };
        for c in state.configs().iter().flatten() {
            let Some(reading) = computer.snapshot.readings.get(&c.id).filter(|r| !r.windows.is_empty()) else {
                continue;
            };
            out.push(Candidate {
                agent: Agent::of(AgentKind::of(c), &c.name, &reading.windows, now),
                running: h.boxes().iter().any(|b| {
                    !b.is_archived() && b.is_running() && b.config.harness_config_id.as_deref() == Some(c.id.as_str())
                }),
                default: state.default().as_deref() == Some(c.id.as_str()),
            });
        }
    }
    out
}

/// The agents to show, unordered: each that a running box runs or that is close; else the
/// default harness's reading. One per agent and name, the reading with the highest pressure.
pub fn pick(candidates: Vec<Candidate>) -> Vec<Agent> {
    let fallback = candidates.iter().find(|c| c.default).map(|c| c.agent.clone());
    let kept: Vec<Agent> = candidates.into_iter().filter(|c| c.running || c.agent.close).map(|c| c.agent).collect();
    if kept.is_empty() {
        return fallback.into_iter().collect();
    }
    let mut merged: Vec<Agent> = Vec::new();
    for a in kept {
        match merged.iter_mut().find(|m| m.key() == a.key()) {
            Some(m) if a.pressure > m.pressure => *m = a,
            Some(_) => {}
            None => merged.push(a),
        }
    }
    merged
}

/// The order the card last showed, kept so rows don't swap as numbers tick: re-sorted only when
/// the set of agents changes or one crosses its limit.
#[derive(Default)]
pub struct Order {
    keys: Vec<(AgentKind, String)>,
    close: BTreeSet<(AgentKind, String)>,
}

impl Order {
    /// `agents` in the order to show them. Whether the order changed.
    pub fn arrange(&mut self, mut agents: Vec<Agent>) -> (Vec<Agent>, bool) {
        let set: BTreeSet<_> = agents.iter().map(Agent::key).collect();
        let close: BTreeSet<_> = agents.iter().filter(|a| a.close).map(Agent::key).collect();
        let same_set = set.len() == self.keys.len() && self.keys.iter().all(|k| set.contains(k));
        if same_set && close == self.close {
            agents.sort_by_key(|a| self.keys.iter().position(|k| *k == a.key()));
            return (agents, false);
        }
        // Highest pressure first; an agent awaiting an update keeps the place it had.
        let (mut waiting, mut live): (Vec<Agent>, Vec<Agent>) = agents.into_iter().partition(|a| a.shown.is_none());
        live.sort_by(|a, b| b.pressure.total_cmp(&a.pressure).then_with(|| a.name.cmp(&b.name)));
        waiting.sort_by_key(|a| self.keys.iter().position(|k| *k == a.key()).unwrap_or(usize::MAX));
        for a in waiting {
            let at = self.keys.iter().position(|k| *k == a.key()).unwrap_or(usize::MAX).min(live.len());
            live.insert(at, a);
        }
        let keys: Vec<_> = live.iter().map(Agent::key).collect();
        let changed = keys != self.keys;
        self.keys = keys;
        self.close = close;
        (live, changed)
    }
}

#[cfg(test)]
#[path = "card_tests.rs"]
mod tests;
