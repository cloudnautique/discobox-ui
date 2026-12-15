//! Onboarding (docs/design/new-shell/SPEC.md §10 and §11): step 1 picks a harness, signs it in
//! and checks that it runs; step 2 is the conversation with it, in a box of its own. Nothing here
//! is a form: the harness is the first thing, and everything after it is the agent's.

use crate::api::{Api, NewBox};
use crate::app::shell::{HarnessConfig, Page};
use crate::app::{BoxRef, Host, Msg, State};
use crate::client::{Operation, Request, Result};
use crate::files::transfer::Access;
use crate::model::Sandbox;
use std::collections::BTreeMap;
use std::sync::Arc;

mod computer;
mod conversation;
pub use conversation::*;
mod create;
pub use create::*;
mod prompts;
pub use prompts::*;
mod proposal;
pub use proposal::*;
mod staging;
pub use staging::*;
#[cfg(test)]
mod tests;

/// What *Create it* grants the manager, in the words the card shows: it is the `discoboxApi` flag
/// on the create request, which lets the box call the Discobox API on the boxes it leads and no
/// others. The request names no secrets to delegate, so it gets none; a secret is shared only when
/// the person picks it.
pub const ACCESS: &str = "Discobox API access, on the boxes it leads only. No secrets are shared unless you pick them.";

/// The tag on the onboarding box.
pub const TAG: &str = "onboarding";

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
    chosen: Option<(String, String)>,
    /// Counts the person's choices of computer and harness on step 1. A Start remembers the count
    /// it began at, so its late answer can tell whether the person has chosen again since.
    picks: u64,
    /// The onboarding box, once step 2 has started.
    agent: Option<BoxRef>,
    /// The box the conversation's state below belongs to, and which attempt of it this is. Both
    /// change together when the agent changes, and every async result carries them.
    owner: Option<BoxRef>,
    attempt: u64,
    /// A box that was only *named* Getting started, which the person chose to continue. It is
    /// never recorded as onboarding's and never archived when the manager is made.
    adopted: Option<BoxRef>,
    /// Creating the onboarding box.
    starting: bool,
    /// Why it couldn't start.
    error: Option<String>,
    /// A request for the box has been seen: its read access is settled once none waits.
    seen_request: bool,
    /// What the agent proposed, once it wrote it.
    proposal: Option<Proposal>,
    /// The agent's `manager.yaml` draft and its diff, read-only.
    drafts: Drafts,
    /// The server refused `discoboxApi` for the onboarding box, so the confirmation sheet is the way.
    api_unavailable: bool,
    /// Files to copy into the sheet-made manager once it runs.
    staged: Option<Staged>,
    copying: bool,
    /// The Getting started box to archive once its edited files are in the manager: it holds the
    /// only copy until then.
    pending_archive: Option<Source>,
    /// How the copy went, for the card.
    files_note: Option<String>,
    /// The proposal read in flight, by box, connection generation and attempt: only its own reply
    /// settles it, and it is dropped when its connection or conversation changes.
    proposal_reading: Option<(BoxRef, u64, u64)>,
    proposal_next: f64,
    /// *Create it* is under way.
    creating: bool,
    /// The manager *Create it* made.
    created: Option<BoxRef>,
    /// Why it couldn't be created.
    create_error: Option<String>,
    /// The onboarding box is made and its terminal should go live, with the keyboard in it, as
    /// soon as it runs: the person types to the agent, it isn't a saved screen.
    go_live: bool,
    reread_next: f64,
    /// Why step 1 is showing instead of step 2.
    note: Option<String>,
    /// The confirmation sheet for a ready proposal is open, over whatever page shows.
    sheet: bool,
    /// The ready proposal the sheet last opened for, so *Not now* isn't undone by the next read.
    sheet_seen: Option<String>,
    /// The manager's box exists and only its name and tags are left (retried by *Try again*).
    manager_meta: Option<MetaPending>,
}

