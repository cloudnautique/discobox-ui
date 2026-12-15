//! Signing a harness in from the app (docs/design/new-shell/RESEARCH-8-10.md, item 8), the way
//! the CLI does it: a box of its own on the harness, its terminal live in the app so the person
//! runs the harness's own login there, then the server's *harness config change* is saved so
//! every box on that harness has the login, and the box is removed.
//!
//! Nothing is saved until the person presses *Save this sign-in*, and what is saved is the
//! candidate the app showed (its id and fingerprint go back with the request). The sign-in box is
//! removed whether the sign-in was saved or cancelled.

use super::Harness;
use crate::app::{BoxRef, Msg};
use crate::client::{Operation, Request, Result, decode};
use crate::cx::{Cx, Effect, View};
use crate::features::shell::Page;
use crate::harness_management::{candidate, saveable};
use crate::model::Sandbox;
use serde_json::{Value, json};
use std::collections::BTreeMap;

mod flow;

/// The tag on a sign-in box.
pub const TAG: &str = "signin";

/// How often the box's pending change is read while the person signs in.
pub(super) const POLL_SECONDS: f64 = 3.0;
/// How long a computer that can't watch a harness is given before the app says so.
pub(super) const UNSUPPORTED_SECONDS: f64 = 10.0;

/// Where a sign-in stands.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Phase {
    /// Making the box.
    Starting,
    /// The terminal is open and the person is signing in; the box's changes are watched.
    Signing,
    /// The server has a pending change: *Save this sign-in*.
    Ready,
    /// The save is under way.
    Saving,
    /// The box is being removed, after a save or a cancel.
    Removing,
}

/// What *Try again* does, after a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    Start,
    Save,
    Remove,
}

/// How the sign-in ends once its box is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Saved,
    Cancelled,
}

pub struct SignIn {
    host: String,
    /// The harness being signed in.
    harness: String,
    name: String,
    phase: Phase,
    box_id: Option<String>,
    /// Plain words for what went wrong, with what *Try again* does.
    error: Option<(Retry, String)>,
    /// The last pending change the server showed: its fingerprint and the change itself.
    preview: Option<(String, Value)>,
    /// The computer says it can't watch this harness.
    unsupported: bool,
    /// The terminal goes live, with the keyboard in it, once the box runs.
    go_live: bool,
    generation: u64,
    run: u64,
    reading: bool,
    /// The latest read or save started. An answer that carries any other is a stale one.
    op: u64,
    next: f64,
    started: f64,
    ending: Option<Ending>,
    /// The page *Cancel* and a finished sign-in return to.
    from: Page,
    /// The sign-in boxes this desktop had recorded on this computer when the flow began: left by
    /// earlier flows, so never this flow's own, whatever their name and tag say.
    earlier: Vec<String>,
}

#[derive(Default)]
pub(super) struct Flow {
    pub(super) current: Option<SignIn>,
    runs: u64,
}

pub enum Update {
    /// `server` is whom the create was asked of (`Host::server_key`): a box it made is recorded
    /// under that server whatever connection the answer comes back on.
    Created {
        host: String,
        generation: u64,
        server: String,
        run: u64,
        result: Result<Box<Sandbox>>,
    },
    Changes {
        host: String,
        generation: u64,
        run: u64,
        op: u64,
        result: Result<(String, Value)>,
    },
    Saved {
        host: String,
        generation: u64,
        run: u64,
        op: u64,
        result: Result<()>,
    },
    /// `orphan` is the id of a box a sign-in made after the person had left it (run 0).
    Removed {
        host: String,
        generation: u64,
        run: u64,
        orphan: Option<String>,
        result: Result<()>,
    },
}

impl SignIn {
    /// What a pending change the box showed was, set by hand.
    #[cfg(test)]
    pub(crate) fn set_preview(&mut self, preview: Option<(String, Value)>) {
        self.preview = preview;
    }

    /// The answer to making the box was lost: the flow doesn't know it, and *Try again* looks.
    #[cfg(test)]
    pub(crate) fn lose_the_box(&mut self) {
        self.box_id = None;
        self.phase = Phase::Starting;
        self.error = Some((Retry::Start, "The connection changed. Try again.".into()));
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    /// The harness being signed in.
    pub fn harness(&self) -> &str {
        &self.harness
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn box_id(&self) -> &Option<String> {
        &self.box_id
    }

    /// Plain words for what went wrong, with what *Try again* does.
    pub fn error(&self) -> &Option<(Retry, String)> {
        &self.error
    }

    /// The last pending change the server showed: its fingerprint and the change itself.
    pub fn preview(&self) -> &Option<(String, Value)> {
        &self.preview
    }

    /// The computer says it can't watch this harness.
    pub fn unsupported(&self) -> bool {
        self.unsupported
    }

    pub fn run(&self) -> u64 {
        self.run
    }

    pub fn op(&self) -> u64 {
        self.op
    }

    pub fn target(&self) -> Option<BoxRef> {
        self.box_id.as_ref().map(|id| BoxRef::new(&self.host, id))
    }

    /// What is about to be saved, as lines: each credential with what kind it is and the hosts it
    /// goes to, then every settings file by path. Never a value. The box wrote all of it, so each
    /// part is cleaned and cut short.
    pub fn summary(&self) -> Vec<String> {
        let Some((_, changes)) = &self.preview else { return Vec::new() };
        let clean = |v: &Value, limit| crate::activity::clean_text(v.as_str().unwrap_or_default(), limit);
        let mut lines = Vec::new();
        for c in changes["credentials"].as_array().into_iter().flatten() {
            let who = ["account", "provider", "envName"]
                .iter()
                .map(|k| clean(&c[*k], 60))
                .find(|v| !v.is_empty())
                .unwrap_or_else(|| "A".to_owned());
            let kind = if c["type"] == "oauth" { "sign-in" } else { "credential" };
            let ty =
                Some(clean(&c["type"], 24)).filter(|t| !t.is_empty()).map_or(String::new(), |t| format!(" · type {t}"));
            let mut hosts: Vec<String> = c["hosts"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(
                    c["routes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .flat_map(|r| r["hosts"].as_array().into_iter().flatten()),
                )
                .map(|h| clean(h, 80))
                .chain(Some(clean(&c["host"], 80)))
                .filter(|h| !h.is_empty())
                .collect();
            hosts.sort();
            hosts.dedup();
            let to = if hosts.is_empty() { "hosts not stated".to_owned() } else { format!("for {}", hosts.join(", ")) };
            lines.push(format!("{who} {kind}{ty} · {to}"));
        }
        for f in changes["files"].as_array().into_iter().flatten() {
            let path = clean(&f["path"], 120);
            lines.push(if path.is_empty() {
                "A settings file (no path given)".to_owned()
            } else {
                format!("File {path}")
            });
        }
        lines
    }
}
