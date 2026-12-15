//! The harness check (docs/design/new-shell/SPEC.md §6): Discobox starts a short-lived box on a
//! harness, asks its agent to say hello and reads the answer, then removes the box. It is not a
//! server test; each step says what it saw and a failure stops at its step with the reason.
//!
//! The hello is the box's first prompt, so nothing has to type into a terminal. Every step is a
//! job of its own and its result comes back as a `Msg`, so each lands as it happens and a stale
//! one (another connection, another run) is dropped, though the box it names is still removed.
//! One check runs per harness at a time.

use super::{Harness, HarnessMsg};
use crate::app::Msg;
use crate::client::{Result, SharedClient};
use crate::cx::Cx;
use crate::model::Screen;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

mod steps;
use crate::cx::Effect;
pub(super) use steps::remove;
use steps::*;
#[cfg(test)]
mod tests;

/// The four steps, as the page lists them.
pub const STEPS: [&str; 4] =
    ["Start a harness-check box", "The harness starts", "Ask it to say hello", "Read its answer"];

/// What the agent is asked. It is also how step 3 finds it on the screen.
pub const HELLO: &str = "Say hello in one short sentence.";

/// The box's name in the inventory while the check runs.
pub const BOX_NAME: &str = "harness-check";

/// The tag on a check box.
pub const TAG: &str = "harness-check";

/// How long after it started a check box may live before this desktop removes it. A check takes a
/// few minutes at most (four steps, each waiting up to 90 s).
pub const EXPIRES_AFTER: i64 = 30 * 60;

/// What the tag records: which desktop made the check, and the Unix time it started.
fn tag_value(now: i64) -> String {
    format!("{}:{now}", crate::ledger::desktop_id())
}

/// What to do with a box the sweep found.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    /// This session's own check is using it, or another's may still be running.
    Leave,
    /// This desktop's own check, started long enough ago to be over.
    Expired,
    /// Another desktop's check (whatever its age): not ours to remove, only to list.
    Elsewhere,
    /// Named or tagged like a check box but nothing records that a check made it.
    Unproven,
}

