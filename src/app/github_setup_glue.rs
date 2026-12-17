//! GitHub setup inside a review (Act 6 SPEC §5, boards 29 and 30): the main window's side of
//! `features::github::in_review`. The setup is Settings ▸ Credentials' own (`accounts::act`), run
//! for the computer of the request it was opened from; the Apps it makes or changes are written to
//! the main window's preferences, and a login it connects is offered to the review, which still
//! approves nothing until its button is pressed.

use super::{Msg, State};
use crate::features::github::accounts::{self, Ax, Env, Flow, IdentityAction, Setup, Update};
use crate::features::github::in_review::SetupStart;
use crate::settings_catalog::{Project, Scope};

fn wrap(update: Update) -> Msg {
    Msg::GithubSetup(Box::new(update))
}

/// What a step of the setup was doing before it ran, to see where it went.
struct Before {
    flow: Flow,
    card_app: Option<String>,
}

impl State {
    /// The computer `host` as GitHub's setup acts on it, while connected.
    pub fn github_scope(&self, host: &str) -> Option<Scope> {
        let h = self.host(host).filter(|h| h.connection().is_connected())?;
        Some(Scope { host: h.id().to_owned(), generation: h.generation(), project: h.project_id()?.to_owned() })
    }

    /// The setup's environment: the computer of the request it was opened for, while connected.
    pub fn github_setup_env(&self) -> Env {
        let project = self
            .github_scope(self.github_setup.host())
            .map(|scope| Project { client: self.host(&scope.host).expect("connected").transport().clone(), scope });
        Env::for_form(project, &self.github_setup.form)
    }

    /// The review's *Connect GitHub*, *Connect a bot login*, *Reconnect* and *Add a token*: the
    /// setup takes the review's place, for the request it shows.
    pub fn open_github_setup(&mut self, start: SetupStart) {
        let Some(review) = self.needs_you_reviewing() else { return };
        let key = review.item().key.clone();
        let (owner, reach) = review.item().github_reach();
        let (apps, removed) = (self.prefs.github_apps.clone(), self.prefs.github_removed_logins.clone());
        let was = self.host(self.github_setup.host()).map(|h| h.name().to_owned()).unwrap_or_default();
        let stopped = self.github_setup.show_for(key, &apps, &removed);
        let env = self.github_setup_env();
        if env.project().is_none() {
            self.github_setup.hide();
            return;
        }
        let before = self.setup_before();
        let setup = &mut self.github_setup;
        if setup.accounts.sync_scope(&env) {
            setup.form.clear_drafts();
        }
        setup.accounts.show(&mut Ax::new(&env, &mut self.jobs, wrap), &apps);
        match start {
            SetupStart::Connect { bot } => {
                if !setup.accounts.usable().is_empty() {
                    if *setup.accounts.flow() == Flow::Idle {
                        self.setup_act(IdentityAction::Connect { bot });
                    }
                } else {
                    // Once the App is ready, it signs this login in.
                    setup.then = Some(bot);
                    // A card already partway through making an App goes on as it is. One that
                    // only offers to start (the first run, with no App saved) starts here.
                    let a = &setup.accounts;
                    let blank = a.app().is_none() && a.setup() == Setup::Start && a.busy().is_none();
                    if !a.card() || blank {
                        // An App partway through setup goes on from the step it saved; otherwise
                        // a new one, owned by whoever owns what the request asks for.
                        let unfinished = a
                            .apps()
                            .iter()
                            .find(|a| !a.missing && !a.client_id.is_empty() && a.stage != "ready")
                            .map(|a| a.client_id.clone());
                        match unfinished {
                            Some(id) => self.setup_act(IdentityAction::ContinueApp { client_id: id }),
                            None => {
                                self.setup_act(IdentityAction::AddApp {});
                                if !owner.is_empty() {
                                    self.github_setup.form.app_owner = rune::TextEdit::new(owner);
                                }
                            }
                        }
                    }
                }
            }
            SetupStart::Reconnect { id, scope } => {
                if setup.accounts.read {
                    self.setup_act(IdentityAction::Reconnect { id, scope });
                } else {
                    setup.pending = Some((id, scope));
                }
            }
            SetupStart::Token {} => {
                setup.accounts.cancel();
                setup.form.clear_drafts();
                setup.accounts.toggle_token_form();
                setup.form.scope = rune::TextEdit::new(reach);
            }
        }
        if stopped {
            // The sign-in waiting on the other computer ended with its setup (S2).
            self.github_setup.accounts.tell(format!("Signing in on {was} was stopped."));
        }
        self.after_setup_step(before);
    }

    /// A press inside the setup.
    pub fn act_github_setup(&mut self, action: IdentityAction) {
        if self.github_setup.open().is_none() {
            return;
        }
        if matches!(action, IdentityAction::Cancel {} | IdentityAction::CloseCard {} | IdentityAction::StartOver {}) {
            self.github_setup.then = None;
        }
        let before = self.setup_before();
        self.setup_act(action);
        self.after_setup_step(before);
    }

