//! The Apps and accounts on the page: showing, choosing, forgetting.

use super::*;
use crate::features::github::app::{self as gh};
use crate::prefs::GithubApp;

impl Accounts {
    /// Called when the page is shown: takes the saved Apps (once), and reads the accounts.
    pub fn show<M: Send + 'static>(&mut self, ax: &mut Ax<M>, saved: &[GithubApp]) {
        let (env, jobs, wrap) = ax.parts();
        self.sync_scope(env);
        if !self.loaded {
            self.apps = saved.iter().filter(|a| !a.client_id.is_empty()).cloned().collect();
            self.loaded = !self.apps.is_empty() || env.project.is_some();
            self.card = self.apps.is_empty();
        }
        if env.demo && !self.demo_seeded && self.apps.is_empty() {
            self.demo_seeded = true;
            self.apps = demo_apps();
            self.card = false;
        }
        self.read(&mut Ax::new(env, jobs, wrap));
    }

    /// Notices that the computer changed (or reconnected): what was read from the other one is
    /// forgotten at once, a sign-in begun there is called off, and no row of the old list can be
    /// acted on. Returns whether it changed, so the caller can drop the form's drafts too.
    pub fn sync_scope(&mut self, env: &Env) -> bool {
        if env.project.is_some() {
            self.on_demo = env.demo;
        }
        if self.scope.as_ref() == env.scope() {
            return false;
        }
        self.scope = env.scope().cloned();
        self.accounts.clear();
        self.read = false;
        self.flow = Flow::Idle;
        self.token_form = false;
        self.error = None;
        self.probed.clear();
        self.suspected.clear();
        // Waiting for GitHub to make the App needs no computer: it goes on, and what it brings
        // back is saved (otherwise the App exists on GitHub and is never recorded).
        if !self.making_app {
            self.end_flow();
            self.busy = None;
            self.attempt += 1;
        }
        true
    }

    /// The question *Which GitHub app?* is still the one that was asked: the same kind of login,
    /// computer and login being reconnected (cx3:t11, t12).
    pub fn choosing(&self, bot: bool, again: Option<&str>, scope: &str, login: &str, question: u32) -> bool {
        matches!(&self.flow, Flow::Choose { bot: b, again: a, scope: s, login: l, question: q }
            if *b == bot && a.as_deref() == again && s == scope && l == login && *q == question)
            && again.is_none_or(|id| self.accounts.iter().any(|a| a.id == id && a.login == login))
    }

    /// A press on a row drawn for another computer (or another connection) is not applied.
    pub fn refuse_stale_row(&mut self) {
        self.error = Some("That computer changed. Nothing was changed; look at its logins again.".into());
    }

    /// The number of the read about to start.
    pub(super) fn next_read(&self) -> u64 {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
    }

    /// The counter itself, for a job that numbers its read when it starts it.
    pub(super) fn read_counter(&self) -> std::sync::Arc<std::sync::atomic::AtomicU64> {
        self.reads.clone()
    }

    pub fn read<M: Send + 'static>(&mut self, ax: &mut Ax<M>) {
        let (env, jobs, wrap) = ax.parts();
        let Some(project) = env.project.clone() else { return };
        let seq = self.next_read();
        jobs.spawn(move || wrap(read_job(&project, seq, None, None)));
    }

    /// The Apps a login can be made through: set up, and still on GitHub.
    pub fn usable(&self) -> Vec<&GithubApp> {
        self.apps.iter().filter(|a| a.stage == "ready" && !a.missing && !a.client_id.is_empty()).collect()
    }

    /// The App a login was made through. A login made before Apps were recorded belongs to the
    /// only App there is.
    pub fn app_of(&self, login: &Account) -> Option<&GithubApp> {
        let host = self.scope.as_ref().map_or("", |s| s.host.as_str());
        app_through(&self.apps, &self.removed_logins, host, login)
    }

    /// How a login is recorded: by the computer it was saved on and its secret's *id*, since a
    /// name can be reused by a different login (and two computers can each have a `github-you`
    /// that came through different Apps). Links written by name, or by name alone (as older
    /// versions saved them), still match, but never over an exact one.
    fn login_keys(&self, login: &Account) -> LoginKeys {
        let host = self.scope.as_ref().map_or("", |s| s.host.as_str());
        LoginKeys::new(host, &login.name, Some(&login.id))
    }

    /// The login came through an App that was removed here.
    pub fn through_removed_app(&self, login: &Account) -> bool {
        self.login_keys(login).rank(&self.removed_logins).is_some() && self.app_of(login).is_none()
    }

    /// Takes the saved list of orphaned logins, once, before the Apps are loaded.
    pub fn load_removed(&mut self, removed: &[String]) {
        if !self.loaded {
            self.removed_logins = removed.to_vec();
        }
    }

    pub(super) fn app_mut(&mut self, client_id: &str) -> Option<&mut GithubApp> {
        self.apps.iter_mut().find(|a| a.client_id == client_id)
    }

    /// Writes the card's App into the list (or updates it there) at `stage`.
    pub(super) fn save_app(&mut self, made: Option<&gh::App>, stage: Setup) {
        let current = self.app.clone().unwrap_or_default();
        let mut saved = GithubApp {
            client_id: made.map_or(current.client_id.clone(), |a| a.client_id.clone()),
            slug: made.map_or(current.slug.clone(), |a| a.slug.clone()),
            name: made
                .map_or(current.name.clone(), |a| if a.name.is_empty() { a.slug.clone() } else { a.name.clone() }),
            stage: stage.stage().into(),
            owner: if made.is_some() { self.making_owner.clone() } else { current.owner.clone() },
            public: if made.is_some() { self.making_public } else { current.public },
            missing: false,
            logins: current.logins.clone(),
        };
        match self.app_mut(&saved.client_id) {
            Some(existing) => {
                saved.logins = existing.logins.clone();
                *existing = saved.clone();
            }
            None => self.apps.push(saved.clone()),
        }
        self.app = Some(saved);
        self.apps_changed = true;
    }

    /// Opens the card on a new App, at step 1.
    pub fn begin_add(&mut self) {
        self.attempt += 1;
        self.app = None;
        self.setup = Setup::Start;
        self.card = true;
        self.error = None;
        self.busy = None;
        self.end_flow();
        self.making_app = false;
        self.existing = false;
    }

    /// Closes the card; the App in it stays in the list, as far as it got.
    pub fn close_card(&mut self) {
        self.attempt += 1;
        self.card = false;
        self.app = None;
        self.setup = Setup::Start;
        self.error = None;
        self.busy = None;
        self.end_flow();
        self.making_app = false;
        self.existing = false;
    }

    /// Opens the card on an App that isn't finished, at the step it reached.
    pub fn continue_setup(&mut self, client_id: &str) {
        let Some(app) = self.apps.iter().find(|a| a.client_id == client_id && !a.missing).cloned() else { return };
        self.setup = match app.stage.as_str() {
            "ready" => return,
            "install" => Setup::Install,
            _ => Setup::DeviceFlow,
        };
        self.app = Some(app);
        self.card = true;
        self.error = None;
        self.busy = None;
        self.end_flow();
        self.making_app = false;
        self.attempt += 1;
    }

    /// Forgets an App on this desktop. GitHub is never touched.
    fn forget(&mut self, client_id: &str) {
        // Its logins stay on the computer; they must not pass to another App by default.
        let orphans: Vec<String> = self
            .accounts
            .iter()
            .filter(|a| a.kind != Kind::Token && self.app_of(a).is_some_and(|o| o.client_id == client_id))
            .map(|a| self.login_keys(a).exact().to_owned())
            .chain(self.apps.iter().filter(|a| a.client_id == client_id).flat_map(|a| a.logins.clone()))
            .collect();
        for name in orphans {
            if !self.removed_logins.contains(&name) {
                self.removed_logins.push(name);
            }
        }
        self.apps.retain(|a| a.client_id != client_id);
        self.apps_changed = true;
        if self.app.as_ref().is_some_and(|a| a.client_id == client_id) {
            self.app = None;
        }
    }

    /// "Remove from Discobox": the App leaves the list; logins already made stay on the computer.
    pub fn remove_app(&mut self, client_id: &str) {
        let in_card = self.app.as_ref().is_some_and(|a| a.client_id == client_id);
        self.forget(client_id);
        if in_card {
            self.close_card();
        }
        if self.apps.is_empty() {
            self.begin_add();
        }
    }

    /// "Start over" in the card, at any step: forgets the App being set up and returns to step 1.
    pub fn start_over(&mut self) {
        if let Some(app) = self.app.clone() {
            self.forget(&app.client_id);
        }
        self.begin_add();
    }

    /// "Set up again" for an App GitHub no longer has: forgets it and opens step 1.
    pub fn set_up_again(&mut self, client_id: &str) {
        self.forget(client_id);
        self.begin_add();
    }

    /// GitHub doesn’t know this App: it was deleted there.
    pub fn mark_missing(&mut self, client_id: &str) {
        if let Some(app) = self.app_mut(client_id) {
            app.missing = true;
            self.apps_changed = true;
        }
        if self.app.as_ref().is_some_and(|a| a.client_id == client_id) {
            self.close_card();
        }
    }

    /// Notes that the login saved on `host` came through this App. Only called once the save has
    /// succeeded, so a failed one never leaves a link behind. It is kept by the secret's id when
    /// the save said which it is. Another computer's, or an older, name-only link is left alone.
    pub(super) fn record_login(&mut self, host: &str, client_id: &str, secret_name: &str, secret_id: Option<&str>) {
        let keys = LoginKeys::new(host, secret_name, secret_id);
        for app in &mut self.apps {
            app.logins.retain(|l| !keys.is_this(l));
        }
        self.removed_logins.retain(|l| !keys.is_this(l));
        if let Some(app) = self.app_mut(client_id) {
            app.logins.push(keys.exact().to_owned());
        }
        self.apps_changed = true;
    }

    /// An owner as saved: empty for the person's own account (or their own login).
    pub(super) fn owner_of(&self, text: &str) -> String {
        let text = text.trim();
        let own = self.accounts.iter().any(|a| a.kind == Kind::User && a.login.eq_ignore_ascii_case(text));
        if own { String::new() } else { text.to_owned() }
    }
}

/// The App `login`, saved on computer `host`, came through, from the saved Apps and the logins of
/// removed ones (`Accounts::app_of`, and the review's credential list, which reads them from
/// preferences). A login made before Apps were recorded belongs to the only App there is.
pub fn app_through<'a>(
    apps: &'a [GithubApp],
    removed: &[String],
    host: &str,
    login: &Account,
) -> Option<&'a GithubApp> {
    let keys = LoginKeys::new(host, &login.name, Some(&login.id));
    let best = apps.iter().filter_map(|a| keys.rank(&a.logins).map(|r| (r, a))).max_by_key(|(r, _)| *r);
    best.map(|(_, a)| a).or_else(|| {
        let orphan = keys.rank(removed).is_some();
        if apps.len() == 1 && !orphan { apps.first() } else { None }
    })
}
