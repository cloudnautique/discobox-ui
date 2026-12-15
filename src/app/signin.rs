//! Signing a harness in from the app (docs/design/new-shell/RESEARCH-8-10.md, item 8), the way
//! the CLI does it: a box of its own on the harness, its terminal live in the app so the person
//! runs the harness's own login there, then the server's *harness config change* is saved so
//! every box on that harness has the login, and the box is removed.
//!
//! Nothing is saved until the person presses *Save this sign-in*, and what is saved is the
//! candidate the app showed (its id and fingerprint go back with the request). The sign-in box is
//! removed whether the sign-in was saved or cancelled.

use super::shell::Page;
use super::{BoxRef, Msg, State};
use crate::client::{Operation, Request, Result, decode};
use crate::harness_management::{candidate, saveable};
use crate::model::Sandbox;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The tag on a sign-in box.
pub const TAG: &str = "signin";

/// How often the box's pending change is read while the person signs in.
const POLL_SECONDS: f64 = 3.0;
/// How long a computer that can't watch a harness is given before the app says so.
const UNSUPPORTED_SECONDS: f64 = 10.0;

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
    pub host: String,
    /// The harness being signed in.
    pub harness: String,
    pub name: String,
    pub phase: Phase,
    pub box_id: Option<String>,
    /// Plain words for what went wrong, with what *Try again* does.
    pub error: Option<(Retry, String)>,
    /// The last pending change the server showed: its fingerprint and the change itself.
    pub preview: Option<(String, Value)>,
    /// The computer says it can't watch this harness.
    pub unsupported: bool,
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
}

#[derive(Default)]
pub struct Flow {
    pub current: Option<SignIn>,
    runs: u64,
}

pub enum Update {
    Created { host: String, generation: u64, run: u64, result: Result<Box<Sandbox>> },
    Changes { host: String, generation: u64, run: u64, op: u64, result: Result<(String, Value)> },
    Saved { host: String, generation: u64, run: u64, op: u64, result: Result<()> },
    Removed { host: String, generation: u64, run: u64, result: Result<()> },
}

impl SignIn {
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

impl State {
    pub fn signin(&self) -> Option<&SignIn> {
        self.shell.signin.current.as_ref()
    }

    /// The sign-in page is showing, on its box.
    pub fn on_signin(&self) -> bool {
        self.shell.page == Page::SignIn && self.shell.signin.current.is_some()
    }

    /// A sign-in for this harness is under way.
    pub fn signing_in(&self, host: &str, harness: &str) -> bool {
        self.signin().is_some_and(|s| s.host == host && s.harness == harness)
    }

    /// *Sign X in*: makes a box on the harness and opens its terminal. Pressed again while one is
    /// under way, it goes back to that one.
    pub fn start_sign_in(&mut self, host: &str, harness: &str) {
        if self.signing_in(host, harness) {
            self.show_signin();
            return;
        }
        if self.signin().is_some() {
            return;
        }
        let Some(h) = self.host(host).filter(|h| h.connection.is_connected()) else { return };
        let Some(config) =
            self.shell.configs(host).and_then(|c| c.configs.as_ref()).and_then(|c| c.iter().find(|c| c.id == harness))
        else {
            return;
        };
        if h.project_id.is_none() {
            return;
        }
        let (name, generation) = (config.name.clone(), h.generation);
        let from = self.shell.page;
        self.shell.signin.runs += 1;
        let run = self.shell.signin.runs;
        self.shell.signin.current = Some(SignIn {
            host: host.to_owned(),
            harness: harness.to_owned(),
            name,
            phase: Phase::Starting,
            box_id: None,
            error: None,
            preview: None,
            unsupported: false,
            go_live: true,
            generation,
            run,
            reading: false,
            op: 0,
            next: 0.0,
            started: self.now,
            ending: None,
            from: if from == Page::SignIn { Page::Home } else { from },
        });
        self.selected = None;
        self.live_selection = None;
        self.shell.page = Page::SignIn;
        self.spawn_signin_create();
    }

    fn show_signin(&mut self) {
        let Some(target) = self.signin().and_then(SignIn::target) else {
            self.shell.page = Page::SignIn;
            return;
        };
        self.select(target);
        self.shell.page = Page::SignIn;
    }