    /// *Back to it* and *Back to the request*: the review again, the setup kept as it is. *Cancel*
    /// also ends what the setup was doing; an App keeps the step it reached.
    pub fn leave_github_setup(&mut self, cancel: bool) {
        if cancel {
            let setup = &mut self.github_setup;
            setup.then = None;
            setup.accounts.cancel();
            if setup.accounts.card() {
                setup.accounts.close_card();
            }
        }
        self.github_setup.hide();
    }

    pub(crate) fn apply_github_setup(&mut self, update: Update) {
        let env = self.github_setup_env();
        let before = self.setup_before();
        let setup = &mut self.github_setup;
        if setup.accounts.sync_scope(&env) {
            setup.form.clear_drafts();
        }
        let read = matches!(update, Update::Read { .. });
        // The id a login or token was saved as: the review is offered that secret, not a name.
        if let Update::Saved { result: Ok(()), after, .. } = &update {
            setup.saved_id = after.secret_id().map(str::to_owned);
        }
        setup.accounts.apply(&mut Ax::new(&env, &mut self.jobs, wrap), update);
        if read
            && setup.accounts.read
            && let Some((id, scope)) = setup.pending.take()
        {
            self.setup_act(IdentityAction::Reconnect { id, scope });
        }
        self.after_setup_step(before);
    }

    /// The setup hides when the review it was opened for is no longer the one showing. A login
    /// connected for the request showing that its review hasn't had yet is offered to it.
    pub(crate) fn keep_github_setup(&mut self) -> bool {
        self.offer_connected();
        let Some(open) = self.github_setup.open() else { return false };
        let showing = self.needs_you_reviewing().map(|r| &r.item().key);
        if showing == Some(open) {
            return false;
        }
        self.github_setup.hide();
        true
    }

    /// The review showing reads its context again for a login connected for it, choosing that
    /// login's secret if it fits; whether the setup was still open when it finished or not.
    fn offer_connected(&mut self) {
        let Some(key) = self.needs_you_reviewing().map(|r| r.item().key.clone()) else { return };
        if let Some(secret) = self.github_setup.offer_for(&key) {
            self.reload_approval_preferring(secret);
        }
    }

    fn setup_before(&self) -> Before {
        let a = &self.github_setup.accounts;
        Before { flow: a.flow().clone(), card_app: a.app().filter(|_| a.card()).map(|a| a.client_id.clone()) }
    }

    fn setup_act(&mut self, action: IdentityAction) {
        let env = self.github_setup_env();
        let setup = &mut self.github_setup;
        if setup.accounts.sync_scope(&env) {
            setup.form.clear_drafts();
        }
        accounts::act(&mut setup.accounts, &mut setup.form, &env, &mut self.jobs, wrap, action);
    }

    /// What follows a step: an App just made ready signs in through itself; a login just connected
    /// is offered to the review; the Apps are saved; a setup with nothing left to show hides.
    fn after_setup_step(&mut self, before: Before) {
        let finished = before.card_app.filter(|id| {
            !self.github_setup.accounts.card() && self.github_setup.accounts.usable().iter().any(|a| &a.client_id == id)
        });
        if let Some(client_id) = finished
            && let Some(bot) = self.github_setup.then.take()
            && self.github_setup.open().is_some()
        {
            let env = self.github_setup_env();
            let setup = &mut self.github_setup;
            setup.accounts.connect(&mut Ax::new(&env, &mut self.jobs, wrap), bot, None, Some(client_id));
        }
        // A sign-in or save under way belongs to the request it began for.
        let flow = self.github_setup.accounts.flow().clone();
        let active =
            self.github_setup.accounts.busy().is_some() || matches!(flow, Flow::Code { .. } | Flow::Choose { .. });
        if active {
            self.github_setup.note_started();
        }
        if let Flow::Connected { login } = flow
            && !matches!(&before.flow, Flow::Connected { login: was } if *was == login)
        {
            self.github_setup.then = None;
            self.github_setup.note_connected(login);
            self.offer_connected();
        } else if !active {
            self.github_setup.forget_started();
        }
        self.save_setup_apps();
        if self.github_setup.open().is_some() && self.github_setup.empty() && self.github_setup.pending.is_none() {
            self.github_setup.hide();
        }
    }

    /// Writes what the setup changed of the Apps to preferences. The offline demo's Apps are made
    /// up: nothing done to them is saved.
    fn save_setup_apps(&mut self) {
        let setup = &mut self.github_setup;
        let changed = setup.accounts.take_apps_changed();
        if !changed || setup.accounts.on_demo() || self.github_setup_env().demo() {
            return;
        }
        let setup = &mut self.github_setup;
        let (apps, removed) = (setup.accounts.apps().to_vec(), setup.accounts.removed_logins().to_vec());
        crate::features::github::settings::merge_apps(&mut self.prefs.github_apps, &setup.seen_apps, &apps);
        crate::features::github::settings::merge_removed(
            &mut self.prefs.github_removed_logins,
            &setup.seen_removed,
            &removed,
        );
        setup.seen_apps = apps;
        setup.seen_removed = removed;
        self.prefs_changed();
    }
}
