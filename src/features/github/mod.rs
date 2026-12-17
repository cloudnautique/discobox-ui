//! GitHub: the Apps and logins Discobox acts as, and how a manager's box is given access.
//!
//! - `access`: the GitHub choice of the manager that onboarding creates, owned by `State` as one
//!   `Github` field. Its state is private; it works through a `Cx` and is told of the
//!   conversation it serves with `begin` and `reset`.
//! - `flows`: the process-wide `FlowLease` that keeps one sign-in or app creation running at a time.
//! - `app`: the manifest flow that makes the person's own GitHub App, and the device flow.
//! - `accounts`: the logins kept on the computer, and the page's state.
//! - `settings`: the Settings window's page.
//! - `in_review`: the same setup inside a review on the Needs you page.

pub mod access;
pub mod accounts;
pub mod app;
pub mod flows;
pub mod in_review;
pub mod settings;
#[cfg(test)]
mod spec_pins;

use crate::jobs::{Attempts, Scoped};
use crate::{client::ClientError, jobs::Scope};
pub use access::{Choice, Command, ENV, Progress, Reach, create_with_access, grants, is_github};
use serde::{Deserialize, Serialize};

/// What a person can do to the GitHub choice (from the views).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/github.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum GithubAction {
    /// Pick `none`, `paste`, or a listed secret's id.
    Choose { choice: String },
    /// Delete the secret made from the pasted token: the one the button was drawn for, by id.
    Discard { id: String },
}

/// What a job of this feature brings back.
pub enum GithubMsg {
    Secrets(Scoped<Vec<(String, String)>>),
    Discarded(Scoped<Result<(), ClientError>>),
}

impl GithubMsg {
    /// The connection it was asked of.
    pub fn scope(&self) -> &Scope {
        match self {
            GithubMsg::Secrets(s) => &s.scope,
            GithubMsg::Discarded(s) => &s.scope,
        }
    }
}

#[derive(Default)]
pub struct Github {
    choice: Choice,
    /// The GitHub secrets the server holds: id and name.
    secrets: Vec<(String, String)>,
    secrets_read: bool,
    token: rune::TextEdit,
    /// How many times the pasted token was edited. A count, never the token: it lets what the
    /// person confirmed say the token changed under it (cx4:t4).
    token_revision: u64,
    progress: Progress,
    /// The secret made from the pasted token, id and name. It exists before the manager does, so
    /// when the create fails it is kept for *Try again*, or deleted on request.
    made: Option<(String, String)>,
    /// What `made` was routed for. A proposal that has changed since needs its own secret.
    made_for: Option<Reach>,
    /// `made` secrets the proposal has outgrown, or that could not be deleted: replaced (deleted,
    /// then made again) when the manager is next created.
    stale: Vec<(String, String)>,
    /// Deleting `made` is under way.
    discarding: bool,
    discard_error: Option<String>,
    /// One per conversation (`begin`); an answer for an earlier one is dropped.
    attempts: Attempts,
    /// The computer of the conversation.
    target: Option<String>,
}

impl Github {
    pub fn choice(&self) -> &Choice {
        &self.choice
    }

    pub fn secrets(&self) -> &[(String, String)] {
        &self.secrets
    }

    pub fn token(&self) -> &rune::TextEdit {
        &self.token
    }

    /// For the field's `on_edit`.
    pub fn token_mut(&mut self) -> &mut rune::TextEdit {
        self.token_revision += 1;
        &mut self.token
    }

    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    pub fn made(&self) -> Option<&(String, String)> {
        self.made.as_ref()
    }

    pub fn discarding(&self) -> bool {
        self.discarding
    }

    pub fn discard_error(&self) -> Option<&str> {
        self.discard_error.as_deref()
    }
}

/// For the `--snap` scenes and tests, which set a conversation up without the server.
impl Github {
    pub fn set_secrets(&mut self, secrets: Vec<(String, String)>, read: bool) {
        self.secrets = secrets;
        self.secrets_read = read;
    }

    #[cfg(test)]
    pub fn secrets_read(&self) -> bool {
        self.secrets_read
    }

    pub fn token_revision(&self) -> u64 {
        self.token_revision
    }

    pub fn set_token(&mut self, token: &str) {
        self.token_revision += 1;
        self.token.replace_text(token);
    }
}

#[cfg(test)]
impl Github {
    pub fn set_choice(&mut self, choice: Choice) {
        self.choice = choice;
    }

    pub fn set_made(&mut self, made: Option<(String, String)>, made_for: Option<Reach>) {
        self.made = made;
        self.made_for = made_for;
    }

    pub fn set_stale(&mut self, stale: Vec<(String, String)>) {
        self.stale = stale;
    }

    pub fn set_discarding(&mut self, on: bool) {
        self.discarding = on;
    }

    pub fn attempt(&self) -> u64 {
        self.attempts.current()
    }

    pub fn stale(&self) -> &[(String, String)] {
        &self.stale
    }

    pub fn made_for(&self) -> Option<&Reach> {
        self.made_for.as_ref()
    }
}
