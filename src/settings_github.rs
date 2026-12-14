//! Settings ▸ Credentials, GitHub section: the logins Discobox may act as and the pasted tokens
//! (`github_accounts.rs` holds the flows; this is the window's side of them).

use crate::github_accounts::{Env, Update};
use crate::settings::{Msg, Settings, Tab};
use zeroize::Zeroizing;

fn wrap(update: Update) -> Msg {
    Msg::Github(Box::new(update))
}

impl Settings {
    pub fn github_env(&self) -> Env {
        let project = self.catalog_project().cloned();
        let demo = project.as_ref().is_some_and(|p| p.client.is_demo());
        Env { project, demo, app_name: self.github_app_name.text.clone() }
    }

    /// Shown (or the computer changed): take the saved app and read the accounts.
    pub fn show_github(&mut self) {
        if self.tab != Tab::Credentials {
            return;
        }
        let env = self.github_env();
        let saved = self.prefs.github_app.clone();
        self.github.show(&env, saved.as_ref(), &mut self.jobs, wrap);
    }

    pub fn apply_github(&mut self, update: Update) {
        let env = self.github_env();
        self.github.apply(&env, &mut self.jobs, wrap, update);
        self.save_github_app();
    }

    /// Writes the app to preferences, here and in the main window, when it changed.
    pub fn save_github_app(&mut self) {
        if std::mem::take(&mut self.github.app_changed) {
            let app = self.github.app.clone();
            self.patch(move |p| p.github_app = app.clone());
        }
    }

    pub fn github_step(&mut self, step: GithubStep) {
        let env = self.github_env();
        let github = &mut self.github;
        match step {
            GithubStep::App => github.app_step(&env, &mut self.jobs, wrap),
            GithubStep::Reset => github.app_reset(&env),
            GithubStep::OpenSettings => github.open_settings(&env),
            GithubStep::OpenInstall => github.open_install(&env),
            GithubStep::Connect { bot } => github.connect(&env, &mut self.jobs, wrap, bot, None),
            GithubStep::Reconnect(id) => github.connect(&env, &mut self.jobs, wrap, false, Some(id)),
            GithubStep::OpenDevice => github.open_device(&env),
            GithubStep::Approve => github.approve(&env, &mut self.jobs, wrap),
            GithubStep::Cancel => github.cancel(),
            GithubStep::Break => github.break_one(),
            GithubStep::Remove(id) => github.remove(&env, &mut self.jobs, wrap, &id),
            GithubStep::TokenForm => {
                github.error = None;
                github.token_form = !github.token_form;
            }
            GithubStep::SaveToken => {
                let token = Zeroizing::new(std::mem::take(&mut self.github_token.text));
                let scope = self.github_scope.text.clone();
                github.add_token(&env, &mut self.jobs, wrap, token, &scope);
                // The pasted text is gone from the field whether or not it was saved.
                self.github_token = rune::TextEdit::new("");
                if self.github.token_form && self.github.error.is_none() {
                    self.github_scope = rune::TextEdit::new("");
                }
            }
        }
        self.save_github_app();
    }
}

pub enum GithubStep {
    App,
    Reset,
    OpenSettings,
    OpenInstall,
    Connect { bot: bool },
    Reconnect(String),
    OpenDevice,
    Approve,
    Cancel,
    Break,
    Remove(String),
    TokenForm,
    SaveToken,
}
