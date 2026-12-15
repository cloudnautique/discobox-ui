//! The computers the app talks to: what one is (`Host`, `Connection`).

use crate::client::{ClientError, SharedClient};
use crate::model::Sandbox;

#[derive(Clone, Debug, PartialEq)]
pub enum Connection {
    Connecting,
    Connected,
    /// A transport failure; recovery retries on its own at `retry_at` (infinite while a retry
    /// is in flight).
    Recovering {
        error: String,
        retry_at: f64,
    },
    /// A failure recovery won't retry (refused, certificate, protocol): it needs the person.
    NeedsAction(String),
    /// The person disconnected this computer.
    Disconnected,
}

impl Connection {
    pub fn is_connected(&self) -> bool {
        matches!(self, Connection::Connected)
    }

    /// The connection badge's text (§2.17).
    pub fn badge(&self, demo: bool) -> &'static str {
        match self {
            Connection::Connected if demo => "Demo",
            Connection::Connected => "Connected",
            Connection::Connecting => "Connecting…",
            Connection::Recovering { retry_at, .. } if retry_at.is_infinite() => "Retrying…",
            Connection::Recovering { .. } => "Reconnecting…",
            Connection::NeedsAction(_) => "Connection issue",
            Connection::Disconnected => "Disconnected",
        }
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Connection::Recovering { error, .. } | Connection::NeedsAction(error) => Some(error),
            _ => None,
        }
    }
}

/// One computer the app talks to.
pub struct Host {
    pub id: String,
    pub name: String,
    /// The canonical address (`unix:///…`, `discobox://d1-…`, `https://…`).
    pub address: String,
    pub local: bool,
    pub client: SharedClient,
    pub connection: Connection,
    /// The error that put the connection in trouble, for Diagnostics: which step failed.
    pub failure: Option<ClientError>,
    pub project_id: Option<String>,
    pub boxes: Vec<Sandbox>,
    pub loaded: bool,
    /// How the host's client was configured (address, relays, direct-only); a change to it in
    /// Settings replaces the client.
    pub config: String,
    pub editor_server: Option<crate::editor::Server>,
    pub(crate) generation: u64,
    pub reads: crate::read_counts::ReadCounts,
    pub(super) refreshing: bool,
    pub(super) events: crate::event_inventory::EventInventory,
    pub(super) created_during_refresh: Vec<Sandbox>,
    pub(super) next_refresh: f64,
    pub(super) last_read: f64,
    pub(super) failures: u32,
    pub notifications: crate::notifications::HostNotices,
}

impl Host {
    /// Which step of connecting failed, the route tried and the error, to read or send back.
    pub fn diagnosis(&self) -> Option<String> {
        self.failure.as_ref().map(|e| crate::net::diagnosis::report(&self.address, e))
    }

    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        address: impl Into<String>,
        local: bool,
        client: SharedClient,
    ) -> Host {
        Host {
            id: id.into(),
            name: name.into(),
            address: address.into(),
            local,
            client,
            connection: Connection::Connecting,
            failure: None,
            project_id: None,
            boxes: Vec::new(),
            loaded: false,
            config: String::new(),
            editor_server: None,
            generation: 0,
            reads: Default::default(),
            refreshing: false,
            events: Default::default(),
            created_during_refresh: Vec::new(),
            next_refresh: 0.0,
            last_read: f64::NEG_INFINITY,
            failures: 0,
            notifications: Default::default(),
        }
    }

    /// Who the ledger knows this computer as: its peer id, or its address and the project the
    /// server named. Never the address alone, which a replacement server can take over.
    pub fn server_key(&self) -> String {
        crate::ledger::server_key(&self.address, self.project_id.as_deref())
    }

    /// When the inventory was last read, on the app's clock.
    pub fn last_read(&self) -> f64 {
        self.last_read
    }

    pub fn is_demo(&self) -> bool {
        self.client.is_demo()
    }

    pub fn find(&self, id: &str) -> Option<&Sandbox> {
        self.boxes.iter().find(|b| b.id == id)
    }

    /// Seconds until the next retry, for the banner's countdown.
    pub fn retry_in(&self, now: f64) -> Option<u64> {
        match &self.connection {
            Connection::Recovering { retry_at, .. } if retry_at.is_finite() => {
                Some((retry_at - now).max(0.0).ceil() as u64)
            }
            _ => None,
        }
    }
}