/// Whether a box is a leftover check box. Only a tag whose value is a start time proves it; a
/// name never does, and a tag with no time (an earlier build's, or anyone's) doesn't either.
fn classify(tag: Option<&str>, name: Option<&str>, now: i64) -> Option<Found> {
    match tag {
        Some(value) => Some(match value.trim().split_once(':').map(|(id, t)| (id, t.parse::<i64>())) {
            Some((id, Ok(started))) if id == crate::ledger::desktop_id() => {
                if now - started >= EXPIRES_AFTER {
                    Found::Expired
                } else {
                    Found::Leave
                }
            }
            Some((id, Ok(_))) if !id.is_empty() => Found::Elsewhere,
            _ => Found::Unproven,
        }),
        None => (name == Some(BOX_NAME)).then_some(Found::Unproven),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Running,
    Passed,
    Failed,
}

/// A check in progress or finished. The last one for a harness stays until it is run again.
#[derive(Clone, Debug)]
pub struct Check {
    run: u64,
    generation: u64,
    outcome: Outcome,
    /// What each finished step saw, in order.
    seen: Vec<String>,
    /// The step that failed and why.
    failure: Option<(usize, String)>,
    /// The check box was removed; or why it couldn't be.
    cleanup: Option<String>,
}

impl Check {
    pub fn outcome(&self) -> Outcome {
        self.outcome
    }

    /// What each finished step saw, in order.
    pub fn seen(&self) -> &[String] {
        &self.seen
    }

    /// The step that failed and why.
    pub fn failure(&self) -> &Option<(usize, String)> {
        &self.failure
    }

    /// The check box was removed; or why it couldn't be.
    pub fn cleanup(&self) -> &Option<String> {
        &self.cleanup
    }

    /// The step in progress: the one after those that finished.
    pub fn now(&self) -> Option<usize> {
        (self.outcome == Outcome::Running).then_some(self.seen.len())
    }
}

#[derive(Default)]
pub(super) struct Checks {
    runs: u64,
    by_harness: BTreeMap<(String, String), Check>,
}

impl Checks {
    pub(super) fn get(&self, host: &str, harness: &str) -> Option<&Check> {
        self.by_harness.get(&(host.to_owned(), harness.to_owned()))
    }
}

pub enum Update {
    /// Step `step` finished with what it saw, and the box when this step made it.
    Step {
        host: String,
        generation: u64,
        harness: String,
        run: u64,
        step: usize,
        /// The client and project the step ran against, so a box it made is removed there even if
        /// the connection has moved on.
        client: SharedClient,
        project: String,
        result: Result<Seen>,
    },
    /// The box is gone, or why it isn't.
    Removed { host: String, generation: u64, harness: String, run: u64, box_id: String, result: Result<()> },
}

pub struct Seen {
    pub text: String,
    pub box_id: Option<String>,
}

impl Harness {
    /// A check that passed, without running one (tests).
    #[cfg(test)]
    pub(crate) fn mark_passed(&mut self, host: &str, harness: &str, generation: u64) {
        self.checks.runs += 1;
        let run = self.checks.runs;
        self.checks.by_harness.insert(
            (host.to_owned(), harness.to_owned()),
            Check { run, generation, outcome: Outcome::Passed, seen: Vec::new(), failure: None, cleanup: None },
        );
    }

    pub fn check(&self, host: &str, harness: &str) -> Option<&Check> {
        self.checks.get(host, harness)
    }

    /// *Run the check*. A harness that is already being checked, or isn't set up, isn't started.
    pub fn run_check(&mut self, cx: &mut Cx, host: &str, harness: &str) {
        let (generation, ready) = {
            let v = cx.view();
            let Some(h) = v.host(host).filter(|h| h.connection().is_connected()) else { return };
            if h.project_id().is_none() {
                return;
            }
            let ready = self
                .configs(host)
                .and_then(|c| c.configs().as_ref())
                .is_some_and(|c| c.iter().any(|c| c.id == harness && c.configured != Some(false)));
            (h.generation(), ready)
        };
        let key = (host.to_owned(), harness.to_owned());
        if !ready || self.checks.by_harness.get(&key).is_some_and(|c| c.outcome == Outcome::Running) {
            return;
        }
        self.checks.runs += 1;
        let run = self.checks.runs;
        self.checks.by_harness.insert(
            key,
            Check { run, generation, outcome: Outcome::Running, seen: Vec::new(), failure: None, cleanup: None },
        );
        self.spawn_check_step(cx, host, harness, run, 0, String::new());
    }

    fn spawn_check_step(&self, cx: &mut Cx, host: &str, harness: &str, run: u64, index: usize, box_id: String) {
        let Some(h) = cx.host(host) else { return };
        let (Some(project), client, generation) =
            (h.project_id().map(str::to_owned), h.transport().clone(), h.generation())
        else {
            return;
        };
        let (host, harness) = (host.to_owned(), harness.to_owned());
        cx.spawn(move || {
            let result = step(&client, &project, &harness, index, &box_id);
            Msg::from(HarnessMsg::Check(Update::Step {
                host,
                generation,
                harness,
                run,
                step: index,
                client,
                project,
                result,
            }))
        });
    }

    fn spawn_check_removal(&self, cx: &mut Cx, host: &str, harness: &str, run: u64, box_id: String) {
        let Some(h) = cx.host(host) else { return };
        let (Some(project), client, generation) =
            (h.project_id().map(str::to_owned), h.transport().clone(), h.generation())
        else {
            return;
        };
        self.spawn_removal_on(cx, client, project, generation, host, harness, run, box_id);
    }

    /// Removes a check's box through the client and project it was made with.
    #[allow(clippy::too_many_arguments)]
    fn spawn_removal_on(
        &self,
        cx: &mut Cx,
        client: SharedClient,
        project: String,
        generation: u64,
        host: &str,
        harness: &str,
        run: u64,
        box_id: String,
    ) {
        let removal =
            crate::features::boxes::destroy::authorise(cx, host, &box_id, crate::features::boxes::Reason::HarnessCheck);
        let (host, harness) = (host.to_owned(), harness.to_owned());
        cx.spawn(move || {
            let result = remove(&client, &project, removal.as_ref());
            Msg::from(HarnessMsg::Check(Update::Removed { host, generation, harness, run, box_id, result }))
        });
    }

    pub(super) fn apply_check(&mut self, cx: &mut Cx, update: Update) {
        match update {
            Update::Step { host, generation, harness, run, step, client, project, result } => {
                // This desktop made that box, for a check: only a box in the ledger is ever purged
                // by the sweep, whatever its tag says.
                if let Ok(Seen { box_id: Some(id), .. }) = &result
                    && let Some(address) = cx.host(&host).map(|h| h.server_key())
                {
                    cx.record_made(address, id.clone(), crate::ledger::Purpose::Check);
                }
                let key = (host.clone(), harness.clone());
                // Still this run, and still the connection it started on: a computer that has
                // disconnected since, or reconnected, takes no further step of it.
                let current = host_is_live(cx, &host, generation)
                    && self
                        .checks
                        .by_harness
                        .get(&key)
                        .is_some_and(|c| c.run == run && c.generation == generation && c.seen.len() == step);
                if !current {
                    // The box this made still has to go, through the client that made it.
                    if let Ok(Seen { box_id: Some(id), .. }) = result {
                        self.spawn_removal_on(cx, client, project, generation, &host, &harness, run, id);
                    }
                    return;
                }
                match result {
                    Ok(seen) => {
                        let check = self.checks.by_harness.get_mut(&key).expect("current");
                        check.seen.push(seen.text);
                        if let Some(id) = seen.box_id {
                            self.check_boxes.insert(key.clone(), id);
                        }
                        if step + 1 < STEPS.len() {
                            let id = self.check_boxes.get(&key).cloned().unwrap_or_default();
                            self.spawn_check_step(cx, &host, &harness, run, step + 1, id);
                        } else {
                            check.outcome = Outcome::Passed;
                            self.finish_check(cx, &key, run);
                        }
                    }
                    Err(error) => {
                        let check = self.checks.by_harness.get_mut(&key).expect("current");
                        check.outcome = Outcome::Failed;
                        check.failure = Some((step, error.message));
                        self.finish_check(cx, &key, run);
                    }
                }
            }
            Update::Removed { host, generation, harness, run, box_id, result } => {
                // A box that is gone leaves the ledger; one that couldn't be removed stays in it.
                if result.is_ok()
                    && let Some(h) = cx.host(&host)
                {
                    cx.emit(Effect::LedgerForget { address: h.server_key(), id: box_id });
                }
                let key = (host, harness);
                if let Some(check) =
                    self.checks.by_harness.get_mut(&key).filter(|c| c.run == run && c.generation == generation)
                {
                    check.cleanup = result.err().map(|e| format!("The check box couldn't be removed: {}", e.message));
                }
            }
        }
    }

    /// Boxes a check made and never removed (the app quit, or a purge failed). Each is archived and
    /// purged once per connection, but only when something records that a check made it and that
    /// the check is over: the tag's value is a start time at least `EXPIRES_AFTER` ago. A box this
    /// session's check is using, and a tagged one that may still be running on another desktop, are
    /// left. A box that is only *named* `harness-check`, or tagged with no time, is never purged:
    /// it is listed in a notice for the person to deal with.
    pub(super) fn sweep(&mut self, cx: &mut Cx) {
        self.drop_stale_checks(cx);
        let hosts: Vec<(String, u64)> = cx
            .hosts()
            .iter()
            .filter(|h| h.connection().is_connected() && h.loaded())
            .map(|h| (h.id().to_owned(), h.generation()))
            .collect();
        let now = chrono::Utc::now().timestamp();
        for (host, generation) in hosts {
            if !self.check_swept.insert((host.clone(), generation)) {
                continue;
            }
            let Some(h) = cx.host(&host) else { continue };
            let (Some(project), client) = (h.project_id().map(str::to_owned), h.transport().clone()) else { continue };
            let in_use: Vec<&String> = self.check_boxes.values().collect();
            let address = h.server_key();
            let ledger = cx.view().ledger;
            let mut expired: Vec<String> = Vec::new();
            let mut earlier_build = 0usize;
            let mut unproven: Vec<String> = Vec::new();
            let mut elsewhere = 0usize;
            let signing_in = self.signin_box_id().map(str::to_owned);
            let mut signins = 0usize;
            for b in h.boxes().iter().filter(|b| !in_use.contains(&&b.id) && !b.is_deleted()) {
                let name = b.meta.as_ref().and_then(|m| m.name.as_deref());
                // A sign-in box that isn't this session's was left by one that ended unfinished.
                if b.tag(super::signin::TAG).is_some()
                    && !b.is_archived()
                    && signing_in.as_deref() != Some(b.id.as_str())
                {
                    signins += 1;
                }
                match classify(b.tag(TAG), name, now) {
                    // Over, by its tag, and this desktop recorded making it: removed. Over by its
                    // tag alone (an earlier build's, or anyone's): never, only listed, once.
                    Some(Found::Expired) if ledger.has(&address, &b.id, crate::ledger::Purpose::Check) => {
                        expired.push(b.id.clone())
                    }
                    Some(Found::Expired) => {
                        if self.leftovers_listed.insert((host.clone(), b.id.clone())) {
                            earlier_build += 1;
                        }
                    }
                    Some(Found::Unproven) => unproven.push(name.map_or(b.id.clone(), str::to_owned)),
                    Some(Found::Elsewhere) => elsewhere += 1,
                    Some(Found::Leave) | None => {}
                }
            }
            for id in expired {
                let (client, project, host) = (client.clone(), project.clone(), host.clone());
                let removal = crate::features::boxes::destroy::authorise(
                    cx,
                    &host,
                    &id,
                    crate::features::boxes::Reason::HarnessCheck,
                );
                cx.spawn(move || {
                    let result = remove(&client, &project, removal.as_ref());
                    // Run 0 belongs to no check: nothing shows it, but the host is read again.
                    Msg::from(HarnessMsg::Check(Update::Removed {
                        host,
                        generation,
                        harness: String::new(),
                        run: 0,
                        box_id: id,
                        result,
                    }))
                });
            }
            let mut notice: Vec<String> = Vec::new();
            if !unproven.is_empty() {
                let n = unproven.len();
                notice.push(format!(
                    "{n} box{} named or tagged “harness-check” {} left alone: nothing records that Discobox made {}. Archive {} yourself if {} not yours.",
                    if n == 1 { "" } else { "es" },
                    if n == 1 { "was" } else { "were" },
                    if n == 1 { "it" } else { "them" },
                    if n == 1 { "it" } else { "them" },
                    if n == 1 { "it is" } else { "they are" },
                ));
            }
            if earlier_build > 0 {
                notice.push(format!(
                    "{earlier_build} left over from an earlier version of Discobox {} not removed: nothing records that this desktop made {}. Archive {} yourself if {} finished.",
                    if earlier_build == 1 { "is" } else { "are" },
                    if earlier_build == 1 { "it" } else { "them" },
                    if earlier_build == 1 { "it" } else { "them" },
                    if earlier_build == 1 { "it is" } else { "they are" },
                ));
            }
            if elsewhere > 0 {
                notice.push(format!(
                    "{elsewhere} harness check {} from another desktop {} left alone, however old. Archive {} yourself if {} finished.",
                    if elsewhere == 1 { "box" } else { "boxes" },
                    if elsewhere == 1 { "was" } else { "were" },
                    if elsewhere == 1 { "it" } else { "them" },
                    if elsewhere == 1 { "it is" } else { "they are" },
                ));
            }
            if signins > 0 {
                notice.push(format!(
                    "{signins} sign-in {} {} left over from an earlier sign-in. Archive {} yourself if you aren’t signing in.",
                    if signins == 1 { "box" } else { "boxes" },
                    if signins == 1 { "is" } else { "are" },
                    if signins == 1 { "it" } else { "them" },
                ));
            }
            if !notice.is_empty() {
                cx.notice(notice.join(" "), false);
            }
        }
    }

    /// A check still running on a connection that has since ended will never get its answers (they
    /// are dropped), so it is forgotten and the harness can be checked again. Its box is no longer
    /// in use: the sweep removes it once its tag says the check is over.
    fn drop_stale_checks(&mut self, cx: &Cx) {
        let stale: Vec<(String, String)> = self
            .checks
            .by_harness
            .iter()
            .filter(|(key, c)| c.outcome == Outcome::Running && !host_is_live(cx, &key.0, c.generation))
            .map(|(key, _)| key.clone())
            .collect();
        for key in stale {
            self.checks.by_harness.remove(&key);
            // Its box is known from the first step: it is kept to be removed, not forgotten.
            if let Some(id) = self.check_boxes.remove(&key) {
                self.retired.push((key.0.clone(), id));
            }
        }
    }

    /// The boxes of abandoned checks, on the computers that are connected again. The answer is
    /// run 0's: nothing shows it; a box that can't be removed now is left to the sweep.
    pub(super) fn remove_retired(&mut self, cx: &mut Cx) {
        let (ready, waiting): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.retired).into_iter().partition(|(host, _)| {
                cx.host(host).is_some_and(|h| h.connection().is_connected() && h.project_id().is_some())
            });
        self.retired = waiting;
        for (host, id) in ready {
            let Some(h) = cx.host(&host) else { continue };
            let (Some(project), client, generation) =
                (h.project_id().map(str::to_owned), h.transport().clone(), h.generation())
            else {
                continue;
            };
            self.spawn_removal_on(cx, client, project, generation, &host, "", 0, id);
        }
    }

    /// The box is removed whether the check passed or failed.
    fn finish_check(&mut self, cx: &mut Cx, key: &(String, String), run: u64) {
        if let Some(id) = self.check_boxes.remove(key) {
            self.spawn_check_removal(cx, &key.0, &key.1, run, id);
        }
    }
}

fn host_is_live(cx: &Cx, host: &str, generation: u64) -> bool {
    cx.host(host).is_some_and(|h| h.connection().is_connected() && h.generation() == generation)
}
