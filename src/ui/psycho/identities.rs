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
    pub id: u32,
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
    pub id: u32,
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
                Status::ReconnectBy(d) => (format!("Reconnect by {d}"), "warn"),
                Status::Expired => ("Expired".to_owned(), "bad"),
                Status::Ended => ("Sign-in ended".to_owned(), "bad"),
            };
            AccountRow {
                id: a.id,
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
        Flow::Code { bot, code, opened, again } => Some(FlowModel {
            stage: "code".into(),
            bot: *bot,
            code: code.clone(),
            opened: *opened,
            reconnecting: again.is_some(),
            login: None,
        }),
        Flow::Connected { id } => Some(FlowModel {
            stage: "connected".into(),
            bot: false,
            code: String::new(),
            opened: true,
            reconnecting: false,
            login: ids.accounts.iter().find(|a| a.id == *id).map(|a| a.login.clone()),
        }),
    };
    let ended = ids.accounts.iter().filter(|a| a.status == Status::Ended).collect::<Vec<_>>();
    let ended = ended.first().map(|a| EndedBanner {
        id: a.id,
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
    IdentitiesModel { app: app.into(), accounts, ended, flow, animate }
}

pub fn apply(s: &mut State, action: Action) {
    let ids = &mut s.shell.identities;
    match action {
        Action::IdentityConnect { bot } => ids.connect(bot, None),
        Action::IdentityReconnect { id } => ids.connect(false, Some(id)),
        Action::IdentityOpenDevice {} => ids.open_device(),
        Action::IdentityApprove {} => ids.approve(),
        Action::IdentityCancel {} => ids.flow = Flow::Idle,
        Action::IdentityAddToken {} => ids.add_token(),
        Action::IdentityBreak {} => ids.break_one(),
        Action::IdentityAppStep {} => ids.advance_setup(),
        Action::IdentityAppReset {} => ids.setup = Setup::Start,
        Action::IdentityRemove { id } => ids.remove(id),
        _ => {}
    }
}
