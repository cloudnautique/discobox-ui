//! The `connections` area (docs/PSYCHOSCRIPT.md, "Area models and actions"): the computers,
//! their connections, and the sidebar's scope.

use super::Action;
use crate::app::{Connection, State};
use serde::Serialize;

/// A connection's state (`Connection`), without its data.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum ConnectionState {
    Connecting,
    Connected,
    Recovering,
    NeedsAction,
    Disconnected,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Computer {
    pub id: String,
    pub name: String,
    pub address: String,
    pub local: bool,
    pub demo: bool,
    pub state: ConnectionState,
    /// `Connected`, `Reconnecting…`, `Demo`, … (§2.17).
    pub badge: String,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// It has listed its boxes.
    pub loaded: bool,
    /// Its live boxes.
    pub boxes: u32,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ConnectionsModel {
    pub computers: Vec<Computer>,
    /// The computer the sidebar is scoped to, by id; none for all.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// The first connection error among the computers in scope.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope_error: Option<String>,
}

pub fn model(s: &State) -> ConnectionsModel {
    let computers = s
        .hosts
        .iter()
        .map(|h| Computer {
            id: h.id().to_owned(),
            name: h.name().to_owned(),
            address: h.address().to_owned(),
            local: h.local(),
            demo: h.is_demo(),
            state: match h.connection() {
                Connection::Connecting => ConnectionState::Connecting,
                Connection::Connected => ConnectionState::Connected,
                Connection::Recovering { .. } => ConnectionState::Recovering,
                Connection::NeedsAction(_) => ConnectionState::NeedsAction,
                Connection::Disconnected => ConnectionState::Disconnected,
            },
            badge: h.connection().badge(h.is_demo()).to_owned(),
            error: h.connection().error().map(str::to_owned),
            loaded: h.loaded(),
            boxes: h.boxes().iter().filter(|b| !b.is_archived()).count() as u32,
        })
        .collect();
    ConnectionsModel {
        computers,
        scope: s.prefs.scope.clone(),
        scope_error: s.scoped_hosts().find_map(|h| h.connection().error().map(str::to_owned)),
    }
}

/// Runs a `connections` action.
pub fn apply(s: &mut State, action: Action) {
    if let Action::SetScope { computer } = action
        && computer.as_ref().is_none_or(|id| s.host(id).is_some())
    {
        s.set_scope(computer);
    }
}
