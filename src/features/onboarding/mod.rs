//! Onboarding (docs/design/new-shell/SPEC.md §10 and §11): step 1 picks a harness, signs it in
//! and checks that it runs; step 2 is the conversation with it, in a box of its own. Nothing here
//! is a form: the harness is the first thing, and everything after it is the agent's.

use crate::api::{Api, NewBox};
use crate::app::{BoxRef, Host, Msg};
use crate::client::Result;
use crate::cx::{Cx, Effect, View};
use crate::features::files::transfer::Access;
use crate::features::github::{Command, Github};
use crate::features::harness::HarnessConfig;
use crate::features::shell::Page;
use crate::model::Sandbox;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

mod computer;
pub use computer::Offered;
use computer::inventory_settled;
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
pub const ACCESS: &str = "Discobox API access, on the tasks it leads only. No secrets are shared unless you pick them.";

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

/// What a person can do on the onboarding pages (from the views).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/onboarding.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum OnboardingAction {
    /// Picks a harness on step 1.
    Choose { host: String, id: String },
    /// Picks the computer a new manager runs on, on step 1.
    Computer { host: String },
    /// *Continue this conversation* on a box that is only named Getting started.
    Adopt {},
    /// Continues the Getting started box that is on another computer.
    ContinueOn { host: String },
    /// *Continue with <Agent>*.
    Start {},
    /// *Start it*: the Getting started box has stopped.
    Resume {},
    /// *Create it*. The card and the sheet send the proposal they showed (its `signature`), and a
    /// proposal that changed since is not created. One that sends none is refused.
    Create {
        #[serde(default)]
        #[cfg_attr(test, ts(optional))]
        shown: Option<String>,
    },
    /// *Open <manager>* on the card.
    OpenManager {},
}

/// What a job of this feature brings back. A late answer for a conversation or a connection that
/// has gone is still delivered: each one decides for itself what it still means (a create that
/// finished after the person left made things they should hear about).
pub enum OnboardingMsg {
    /// The onboarding box was created (or refused).
    Started(Box<Reply>),
    /// The agent's proposal was read.
    Proposal(Box<ProposalReply>),
    /// *Create it* answered.
    Created(Box<CreatedReply>),
    /// The agent's edited files were copied into the manager.
    Files(Box<FilesReply>),
    /// A box the server made was named and tagged.
    Meta(Box<MetaReply>),
}

impl From<OnboardingMsg> for Msg {
    fn from(m: OnboardingMsg) -> Msg {
        Msg::Onboarding(Box::new(m))
    }
}

/// What onboarding reads of the features beside it and may not change.
pub struct Around<'a> {
    pub(crate) github: &'a Github,
    /// The hue the next manager gets.
    pub(crate) hue: &'static str,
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
    /// Creating the onboarding box: the attempt that is in flight. Only its own reply clears it.
    starting: Option<u64>,
    starts: crate::jobs::Attempts,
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
    /// When the sheet last opened (the app's clock): Enter pressed as it appears confirms nothing.
    sheet_opened_at: Option<f64>,
    /// The confirmation the guard's second was counted for. A press for another one (the token or
    /// choice changed since the last tick) starts the second over instead of borrowing this one.
    armed_for: Option<String>,
    /// The ready proposal the sheet last opened for, so *Not now* isn't undone by the next read.
    sheet_seen: Option<String>,
    /// The manager's box exists and only its name and tags are left (retried by *Try again*).
    manager_meta: Option<MetaPending>,
}

impl Onboarding {
    /// What a person asked for.
    pub fn act(&mut self, cx: &mut Cx, around: Around, action: OnboardingAction) {
        match action {
            OnboardingAction::Choose { host, id } => self.choose_harness(cx, &host, &id),
            OnboardingAction::Computer { host } => self.choose_computer(cx, &host),
            OnboardingAction::Adopt {} => self.adopt(cx),
            OnboardingAction::ContinueOn { host } => self.continue_on(cx, &host),
            OnboardingAction::Start {} => self.start(cx),
            OnboardingAction::Resume {} => self.resume(cx),
            OnboardingAction::Create { shown } => self.create(cx, around.github, around.hue, shown.as_deref()),
            OnboardingAction::OpenManager {} => self.open_manager(cx),
        }
    }

