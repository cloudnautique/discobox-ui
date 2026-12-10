//! The harness check (docs/design/new-shell/SPEC.md §6): Discobox starts a short-lived box on a
//! harness, asks its agent to say hello and reads the answer, then removes the box. It is not a
//! server test; each step says what it saw and a failure stops at its step with the reason.
//!
//! The hello is the box's first prompt, so nothing has to type into a terminal. Every step is a
//! job of its own and its result comes back as a `Msg`, so each lands as it happens and a stale
//! one (another connection, another run) is dropped, though the box it names is still removed.
//! One check runs per harness at a time.

use super::{Msg, State};
use crate::client::{Operation, Request, Result, SharedClient, decode};
use crate::model::{ExecList, Sandbox, Screen};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// The four steps, as the page lists them.
pub const STEPS: [&str; 4] =
    ["Start a harness-check box", "The harness starts", "Ask it to say hello", "Read its answer"];

/// What the agent is asked. It is also how step 3 finds it on the screen.
pub const HELLO: &str = "Say hello in one short sentence.";

/// The box's name in the inventory while the check runs.
pub const BOX_NAME: &str = "harness-check";

/// How long a step waits for what it needs before it fails.
const WAIT: Duration = if cfg!(test) { Duration::from_millis(40) } else { Duration::from_secs(90) };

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
    pub outcome: Outcome,
    /// What each finished step saw, in order.
    pub seen: Vec<String>,
    /// The step that failed and why.
    pub failure: Option<(usize, String)>,
    /// The check box was removed; or why it couldn't be.
    pub cleanup: Option<String>,
}

impl Check {
    /// The step in progress: the one after those that finished.
    pub fn now(&self) -> Option<usize> {
        (self.outcome == Outcome::Running).then_some(self.seen.len())
    }
}

#[derive(Default)]
pub struct Checks {
    runs: u64,
    by_harness: BTreeMap<(String, String), Check>,
}

impl Checks {
    pub fn get(&self, host: &str, harness: &str) -> Option<&Check> {
        self.by_harness.get(&(host.to_owned(), harness.to_owned()))
    }
}

pub enum Update {
    /// Step `step` finished with what it saw, and the box when this step made it.
    Step { host: String, generation: u64, harness: String, run: u64, step: usize, result: Result<Seen> },
    /// The box is gone, or why it isn't.
    Removed { host: String, generation: u64, harness: String, run: u64, result: Result<()> },
}

pub struct Seen {
    pub text: String,
    pub box_id: Option<String>,
}

fn pause() {
    std::thread::sleep(Duration::from_millis(if cfg!(test) { 1 } else { 1000 }));
}

/// Polls until `read` yields a value; fails with `timeout` after [`WAIT`].
fn until<T>(timeout: &str, mut read: impl FnMut() -> Result<Option<T>>) -> Result<T> {
    let start = Instant::now();
    loop {
        if let Some(value) = read()? {
            return Ok(value);
        }
        if start.elapsed() > WAIT {
            return Err(crate::client::ClientError::new(timeout));
        }
        pause();
    }
}

fn primary_exec(client: &SharedClient, project: &str, id: &str) -> Result<Option<String>> {
    let body = match client.perform(&Request::new(Operation::Execs).project(project).sandbox(id)) {
        Ok(body) => body,
        // Not running yet: the list isn't offered.
        Err(_) => return Ok(None),
    };
    let list = decode::<ExecList>(Operation::Execs, &body)?;
    Ok(list.execs.into_iter().find(|e| e.primary && e.status == "running").map(|e| e.id))
}

fn screen(client: &SharedClient, project: &str, id: &str, exec: &str) -> Result<Screen> {
    let body = client.perform(&Request::new(Operation::Screen).project(project).sandbox(id).exec(exec))?;
    decode(Operation::Screen, &body)
}

fn text(screen: &Screen) -> Vec<String> {
    screen.scrollback.iter().chain(&screen.lines).map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect()
}

fn clip(line: &str) -> String {
    let mut out: String = line.chars().take(72).collect();
    if line.chars().count() > 72 {
        out.push('…');
    }
    out
}

