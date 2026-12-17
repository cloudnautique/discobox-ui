//! GitHub setup inside a review (Act 6 SPEC §5, boards 29 and 30): the setup Settings ▸
//! Credentials shows, over its own `Accounts` and `Form`, in the place of a request's review on the
//! Needs you page. It is shown for one request at a time and hides when that review goes; what it
//! was doing stays (a code keeps waiting, an App keeps its step) for the next time it opens.
//!
//! This is the state; `app::github_setup_glue` runs it in the main window.

use crate::features::approvals::Key;
use crate::features::github::accounts::{Accounts, Flow, Form};
use crate::prefs::GithubApp;
use serde::{Deserialize, Serialize};

/// What opened the setup: a button of the review's credential list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum SetupStart {
    /// *Connect GitHub* or *Connect a bot login*.
    Connect { bot: bool },
    /// *Reconnect* on a login whose sign-in ended: the secret's id, and the computer's key the
    /// row was drawn for (`Scope::key`), so a row from another computer reconnects nothing.
    Reconnect { id: String, scope: String },
    /// *Add a token*.
    Token {},
}

#[derive(Default)]
pub struct InReview {
    pub accounts: Accounts,
    pub form: Form,
    /// The request the setup is showing for, while it shows.
    open: Option<Key>,
    /// The computer `accounts` were last shown for.
    host: String,
    /// The Apps and orphaned logins as preferences had them when `accounts` last read or wrote
    /// them: only what this setup changed since is written back (`settings::merge_apps`).
    pub(crate) seen_apps: Vec<GithubApp>,
    pub(crate) seen_removed: Vec<String>,
    /// A *Reconnect* waiting for the computer's logins to be read: the secret's id and the
    /// computer's key its row was drawn for.
    pub(crate) pending: Option<(String, String)>,
    /// *Connect GitHub* or *Connect a bot login* opened the App's setup first: once the App is
    /// ready, it signs in that kind of login.
    pub(crate) then: Option<bool>,
    /// The request a sign-in or token save under way was started for: what it connects is
    /// offered to that request, even when the setup was left (*Back to it*) before it finished.
    started: Option<Key>,
    /// The login the setup connected, the request it was connected for, and the id it was saved
    /// as: the review of that request reads its context again, preferring that secret.
    connected: Option<Connected>,
    /// The id the last login or token was saved as (`Update::Saved`), until it is connected.
    pub(crate) saved_id: Option<String>,
}

#[derive(Clone, Debug)]
struct Connected {
    key: Key,
    login: String,
    secret: Option<String>,
    /// The review of `key` has been asked to read its context again for it.
    offered: bool,
}

impl InReview {
    /// The request the setup is showing for.
    pub fn open(&self) -> Option<&Key> {
        self.open.as_ref()
    }

    /// The computer the setup belongs to.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Shows the setup for `key`. A setup that is doing nothing starts afresh from preferences;
    /// one that is waiting on GitHub or partway through a step is kept as it was, unless `key` is
    /// on another computer: then it starts afresh all the same, and this says whether a sign-in
    /// begun on the other one was stopped by it.
    pub(crate) fn show_for(&mut self, key: Key, prefs_apps: &[GithubApp], prefs_removed: &[String]) -> bool {
        let idle = *self.accounts.flow() == Flow::Idle
            && self.accounts.busy().is_none()
            && !self.accounts.card()
            && !self.accounts.token_form();
        let moved = !self.host.is_empty() && self.host != key.host;
        let stopped = moved && matches!(self.accounts.flow(), Flow::Code { .. } | Flow::Choose { .. });
        // The offline demo's Apps are never written to preferences: its setup keeps its own.
        if (idle && !self.accounts.on_demo()) || self.host != key.host {
            self.accounts = Accounts::default();
            self.form.clear_drafts();
            self.accounts.load_removed(prefs_removed);
            self.seen_apps = prefs_apps.to_vec();
            self.seen_removed = prefs_removed.to_vec();
        }
        self.host = key.host.clone();
        self.pending = None;
        // A login connected for this request is still its own; one for another is not.
        self.connected = self.connected.take().filter(|c| c.key == key);
        // What is chained after the App is decided again by the button that opened it.
        self.then = None;
        self.open = Some(key);
        if moved {
            self.started = None;
        }
        stopped
    }

    /// Hides the setup; what it was doing stays. The pasted token never does.
    pub fn hide(&mut self) {
        self.open = None;
        self.pending = None;
        self.form.clear_drafts();
        if self.accounts.token_form() {
            self.accounts.close_token_form();
        }
    }

    /// Nothing is left to show: no card, no sign-in, no token form.
    pub fn empty(&self) -> bool {
        *self.accounts.flow() == Flow::Idle && !self.accounts.card() && !self.accounts.token_form()
    }

    /// Notes that a sign-in or token save began while the setup showed its request.
    pub(crate) fn note_started(&mut self) {
        if self.started.is_none() {
            self.started = self.open.clone();
        }
    }

    /// A sign-in that ended without connecting anything belongs to no request any more.
    pub(crate) fn forget_started(&mut self) {
        self.started = None;
    }

    /// Records that `login` was connected for the request it was started for (or the one
    /// showing), as the secret the server last said it saved.
    pub(crate) fn note_connected(&mut self, login: String) {
        let secret = self.saved_id.take();
        if let Some(key) = self.started.take().or_else(|| self.open.clone()) {
            self.connected = Some(Connected { key, login, secret, offered: false });
        }
    }

    /// A login connected for `key` and not yet offered to its review, once: the id it was saved
    /// as, when the server said.
    pub(crate) fn offer_for(&mut self, key: &Key) -> Option<Option<String>> {
        let c = self.connected.as_mut().filter(|c| &c.key == key && !c.offered)?;
        c.offered = true;
        Some(c.secret.clone())
    }

    /// The login connected for the request showing, if one was, with the id it was saved as.
    pub fn connected(&self) -> Option<(&str, Option<&str>)> {
        self.connected
            .as_ref()
            .filter(|c| Some(&c.key) == self.open.as_ref())
            .map(|c| (c.login.as_str(), c.secret.as_deref()))
    }
}
