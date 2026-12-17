//! What a person can do to the GitHub logins and Apps, wherever the setup is shown: Settings ▸
//! Credentials, or a review on the Needs you page (Act 6 SPEC §5, boards 29 and 30). Each keeps its
//! own `Accounts` and `Form`; this is the one place their actions are applied.

use super::{Accounts, Ax, Env, Form, Kind, Update};
use crate::jobs::Jobs;
use crate::settings_catalog::Project;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

impl Env {
    /// The environment of a setup shown for `project`, with what its form says now.
    pub fn for_form(project: Option<Project>, form: &Form) -> Env {
        let demo = project.as_ref().is_some_and(|p| p.client.is_demo());
        Env {
            project,
            demo,
            app_name: form.app_name.text.clone(),
            app_owner: form.app_owner.text.clone(),
            app_public: form.app_public,
            app_admin: form.app_admin,
        }
    }

    pub fn demo(&self) -> bool {
        self.demo
    }

    /// The computer's key, as rows drawn for it carry it (`Scope::key`); None with none connected.
    pub fn scope_key(&self) -> Option<String> {
        self.project.as_ref().map(|p| p.scope.key())
    }

    pub fn project(&self) -> Option<&Project> {
        self.project.as_ref()
    }
}

impl Form {
    /// The pasted token and where it may be used are never kept past the form: not on Cancel, not
    /// on leaving, not when the computer changes.
    pub fn clear_drafts(&mut self) {
        use zeroize::Zeroize;
        self.token.text.zeroize();
        self.token = rune::TextEdit::new("");
        self.scope = rune::TextEdit::new("");
    }
}

/// Your own GitHub login, if a login of yours is listed: the Owner field's default.
pub fn own_login(github: &Accounts) -> String {
    github.accounts().iter().find(|a| a.kind == Kind::User).map(|a| a.login.clone()).unwrap_or_default()
}

/// Applies `action` to the setup in `github` and `form`, shown for the computer in `env`.
pub fn act<M: Send + 'static>(
    github: &mut Accounts,
    form: &mut Form,
    env: &Env,
    jobs: &mut Jobs<M>,
    wrap: fn(Update) -> M,
    action: IdentityAction,
) {
    match action {
        IdentityAction::AppStep {} => github.app_step(&mut Ax::new(env, jobs, wrap)),
        IdentityAction::StartOver {} => github.start_over(),
        IdentityAction::AddApp {} => {
            github.begin_add();
            // A new App is named afresh and owned by you until another owner is typed.
            form.app_name = rune::TextEdit::new(crate::features::github::app::suggested_name());
            form.app_owner = rune::TextEdit::new(own_login(github));
            form.app_public = false;
            form.app_admin = false;
        }
        IdentityAction::UseExisting {} => {
            github.toggle_existing();
            form.existing_url = rune::TextEdit::new("");
            form.existing_id = rune::TextEdit::new("");
            form.existing_owner = rune::TextEdit::new("");
            form.existing_org = false;
            form.app_public = false;
        }
        IdentityAction::ToggleExistingOrg {} => form.existing_org = !form.existing_org,
        IdentityAction::AddExisting {} => {
            let (url, id) = (form.existing_url.text.clone(), form.existing_id.text.clone());
            let owner = form.existing_org.then(|| form.existing_owner.text.clone());
            github.add_existing(&mut Ax::new(env, jobs, wrap), &url, &id, owner.as_deref());
        }
        IdentityAction::CloseCard {} => github.close_card(),
        IdentityAction::TogglePublic {} => form.app_public = !form.app_public,
        IdentityAction::ToggleAdmin {} => form.app_admin = !form.app_admin,
        IdentityAction::ContinueApp { client_id: id } => github.continue_setup(&id),
        IdentityAction::RemoveApp { client_id: id } => github.remove_app(&id),
        IdentityAction::SetUpAgain { client_id: id } => {
            let owner = github.apps().iter().find(|a| a.client_id == id).map(|a| a.owner.clone());
            github.set_up_again(&id);
            form.app_name = rune::TextEdit::new(crate::features::github::app::suggested_name());
            let own = own_login(github);
            form.app_owner = rune::TextEdit::new(owner.filter(|o| !o.is_empty()).unwrap_or(own));
            form.app_public = false;
            form.app_admin = false;
        }
        IdentityAction::CheckAgain { client_id: id } => github.check_again(jobs, wrap, &id),
        IdentityAction::OpenSettings {} => github.open_settings(env),
        IdentityAction::OpenInstall {} => github.open_install(env),
        IdentityAction::Connect { bot } => github.connect(&mut Ax::new(env, jobs, wrap), bot, None, None),
        // The answer to *Which GitHub app?* is applied only to the question that was asked.
        IdentityAction::ConnectWith { client_id, bot, again, scope, login, question } => {
            if env.project.as_ref().map(|p| p.scope.key()).as_ref() != Some(&scope)
                || !github.choosing(bot, again.as_deref(), &scope, &login, question)
            {
                github.refuse_stale_row();
            } else {
                github.connect(&mut Ax::new(env, jobs, wrap), bot, again, Some(client_id))
            }
        }
        IdentityAction::Reconnect { ref scope, .. } | IdentityAction::Remove { ref scope, .. }
            if env.project.as_ref().map(|p| p.scope.key()).as_ref() != Some(scope) =>
        {
            github.refuse_stale_row();
        }
        IdentityAction::Reconnect { id, .. } => github.connect(&mut Ax::new(env, jobs, wrap), false, Some(id), None),
        IdentityAction::OpenDevice {} => github.open_device(env),
        IdentityAction::Approve {} => github.approve(&mut Ax::new(env, jobs, wrap)),
        IdentityAction::Cancel {} => {
            github.cancel();
            form.clear_drafts();
        }
        IdentityAction::Break {} => github.break_one(),
        IdentityAction::Remove { id, .. } => github.remove(&mut Ax::new(env, jobs, wrap), &id),
        IdentityAction::TokenForm {} => {
            github.toggle_token_form();
            form.clear_drafts();
        }
        IdentityAction::SaveToken {} => {
            let token = Zeroizing::new(std::mem::take(&mut form.token.text));
            let scope = form.scope.text.clone();
            github.add_token(&mut Ax::new(env, jobs, wrap), token, &scope);
            // The pasted text is gone from the field whether or not it was saved.
            form.token = rune::TextEdit::new("");
            if github.token_form() && github.error().is_none() {
                form.scope = rune::TextEdit::new("");
            }
        }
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
