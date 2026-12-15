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

/// The tag on a check box.
pub const TAG: &str = "harness-check";

/// How long after it started a check box may live before this desktop removes it. A check takes a
/// few minutes at most (four steps, each waiting up to 90 s).
pub const EXPIRES_AFTER: i64 = 30 * 60;

/// This desktop's own ID, kept in the state directory so a later run knows its earlier checks.
/// It is not a secret: it only tells this desktop's check boxes from another's.
fn desktop_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        use std::hash::{BuildHasher, Hasher};
        let fresh = || {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default() as u128);
            h.write_u32(std::process::id());
            format!("d{:016x}", h.finish())
        };
        // A test never reads or writes the person's state directory.
        if cfg!(test) {
            return fresh();
        }
        let path = dirs::state_dir().or_else(dirs::data_local_dir).map(|d| d.join("discobox").join("desktop-id"));
        let Some(path) = path else { return fresh() };
        if let Ok(text) = std::fs::read_to_string(&path)
            && let id = text.trim()
            && id.len() >= 8
            && id.chars().all(|c| c.is_ascii_alphanumeric())
        {
            return id.to_owned();
        }
        let id = fresh();
        let _ = path.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&path, &id);
        id
    })
}

/// What the tag records: which desktop made the check, and the Unix time it started.
fn tag_value(now: i64) -> String {
    format!("{}:{now}", desktop_id())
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
            Some((id, Ok(started))) if id == desktop_id() => {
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
    let result = run_step(client, project, harness, index, box_id);
    match &result {
        // What the harness showed is never logged: its screen can hold anything that was typed.
        Ok(_) => crate::diag::log("check", format!("{harness} step {index} passed")),
        Err(e) => crate::diag::log("check", format!("{harness} step {index} FAILED: {}", e.message)),
    }
    result
}

fn run_step(client: &SharedClient, project: &str, harness: &str, index: usize, box_id: &str) -> Result<Seen> {
    let seen = |text: String| Seen { text, box_id: None };
    match index {
        0 => {
            let mut request = Request::new(Operation::CreateBox).project(project);
            request.harness_id = Some(harness.to_owned());
            request.prompt = Some(HELLO.to_owned());
            let body = client.perform(&request)?;
            let created = decode::<Sandbox>(Operation::CreateBox, &body)?;
            // Named and tagged so it can be told apart while it exists, and found and removed if
            // the app stops before it does; a failed rename changes nothing.
            let mut meta = Request::new(Operation::BoxAction).project(project).sandbox(&created.id).action("meta");
            meta.name = Some(BOX_NAME.to_owned());
            meta.tags = Some(BTreeMap::from([(TAG.to_owned(), tag_value(chrono::Utc::now().timestamp()))]));
            let _ = client.perform(&meta);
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
                let lines = text(&screen);
                let found = lines.iter().find(|l| l.contains(HELLO)).map(|l| clip(l));
                crate::diag::log_changed(
                    &format!("check.hello.{box_id}"),
                    "check",
                    format!(
                        "{harness} step 2 (hello on screen): {} -> {}; {}",
                        box_id,
                        if found.is_some() { "pass" } else { "not yet" },
                        screen_shape(&lines)
                    ),
                );
                Ok(found)
            })
            .map(seen)
        }
        _ => {
            let exec = until("The harness didn't start within 90 seconds.", || primary_exec(client, project, box_id))?;
            until("It never finished answering within 90 seconds.", || {
                let screen = screen(client, project, box_id, &exec)?;
                let lines = text(&screen);
                let answer = reply(&lines).map(|l| clip(&l));
                crate::diag::log_changed(
                    &format!("check.answer.{box_id}"),
                    "check",
                    format!(
                        "{harness} step 3 (its answer): {box_id} -> {}; {}",
                        match &answer {
                            Some(_) => "pass".to_owned(),
                            None => format!("not yet: {}", why_no_reply(&lines)),
                        },
                        screen_shape(&lines)
                    ),
                );
                Ok(answer)
            })
            .map(seen)
        }
    }
}

