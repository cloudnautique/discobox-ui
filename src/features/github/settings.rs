//! Settings ▸ Credentials, GitHub section: the logins Discobox may act as and the pasted tokens
//! (`accounts` holds the flows; this is the window's side of them).

use crate::features::github::accounts::{Ax, Env, Update};
use crate::settings::{Msg, Settings, Tab};
use zeroize::Zeroizing;

fn wrap(update: Update) -> Msg {
    Msg::Github(Box::new(update))
}

impl Settings {
    pub fn github_env(&self) -> Env {
        let project = self.catalog_project().cloned();
        let demo = project.as_ref().is_some_and(|p| p.client.is_demo());
        Env {
            project,
            demo,
            app_name: self.github_app_name.text.clone(),
            app_owner: self.github_app_owner.text.clone(),
            app_public: self.github_app_public,
            app_admin: self.github_app_admin,
        }
    }

    /// Shown (or the computer changed): take the saved app and read the accounts.
    pub fn show_github(&mut self) {
        if self.tab != Tab::Credentials {
            return;
        }
        let env = self.github_env();
        if self.github.sync_scope(&env) {
            self.clear_github_drafts();
        }
        let saved = self.prefs.github_apps.clone();
        self.github.load_removed(&self.prefs.github_removed_logins.clone());
        self.github.show(&mut Ax::new(&env, &mut self.jobs, wrap), &saved);
    }

    /// The pasted token and where it may be used are never kept past the form: not on Cancel, not
    /// on leaving the tab, not when the computer changes.
    pub fn clear_github_drafts(&mut self) {
        self.github_token = rune::TextEdit::new("");
        self.github_scope = rune::TextEdit::new("");
    }

    pub fn apply_github(&mut self, update: Update) {
        let env = self.github_env();
        if self.github.sync_scope(&env) {
            self.clear_github_drafts();
        }
        self.github.apply(&mut Ax::new(&env, &mut self.jobs, wrap), update);
        self.save_github_app();
    }

    /// Writes the app to preferences, here and in the main window, when it changed.
    pub fn save_github_app(&mut self) {
        let changed = self.github.take_apps_changed();
        // The offline demo's Apps are made up (`Iv23demo-…`): whatever is done to them in the demo
        // is never written to the preferences file the real app reads, nor to this window's copy.
        if changed && !self.github_env().demo && !self.github.on_demo() {
            let apps = self.github.apps().to_vec();
            let removed = self.github.removed_logins().to_vec();
            self.patch(move |p| {
                p.github_apps = apps.clone();
                p.github_removed_logins = removed.clone();
            });
        }
    }

    /// Your own GitHub login, if a login of yours is listed: the Owner field's default.
    fn own_login(&self) -> String {
        use crate::features::github::accounts::Kind;
        self.github.accounts().iter().find(|a| a.kind == Kind::User).map(|a| a.login.clone()).unwrap_or_default()
    }

    pub fn github_step(&mut self, step: GithubStep) {
        let env = self.github_env();
        if self.github.sync_scope(&env) {
            self.clear_github_drafts();
        }
        let github = &mut self.github;
        match step {
            GithubStep::App => github.app_step(&mut Ax::new(&env, &mut self.jobs, wrap)),
            GithubStep::StartOver => github.start_over(),
            GithubStep::AddApp => {
                github.begin_add();
                // A new App is named afresh and owned by you until another owner is typed.
                self.github_app_name = rune::TextEdit::new(crate::features::github::app::suggested_name());
                self.github_app_owner = rune::TextEdit::new(self.own_login());
                self.github_app_public = false;
                self.github_app_admin = false;
            }
            GithubStep::CloseCard => github.close_card(),
            GithubStep::TogglePublic => self.github_app_public = !self.github_app_public,
            GithubStep::ToggleAdmin => self.github_app_admin = !self.github_app_admin,
            GithubStep::ContinueApp(id) => github.continue_setup(&id),
            GithubStep::RemoveApp(id) => github.remove_app(&id),
            GithubStep::SetUpAgain(id) => {
                let owner = github.apps().iter().find(|a| a.client_id == id).map(|a| a.owner.clone());
                github.set_up_again(&id);
                self.github_app_name = rune::TextEdit::new(crate::features::github::app::suggested_name());
                let own = self.own_login();
                self.github_app_owner = rune::TextEdit::new(owner.filter(|o| !o.is_empty()).unwrap_or(own));
                self.github_app_public = false;
                self.github_app_admin = false;
            }
            GithubStep::CheckAgain(id) => github.check_again(&mut self.jobs, wrap, &id),
            GithubStep::OpenSettings => github.open_settings(&env),
            GithubStep::OpenInstall => github.open_install(&env),
            GithubStep::Connect { bot } => github.connect(&mut Ax::new(&env, &mut self.jobs, wrap), bot, None, None),
            GithubStep::ConnectWith { client_id, bot, again } => {
                github.connect(&mut Ax::new(&env, &mut self.jobs, wrap), bot, again, Some(client_id))
            }
            GithubStep::Reconnect(id) => {
                github.connect(&mut Ax::new(&env, &mut self.jobs, wrap), false, Some(id), None)
            }
            GithubStep::OpenDevice => github.open_device(&env),
            GithubStep::Approve => github.approve(&mut Ax::new(&env, &mut self.jobs, wrap)),
            GithubStep::Cancel => {
                github.cancel();
                self.clear_github_drafts();
            }
            GithubStep::Break => github.break_one(),
            GithubStep::Remove(id) => github.remove(&mut Ax::new(&env, &mut self.jobs, wrap), &id),
            GithubStep::TokenForm => {
                github.toggle_token_form();
                self.clear_github_drafts();
            }
            GithubStep::SaveToken => {
                let token = Zeroizing::new(std::mem::take(&mut self.github_token.text));
                let scope = self.github_scope.text.clone();
                github.add_token(&mut Ax::new(&env, &mut self.jobs, wrap), token, &scope);
                // The pasted text is gone from the field whether or not it was saved.
                self.github_token = rune::TextEdit::new("");
                if self.github.token_form() && self.github.error().is_none() {
                    self.github_scope = rune::TextEdit::new("");
                }
            }
        }
        self.save_github_app();
    }
}

pub enum GithubStep {
    App,
    StartOver,
    AddApp,
    CloseCard,
    TogglePublic,
    ToggleAdmin,
    ContinueApp(String),
    RemoveApp(String),
    SetUpAgain(String),
    CheckAgain(String),
    OpenSettings,
    OpenInstall,
    Connect { bot: bool },
    ConnectWith { client_id: String, bot: bool, again: Option<String> },
    Reconnect(String),
    OpenDevice,
    Approve,
    Cancel,
    Break,
    Remove(String),
    TokenForm,
    SaveToken,
}