impl Onboarding {
    /// The harness picked on step 1: its computer and id.
    pub fn chosen(&self) -> &Option<(String, String)> {
        &self.chosen
    }
    /// How many times the person has chosen a computer or harness on step 1.
    pub fn picks(&self) -> u64 {
        self.picks
    }
    /// The onboarding box, once step 2 has started.
    pub fn agent(&self) -> &Option<BoxRef> {
        &self.agent
    }
    /// A Getting started box the person chose to continue, which onboarding didn't make.
    pub fn adopted(&self) -> &Option<BoxRef> {
        &self.adopted
    }
    /// The onboarding box is being created.
    pub fn starting(&self) -> bool {
        self.starting
    }
    /// Why it couldn't start.
    pub fn error(&self) -> &Option<String> {
        &self.error
    }
    /// A request for the box has been seen.
    pub fn seen_request(&self) -> bool {
        self.seen_request
    }
    /// What the agent proposed, once it wrote it.
    pub fn proposal(&self) -> &Option<Proposal> {
        &self.proposal
    }
    /// The agent's `manager.yaml` draft and its diff.
    pub fn drafts(&self) -> &Drafts {
        &self.drafts
    }
    /// The server refused `discoboxApi` for the onboarding box.
    pub fn api_unavailable(&self) -> bool {
        self.api_unavailable
    }
    /// Files waiting to be copied into the manager.
    pub fn staged(&self) -> &Option<Staged> {
        &self.staged
    }
    /// How the copy of the agent's files went.
    pub fn files_note(&self) -> &Option<String> {
        &self.files_note
    }
    /// *Create it* is under way.
    pub fn creating(&self) -> bool {
        self.creating
    }
    /// The manager *Create it* made.
    pub fn created(&self) -> &Option<BoxRef> {
        &self.created
    }
    /// Why it couldn't be created.
    pub fn create_error(&self) -> &Option<String> {
        &self.create_error
    }
    /// The onboarding box's terminal should go live as soon as it runs.
    pub fn go_live(&self) -> bool {
        self.go_live
    }
    /// Why step 1 is showing instead of step 2.
    pub fn note(&self) -> &Option<String> {
        &self.note
    }
    /// The confirmation sheet for a ready proposal is open.
    pub fn sheet(&self) -> bool {
        self.sheet
    }

    /// *New manager*: step 1 starts from the default harness, whatever was picked before.
    pub fn forget_choice(&mut self) {
        self.chosen = None;
        self.picks += 1;
        self.error = None;
        self.note = None;
    }

    /// What a scene shows of the agent's proposal and drafts.
    pub fn set_proposal(&mut self, proposal: Option<Proposal>) {
        self.proposal = proposal;
    }
    pub fn set_drafts(&mut self, drafts: Drafts) {
        self.drafts = drafts;
    }

    #[cfg(test)]
    pub(crate) fn set_agent(&mut self, agent: Option<BoxRef>) {
        self.agent = agent;
    }
    #[cfg(test)]
    pub(crate) fn set_created(&mut self, created: Option<BoxRef>) {
        self.created = created;
    }
    #[cfg(test)]
    pub(crate) fn set_staged(&mut self, staged: Option<Staged>) {
        self.staged = staged;
    }
    /// A restart: nothing of the conversation's proposal is in memory.
    #[cfg(test)]
    pub(crate) fn forget_proposal(&mut self) {
        self.proposal = None;
        self.agent = None;
        self.sheet = false;
        self.sheet_seen = None;
    }
    #[cfg(test)]
    pub(crate) fn set_api_unavailable(&mut self, on: bool) {
        self.api_unavailable = on;
    }
    #[cfg(test)]
    pub(crate) fn set_create_error(&mut self, error: Option<String>) {
        self.create_error = error;
    }
    #[cfg(test)]
    pub(crate) fn proposal_mut(&mut self) -> &mut Option<Proposal> {
        &mut self.proposal
    }
    /// The computer the conversation's box is on.
    pub(crate) fn owner_host(&self) -> Option<&str> {
        self.owner.as_ref().map(|o| o.host.as_str())
    }
}