/// Words the harness's own chrome is made of: status lines, key hints and spinners. None of them
/// is an answer, however much they look like text.
const CHROME: [&str; 22] = [
    "shift+tab",
    "esc to interrupt",
    "esc to cancel",
    "? for shortcuts",
    "ctrl+c",
    "ctrl+t",
    "ctrl+o",
    "auto mode",
    "auto-accept",
    "accept edits",
    "plan mode",
    "bypass permissions",
    "bypassing permissions",
    "context left",
    "auto-compact",
    "tab to cycle",
    "press enter",
    "to interrupt",
    "tokens",
    "/help",
    "(thinking)",
    "thinking…",
];

/// What the harness puts before its answer: Claude Code `●`/`⏺`, Codex and OpenCode `•`.
const ANSWER_MARKS: [char; 6] = ['\u{25cf}', '\u{23fa}', '\u{2022}', '\u{25c6}', '\u{2726}', '\u{25b8}'];

fn is_chrome(line: &str) -> bool {
    let lower = line.to_lowercase();
    !line.chars().any(char::is_alphanumeric)
        || line.starts_with(['\u{2502}', '\u{256d}', '\u{2570}', '\u{2500}', '\u{250c}', '\u{2514}', '\u{23f5}'])
        || CHROME.iter().any(|c| lower.contains(c))
}

/// A tool call (`Bash(ls)`), not words.
fn is_tool_call(line: &str) -> bool {
    line.split_once('(').is_some_and(|(head, _)| !head.is_empty() && head.chars().all(char::is_alphanumeric))
}

/// A working spinner (`✶ Swirling…`, `✻ Pondering… (3s · esc to interrupt)`): a glyph, then one word
/// ending in an ellipsis. It means the agent is still busy, and is never words of its own.
fn is_spinner(line: &str) -> bool {
    let rest = line.trim_start_matches(|c: char| !c.is_alphanumeric());
    let first = rest.split_whitespace().next().unwrap_or("");
    line.len() > rest.len() && (first.ends_with('\u{2026}') || first.ends_with("..."))
}

/// A sentence: two or more words, or one closed with punctuation (`Hello!`), and not left hanging
/// on an ellipsis.
fn is_sentence(line: &str) -> bool {
    let words = line.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).count();
    (words >= 2 || (words == 1 && line.ends_with(['!', '.', '?']))) && !line.ends_with('\u{2026}')
}

/// How much the screen shows, for the diagnostics log: counts only, never its text, which can
/// hold anything the person or the harness typed.
fn screen_shape(lines: &[String]) -> String {
    let shown = lines.iter().filter(|l| !l.trim().is_empty()).count();
    format!("screen: {shown} non-empty of {} lines", lines.len())
}

/// Why [`reply`] found nothing, for the diagnostics log.
fn why_no_reply(lines: &[String]) -> &'static str {
    let Some(at) = lines.iter().position(|l| l.contains(HELLO)) else { return "the hello isn't on screen" };
    if lines[at + 1..].iter().any(|l| is_spinner(l)) {
        "a working spinner is showing: the agent hasn't finished"
    } else {
        "no finished sentence after the hello (only chrome, tool calls or a single word)"
    }
}

/// The harness's reply to the hello, once the agent has finished: the first line after it that is
/// its own words, with its marker taken off. Nothing but a prompt box and a status line is no
/// reply, a spinner anywhere after the hello means it is still working, and a lone word is no
/// sentence, so a harness that started but never answered doesn't pass.
fn reply(lines: &[String]) -> Option<String> {
    let at = lines.iter().position(|l| l.contains(HELLO))?;
    let rest = &lines[at + 1..];
    if rest.iter().any(|l| is_spinner(l)) {
        return None;
    }
    let words = |l: &str| is_sentence(l);
    let marked = rest.iter().find_map(|l| {
        let body = l.strip_prefix(ANSWER_MARKS)?.trim();
        (!is_chrome(body) && !is_tool_call(body) && words(body)).then(|| body.to_owned())
    });
    marked.or_else(|| {
        rest.iter()
            .find(|l| !l.contains(HELLO) && !is_chrome(l) && !l.starts_with(['>', '\u{276f}']) && words(l))
            .map(|l| l.trim_start_matches(ANSWER_MARKS).trim().to_owned())
    })
}

