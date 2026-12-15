//! Settings ▸ Credentials' GitHub section, drawn by `psycho/settings/github.tsx`.

use super::Action;
use crate::features::github::accounts::{Accounts, Flow, Kind, Setup, Status};
use crate::features::github::settings::GithubStep;
use crate::prefs::GithubApp;
use crate::settings::Settings;
use serde::Serialize;

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AccountRow {
    pub id: String,
    /// The computer it was read from: Remove and Reconnect carry it back.
    pub scope: String,
    pub login: String,
    /// `user login`, `bot login` or `pasted token`.
    pub kind: String,
    pub orgs: Vec<String>,
    pub status: String,
    /// `ok`, `warn` or `bad`.
    pub tone: String,
    /// The login can be connected again.
    pub reconnect: bool,
    /// GitHub no longer accepts this login.
    pub ended: bool,
    /// The name of the App this login came through, or empty when that isn't known.
    pub app: String,
    /// The App it came through was deleted on GitHub: the login needs a new one.
    pub needs_app: bool,
    /// Key suffix of Reconnect and Remove (`ui::bound::suffix`): the computer, the login and what
    /// the row says.
    pub bind: String,
}

/// One of the person's GitHub Apps, as a row.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AppRow {
    pub client_id: String,
    pub name: String,
    /// `Your account` or the org's login.
    pub owner: String,
    /// `device`, `install` or `ready`.
    pub stage: String,
    /// Words for where it is: `Ready`, `Turn on Device Flow`, `Install it`, `Not found on GitHub`.
    pub status: String,
    /// `ok`, `warn` or `bad`.
    pub tone: String,
    /// GitHub no longer knows it.
    pub missing: bool,
    /// One check was told GitHub doesn’t know it; not saved until the person checks again.
    pub suspected: bool,
    /// A "Check again" is waiting for GitHub.
    pub checking: bool,
    /// Setup is unfinished (and it still exists): it can be continued.
    pub unfinished: bool,
    /// How many of the listed logins came through it.
    pub logins: u32,
    /// Any account can install it (else only its owner).
    pub public: bool,
    /// Key suffix of this App's buttons (`ui::bound::suffix`): what the row says.
    pub bind: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct FlowModel {
    /// `code` while waiting, `connected` once approved.
    pub stage: String,
    pub bot: bool,
    pub code: String,
    pub opened: bool,
    pub reconnecting: bool,
    /// Which App to sign in with (stage `choose`): the ones that can.
    pub apps: Vec<AppRow>,
    /// The login being reconnected, kept for the choice.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub again: Option<String>,
    /// The computer the question was asked on (stage `choose`): the answer carries it back.
    pub scope: String,
    /// Which asking of the question this is (stage `choose`).
    pub question: u32,
    /// Key suffix of the chooser's buttons (`ui::bound::suffix`): the whole question, so a press
    /// begun on one question can't answer another.
    pub bind: String,
    /// The App the code is for (stage `code`).
    pub app: String,
    /// The account made or reconnected, once connected.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct EndedBanner {
    /// The first login that ended, and how many have.
    pub id: String,
    /// The computer it was read from (`AccountRow::scope`).
    pub scope: String,
    pub login: String,
    pub bot: bool,
    pub count: u32,
    /// Key suffix of the banner's Reconnect (`ui::bound::suffix`).
    pub bind: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct GithubModel {
    /// The setup card's step: `start`, `device` or `install`; `closed` when the card is shut.
    pub app: String,
    /// The setup card is asking for an App the person already has (address and client ID).
    pub existing: bool,
    /// Each field of that form, flagged as it is typed (nothing is said of an untouched field).
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_address_problem: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_id_problem: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_owner_problem: Option<String>,
    /// Owner is an organisation (its login is asked for).
    pub existing_org: bool,
    /// What a hand-made App needs, one line each.
    pub existing_checklist: Vec<String>,
    /// The name of the App in the card, once GitHub has made it.
    pub card_name: String,
    /// Who the card's App is for: "Only {owner} can install it." (or any account, if ticked).
    pub card_install: String,
    /// "Let other accounts install it" is ticked.
    pub card_public: bool,
    /// "Let it create repositories and forks" is ticked.
    pub card_admin: bool,
    /// Every permission the app will ask GitHub for, in words.
    pub card_permissions: String,
    /// The card's App is private and owned by you, but logins here reach an org: it can't be
    /// installed there.
    pub card_warn: bool,
    /// Closing the card is allowed: other Apps are listed.
    pub can_close: bool,
    /// Every App on this desktop.
    pub apps: Vec<AppRow>,
    /// At least one App can sign a login in.
    pub ready: bool,
    pub accounts: Vec<AccountRow>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended: Option<EndedBanner>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow: Option<FlowModel>,
    pub animate: bool,
    /// The offline demo: its GitHub steps are stand-ins.
    pub demo: bool,
    /// What the app is waiting on, in words.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The Add a token form is open (its fields are the slots `github-token` and `github-scope`).
    pub token_form: bool,
    /// Key suffix of *Save token*: the scope typed and a keyed mark of the token (never the token).
    pub token_bind: String,
    /// Key suffix of the setup card's confirming buttons: the step and every field it shows.
    pub setup_bind: String,
}

fn app_row(ids: &Accounts, a: &GithubApp) -> AppRow {
    let suspected = !a.missing && ids.suspected().contains(&a.client_id);
    let (status, tone) = match (a.missing, a.stage.as_str()) {
        (true, _) => ("Not found on GitHub", "bad"),
        (false, "ready") if suspected => ("May be gone from GitHub", "warn"),
        (false, "ready") => ("Ready", "ok"),
        (false, "install") => ("Install it to finish", "warn"),
        _ => ("Turn on Device Flow to finish", "warn"),
    };
    let logins = ids
        .accounts()
        .iter()
        .filter(|x| x.kind != Kind::Token && ids.app_of(x).is_some_and(|o| o.client_id == a.client_id))
        .count() as u32;
    let (name, owner) = (a.name.clone(), if a.owner.is_empty() { "Your account".to_owned() } else { a.owner.clone() });
    let stage = if a.stage.is_empty() { "device".to_owned() } else { a.stage.clone() };
    let checking = ids.checking().contains(&a.client_id);
    let bind = crate::ui::bound::suffix(&[
        &a.client_id,
        &name,
        &owner,
        &stage,
        status,
        &format!("{}{}{}{}", a.missing, suspected, checking, a.public),
        &logins.to_string(),
    ]);
    AppRow {
        client_id: a.client_id.clone(),
        name,
        owner,
        stage,
        status: status.into(),
        tone: tone.into(),
        missing: a.missing,
        suspected,
        checking,
        unfinished: !a.missing && a.stage != "ready",
        public: a.public,
        logins,
        bind,
    }
}

/// The existing-App form's problems for what has been typed: an untouched (empty) field says nothing.
fn existing_problems(w: &Settings) -> ExistingProblems {
    if !w.github.using_existing() {
        return ExistingProblems::default();
    }
    let host = crate::features::github::app::Endpoints::from_env();
    let owner = w.github_existing_org.then_some(w.github_existing_owner.text.as_str());
    let found = crate::features::github::app::existing_problems(
        &w.github_existing_url.text,
        &w.github_existing_id.text,
        owner,
        host.web_host(),
    );
    let said =
        |text: &str, problem: Option<&'static str>| problem.filter(|_| !text.trim().is_empty()).map(str::to_owned);
    ExistingProblems {
        address: said(&w.github_existing_url.text, found.address),
        client_id: said(&w.github_existing_id.text, found.client_id),
        owner: if w.github_existing_org { said(&w.github_existing_owner.text, found.owner) } else { None },
    }
}

#[derive(Default)]
struct ExistingProblems {
    address: Option<String>,
    client_id: Option<String>,
    owner: Option<String>,
}

/// The card's owner as the person typed it: empty or their own login is themselves.
fn card_owner(w: &Settings) -> String {
    let typed = w.github_app_owner.text.trim();
    if let Some(app) = w.github.app().as_ref().filter(|_| w.github.setup() != Setup::Start) {
        return app.owner.clone();
    }
    let own = w.github.accounts().iter().any(|a| a.kind == Kind::User && a.login.eq_ignore_ascii_case(typed));
    if own { String::new() } else { typed.to_owned() }
}

fn card_public(w: &Settings) -> bool {
    match w.github.app().as_ref().filter(|_| w.github.setup() != Setup::Start) {
        Some(app) => app.public,
        None => w.github_app_public,
    }
}

fn card_install(w: &Settings) -> String {
    if card_public(w) {
        return "Any account can install it.".into();
    }
    let who = match card_owner(w) {
        o if o.is_empty() => {
            w.github.accounts().iter().find(|a| a.kind == Kind::User).map_or("you".to_owned(), |a| a.login.clone())
        }
        o => o,
    };
    format!("Only {who} can install it.")
}

/// A private app owned by your own account can't be installed on an org; warn when logins here
/// reach one.
fn card_warn(w: &Settings) -> bool {
    let own: Vec<&str> =
        w.github.accounts().iter().filter(|a| a.kind == Kind::User).map(|a| a.login.as_str()).collect();
    let org = w
        .github
        .accounts()
        .iter()
        .filter(|a| a.kind != Kind::Token)
        .flat_map(|a| a.orgs.iter())
        .any(|o| !own.iter().any(|u| u.eq_ignore_ascii_case(o)));
    !card_public(w) && card_owner(w).is_empty() && org
}

pub fn model(w: &Settings, animate: bool) -> GithubModel {
    let ids = &w.github;
    let demo = w.catalog_project().is_some_and(|p| p.client.is_demo());
    // Rows read from another computer are never shown, so none can be acted on.
    let here = w.catalog_project().map(|p| &p.scope) == ids.scope();
    let accounts = ids
        .accounts()
        .iter()
        .filter(|_| here)
        .map(|a| {
            let (status, tone) = match &a.status {
                Status::Refreshes => ("Refreshes itself".to_owned(), "ok"),
                Status::Static => ("Doesn’t refresh".to_owned(), "warn"),
                Status::Ended => ("Sign-in ended".to_owned(), "bad"),
            };
            let app = (a.kind != Kind::Token).then(|| ids.app_of(a)).flatten();
            let needs_app = app.is_some_and(|app| app.missing);
            let (status, tone) =
                if needs_app { ("Needs a new app".to_owned(), "bad".to_owned()) } else { (status, tone.to_owned()) };
            let scope = ids.scope().map(|s| s.key()).unwrap_or_default();
            let bind = crate::ui::bound::suffix(&[&scope, &a.id, &a.login, &status, &format!("{:?}", a.kind)]);
            AccountRow {
                id: a.id.clone(),
                scope,
                login: a.login.clone(),
                kind: match a.kind {
                    Kind::User => "user login",
                    Kind::Bot => "bot login",
                    Kind::Token => "pasted token",
                }
                .into(),
                orgs: a.orgs.clone(),
                status,
                tone,
                reconnect: a.kind != Kind::Token,
                ended: a.status == Status::Ended,
                app: match app {
                    Some(app) => app.name.clone(),
                    None if a.kind != Kind::Token && ids.through_removed_app(a) => "a removed app".to_owned(),
                    None => String::new(),
                },
                needs_app,
                bind,
            }
        })
        .collect();
    let app_row = |a: &GithubApp| app_row(ids, a);
    let flow = match ids.flow() {
        Flow::Idle => None,
        Flow::Code { bot, client_id, code, opened, again, .. } => Some(FlowModel {
            stage: "code".into(),
            bot: *bot,
            code: code.clone(),
            opened: *opened,
            reconnecting: again.is_some(),
            apps: Vec::new(),
            again: None,
            scope: String::new(),
            question: 0,
            bind: String::new(),
            app: ids.apps().iter().find(|a| &a.client_id == client_id).map(|a| a.name.clone()).unwrap_or_default(),
            login: None,
        }),
        Flow::Choose { bot, again, scope, login, question } => {
            let apps: Vec<AppRow> = ids.usable().into_iter().map(app_row).collect();
            // Each row's own bind: id, name, owner and state, as the chooser shows them (cx5:t15).
            let shown = apps.iter().map(|a| a.bind.as_str()).collect::<Vec<_>>().join(",");
            Some(FlowModel {
                stage: "choose".into(),
                bot: *bot,
                code: String::new(),
                opened: false,
                reconnecting: again.is_some(),
                apps,
                again: again.clone(),
                scope: scope.clone(),
                question: *question,
                bind: crate::ui::bound::suffix(&[
                    if *bot { "bot" } else { "user" },
                    again.as_deref().unwrap_or(""),
                    scope,
                    login,
                    &question.to_string(),
                    &shown,
                ]),
                app: String::new(),
                login: Some(login.clone()),
            })
        }
        Flow::Connected { login } => Some(FlowModel {
            stage: "connected".into(),
            bot: false,
            code: String::new(),
            opened: true,
            reconnecting: false,
            apps: Vec::new(),
            again: None,
            scope: String::new(),
            question: 0,
            bind: String::new(),
            app: String::new(),
            login: Some(login.clone()),
        }),
    };
    let ended = ids.accounts().iter().filter(|a| a.status == Status::Ended).collect::<Vec<_>>();
    let ended = ended.first().map(|a| {
        let scope = ids.scope().map(|s| s.key()).unwrap_or_default();
        let bind = crate::ui::bound::suffix(&[&scope, &a.id, &a.login]);
        EndedBanner {
            id: a.id.clone(),
            scope,
            login: a.login.clone(),
            bot: a.kind == Kind::Bot,
            count: ended.len() as u32,
            bind,
        }
    });
    let existing = existing_problems(w);
    let app = match (ids.card(), ids.setup()) {
        (false, _) => "closed",
        (_, Setup::Start) => "start",
        (_, Setup::DeviceFlow) => "device",
        (_, Setup::Install) => "install",
        (_, Setup::Ready) => "closed",
    };
    GithubModel {
        app: app.into(),
        existing: ids.using_existing(),
        existing_address_problem: existing.address,
        existing_id_problem: existing.client_id,
        existing_owner_problem: existing.owner,
        existing_org: w.github_existing_org,
        existing_checklist: crate::features::github::app::checklist(),
        card_name: ids.app().as_ref().map(|a| a.name.clone()).unwrap_or_default(),
        card_install: card_install(w),
        card_public: card_public(w),
        card_admin: w.github_app_admin,
        card_permissions: crate::features::github::app::permission_words(w.github_app_admin),
        card_warn: card_warn(w),
        can_close: !ids.apps().is_empty(),
        apps: ids.apps().iter().map(app_row).collect(),
        ready: !ids.usable().is_empty(),
        accounts,
        ended,
        flow,
        animate,
        demo,
        busy: ids.busy().map(str::to_owned),
        token_form: ids.token_form(),
        token_bind: if ids.token_form() {
            crate::ui::bound::suffix(&[&w.github_scope.text, &crate::ui::bound::secret_part(&w.github_token.text)])
        } else {
            String::new()
        },
        setup_bind: crate::ui::bound::suffix(&[
            app,
            &format!("{}{}{}{}", ids.using_existing(), w.github_existing_org, card_public(w), w.github_app_admin),
            &ids.app().as_ref().map(|a| a.client_id.clone()).unwrap_or_default(),
            &w.github_app_name.text,
            &w.github_app_owner.text,
            &w.github_existing_url.text,
            &w.github_existing_id.text,
            &w.github_existing_owner.text,
            &card_install(w),
        ]),
        error: ids.error().map(str::to_owned),
    }
}

pub fn apply(w: &mut Settings, action: Action) {
    let step = match action {
        Action::IdentityConnect { bot } => GithubStep::Connect { bot },
        Action::IdentityReconnect { id, scope } => GithubStep::Reconnect(id, scope),
        Action::IdentityOpenDevice {} => GithubStep::OpenDevice,
        Action::IdentityApprove {} => GithubStep::Approve,
        Action::IdentityCancel {} => GithubStep::Cancel,
        Action::IdentityAddToken {} => GithubStep::TokenForm,
        Action::IdentitySaveToken {} => GithubStep::SaveToken,
        Action::IdentityBreak {} => GithubStep::Break,
        Action::IdentityAppStep {} => GithubStep::App,
        Action::IdentityAppReset {} => GithubStep::StartOver,
        Action::IdentityAddApp {} => GithubStep::AddApp,
        Action::IdentityUseExisting {} => GithubStep::UseExisting,
        Action::IdentityAddExisting {} => GithubStep::AddExisting,
        Action::IdentityToggleExistingOrg {} => GithubStep::ExistingOrg,
        Action::IdentityCloseCard {} => GithubStep::CloseCard,
        Action::IdentityTogglePublic {} => GithubStep::TogglePublic,
        Action::IdentityToggleAdmin {} => GithubStep::ToggleAdmin,
        Action::IdentityContinueApp { client_id } => GithubStep::ContinueApp(client_id),
        Action::IdentityRemoveApp { client_id } => GithubStep::RemoveApp(client_id),
        Action::IdentitySetUpAgain { client_id } => GithubStep::SetUpAgain(client_id),
        Action::IdentityCheckAgain { client_id } => GithubStep::CheckAgain(client_id),
        Action::IdentityConnectWith { client_id, bot, again, scope, login, question } => {
            GithubStep::ConnectWith { client_id, bot, again, scope, login, question }
        }
        Action::IdentityOpenSettings {} => GithubStep::OpenSettings,
        Action::IdentityOpenInstall {} => GithubStep::OpenInstall,
        Action::IdentityRemove { id, scope } => GithubStep::Remove(id, scope),
        _ => return,
    };
    w.github_step(step);
}
