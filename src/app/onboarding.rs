//! Onboarding (docs/design/new-shell/SPEC.md §10 and §11): step 1 picks a harness, signs it in
//! and checks that it runs; step 2 is the conversation with it, in a box of its own. Nothing here
//! is a form: the harness is the first thing, and everything after it is the agent's.

use super::shell::{HarnessConfig, Page};
use super::{BoxRef, Msg, State};
use crate::client::{Operation, Request, Result, decode};
use crate::files::transfer::Access;
use crate::model::Sandbox;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Where the agent writes what it proposes, in its box.
pub const PROPOSALS: &str = "~/.discobox/proposals";
const PROPOSAL_EVERY: f64 = 5.0;

/// A manager the agent proposes: the file `~/.discobox/proposals/<name>.json`.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct Proposal {
    pub name: String,
    pub repo: String,
    #[serde(default)]
    pub job: String,
    #[serde(default)]
    pub factory: String,
}

pub struct ProposalReply {
    target: BoxRef,
    generation: u64,
    result: Result<Option<Proposal>>,
}

pub struct CreatedReply {
    host: String,
    generation: u64,
    result: Result<Sandbox>,
}

/// The tag on the onboarding box.
pub const TAG: &str = "onboarding";

/// What the onboarding box's agent is first asked (§11). It writes its proposal as a file, since
/// the app can't read it from the chat (DESIGN, assumptions).
pub const PROMPT: &str = "You are helping set up a Discobox manager. Ask which repository or project to start with, \
and ask for read-only access to it (a credential request; only the person can answer it). Report on its issues, \
pull requests and CI, then ask what they would like to do. When you know, propose a manager: write \
~/.discobox/proposals/<name>.json with {\"name\", \"repo\", \"job\", \"factory\"}. You can't create boxes or grant \
access: Discobox creates what the person confirms, as them.";

/// The two steps.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Step {
    /// Step 1 of 2: the harness (§10).
    Harness,
    /// Step 2 of 2: the conversation in the onboarding box (§11).
    Agent,
}

#[derive(Default)]
pub struct Onboarding {
    /// The harness picked on step 1: its computer and id.
    pub chosen: Option<(String, String)>,
    /// The onboarding box, once step 2 has started.
    pub agent: Option<BoxRef>,
    /// Creating the onboarding box.
    pub starting: bool,
    /// Why it couldn't start.
    pub error: Option<String>,
    /// A request for the box has been seen: its read access is settled once none waits.
    pub seen_request: bool,
    /// What the agent proposed, once it wrote it.
    pub proposal: Option<Proposal>,
    proposal_reading: bool,
    proposal_next: f64,
    /// *Create it* is under way.
    pub creating: bool,
    /// The manager *Create it* made.
    pub created: Option<BoxRef>,
    /// Why it couldn't be created.
    pub create_error: Option<String>,
}

pub struct Reply {
    host: String,
    generation: u64,
    result: Result<Sandbox>,
}

/// A harness the computers in scope offer.
pub struct Offered<'a> {
    pub host: &'a str,
    pub config: &'a HarnessConfig,
    /// The harness new managers run.
    pub is_default: bool,
}

