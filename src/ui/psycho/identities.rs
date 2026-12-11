//! GitHub accounts (a mocked prototype), drawn by `psycho/identities/identities.tsx`.

use super::Action;
use crate::app::State;
use crate::app::identities::{Flow, Kind, Setup, Status};
use crate::app::shell::Page;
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
pub struct IdentitiesModel {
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
}

pub fn shown(s: &State) -> bool {
    s.shell.page == Page::Identities && s.managers_shell()
}

pub fn model(s: &State, animate: bool) -> IdentitiesModel {
    let ids = &s.shell.identities;
    let accounts = ids
        .accounts
        .iter()
        .map(|a| {
            let (status, tone) = match &a.status {
                Status::Refreshes => ("Refreshes itself".to_owned(), "ok"),
                Status::Static => ("Doesn’t refresh".to_owned(), "warn"),
                Status::ReconnectBy(d) => (format!("Reconnect by {d}"), "warn"),
                Status::Expired => ("Expired".to_owned(), "bad"),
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
                reconnect: a.kind != Kind::Token || a.status == Status::Expired,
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
    IdentitiesModel {
        app: app.into(),
        accounts,
        ended,
        flow,
        animate,
        demo: s.is_demo(),
        busy: ids.busy.clone(),
        error: ids.error.clone(),
        app_name: ids.app_name.clone(),
    }
}

pub fn apply(s: &mut State, action: Action) {
    match action {
        Action::IdentityConnect { bot } => s.identity_connect(bot, None),
        Action::IdentityReconnect { id } => s.identity_connect(false, Some(id)),
        Action::IdentityOpenDevice {} => s.identity_open_device(),
        Action::IdentityApprove {} => s.identity_approve(),
        Action::IdentityCancel {} => s.identity_cancel(),
        Action::IdentityAddToken {} => s.identity_add_token(),
        Action::IdentityBreak {} => s.shell.identities.break_one(),
        Action::IdentityAppStep {} => s.identity_app_step(),
        Action::IdentityAppReset {} => s.identity_app_reset(),
        Action::IdentityOpenSettings {} => s.identity_open_settings(),
        Action::IdentityOpenInstall {} => s.identity_open_install(),
        Action::IdentityRemove { id } => s.identity_remove(&id),
        _ => {}
    }
}
