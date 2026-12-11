//! Settings ▸ Credentials' GitHub section, drawn by `psycho/settings/github.tsx`.

use super::Action;
use crate::github_accounts::{Flow, Kind, Setup, Status};
use crate::settings::Settings;
use crate::settings_github::GithubStep;
use serde::Serialize;

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AccountRow {
    pub id: String,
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
    pub login: String,
    pub bot: bool,
    pub count: u32,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct GithubModel {
    /// `start`, `device`, `install` or `ready`.
    pub app: String,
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
    /// The app's name on GitHub, once made.
    pub app_name: String,
    /// The Add a token form is open (its fields are the slots `github-token` and `github-scope`).
    pub token_form: bool,
}

pub fn model(w: &Settings, animate: bool) -> GithubModel {
    let ids = &w.github;
    let demo = w.catalog_project().is_some_and(|p| p.client.is_demo());
    let accounts = ids
        .accounts
        .iter()
        .map(|a| {
            let (status, tone) = match &a.status {
                Status::Refreshes => ("Refreshes itself".to_owned(), "ok"),
                Status::Static => ("Doesn’t refresh".to_owned(), "warn"),
                Status::Ended => ("Sign-in ended".to_owned(), "bad"),
            };
            AccountRow {
                id: a.id.clone(),
                login: a.login.clone(),
                kind: match a.kind {
                    Kind::User => "user login",
                    Kind::Bot => "bot login",
                    Kind::Token => "pasted token",
                }
                .into(),
                orgs: a.orgs.clone(),
                status,
                tone: tone.into(),
                reconnect: a.kind != Kind::Token,
                ended: a.status == Status::Ended,
            }
        })
        .collect();
    let flow = match &ids.flow {
        Flow::Idle => None,
        Flow::Code { bot, code, opened, again, .. } => Some(FlowModel {
            stage: "code".into(),
            bot: *bot,
            code: code.clone(),
            opened: *opened,
            reconnecting: again.is_some(),
            login: None,
        }),
        Flow::Connected { login } => Some(FlowModel {
            stage: "connected".into(),
            bot: false,
            code: String::new(),
            opened: true,
            reconnecting: false,
            login: Some(login.clone()),
        }),
    };
    let ended = ids.accounts.iter().filter(|a| a.status == Status::Ended).collect::<Vec<_>>();
    let ended = ended.first().map(|a| EndedBanner {
        id: a.id.clone(),
        login: a.login.clone(),
        bot: a.kind == Kind::Bot,
        count: ended.len() as u32,
    });
    let app = match ids.setup {
        Setup::Start => "start",
        Setup::DeviceFlow => "device",
        Setup::Install => "install",
        Setup::Ready => "ready",
    };
    GithubModel {
        app: app.into(),
        accounts,
        ended,
        flow,
        animate,
        demo,
        busy: ids.busy.clone(),
        token_form: ids.token_form,
        error: ids.error.clone(),
        app_name: ids.app_name.clone(),
    }
}

pub fn apply(w: &mut Settings, action: Action) {
    let step = match action {
        Action::IdentityConnect { bot } => GithubStep::Connect { bot },
        Action::IdentityReconnect { id } => GithubStep::Reconnect(id),
        Action::IdentityOpenDevice {} => GithubStep::OpenDevice,
        Action::IdentityApprove {} => GithubStep::Approve,
        Action::IdentityCancel {} => GithubStep::Cancel,
        Action::IdentityAddToken {} => GithubStep::TokenForm,
        Action::IdentitySaveToken {} => GithubStep::SaveToken,
        Action::IdentityBreak {} => GithubStep::Break,
        Action::IdentityAppStep {} => GithubStep::App,
        Action::IdentityAppReset {} => GithubStep::Reset,
        Action::IdentityOpenSettings {} => GithubStep::OpenSettings,
        Action::IdentityOpenInstall {} => GithubStep::OpenInstall,
        Action::IdentityRemove { id } => GithubStep::Remove(id),
        _ => return,
    };
    w.github_step(step);
}
