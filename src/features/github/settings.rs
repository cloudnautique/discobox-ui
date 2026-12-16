//! Settings ▸ Credentials, GitHub section: the logins Discobox may act as and the pasted tokens
//! (`accounts` holds the flows; this is the window's side of them).

use crate::features::github::accounts::{Ax, Env, Update};
use crate::settings::{Msg, Settings, Tab};
use serde::{Deserialize, Serialize};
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
            // What this window last saw, so only what it changed is written (cx:t46).
            let seen = self.prefs.github_apps.clone();
            let seen_removed = self.prefs.github_removed_logins.clone();
            self.patch(move |p| {
                merge_apps(&mut p.github_apps, &seen, &apps);
                merge_removed(&mut p.github_removed_logins, &seen_removed, &removed);
            });
        }
    }

    /// Your own GitHub login, if a login of yours is listed: the Owner field's default.
    fn own_login(&self) -> String {
        use crate::features::github::accounts::Kind;
        self.github.accounts().iter().find(|a| a.kind == Kind::User).map(|a| a.login.clone()).unwrap_or_default()
    }

    pub fn act_identity(&mut self, action: IdentityAction) {
        let env = self.github_env();
        if self.github.sync_scope(&env) {
            self.clear_github_drafts();
        }
        let github = &mut self.github;
        match action {
            IdentityAction::AppStep {} => github.app_step(&mut Ax::new(&env, &mut self.jobs, wrap)),
            IdentityAction::StartOver {} => github.start_over(),
            IdentityAction::AddApp {} => {
                github.begin_add();
                // A new App is named afresh and owned by you until another owner is typed.
                self.github_app_name = rune::TextEdit::new(crate::features::github::app::suggested_name());
                self.github_app_owner = rune::TextEdit::new(self.own_login());
                self.github_app_public = false;
                self.github_app_admin = false;
            }
            IdentityAction::UseExisting {} => {
                github.toggle_existing();
                self.github_existing_url = rune::TextEdit::new("");
                self.github_existing_id = rune::TextEdit::new("");
                self.github_existing_owner = rune::TextEdit::new("");
                self.github_existing_org = false;
                self.github_app_public = false;
            }
            IdentityAction::ToggleExistingOrg {} => self.github_existing_org = !self.github_existing_org,
            IdentityAction::AddExisting {} => {
                let (url, id) = (self.github_existing_url.text.clone(), self.github_existing_id.text.clone());
                let owner = self.github_existing_org.then(|| self.github_existing_owner.text.clone());
                github.add_existing(&mut Ax::new(&env, &mut self.jobs, wrap), &url, &id, owner.as_deref());
            }
            IdentityAction::CloseCard {} => github.close_card(),
            IdentityAction::TogglePublic {} => self.github_app_public = !self.github_app_public,
            IdentityAction::ToggleAdmin {} => self.github_app_admin = !self.github_app_admin,
            IdentityAction::ContinueApp { client_id: id } => github.continue_setup(&id),
            IdentityAction::RemoveApp { client_id: id } => github.remove_app(&id),
            IdentityAction::SetUpAgain { client_id: id } => {
                let owner = github.apps().iter().find(|a| a.client_id == id).map(|a| a.owner.clone());
                github.set_up_again(&id);
                self.github_app_name = rune::TextEdit::new(crate::features::github::app::suggested_name());
                let own = self.own_login();
                self.github_app_owner = rune::TextEdit::new(owner.filter(|o| !o.is_empty()).unwrap_or(own));
                self.github_app_public = false;
                self.github_app_admin = false;
            }
            IdentityAction::CheckAgain { client_id: id } => github.check_again(&mut self.jobs, wrap, &id),
            IdentityAction::OpenSettings {} => github.open_settings(&env),
            IdentityAction::OpenInstall {} => github.open_install(&env),
            IdentityAction::Connect { bot } => {
                github.connect(&mut Ax::new(&env, &mut self.jobs, wrap), bot, None, None)
            }
            // The answer to *Which GitHub app?* is applied only to the question that was asked.
            IdentityAction::ConnectWith { client_id, bot, again, scope, login, question } => {
                if env.project.as_ref().map(|p| p.scope.key()).as_ref() != Some(&scope)
                    || !github.choosing(bot, again.as_deref(), &scope, &login, question)
                {
                    github.refuse_stale_row();
                } else {
                    github.connect(&mut Ax::new(&env, &mut self.jobs, wrap), bot, again, Some(client_id))
                }
            }
            IdentityAction::Reconnect { ref scope, .. } | IdentityAction::Remove { ref scope, .. }
                if env.project.as_ref().map(|p| p.scope.key()).as_ref() != Some(scope) =>
            {
                github.refuse_stale_row();
            }
            IdentityAction::Reconnect { id, .. } => {
                github.connect(&mut Ax::new(&env, &mut self.jobs, wrap), false, Some(id), None)
            }
            IdentityAction::OpenDevice {} => github.open_device(&env),
            IdentityAction::Approve {} => github.approve(&mut Ax::new(&env, &mut self.jobs, wrap)),
            IdentityAction::Cancel {} => {
                github.cancel();
                self.clear_github_drafts();
            }
            IdentityAction::Break {} => github.break_one(),
            IdentityAction::Remove { id, .. } => github.remove(&mut Ax::new(&env, &mut self.jobs, wrap), &id),
            IdentityAction::TokenForm {} => {
                github.toggle_token_form();
                self.clear_github_drafts();
            }
            IdentityAction::SaveToken {} => {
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

/// What a person can do to the GitHub accounts and Apps in Settings (from the views).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/github.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum IdentityAction {
    /// The setup card's next step.
    AppStep {},
    /// The setup card's switch between making an App and using one the person has.
    UseExisting {},
    AddExisting {},
    /// "Owner" of an existing App: the person's account, or an organisation.
    ToggleExistingOrg {},
    /// "Start over" in the setup card: forgets the App being set up, on this desktop only.
    StartOver {},
    AddApp {},
    CloseCard {},
    TogglePublic {},
    ToggleAdmin {},
    ContinueApp {
        client_id: String,
    },
    RemoveApp {
        client_id: String,
    },
    SetUpAgain {
        client_id: String,
    },
    CheckAgain {
        client_id: String,
    },
    OpenSettings {},
    OpenInstall {},
    Connect {
        bot: bool,
    },
    /// `scope` and `login` are what the chooser was asked for (`FlowModel`).
    ConnectWith {
        client_id: String,
        bot: bool,
        again: Option<String>,
        scope: String,
        login: String,
        question: u32,
    },
    /// `scope` is the computer the row was drawn for (`AccountRow::scope`).
    Reconnect {
        id: String,
        scope: String,
    },
    Remove {
        id: String,
        scope: String,
    },
    OpenDevice {},
    Approve {},
    Cancel {},
    Break {},
    /// Opens or closes the form for a pasted token.
    TokenForm {},
    SaveToken {},
}

/// Writes this window's changes to the Apps into `current` (the main window's list, which may have
/// changed since this window read it): Apps it removed go, Apps it added or changed replace or join
/// by client id, and every App it did not touch stays as `current` has it.
fn merge_apps(
    current: &mut Vec<crate::prefs::GithubApp>,
    seen: &[crate::prefs::GithubApp],
    mine: &[crate::prefs::GithubApp],
) {
    current.retain(|c| {
        !(seen.iter().any(|s| s.client_id == c.client_id) && !mine.iter().any(|m| m.client_id == c.client_id))
    });
    for app in mine {
        if seen.iter().any(|s| s == app) {
            continue;
        }
        match current.iter_mut().find(|c| c.client_id == app.client_id) {
            Some(slot) => *slot = app.clone(),
            None => current.push(app.clone()),
        }
    }
}

/// The same for the logins whose App was removed: what this window added or dropped, nothing else.
fn merge_removed(current: &mut Vec<String>, seen: &[String], mine: &[String]) {
    current.retain(|c| !(seen.contains(c) && !mine.contains(c)));
    for key in mine {
        if !seen.contains(key) && !current.contains(key) {
            current.push(key.clone());
        }
    }
}

#[cfg(test)]
mod merge_tests {
    use super::*;
    use crate::prefs::GithubApp;

    fn app(id: &str, stage: &str) -> GithubApp {
        GithubApp { client_id: id.into(), stage: stage.into(), ..GithubApp::default() }
    }

    #[test]
    fn a_stale_window_changes_only_what_it_changed() {
        let seen = vec![app("a", "ready"), app("b", "ready")];
        // The main window meanwhile made App c and finished setting up b.
        let mut current = vec![app("a", "ready"), app("b", "done"), app("c", "ready")];
        // This window removes a and leaves b as it saw it.
        merge_apps(&mut current, &seen, &[app("b", "ready")]);
        assert_eq!(current, vec![app("b", "done"), app("c", "ready")], "c and the newer b survive; a is gone");
        // It changes b itself: its change wins for b only.
        merge_apps(&mut current, &seen, &[app("a", "ready"), app("b", "mine")]);
        assert_eq!(current.iter().find(|a| a.client_id == "b").unwrap().stage, "mine");
        assert!(current.iter().any(|a| a.client_id == "c"));
    }

    #[test]
    fn orphaned_logins_merge_the_same_way() {
        let mut current = vec!["x".to_owned(), "new".to_owned()];
        merge_removed(&mut current, &["x".to_owned(), "y".to_owned()], &["x".to_owned(), "mine".to_owned()]);
        assert_eq!(current, vec!["x".to_owned(), "new".to_owned(), "mine".to_owned()]);
    }
}