/// An archived box is the only kind the desktop purges, so the check archives, then purges. The
/// server archives for a moment before the box is archived and refuses a purge in between
/// (*Only archived boxes can be purged from the desktop*), so the purge waits for that to end.
pub(super) fn remove(client: &SharedClient, project: &str, box_id: &str) -> Result<()> {
    let action =
        |name: &str| client.perform(&Request::new(Operation::BoxAction).project(project).sandbox(box_id).action(name));
    let read = || -> Result<Sandbox> {
        let body = client.perform(&Request::new(Operation::Sandbox).project(project).sandbox(box_id))?;
        decode::<Sandbox>(Operation::Sandbox, &body)
    };
    if !read()?.is_archived() {
        action("archive")?;
    }
    until("The box didn't finish archiving within 90 seconds.", || Ok(read()?.can_purge().then_some(())))?;
    action("purge").map(drop)
}

impl State {
    /// A check that passed, without running one (tests).
    #[cfg(test)]
    pub(crate) fn mark_check_passed(&mut self, host: &str, harness: &str) {
        let generation = self.host(host).map_or(0, |h| h.generation);
        self.shell.checks.runs += 1;
        let run = self.shell.checks.runs;
        self.shell.checks.by_harness.insert(
            (host.to_owned(), harness.to_owned()),
            Check { run, generation, outcome: Outcome::Passed, seen: Vec::new(), failure: None, cleanup: None },
        );
    }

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
            Msg::HarnessCheck(Update::Step { host, generation, harness, run, step: index, client, project, result })
        });
    }

    fn spawn_check_removal(&mut self, host: &str, harness: &str, run: u64, box_id: String) {
        let Some(h) = self.host(host) else { return };
        let (Some(project), client, generation) = (h.project_id.clone(), h.client.clone(), h.generation) else {
            return;
        };
        self.spawn_removal_on(client, project, generation, host, harness, run, box_id);
    }

    /// Removes a check's box through the client and project it was made with.
    #[allow(clippy::too_many_arguments)]
    fn spawn_removal_on(
        &mut self,
        client: SharedClient,
        project: String,
        generation: u64,
        host: &str,
        harness: &str,
        run: u64,
        box_id: String,
    ) {
        let (host, harness) = (host.to_owned(), harness.to_owned());
        self.jobs.spawn(move || {
            let result = remove(&client, &project, &box_id);
            Msg::HarnessCheck(Update::Removed { host, generation, harness, run, result })
        });
    }

    pub(super) fn apply_harness_check(&mut self, update: Update) {
        match update {
            Update::Step { host, generation, harness, run, step, client, project, result } => {
                let key = (host.clone(), harness.clone());
                // Still this run, and still the connection it started on: a computer that has
                // disconnected since, or reconnected, takes no further step of it.
                let current = self.host_is_live(&host, generation)
                    && self
                        .shell
                        .checks
                        .by_harness
                        .get(&key)
                        .is_some_and(|c| c.run == run && c.generation == generation && c.seen.len() == step);
                if !current {
                    // The box this made still has to go, through the client that made it.
                    if let Ok(Seen { box_id: Some(id), .. }) = result {
                        self.spawn_removal_on(client, project, generation, &host, &harness, run, id);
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

    /// Boxes a check made and never removed (the app quit, or a purge failed). Each is archived and
    /// purged once per connection, but only when something records that a check made it and that
    /// the check is over: the tag's value is a start time at least `EXPIRES_AFTER` ago. A box this
    /// session's check is using, and a tagged one that may still be running on another desktop, are
    /// left. A box that is only *named* `harness-check`, or tagged with no time, is never purged:
    /// it is listed in a notice for the person to deal with.
    pub(super) fn sweep_check_boxes(&mut self) {
        self.drop_stale_checks();
        let hosts: Vec<(String, u64)> = self
            .hosts
            .iter()
            .filter(|h| h.connection.is_connected() && h.loaded)
            .map(|h| (h.id.clone(), h.generation))
            .collect();
        let now = chrono::Utc::now().timestamp();
        for (host, generation) in hosts {
            if !self.shell.check_swept.insert((host.clone(), generation)) {
                continue;
            }
            let Some(h) = self.host(&host) else { continue };
            let (Some(project), client) = (h.project_id.clone(), h.client.clone()) else { continue };
            let in_use: Vec<&String> = self.shell.check_boxes.values().collect();
            let mut expired: Vec<String> = Vec::new();
            let mut unproven: Vec<String> = Vec::new();
            let mut elsewhere = 0usize;
            let signing_in = self.shell.signin.current.as_ref().and_then(|f| f.box_id.clone());
            let mut signins = 0usize;
            for b in h.boxes.iter().filter(|b| !in_use.contains(&&b.id) && !b.is_deleted()) {
                let name = b.meta.as_ref().and_then(|m| m.name.as_deref());
                // A sign-in box that isn't this session's was left by one that ended unfinished.
                if b.tag(super::signin::TAG).is_some() && !b.is_archived() && signing_in.as_deref() != Some(&b.id) {
                    signins += 1;
                }
                match classify(b.tag(TAG), name, now) {
                    Some(Found::Expired) => expired.push(b.id.clone()),
                    Some(Found::Unproven) => unproven.push(name.map_or(b.id.clone(), str::to_owned)),
                    Some(Found::Elsewhere) => elsewhere += 1,
                    Some(Found::Leave) | None => {}
                }
            }
            for id in expired {
                let (client, project, host) = (client.clone(), project.clone(), host.clone());
                self.jobs.spawn(move || {
                    let result = remove(&client, &project, &id);
                    // Run 0 belongs to no check: nothing shows it, but the host is read again.
                    Msg::HarnessCheck(Update::Removed { host, generation, harness: String::new(), run: 0, result })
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
                self.notice = Some((notice.join(" "), false));
            }
        }
    }

    /// The box is removed whether the check passed or failed.
    fn host_is_live(&self, host: &str, generation: u64) -> bool {
        self.host(host).is_some_and(|h| h.connection.is_connected() && h.generation == generation)
    }

    /// A check still running on a connection that has since ended will never get its answers (they
    /// are dropped), so it is forgotten and the harness can be checked again. Its box is no longer
    /// in use: the sweep removes it once its tag says the check is over.
    fn drop_stale_checks(&mut self) {
        let stale: Vec<(String, String)> = self
            .shell
            .checks
            .by_harness
            .iter()
            .filter(|(key, c)| c.outcome == Outcome::Running && !self.host_is_live(&key.0, c.generation))
            .map(|(key, _)| key.clone())
            .collect();
        for key in stale {
            self.shell.checks.by_harness.remove(&key);
            self.shell.check_boxes.remove(&key);
        }
    }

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
                // The screen echoes something that is no credential to the redactor's eyes.
                (Operation::Screen, Some("echo")) => {
                    let mut screen: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    screen["lines"] =
                        serde_json::json!([format!("❯ {HELLO}"), "● hunter2-correct-horse is the password".to_owned()]);
                    Ok(serde_json::to_vec(&screen).unwrap())
                }
                // The harness shows the prompt and never answers.
                (Operation::Screen, Some("silent")) => {
                    let mut screen: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    screen["lines"] = serde_json::json!([format!("❯ {HELLO}")]);
                    Ok(serde_json::to_vec(&screen).unwrap())
                }
                // The harness shows the prompt and only its own chrome after it.
                (Operation::Screen, Some("chrome")) => {
                    let mut screen: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    screen["lines"] = serde_json::json!([
                        format!("❯ {HELLO}"),
                        "╭────────────────╮",
                        "│ >              │",
                        "╰────────────────╯",
                        "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt"
                    ]);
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
        assert_eq!(
            check.seen[3], "Hello! Ready for your next message.",
            "the answer is the agent’s own line, not its status line"
        );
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

    /// The production path: the computer disconnects (its generation moves, its project stays)
    /// while a step is in flight. The old answer starts nothing new, its box still goes, and the
    /// harness isn't left on Running: after a reconnect it can be checked again.
    #[test]
    fn a_check_does_not_carry_on_after_its_computer_disconnects() {
        let (mut s, client) = state();
        s.run_harness_check("demo", "demo-harness");
        let asked = |client: &Wrapped| client.asked.lock().unwrap().len();
        let before = asked(&client);
        s.disconnect("demo");
        for t in 0..20 {
            s.tick(10.0 + f64::from(t));
        }
        let after: Vec<_> = client.asked.lock().unwrap()[before..].iter().map(|(op, a)| (*op, a.clone())).collect();
        assert!(
            after.iter().all(|(op, _)| matches!(op, Operation::Sandbox | Operation::BoxAction)),
            "nothing but the box's removal is asked once disconnected: {after:?}"
        );
        assert!(after.iter().any(|(_, a)| a.as_deref() == Some("purge")), "the box it made still goes: {after:?}");
        assert!(s.harness_check("demo", "demo-harness").is_none(), "not left on Running");

        // Reconnected, it runs again.
        s.connect("demo");
        for t in 0..8 {
            s.tick(40.0 + f64::from(t));
        }
        let creates = |client: &Wrapped| {
            client.asked.lock().unwrap().iter().filter(|(op, _)| *op == Operation::CreateBox).count()
        };
        let made = creates(&client);
        s.run_harness_check("demo", "demo-harness");
        assert_eq!(creates(&client), made + 1, "a new check starts");
    }

    /// What the harness shows (or echoes) is the person's, and the log is made to be shared: the
    /// check's lines record that a step passed or why not, never the screen's words.
    #[test]
    fn the_check_log_never_holds_what_the_screen_said() {
        let (mut s, client) = state();
        *client.quiet.lock().unwrap() = Some("echo");
        run(&mut s);
        let log = crate::diag::lines().join("\n");
        assert!(log.contains("step 3"), "the check did log: {log}");
        assert!(!log.contains("hunter2"), "a screen's words reach the log: {log}");
        assert!(!log.contains("password"), "{log}");
    }

    #[test]
    fn onboarding_makes_its_box_on_a_connected_computer_once_the_check_passed() {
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
        assert!(s.shell.onboarding.agent.is_some(), "the box was made: {:?}", s.shell.onboarding.error);
        assert!(s.shell.onboarding.error.is_none());
        assert_eq!(creates(&client), before + 1, "one box was asked for");
    }

    fn lines(screen: &[&str]) -> Vec<String> {
        screen.iter().map(|l| (*l).to_owned()).collect()
    }

    /// The failure the desktop showed: the harness's status line was read as its answer.
    #[test]
    fn a_status_line_and_an_empty_prompt_box_are_no_answer() {
        let waiting = lines(&[
            "❯ Say hello in one short sentence.",
            "",
            "✻ Pondering… (3s · esc to interrupt)",
            "╭──────────────────────────────╮",
            "│ >                            │",
            "╰──────────────────────────────╯",
            "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt",
        ]);
        assert_eq!(reply(&waiting), None, "a harness that started but hasn't answered is no pass");
        let answered = lines(&[
            "> Say hello in one short sentence.",
            "",
            "● Hello! Good to meet you.",
            "",
            "╭──────────────────────────────╮",
            "│ >                            │",
            "╰──────────────────────────────╯",
            "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt",
        ]);
        assert_eq!(reply(&answered).as_deref(), Some("Hello! Good to meet you."));
    }

    /// The false pass the desktop showed: Claude Code's working spinner was read as the answer.
    #[test]
    fn a_working_spinner_is_no_answer_and_a_pass_waits_for_the_agent_to_finish() {
        let spinner =
            lines(&["❯ Say hello in one short sentence.", "", "✶ Swirling…", "", "╭────╮", "│ >  │", "╰────╯"]);
        assert_eq!(reply(&spinner), None, "a spinner alone");
        let status = lines(&[
            "❯ Say hello in one short sentence.",
            "",
            "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt",
        ]);
        assert_eq!(reply(&status), None, "a status line alone");
        // An answer that is still streaming, with the spinner below it, is not finished.
        let streaming = lines(&["❯ Say hello in one short sentence.", "● Hello! Good", "✽ Cogitating…"]);
        assert_eq!(reply(&streaming), None, "still working");
        let one_word = lines(&["❯ Say hello in one short sentence.", "● Hello", "", "╭────╮", "│ >  │", "╰────╯"]);
        assert_eq!(reply(&one_word), None, "not a sentence");
        let done = lines(&[
            "❯ Say hello in one short sentence.",
            "",
            "✶ Swirling…",
            "● Hello! Nice to meet you.",
            "",
            "╭────╮",
            "│ >  │",
            "╰────╯",
        ]);
        assert_eq!(reply(&done), None, "a spinner still on screen means it hasn't finished");
        let finished =
            lines(&["❯ Say hello in one short sentence.", "● Hello! Nice to meet you.", "╭────╮", "│ >  │", "╰────╯"]);
        assert_eq!(reply(&finished).as_deref(), Some("Hello! Nice to meet you."));
    }

    #[test]
    fn the_log_says_why_there_was_no_answer() {
        assert_eq!(why_no_reply(&lines(&["Loading…"])), "the hello isn't on screen");
        let spinner = lines(&["> Say hello in one short sentence.", "✶ Swirling…"]);
        assert!(why_no_reply(&spinner).contains("spinner"));
        let bare = lines(&["> Say hello in one short sentence.", "╭──╮"]);
        assert!(why_no_reply(&bare).contains("no finished sentence"));
    }

    #[test]
    fn replies_are_found_in_other_harnesses_and_tool_calls_are_not_replies() {
        let codex = lines(&[
            "› Say hello in one short sentence.",
            "",
            "• Hello there!",
            "",
            "  ? for shortcuts   98% context left",
        ]);
        assert_eq!(reply(&codex).as_deref(), Some("Hello there!"));
        let tools = lines(&["> Say hello in one short sentence.", "● Bash(ls -la)", "● Hello!"]);
        assert_eq!(reply(&tools).as_deref(), Some("Hello!"));
        let plain = lines(&["Say hello in one short sentence.", "Hello, nice to meet you."]);
        assert_eq!(reply(&plain).as_deref(), Some("Hello, nice to meet you."));
        assert_eq!(reply(&lines(&["Loading…"])), None, "no hello on screen yet");
    }

    #[test]
    fn a_check_that_only_shows_chrome_fails_at_its_last_step() {
        let (mut s, client) = state();
        *client.quiet.lock().unwrap() = Some("chrome");
        run(&mut s);
        let check = s.harness_check("demo", "demo-harness").unwrap();
        assert_eq!(check.outcome, Outcome::Failed);
        assert_eq!(check.failure.as_ref().map(|f| f.0), Some(3));
        assert_eq!(leftovers(&s), 0);
    }

    /// The server refuses a purge while a box is still archiving; the demo now does too, so the
    /// check has to wait for archived instead of asking the moment it archived.
    #[test]
    fn the_check_box_is_purged_only_after_it_has_finished_archiving() {
        let (mut s, client) = state();
        run(&mut s);
        assert_eq!(s.harness_check("demo", "demo-harness").unwrap().outcome, Outcome::Passed);
        assert!(
            s.harness_check("demo", "demo-harness").unwrap().cleanup.is_none(),
            "{:?}",
            s.harness_check("demo", "demo-harness")
        );
        assert_eq!(leftovers(&s), 0);
        let asked = client.asked.lock().unwrap();
        let purge = asked.iter().position(|(_, a)| a.as_deref() == Some("purge")).expect("purged");
        let archive = asked.iter().position(|(_, a)| a.as_deref() == Some("archive")).expect("archived");
        assert!(archive < purge);
    }

    #[test]
    fn only_check_boxes_proven_to_be_over_are_purged_when_a_computer_connects() {
        let (mut s, client) = state();
        let make = |name: &str, tags: Option<(&str, &str)>| {
            let mut create = Request::new(Operation::CreateBox).project("demo");
            create.harness_id = Some("demo-harness".into());
            let body = client.perform(&create).unwrap();
            let id = decode::<Sandbox>(Operation::CreateBox, &body).unwrap().id;
            let mut meta = Request::new(Operation::BoxAction).project("demo").sandbox(&id).action("meta");
            meta.name = Some(name.to_owned());
            meta.tags = Some(tags.map(|(k, v)| BTreeMap::from([(k.to_owned(), v.to_owned())])).unwrap_or_default());
            client.perform(&meta).unwrap();
            id
        };
        let now = chrono::Utc::now().timestamp();
        let long_ago = tag_value(now - EXPIRES_AFTER - 60);
        let expired = make("whatever", Some((TAG, &long_ago)));
        // Another desktop's check is never purged here, however old it is.
        let other_desktop = make("whatever", Some((TAG, &format!("dsomeoneelse:{}", now - EXPIRES_AFTER * 10))));
        let running_elsewhere = make("whatever", Some((TAG, &tag_value(now - 30))));
        // A name proves nothing (review #1), and neither does a tag with no start time.
        let named = make(BOX_NAME, None);
        let tag_only = make("someone's", Some((TAG, "")));
        let mine = make("My own box", None);
        // A sign-in box left by an earlier session is listed, never purged.
        let signin = make("Sign in to Demo", Some((crate::app::signin::TAG, "")));
        s.refresh_host("demo");
        s.shell.check_swept.clear();
        for t in 0..8 {
            s.tick(100.0 + f64::from(t));
        }
        let body = client.perform(&Request::new(Operation::Sandboxes).project("demo")).unwrap();
        let ids: Vec<String> = decode::<crate::model::SandboxList>(Operation::Sandboxes, &body)
            .unwrap()
            .sandboxes
            .into_iter()
            .map(|b| b.id)
            .collect();
        assert!(!ids.contains(&expired), "the one that is over is gone: {ids:?}");
        for (id, why) in [
            (&running_elsewhere, "a check another desktop may still be running"),
            (&other_desktop, "another desktop's check, whatever its age"),
            (&named, "a name alone"),
            (&tag_only, "a tag without a start time"),
            (&mine, "someone's own box"),
            (&signin, "a sign-in box"),
        ] {
            assert!(ids.contains(id), "{why} is never purged: {ids:?}");
        }
        let notice = s.notice.as_ref().map(|n| n.0.clone()).unwrap_or_default();
        assert!(notice.contains("2 boxes") && notice.contains("left alone"), "the unproven ones are listed: {notice}");
        assert!(notice.contains("1 sign-in box is left over"), "and the sign-in box: {notice}");
        assert!(notice.contains("1 harness check box from another desktop"), "and the other desktop's: {notice}");
    }

    #[test]
    fn a_check_boxes_tag_says_when_it_started_and_only_an_old_one_is_expired() {
        let now = 1_000_000;
        assert_eq!(classify(Some(&tag_value(now - EXPIRES_AFTER)), None, now), Some(Found::Expired));
        assert_eq!(classify(Some(&tag_value(now - 10)), Some(BOX_NAME), now), Some(Found::Leave));
        // A bare time (an earlier build's) or another desktop's ID is not ours to purge.
        assert_eq!(classify(Some(&(now - 99_999).to_string()), None, now), Some(Found::Unproven));
        assert_eq!(classify(Some(&format!("dother:{}", now - 99_999)), None, now), Some(Found::Elsewhere));
        assert_eq!(classify(Some(""), None, now), Some(Found::Unproven));
        assert_eq!(classify(None, Some(BOX_NAME), now), Some(Found::Unproven));
        assert_eq!(classify(None, Some("My box"), now), None);
    }
}
