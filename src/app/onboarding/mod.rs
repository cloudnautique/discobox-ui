//! Onboarding (docs/design/new-shell/SPEC.md §10 and §11): step 1 picks a harness, signs it in
//! and checks that it runs; step 2 is the conversation with it, in a box of its own. Nothing here
//! is a form: the harness is the first thing, and everything after it is the agent's.

use super::shell::{HarnessConfig, Page};
use super::{BoxRef, Host, Msg, State};
use crate::api::{Api, NewBox};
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
    pub chosen: Option<(String, String)>,
    /// Counts the person's choices of computer and harness on step 1. A Start remembers the count
    /// it began at, so its late answer can tell whether the person has chosen again since.
    pub(in crate::app) picks: u64,
    /// The onboarding box, once step 2 has started.
    pub agent: Option<BoxRef>,
    /// The box the conversation's state below belongs to, and which attempt of it this is. Both
    /// change together when the agent changes, and every async result carries them.
    owner: Option<BoxRef>,
    pub(crate) attempt: u64,
    /// A box that was only *named* Getting started, which the person chose to continue. It is
    /// never recorded as onboarding's and never archived when the manager is made.
    pub adopted: Option<BoxRef>,
    /// Creating the onboarding box.
    pub starting: bool,
    /// Why it couldn't start.
    pub error: Option<String>,
    /// A request for the box has been seen: its read access is settled once none waits.
    pub seen_request: bool,
    /// What the agent proposed, once it wrote it.
    pub proposal: Option<Proposal>,
    /// The agent's `manager.yaml` draft and its diff, read-only.
    pub drafts: Drafts,
    /// The server refused `discoboxApi` for the onboarding box, so the confirmation sheet is the way.
    pub api_unavailable: bool,
    /// Files to copy into the sheet-made manager once it runs.
    pub staged: Option<Staged>,
    copying: bool,
    /// The Getting started box to archive once its edited files are in the manager: it holds the
    /// only copy until then.
    pending_archive: Option<Source>,
    /// How the copy went, for the card.
    pub files_note: Option<String>,
    /// The proposal read in flight, by box, connection generation and attempt: only its own reply
    /// settles it, and it is dropped when its connection or conversation changes.
    proposal_reading: Option<(BoxRef, u64, u64)>,
    proposal_next: f64,
    /// *Create it* is under way.
    pub creating: bool,
    /// The manager *Create it* made.
    pub created: Option<BoxRef>,
    /// Why it couldn't be created.
    pub create_error: Option<String>,
    /// The onboarding box is made and its terminal should go live, with the keyboard in it, as
    /// soon as it runs: the person types to the agent, it isn't a saved screen.
    pub go_live: bool,
    reread_next: f64,
    /// Why step 1 is showing instead of step 2.
    pub note: Option<String>,
    /// The confirmation sheet for a ready proposal is open, over whatever page shows.
    pub sheet: bool,
    /// The ready proposal the sheet last opened for, so *Not now* isn't undone by the next read.
    pub(crate) sheet_seen: Option<String>,
    /// How the manager gets GitHub.
    pub github: super::github_access::GithubAccess,
    /// The manager's box exists and only its name and tags are left (retried by *Try again*).
    pub manager_meta: Option<MetaPending>,
}

impl Onboarding {
    /// The computer the conversation's box is on.
    pub(crate) fn owner_host(&self) -> Option<&str> {
        self.owner.as_ref().map(|o| o.host.as_str())
    }
}