impl State {
    /// Every harness the connected computers in scope offer, set up or not.
    pub fn offered_harnesses(&self) -> Vec<Offered<'_>> {
        let mut out = Vec::new();
        for h in self.scoped_hosts().filter(|h| h.connection.is_connected()) {
            let Some(state) = self.shell.configs(&h.id) else { continue };
            for config in state.configs.iter().flatten() {
                out.push(Offered { host: &h.id, config, is_default: state.default.as_deref() == Some(&config.id) });
            }
        }
        out
    }

    /// The harness step shows this one: the one picked, else the default, else the first that is
    /// set up, else the first offered.
    pub fn onboarding_harness(&self) -> Option<(String, String)> {
        let offered = self.offered_harnesses();
        let set_up = |o: &&Offered| o.config.configured != Some(false);
        let picked = self
            .shell
            .onboarding
            .chosen
            .as_ref()
            .and_then(|(host, id)| offered.iter().find(|o| o.host == host && o.config.id == *id));
        picked
            .or_else(|| offered.iter().find(|o| o.is_default && set_up(o)))
            .or_else(|| offered.iter().find(set_up))
            .or_else(|| offered.first())
            .map(|o| (o.host.to_owned(), o.config.id.clone()))
    }

    /// Opens a step of onboarding in place of any box.
    pub fn open_onboarding(&mut self, step: Step) {
        self.shell.page = Page::Onboarding(step);
        self.selected = None;
        self.live_selection = None;
        self.box_selection.clear();
    }

    /// *Start onboarding with <Agent>*: creates the onboarding box on the harness, with the
    /// onboarding prompt, and opens the conversation. Creating a box is demo-only here, and the
    /// harness must have passed its check. Pressing it again goes back to the box.
    pub fn start_onboarding(&mut self) {
        if let Some(agent) =
            self.shell.onboarding.agent.clone().filter(|a| self.host(&a.host).is_some_and(|h| h.find(&a.id).is_some()))
        {
            self.open_onboarding_agent(&agent);
            return;
        }
        let Some((host, harness)) = self.onboarding_harness() else { return };
        let passed =
            self.harness_check(&host, &harness).is_some_and(|c| c.outcome == super::harness_check::Outcome::Passed);
        if !passed || self.shell.onboarding.starting {
            return;
        }
        let Some(h) = self.host(&host).filter(|h| h.connection.is_connected()) else { return };
        if !h.is_demo() {
            self.shell.onboarding.error =
                Some("Starting onboarding creates a box, which only runs in the demo for now.".into());
            return;
        }
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        let mut request = Request::new(Operation::CreateBox).project(project);
        request.harness_id = Some(harness);
        request.prompt = Some(PROMPT.into());
        request.name = Some("Getting started".into());
        request.tags = Some(BTreeMap::from([(TAG.to_owned(), String::new())]));
        self.shell.onboarding.starting = true;
        self.shell.onboarding.error = None;
        self.jobs.spawn(move || {
            let result = client.perform(&request).and_then(|body| decode::<Sandbox>(Operation::CreateBox, &body));
            Msg::Onboarding(Box::new(Reply { host, generation, result }))
        });
    }

    pub(super) fn apply_onboarding(&mut self, reply: Reply) {
        self.shell.onboarding.starting = false;
        let Some(h) = self.hosts.iter_mut().find(|h| h.id == reply.host && h.generation == reply.generation) else {
            return;
        };
        match reply.result {
            Ok(b) => {
                let target = BoxRef::new(&h.id, &b.id);
                if !h.boxes.iter().any(|x| x.id == b.id) {
                    h.boxes.push(b);
                }
                self.shell.onboarding.agent = Some(target.clone());
                self.shell.onboarding.seen_request = false;
                self.refresh_host(&reply.host);
                self.open_onboarding_agent(&target);
            }
            Err(e) => self.shell.onboarding.error = Some(e.message),
        }
    }

    /// Step 2 is showing, on the onboarding box.
    pub fn on_onboarding_agent(&self) -> bool {
        self.shell.page == Page::Onboarding(Step::Agent)
            && self.selected.is_some()
            && self.selected == self.shell.onboarding.agent
    }

    /// Step 2: the onboarding box's terminal, under the conversation's header.
    pub fn open_onboarding_agent(&mut self, target: &BoxRef) {
        self.select(target.clone());
        self.shell.page = Page::Onboarding(Step::Agent);
    }

    /// Notes that a request for the onboarding box has been seen, so *Read access* can settle, and
    /// reads the agent's proposal while its conversation shows.
    pub(super) fn tick_onboarding(&mut self, now: f64) {
        let Some(agent) = self.shell.onboarding.agent.clone() else { return };
        if self.approvals.count_for_box(&agent.host, &agent.id) > 0 {
            self.shell.onboarding.seen_request = true;
        }
        let o = &self.shell.onboarding;
        if !self.on_onboarding_agent() || o.proposal_reading || o.proposal_next > now || o.created.is_some() {
            return;
        }
        let Some(h) = self.host(&agent.host) else { return };
        if !h.find(&agent.id).is_some_and(|b| b.has_running_runtime()) {
            return;
        }
        let Some(project) = h.project_id.clone() else { return };
        let access =
            Access { client: h.client.clone(), project, sandbox: agent.id.clone(), progress: Arc::new(|_| {}) };
        let generation = h.generation;
        self.shell.onboarding.proposal_reading = true;
        self.shell.onboarding.proposal_next = now + PROPOSAL_EVERY;
        self.jobs.spawn(move || {
            let result = crate::net::transport::runtime().block_on(read_proposal(access));
            Msg::Proposal(Box::new(ProposalReply { target: agent, generation, result }))
        });
    }

    pub(super) fn apply_proposal(&mut self, reply: ProposalReply) {
        let current = self.host(&reply.target.host).map(|h| h.generation);
        if current != Some(reply.generation) {
            return;
        }
        let o = &mut self.shell.onboarding;
        o.proposal_reading = false;
        // A file that isn't a proposal yet (half written) leaves what was shown.
        if let Ok(found) = reply.result {
            o.proposal = found.or(o.proposal.take());
        }
    }

    /// *Create it*: the manager, as you, a box of its own (not a child of the onboarding box),
    /// tagged `manager`, `factory` and `repo`. Demo-only, and once: pressing it again changes
    /// nothing.
    pub fn create_proposed_manager(&mut self) {
        let o = &self.shell.onboarding;
        let (Some(proposal), Some(agent)) = (o.proposal.clone(), o.agent.clone()) else { return };
        if o.creating || o.created.is_some() {
            return;
        }
        let Some(h) = self.host(&agent.host).filter(|h| h.connection.is_connected()) else { return };
        if !h.is_demo() {
            self.shell.onboarding.create_error = Some("Creating a manager only runs in the demo for now.".into());
            return;
        }
        let Some(harness) = h.find(&agent.id).and_then(|b| b.config.harness_config_id.clone()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (host, client, generation) = (h.id.clone(), h.client.clone(), h.generation);
        let mut request = Request::new(Operation::CreateBox).project(project);
        request.harness_id = Some(harness);
        request.name = Some(proposal.name.clone());
        request.repository = Some(proposal.factory.clone());
        request.discobox_api = Some(true);
        request.tags = Some(BTreeMap::from([
            (super::managers::MANAGER_TAG.to_owned(), String::new()),
            ("factory".to_owned(), proposal.factory),
            ("repo".to_owned(), proposal.repo),
        ]));
        self.shell.onboarding.creating = true;
        self.shell.onboarding.create_error = None;
        self.jobs.spawn(move || {
            let result = client.perform(&request).and_then(|body| decode::<Sandbox>(Operation::CreateBox, &body));
            Msg::ManagerCreated(Box::new(CreatedReply { host, generation, result }))
        });
    }

    pub(super) fn apply_manager_created(&mut self, reply: CreatedReply) {
        self.shell.onboarding.creating = false;
        let Some(h) = self.hosts.iter_mut().find(|h| h.id == reply.host && h.generation == reply.generation) else {
            return;
        };
        match reply.result {
            Ok(b) => {
                let target = BoxRef::new(&h.id, &b.id);
                if !h.boxes.iter().any(|x| x.id == b.id) {
                    h.boxes.push(b);
                }
                self.shell.onboarding.created = Some(target);
                self.refresh_host(&reply.host);
            }
            Err(e) => self.shell.onboarding.create_error = Some(e.message),
        }
    }

    /// *Open <manager>* on the card.
    pub fn open_created_manager(&mut self) {
        if let Some(target) = self.shell.onboarding.created.clone() {
            self.select(target);
        }
    }

    /// Picks the harness on step 1. Not while its check is running.
    pub fn choose_onboarding_harness(&mut self, host: &str, id: &str) {
        let known = self.offered_harnesses().iter().any(|o| o.host == host && o.config.id == id);
        let running =
            self.shell.onboarding.chosen.as_ref().or(self.onboarding_harness().as_ref()).is_some_and(|(h, i)| {
                self.harness_check(h, i).is_some_and(|c| c.outcome == super::harness_check::Outcome::Running)
            });
        if known && !running {
            self.shell.onboarding.chosen = Some((host.to_owned(), id.to_owned()));
        }
    }
}

/// The first proposal in the agent's folder, if it has written one that reads.
async fn read_proposal(access: Access) -> Result<Option<Proposal>> {
    let mut files = super::manager_files::list(&access, PROPOSALS).await?;
    files.retain(|f| f.name.ends_with(".json"));
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let Some(file) = files.first() else { return Ok(None) };
    let text = super::manager_files::prefix(&access, &file.path, 16_000).await?;
    Ok(serde_json::from_str::<Proposal>(&text).ok().filter(|p| !p.name.trim().is_empty()))
}
