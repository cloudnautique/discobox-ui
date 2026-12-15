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
    pub(super) id: String,
    pub(super) name: String,
    /// The canonical address (`unix:///…`, `discobox://d1-…`, `https://…`).
    pub(super) address: String,
    pub(super) local: bool,
    pub(super) client: SharedClient,
    pub(super) connection: Connection,
    /// The error that put the connection in trouble, for Diagnostics: which step failed.
    pub(super) failure: Option<ClientError>,
    pub(super) project_id: Option<String>,
    pub(super) boxes: Vec<Sandbox>,
    pub(super) loaded: bool,
    /// How the host's client was configured (address, relays, direct-only); a change to it in
    /// Settings replaces the client.
    pub(super) config: String,
    pub(super) editor_server: Option<crate::editor::Server>,
    pub(super) generation: u64,
    pub(super) reads: crate::read_counts::ReadCounts,
    pub(super) refreshing: bool,
    pub(super) events: crate::event_inventory::EventInventory,
    pub(super) created_during_refresh: Vec<Sandbox>,
    pub(super) next_refresh: f64,
    pub(super) last_read: f64,
    pub(super) failures: u32,
    pub(super) notifications: crate::notifications::HostNotices,
}

/// A computer whose box list is being edited: what [`Hosts::edit_inventory`] and
/// [`Hosts::each_edit`] lend, after they have noted that caches built from the list must rebuild.
/// Everything that reads a `Host` still works; the edits are the few listed here.
pub struct HostEdit<'a> {
    host: &'a mut Host,
}

impl<'a> HostEdit<'a> {
    pub(super) fn new(host: &'a mut Host) -> HostEdit<'a> {
        HostEdit { host }
    }

    /// The listed boxes, to change (scenes and fixtures; the app itself goes through `Hosts`).
    pub fn boxes_mut(&mut self) -> &mut Vec<Sandbox> {
        &mut self.host.boxes
    }

    /// Swaps the computer's client (scenes: a demo whose answers are arranged).
    pub fn client_mut(&mut self) -> &mut SharedClient {
        &mut self.host.client
    }
}

impl std::ops::Deref for HostEdit<'_> {
    type Target = Host;
    fn deref(&self) -> &Host {
        self.host
    }
}

impl std::ops::DerefMut for HostEdit<'_> {
    fn deref_mut(&mut self) -> &mut Host {
        self.host
    }
}

/// What tests arrange on a computer directly.
#[cfg(test)]
impl Host {
    pub fn id_mut(&mut self) -> &mut String {
        &mut self.id
    }
    pub fn client_mut(&mut self) -> &mut SharedClient {
        &mut self.client
    }
    pub fn connection_mut(&mut self) -> &mut Connection {
        &mut self.connection
    }
    pub fn project_id_mut(&mut self) -> &mut Option<String> {
        &mut self.project_id
    }
    pub fn boxes_mut(&mut self) -> &mut Vec<Sandbox> {
        &mut self.boxes
    }
    pub fn loaded_mut(&mut self) -> &mut bool {
        &mut self.loaded
    }
    pub fn generation_mut(&mut self) -> &mut u64 {
        &mut self.generation
    }
    pub fn name_mut(&mut self) -> &mut String {
        &mut self.name
    }
    pub fn config_mut(&mut self) -> &mut String {
        &mut self.config
    }
    pub fn editor_server_mut(&mut self) -> &mut Option<crate::editor::Server> {
        &mut self.editor_server
    }
}

impl Host {
    /// How the client was configured, and the editor server that goes with it.
    pub fn configured(mut self, config: String, editor_server: crate::editor::Server) -> Host {
        self.config = config;
        self.editor_server = Some(editor_server);
        self
    }

    /// The notices and the listed boxes together, to record notices about those boxes.
    pub fn notices_and_boxes(&mut self) -> (&mut crate::notifications::HostNotices, &[Sandbox]) {
        (&mut self.notifications, &self.boxes)
    }

    /// The notices this computer has made, to record what was shown or withdrawn. They are not
    /// part of what the computer lists.
    pub fn notifications_mut(&mut self) -> &mut crate::notifications::HostNotices {
        &mut self.notifications
    }

    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn address(&self) -> &str {
        &self.address
    }
    pub fn local(&self) -> bool {
        self.local
    }
    /// What to ask this computer's project, once its project is known. Whether it is connected
    /// is the caller's to say; an answer belongs to `generation()`.
    pub fn api(&self) -> Option<crate::api::Api> {
        Some(crate::api::Api::new(self.client.clone(), self.project_id.clone()?))
    }

    /// What to ask the computer before there is a project to ask about.
    pub fn server(&self) -> crate::api::Server {
        crate::api::Server::new(self.client.clone())
    }

    /// The handle the terminal, file-transfer, service and editor transports run on. Requests go
    /// through [`Host::api`], never through this.
    pub fn transport(&self) -> &SharedClient {
        &self.client
    }
    pub fn connection(&self) -> &Connection {
        &self.connection
    }
    pub fn failure(&self) -> Option<&ClientError> {
        self.failure.as_ref()
    }
    pub fn project_id(&self) -> Option<&str> {
        self.project_id.as_deref()
    }
    pub fn boxes(&self) -> &[Sandbox] {
        &self.boxes
    }
    pub fn loaded(&self) -> bool {
        self.loaded
    }
    pub fn config(&self) -> &str {
        &self.config
    }
    pub fn editor_server(&self) -> Option<&crate::editor::Server> {
        self.editor_server.as_ref()
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn reads(&self) -> crate::read_counts::ReadCounts {
        self.reads
    }
    pub fn notifications(&self) -> &crate::notifications::HostNotices {
        &self.notifications
    }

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