/// Runs one step. `box_id` is the check box once step 0 made it.
fn step(client: &SharedClient, project: &str, harness: &str, index: usize, box_id: &str) -> Result<Seen> {
    let seen = |text: String| Seen { text, box_id: None };
    match index {
        0 => {
            let mut request = Request::new(Operation::CreateBox).project(project);
            request.harness_id = Some(harness.to_owned());
            request.prompt = Some(HELLO.to_owned());
            let body = client.perform(&request)?;
            let created = decode::<Sandbox>(Operation::CreateBox, &body)?;
            // Named so it can be told apart while it exists; a failed rename changes nothing.
            let _ = client.perform(
                &Request::new(Operation::BoxAction)
                    .project(project)
                    .sandbox(&created.id)
                    .action("rename")
                    .named(BOX_NAME),
            );
            Ok(Seen { text: created.id.clone(), box_id: Some(created.id) })
        }
        1 => until("The harness didn't start within 90 seconds.", || {
            let body = client.perform(&Request::new(Operation::Sandbox).project(project).sandbox(box_id))?;
            let b = decode::<Sandbox>(Operation::Sandbox, &body)?;
            if b.runtime.state == "failed" {
                return Err(crate::client::ClientError::new("The box failed to start."));
            }
            primary_exec(client, project, box_id)
        })
        .map(|_| seen("Running".into())),
        2 => {
            let exec = until("The harness didn't start within 90 seconds.", || primary_exec(client, project, box_id))?;
            until("It never showed the hello within 90 seconds.", || {
                let screen = screen(client, project, box_id, &exec)?;
                Ok(text(&screen).into_iter().find(|l| l.contains(HELLO)).map(|l| clip(&l)))
            })
            .map(seen)
        }
        _ => {
            let exec = until("The harness didn't start within 90 seconds.", || primary_exec(client, project, box_id))?;
            until("It didn't answer within 90 seconds.", || {
                let screen = screen(client, project, box_id, &exec)?;
                let lines = text(&screen);
                // What follows the hello, ignoring the harness's own chrome (boxes and rules).
                let after = lines.iter().position(|l| l.contains(HELLO)).map(|at| &lines[at + 1..]);
                let answer = after.and_then(|rest| {
                    rest.iter().rev().find(|l| l.chars().any(char::is_alphanumeric) && !l.contains(HELLO))
                });
                Ok(answer.map(|l| clip(l)))
            })
            .map(seen)
        }
    }
}

/// An archived box is the only kind the desktop purges, so the check archives, then purges.
fn remove(client: &SharedClient, project: &str, box_id: &str) -> Result<()> {
    let action =
        |name: &str| client.perform(&Request::new(Operation::BoxAction).project(project).sandbox(box_id).action(name));
    action("archive")?;
    until("The box didn't archive within 90 seconds.", || {
        let body = client.perform(&Request::new(Operation::Sandbox).project(project).sandbox(box_id))?;
        Ok(decode::<Sandbox>(Operation::Sandbox, &body)?.is_archived().then_some(()))
    })?;
    action("purge").map(drop)
}

impl State {
    pub fn harness_check(&self, host: &str, harness: &str) -> Option<&Check> {
        self.shell.checks.get(host, harness)
    }

    /// *Run the check*. A harness that is already being checked, or isn't set up, isn't started.
    pub fn run_harness_check(&mut self, host: &str, harness: &str) {
        let Some(h) = self.host(host).filter(|h| h.connection.is_connected()) else { return };
        let generation = h.generation;
        if h.project_id.is_none() {
            return;
        }
        let ready = self
            .shell
            .configs(host)
            .and_then(|c| c.configs.as_ref())
            .is_some_and(|c| c.iter().any(|c| c.id == harness && c.configured != Some(false)));
        let key = (host.to_owned(), harness.to_owned());
        if !ready || self.shell.checks.by_harness.get(&key).is_some_and(|c| c.outcome == Outcome::Running) {
            return;
        }
        self.shell.checks.runs += 1;
        let run = self.shell.checks.runs;
        self.shell.checks.by_harness.insert(
            key,
            Check { run, generation, outcome: Outcome::Running, seen: Vec::new(), failure: None, cleanup: None },
        );
        self.spawn_check_step(host, harness, run, 0, String::new());
    }

    fn spawn_check_step(&mut self, host: &str, harness: &str, run: u64, index: usize, box_id: String) {
        let Some(h) = self.host(host) else { return };
        let (Some(project), client, generation) = (h.project_id.clone(), h.client.clone(), h.generation) else {
            return;
        };
        let (host, harness) = (host.to_owned(), harness.to_owned());
        self.jobs.spawn(move || {
            let result = step(&client, &project, &harness, index, &box_id);
            Msg::HarnessCheck(Update::Step { host, generation, harness, run, step: index, result })
        });
    }

    fn spawn_check_removal(&mut self, host: &str, harness: &str, run: u64, box_id: String) {
        let Some(h) = self.host(host) else { return };
        let (Some(project), client, generation) = (h.project_id.clone(), h.client.clone(), h.generation) else {
            return;
        };
        let (host, harness) = (host.to_owned(), harness.to_owned());
        self.jobs.spawn(move || {
            let result = remove(&client, &project, &box_id);
            Msg::HarnessCheck(Update::Removed { host, generation, harness, run, result })
        });
    }