    /// What a job brought back.
    pub fn update(&mut self, cx: &mut Cx, msg: OnboardingMsg) {
        match msg {
            OnboardingMsg::Started(reply) => self.apply_started(cx, *reply),
            OnboardingMsg::Proposal(reply) => self.apply_proposal(cx, *reply),
            OnboardingMsg::Created(reply) => self.apply_created(cx, *reply),
            OnboardingMsg::Files(reply) => self.apply_files(cx, *reply),
            OnboardingMsg::Meta(reply) => self.apply_meta(cx, *reply),
        }
    }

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
        self.starting.is_some()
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

    /// How long the sheet ignores its *Create it* after it opens, in seconds: time to read what
    /// it asks before an Enter that was meant for something else can confirm it.
    pub const SHEET_ARMS_AFTER: f64 = 1.0;

    /// The sheet has been open long enough for *Create it* to count (`now` is the app's clock).
    pub fn sheet_armed(&self, now: f64) -> bool {
        self.sheet_opened_at.is_none_or(|at| now >= at + Self::SHEET_ARMS_AFTER)
    }

    /// The sheet shows (or shows something new): its guard starts again from `now`, so what the
    /// person is looking at has had its second whether the sheet opened or was redrawn for a
    /// changed proposal while open (cc3:F3).
    pub(super) fn open_sheet(&mut self, now: f64) {
        self.sheet_opened_at = Some(now);
        self.sheet = true;
    }

    /// What the card for the proposal on screen shows, as one string, for *Create it* to send back.
    pub fn signature(&self, v: &View) -> Option<String> {
        self.ready_signature(v)
    }

    /// The guard counts for `confirmation` from now (the sheet showed it, or a press arrived for one it
    /// hadn't counted).
    pub(crate) fn arm_for(&mut self, confirmation: Option<String>, now: f64) {
        self.sheet_opened_at = Some(now);
        self.armed_for = confirmation;
    }

    /// The confirmation the guard's second belongs to.
    pub(crate) fn armed_for(&self) -> Option<&str> {
        self.armed_for.as_deref()
    }

    /// What the card and the sheet confirm, as one string, for the key, the second the sheet
    /// ignores *Create it*, and the create itself: the proposal on screen, the GitHub choice and
    /// the secret it names, the harness the manager would run (read from the agent's box), and how
    /// often a pasted token was edited (never the token) (cx4:t3, t4, t19).
    pub fn confirmation(&self, v: &View, github: &crate::features::github::Github) -> Option<String> {
        let signature = self.ready_signature(v)?;
        let harness = self.agent.as_ref().and_then(|a| v.find_box(a)).and_then(|b| b.config.harness_config_id.clone());
        serde_json::to_string(&serde_json::json!([
            signature,
            format!("{:?}", github.choice()),
            github.token_revision(),
            harness,
            // The secret a retry would reuse (or, once it is deleted, replace with one made from
            // whatever token is typed), and whether its deletion is under way (cx5:t3).
            github.made().map(|(id, _)| id.as_str()),
            github.discarding(),
            // Whether the press would only drop the naming that can't be retried (F2).
            self.naming_blocked(v),
        ]))
        .ok()
    }

    /// A proposal is ready to ask for access to GitHub: its choices can be read.
    pub fn wants_secrets(&self) -> bool {
        self.agent.is_some() && self.proposal.as_ref().is_some_and(Proposal::can_create)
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
    pub(crate) fn put_agent(&mut self, agent: Option<BoxRef>) {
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
    /// What a scene shows for a server that refuses the Discobox API for the box (the sheet's way).
    pub(crate) fn set_api_unavailable(&mut self, on: bool) {
        self.api_unavailable = on;
    }
    #[cfg(test)]
    pub(crate) fn set_note_for_test(&mut self, note: Option<String>) {
        self.note = note;
    }
    /// A *Create it* that was drawn for something else is refused, with the reason.
    pub(crate) fn refuse_create(&mut self, why: &str) {
        self.create_error = Some(why.to_owned());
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