    fn spawn_signin_create(&mut self) {
        let Some(flow) = self.shell.signin.current.as_mut() else { return };
        flow.phase = Phase::Starting;
        flow.error = None;
        let (host, harness, name, run) = (flow.host.clone(), flow.harness.clone(), flow.name.clone(), flow.run);
        let Some(h) = self.host(&host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        let mut request = Request::new(Operation::CreateBox).project(project);
        request.harness_id = Some(harness);
        request.name = Some(format!("Sign in to {name}"));
        request.tags = Some(BTreeMap::from([(TAG.to_owned(), crate::ledger::desktop_id().to_owned())]));
        self.jobs.spawn(move || {
            let result =
                client.perform(&request).and_then(|body| decode::<Sandbox>(Operation::CreateBox, &body).map(Box::new));
            Msg::SignIn(Box::new(Update::Created { host, generation, run, result }))
        });
    }

    pub(super) fn apply_signin(&mut self, update: Update) {
        let (host, generation, run) = match &update {
            Update::Created { host, generation, run, .. }
            | Update::Changes { host, generation, run, .. }
            | Update::Saved { host, generation, run, .. }
            | Update::Removed { host, generation, run, .. } => (host.clone(), *generation, *run),
        };
        if self.host(&host).is_none_or(|h| h.generation != generation) {
            // The connection changed, so the answer is dropped and what it was about is unknown.
            // The box we made, if we know it, still exists: it is kept, so nothing is left behind
            // and no second one is made, and the read it was waiting on is asked again.
            if let Some(flow) = self.shell.signin.current.as_mut().filter(|f| f.run == run) {
                // Only the operation under way (the latest read or save) says anything about where
                // the flow stands; an older answer from the old connection is just dropped.
                let latest = match &update {
                    Update::Changes { op, .. } | Update::Saved { op, .. } => *op == flow.op,
                    _ => true,
                };
                if !latest {
                    return;
                }
                flow.reading = false;
                flow.next = 0.0;
                let changed = "The connection changed.";
                match (flow.phase, flow.box_id.is_some()) {
                    (Phase::Saving, _) if !matches!(update, Update::Saved { .. }) => {}
                    (Phase::Saving, _) => {
                        flow.phase = Phase::Ready;
                        flow.error = Some((
                            Retry::Save,
                            format!("{changed} It isn’t known whether the sign-in was saved. Try saving it again."),
                        ));
                    }
                    (Phase::Removing, _) => {
                        flow.error = Some((
                            Retry::Remove,
                            format!(
                                "{changed} The sign-in box may still be in your boxes as “Sign in to {}”.",
                                flow.name
                            ),
                        ));
                    }
                    // The box is known: keep it and read it again.
                    (Phase::Signing | Phase::Ready, true) => {}
                    (_, true) => flow.error = Some((Retry::Start, format!("{changed} Reading the sign-in again."))),
                    // Not known whether the box was made: try again looks for it before making one.
                    (_, false) => {
                        flow.phase = Phase::Starting;
                        flow.error = Some((Retry::Start, format!("{changed} Try again.")));
                    }
                }
            }
            return;
        }
        let Some(flow) = self.shell.signin.current.as_mut().filter(|f| f.run == run) else {
            // A cancelled or replaced sign-in: a box it made still has to go.
            if let Update::Created { result: Ok(b), .. } = update {
                self.remove_orphan(&host, &b.id);
            }
            return;
        };
        match update {
            Update::Created { result, .. } => match result {
                Ok(b) => {
                    let target = BoxRef::new(&host, &b.id);
                    let name = format!("Sign in to {}", flow.name);
                    let tags = BTreeMap::from([(TAG.to_owned(), crate::ledger::desktop_id().to_owned())]);
                    let named = b.title() == name && b.tag(TAG).is_some();
                    // This desktop made it: only boxes written here are ever adopted or removed.
                    if let Some(h) = self.hosts.iter().find(|h| h.id == host) {
                        self.ledger.record(&h.address, &b.id, crate::ledger::Purpose::Signin);
                    }
                    let Some(flow) = self.shell.signin.current.as_mut() else { return };
                    flow.box_id = Some(b.id.clone());
                    flow.phase = Phase::Signing;
                    flow.started = self.now;
                    flow.go_live = true;
                    if let Some(h) = self.hosts.iter_mut().find(|h| h.id == host)
                        && !h.boxes.iter().any(|x| x.id == b.id)
                    {
                        h.boxes.push(*b);
                    }
                    if !named {
                        self.spawn_meta(&target, &name, tags, None);
                    }
                    self.refresh_host(&host);
                    self.show_signin();
                }
                Err(e) => {
                    flow.error = Some((Retry::Start, format!("Couldn’t start the sign-in. {}", e.message)));
                }
            },
            // An answer to a read or save that is no longer the latest is dropped, whatever phase
            // the flow is in now: a save that failed and was tried again must not be undone by the
            // first one's late answer, nor a save under way reopened by an older read.
            Update::Changes { op, .. } | Update::Saved { op, .. } if op != flow.op => {}
            Update::Changes { result, .. } => {
                flow.reading = false;
                if flow.phase != Phase::Signing && flow.phase != Phase::Ready {
                    return;
                }
                match result {
                    Ok((fingerprint, changes)) => {
                        if matches!(flow.error, Some((Retry::Start, _))) {
                            flow.error = None;
                        }
                        flow.unsupported = changes["state"] == "unsupported" && candidate(&changes).is_none();
                        if saveable(&changes) {
                            flow.preview = Some((fingerprint, changes));
                            flow.phase = Phase::Ready;
                            flow.error = None;
                        } else if flow.phase == Phase::Ready {
                            // What was pending is gone: back to waiting for the sign-in.
                            flow.preview = None;
                            flow.phase = Phase::Signing;
                        }
                    }
                    // A read that failed isn't the end of the sign-in: say so and read again.
                    Err(e) => {
                        flow.error = Some((Retry::Start, format!("Couldn’t check for the sign-in. {}", e.message)))
                    }
                }
            }
            Update::Saved { result, .. } => match result {
                Ok(()) => {
                    flow.ending = Some(Ending::Saved);
                    self.spawn_signin_removal();
                }
                Err(e) => {
                    flow.phase = Phase::Ready;
                    flow.error = Some((Retry::Save, format!("Couldn’t save the sign-in. {}", e.message)));
                }
            },
            Update::Removed { result, .. } => match result {
                Ok(()) => {
                    if let (Some(id), Some(h)) = (flow.box_id.clone(), self.hosts.iter().find(|h| h.id == host)) {
                        let address = h.address.clone();
                        self.ledger.forget(&address, &id);
                    }
                    self.finish_signin()
                }
                Err(e) => {
                    flow.phase = Phase::Removing;
                    flow.error = Some((
                        Retry::Remove,
                        format!(
                            "The sign-in box couldn’t be removed. {} It’s in your boxes as “Sign in to {}”.",
                            e.message, flow.name
                        ),
                    ));
                }
            },
        }
    }

    /// *Save this sign-in*: saves the change the person was shown, then removes the box.
    pub fn save_sign_in(&mut self) {
        let Some(flow) = self.shell.signin.current.as_mut() else { return };
        if flow.phase != Phase::Ready && !matches!(flow.error, Some((Retry::Save, _))) {
            return;
        }
        let (Some((fingerprint, changes)), Some(box_id)) = (flow.preview.clone(), flow.box_id.clone()) else { return };
        let Some(candidate) = candidate(&changes).map(str::to_owned) else { return };
        let (host, harness, run) = (flow.host.clone(), flow.harness.clone(), flow.run);
        // Only once the computer can be asked does the save begin; else the flow would wait in
        // Saving for an answer that can't come, and Cancel is refused there.
        let reached = self.host(&host).filter(|h| h.connection.is_connected()).and_then(|h| {
            let project = h.project_id.clone()?;
            Some((project, h.client.clone(), h.generation))
        });
        let Some(flow) = self.shell.signin.current.as_mut() else { return };
        let Some((project, client, generation)) = reached else {
            flow.error =
                Some((Retry::Save, "Couldn’t save the sign-in: the computer isn’t connected. Try again.".into()));
            return;
        };
        flow.phase = Phase::Saving;
        flow.error = None;
        // Any read still in flight is now stale.
        flow.op += 1;
        flow.reading = false;
        let op = flow.op;
        let mut request = Request::new(Operation::SaveHarnessChanges).project(project).sandbox(&box_id);
        request.harness_id = Some(harness);
        request.payload = Some(json!({"candidateId": candidate, "fingerprint": fingerprint}));
        self.jobs.spawn(move || {
            let result = client.perform(&request).map(drop);
            Msg::SignIn(Box::new(Update::Saved { host, generation, run, op, result }))
        });
    }

    /// *Cancel*: discards what was pending and removes the box. Nothing is saved.
    pub fn cancel_sign_in(&mut self) {
        let Some(flow) = self.shell.signin.current.as_mut() else { return };
        if flow.box_id.is_none() {
            // Nothing made yet, or it failed to start: just leave. A box still being made is
            // removed when it arrives.
            self.finish_signin_as(Ending::Cancelled);
            return;
        }
        match flow.phase {
            Phase::Signing | Phase::Ready => {}
            // The box couldn't be removed: leave it, as the message said where to find it.
            Phase::Removing if flow.error.is_some() => {
                self.finish_signin();
                return;
            }
            _ => return,
        }
        flow.ending = Some(Ending::Cancelled);
        self.spawn_signin_removal();
    }

    /// *Try again*, after a failure.
    pub fn retry_sign_in(&mut self) {
        let Some((retry, _)) = self.shell.signin.current.as_ref().and_then(|f| f.error.clone()) else { return };
        match retry {
            Retry::Start => {
                let Some(flow) = self.shell.signin.current.as_mut() else { return };
                if flow.box_id.is_some() {
                    // Only a failed read: the box is there; read again now.
                    flow.error = None;
                    flow.next = 0.0;
                } else if let Some(found) = self.find_signin_box() {
                    // A box the lost answer was about: use it instead of making a second.
                    let target = BoxRef::new(&found.0, &found.1);
                    if let Some(flow) = self.shell.signin.current.as_mut() {
                        flow.box_id = Some(found.1);
                        flow.phase = Phase::Signing;
                        flow.error = None;
                        flow.started = self.now;
                        flow.go_live = true;
                    }
                    self.select(target);
                } else {
                    self.spawn_signin_create();
                }
            }
            Retry::Save => self.save_sign_in(),
            Retry::Remove => {
                if let Some(flow) = self.shell.signin.current.as_mut() {
                    flow.error = None;
                }
                self.spawn_signin_removal();
            }
        }
    }

    /// A live sign-in box for this flow's harness on its computer that the flow doesn't know yet,
    /// for when the answer to making it was lost.
    fn find_signin_box(&self) -> Option<(String, String)> {
        let flow = self.signin()?;
        let name = format!("Sign in to {}", flow.name);
        let h = self.host(&flow.host)?;
        h.boxes
            .iter()
            .find(|b| {
                // Only a box this desktop recorded making: another desktop's live sign-in is not ours.
                self.ledger.has(&h.address, &b.id, crate::ledger::Purpose::Signin)
                    && b.tag(TAG).is_some()
                    && b.title() == name
                    && b.config.harness_config_id.as_deref() == Some(flow.harness.as_str())
                    && !b.is_archived()
                    && !b.is_deleted()
            })
            .map(|b| (h.id.clone(), b.id.clone()))
    }

    /// Discards a candidate that is still pending (best effort), then archives and purges the box.
    fn spawn_signin_removal(&mut self) {
        let Some((flow_host, box_id)) =
            self.shell.signin.current.as_ref().and_then(|f| Some((f.host.clone(), f.box_id.clone()?)))
        else {
            return;
        };
        // Never remove a box this desktop didn't make (it may be another desktop's live sign-in).
        let ours =
            self.host(&flow_host).is_some_and(|h| self.ledger.has(&h.address, &box_id, crate::ledger::Purpose::Signin));
        let Some(flow) = self.shell.signin.current.as_mut() else { return };
        if !ours {
            flow.error = None;
            self.finish_signin();
            self.notice = Some((
                "The sign-in box was left alone: this desktop didn’t make it, so it won’t remove it.".into(),
                false,
            ));
            return;
        }
        flow.phase = Phase::Removing;
        flow.error = None;
        let discard = (flow.ending == Some(Ending::Cancelled)).then(|| flow.preview.clone()).flatten().and_then(
            |(fingerprint, changes)| {
                (changes["state"] == "pending")
                    .then(|| candidate(&changes).map(|c| json!({"candidateId": c, "fingerprint": fingerprint})))
                    .flatten()
            },
        );
        let (host, harness, run) = (flow.host.clone(), flow.harness.clone(), flow.run);
        let Some(h) = self.host(&host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        self.jobs.spawn(move || {
            if let Some(payload) = discard {
                let mut request = Request::new(Operation::DiscardHarnessChanges).project(&project).sandbox(&box_id);
                request.harness_id = Some(harness);
                request.payload = Some(payload);
                // The box is going either way; a change that can't be discarded goes with it.
                let _ = client.perform(&request);
            }
            let result = super::harness_check::remove(&client, &project, &box_id);
            Msg::SignIn(Box::new(Update::Removed { host, generation, run, result }))
        });
    }

    /// A box a sign-in made after the person had already left it.
    fn remove_orphan(&mut self, host: &str, box_id: &str) {
        let Some(h) = self.host(host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation, host, box_id) = (h.client.clone(), h.generation, host.to_owned(), box_id.to_owned());
        self.jobs.spawn(move || {
            // Run 0 is no sign-in's: the answer is dropped, and the box is gone either way.
            let result = super::harness_check::remove(&client, &project, &box_id);
            Msg::SignIn(Box::new(Update::Removed { host, generation, run: 0, result }))
        });
    }

    fn finish_signin(&mut self) {
        let ending = self.shell.signin.current.as_ref().and_then(|f| f.ending).unwrap_or(Ending::Cancelled);
        self.finish_signin_as(ending);
    }

    fn finish_signin_as(&mut self, ending: Ending) {
        let Some(flow) = self.shell.signin.current.take() else { return };
        if let Some(h) = self.hosts.iter_mut().find(|h| h.id == flow.host)
            && let Some(id) = &flow.box_id
        {
            h.boxes.retain(|b| &b.id != id);
        }
        self.selected = None;
        self.live_selection = None;
        self.box_selection.clear();
        self.shell.page = if matches!(flow.from, Page::Box | Page::SignIn) { Page::Home } else { flow.from };
        if ending == Ending::Saved {
            self.harness_signed_in(&flow.host, &flow.harness);
            self.notice = Some((format!("{} is signed in. Every box that runs it has the sign-in.", flow.name), false));
        } else {
            self.notice = Some((format!("Sign-in to {} cancelled. Nothing was saved.", flow.name), false));
        }
        self.refresh_host(&flow.host);
    }

    /// Reads a harness's configs and login again, so it shows *Signed in* without waiting.
    fn harness_signed_in(&mut self, host: &str, harness: &str) {
        self.reread_harness(host, harness);
    }

    /// Watches the sign-in box: its terminal goes live once it runs, and its pending change is
    /// read while the person signs in.
    pub(super) fn tick_signin(&mut self, now: f64) {
        let Some(flow) = self.shell.signin.current.as_ref() else { return };
        let Some(target) = flow.target() else { return };
        let running = self.find_box(&target).is_some_and(Sandbox::has_running_runtime);
        if flow.go_live && running && self.on_signin() {
            if let Some(flow) = self.shell.signin.current.as_mut() {
                flow.go_live = false;
            }
            self.live_selection = Some(target.clone());
            // The terminal attaches a moment later: ask for the keyboard once it is shown.
            self.task_rail.focus_terminal = true;
        }
        let Some(flow) = self.shell.signin.current.as_mut() else { return };
        if !running || flow.reading || flow.next > now || !matches!(flow.phase, Phase::Signing | Phase::Ready) {
            return;
        }
        flow.reading = true;
        flow.op += 1;
        let op = flow.op;
        flow.next = now + POLL_SECONDS;
        let (host, harness, run) = (flow.host.clone(), flow.harness.clone(), flow.run);
        let Some(h) = self.host(&host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        let mut request = Request::new(Operation::HarnessChanges).project(project).sandbox(&target.id);
        request.harness_id = Some(harness);
        self.jobs.spawn(move || {
            let result = client
                .perform(&request)
                .and_then(|body| decode::<Value>(Operation::HarnessChanges, &body))
                .map(|reply| (reply["fingerprint"].as_str().unwrap_or_default().to_owned(), reply["changes"].clone()));
            Msg::SignIn(Box::new(Update::Changes { host, generation, run, op, result }))
        });
    }

    pub(super) fn signin_wake(&self) -> Option<f64> {
        let flow = self.signin()?;
        matches!(flow.phase, Phase::Signing | Phase::Ready).then_some(flow.next)
    }

    /// `unsupported` for long enough that the person should be told.
    pub fn signin_cannot_watch(&self) -> bool {
        self.signin().is_some_and(|f| f.unsupported && self.now - f.started >= UNSUPPORTED_SECONDS)
    }
}