    pub(super) fn apply_harness_check(&mut self, update: Update) {
        match update {
            Update::Step { host, generation, harness, run, step, result } => {
                let key = (host.clone(), harness.clone());
                let current = self
                    .shell
                    .checks
                    .by_harness
                    .get(&key)
                    .is_some_and(|c| c.run == run && c.generation == generation && c.seen.len() == step);
                if !current {
                    // The box this made still has to go.
                    if let Ok(Seen { box_id: Some(id), .. }) = result {
                        self.spawn_check_removal(&host, &harness, run, id);
                    }
                    return;
                }
                match result {
                    Ok(seen) => {
                        let check = self.shell.checks.by_harness.get_mut(&key).expect("current");
                        check.seen.push(seen.text);
                        if let Some(id) = seen.box_id {
                            self.shell.check_boxes.insert(key.clone(), id);
                        }
                        if step + 1 < STEPS.len() {
                            let id = self.shell.check_boxes.get(&key).cloned().unwrap_or_default();
                            self.spawn_check_step(&host, &harness, run, step + 1, id);
                        } else {
                            check.outcome = Outcome::Passed;
                            self.finish_check(&key, run);
                        }
                    }
                    Err(error) => {
                        let check = self.shell.checks.by_harness.get_mut(&key).expect("current");
                        check.outcome = Outcome::Failed;
                        check.failure = Some((step, error.message));
                        self.finish_check(&key, run);
                    }
                }
            }
            Update::Removed { host, generation, harness, run, result } => {
                let key = (host, harness);
                if let Some(check) =
                    self.shell.checks.by_harness.get_mut(&key).filter(|c| c.run == run && c.generation == generation)
                {
                    check.cleanup = result.err().map(|e| format!("The check box couldn't be removed: {}", e.message));
                }
            }
        }
    }

    /// The box is removed whether the check passed or failed.
    fn finish_check(&mut self, key: &(String, String), run: u64) {
        if let Some(id) = self.shell.check_boxes.remove(key) {
            self.spawn_check_removal(&key.0, &key.1, run, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Host;
    use crate::client::{Client, ClientError, DemoClient};
    use crate::prefs::Prefs;
    use crate::prefs::ShellLayout;
    use std::sync::{Arc, Mutex};

    /// The demo, with one operation made to go wrong and a record of what was asked.
    struct Wrapped {
        inner: DemoClient,
        break_it: Mutex<Option<Operation>>,
        quiet: Mutex<Option<&'static str>>,
        asked: Mutex<Vec<(Operation, Option<String>)>>,
    }

    impl Client for Wrapped {
        fn perform(&self, request: &Request) -> Result<Vec<u8>> {
            self.asked.lock().unwrap().push((request.operation, request.action.clone()));
            if *self.break_it.lock().unwrap() == Some(request.operation) {
                return Err(ClientError::new("Nothing answered."));
            }
            let body = self.inner.perform(request)?;
            let quiet = *self.quiet.lock().unwrap();
            match (request.operation, quiet) {
                // The harness shows the prompt and never answers.
                (Operation::Screen, Some("silent")) => {
                    let mut screen: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    screen["lines"] = serde_json::json!([format!("❯ {HELLO}")]);
                    Ok(serde_json::to_vec(&screen).unwrap())
                }
                // The harness never shows it.
                (Operation::Screen, Some("blank")) => {
                    let mut screen: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    screen["lines"] = serde_json::json!(["Loading…"]);
                    Ok(serde_json::to_vec(&screen).unwrap())
                }
                // The box fails to start.
                (Operation::Sandbox, Some("failed"))
                    if !self.asked.lock().unwrap().iter().any(|(_, a)| a.as_deref() == Some("archive")) =>
                {
                    let mut b: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    b["runtime"] = serde_json::json!({"state":"failed"});
                    Ok(serde_json::to_vec(&b).unwrap())
                }
                _ => Ok(body),
            }
        }
    }

    fn state() -> (State, Arc<Wrapped>) {
        let client = Arc::new(Wrapped {
            inner: DemoClient::new(true),
            break_it: Mutex::new(None),
            quiet: Mutex::new(None),
            asked: Mutex::default(),
        });
        let host = Host::new("demo", "Demo computer", "demo://", true, client.clone());
        let mut s = State::new(vec![host], Prefs::default());
        s.prefs.shell_layout = ShellLayout::Managers;
        s.jobs.set_inline(true);
        s.connect_all();
        for t in 0..4 {
            s.tick(f64::from(t));
        }
        (s, client)
    }

    fn run(s: &mut State) {
        s.run_harness_check("demo", "demo-harness");
        for t in 0..20 {
            s.tick(10.0 + f64::from(t));
        }
    }

    fn leftovers(s: &State) -> usize {
        let body = s.hosts[0].client.perform(&Request::new(Operation::Sandboxes).project("demo")).unwrap();
        decode::<crate::model::SandboxList>(Operation::Sandboxes, &body)
            .unwrap()
            .sandboxes
            .iter()
            .filter(|b| b.id.starts_with("demo-new-"))
            .count()
    }

    #[test]
    fn the_check_walks_its_four_steps_and_leaves_no_box() {
        let (mut s, _) = state();
        s.run_harness_check("demo", "demo-harness");
        assert_eq!(s.harness_check("demo", "demo-harness").unwrap().now(), Some(0), "it starts at the first step");
        run(&mut s);
        let check = s.harness_check("demo", "demo-harness").unwrap();
        assert_eq!(check.outcome, Outcome::Passed);
        assert_eq!(check.seen.len(), 4);
        assert_eq!(check.seen[3], "Ready for your next message.", "the answer is the line after the hello");
        assert!(check.cleanup.is_none());
        assert_eq!(leftovers(&s), 0, "the check box is archived and purged");
    }

    #[test]
    fn each_step_can_fail_and_the_box_is_still_removed() {
        for (step, break_it, quiet) in [
            (0, Some(Operation::CreateBox), None),
            (1, None, Some("failed")),
            (2, None, Some("blank")),
            (3, None, Some("silent")),
        ] {
            let (mut s, client) = state();
            *client.break_it.lock().unwrap() = break_it;
            *client.quiet.lock().unwrap() = quiet;
            run(&mut s);
            let check = s.harness_check("demo", "demo-harness").unwrap();
            assert_eq!(check.outcome, Outcome::Failed, "step {step}");
            assert_eq!(check.failure.as_ref().map(|f| f.0), Some(step), "it stops at step {step}");
            assert_eq!(check.seen.len(), step, "the steps before it passed");
            assert_eq!(leftovers(&s), 0, "step {step} leaves no box");
        }
    }

    #[test]
    fn one_check_runs_per_harness_at_a_time() {
        let (mut s, client) = state();
        s.run_harness_check("demo", "demo-harness");
        s.run_harness_check("demo", "demo-harness");
        let boxes = |client: &Wrapped| {
            client.asked.lock().unwrap().iter().filter(|(op, _)| *op == Operation::CreateBox).count()
        };
        assert_eq!(boxes(&client), 1);
        run(&mut s);
        s.run_harness_check("demo", "demo-harness");
        assert_eq!(boxes(&client), 2, "once it has finished it can run again");
        // Not set up: no box.
        s.run_harness_check("demo", "demo-unconfigured");
        assert_eq!(boxes(&client), 2);
    }

    #[test]
    fn a_stale_step_is_dropped_but_its_box_is_still_removed() {
        let (mut s, client) = state();
        s.run_harness_check("demo", "demo-harness");
        let generation = s.hosts[0].generation;
        // The connection moved on before the first step answered.
        s.shell.checks = Checks::default();
        s.hosts[0].generation = generation + 1;
        for t in 0..20 {
            s.tick(10.0 + f64::from(t));
        }
        assert!(s.harness_check("demo", "demo-harness").is_none());
        let asked = client.asked.lock().unwrap();
        assert!(asked.iter().any(|(op, action)| *op == Operation::BoxAction && action.as_deref() == Some("purge")));
    }

    #[test]
    fn onboarding_never_creates_a_box_on_a_computer_that_is_not_the_demo() {
        let (mut s, client) = state();
        run(&mut s);
        assert_eq!(s.harness_check("demo", "demo-harness").unwrap().outcome, Outcome::Passed);
        let creates = |client: &Wrapped| {
            client.asked.lock().unwrap().iter().filter(|(op, _)| *op == Operation::CreateBox).count()
        };
        let before = creates(&client);
        s.start_onboarding();
        for t in 0..4 {
            s.tick(50.0 + f64::from(t));
        }
        assert!(s.shell.onboarding.agent.is_none());
        assert!(s.shell.onboarding.error.as_deref().is_some_and(|e| e.contains("only runs in the demo")));
        assert_eq!(creates(&client), before, "no box was asked for");
        assert_eq!(leftovers(&s), 0);
    }
}
