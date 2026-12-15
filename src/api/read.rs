//! Reading a computer's boxes, their terminals and their services, and the few small writes that
//! go with them (naming a box, a shell's open and close).

use super::{Api, ApiError, Result};
use crate::client::{Operation, Request, SharedClient};
use crate::features::services::ServiceList;
use crate::model::{Exec, ExecList, Sandbox, SandboxList, Screen};
use std::collections::BTreeMap;

impl Api {
    /// Every box of the project.
    pub fn sandboxes(&self) -> Result<SandboxList> {
        self.fetch(self.request(Operation::Sandboxes))
    }

    /// One box as the server describes it now.
    pub fn sandbox(&self, id: &str) -> Result<Sandbox> {
        self.fetch(self.request(Operation::Sandbox).sandbox(id))
    }

    /// A box's terminals.
    pub fn execs(&self, id: &str) -> Result<ExecList> {
        self.fetch(self.request(Operation::Execs).sandbox(id))
    }

    /// What a terminal shows.
    pub fn screen(&self, id: &str, exec: &str) -> Result<Screen> {
        self.fetch(self.request(Operation::Screen).sandbox(id).exec(exec))
    }

    /// The ports and services a box reports.
    pub fn services(&self, id: &str) -> Result<ServiceList> {
        self.fetch(self.request(Operation::Services).sandbox(id))
    }

    /// Opens a new shell in a box.
    pub fn new_shell(&self, id: &str) -> Result<Exec> {
        self.fetch(self.request(Operation::NewShell).sandbox(id))
    }

    /// Closes one of a box's shells.
    pub fn close_shell(&self, id: &str, exec: &str) -> Result<()> {
        self.send(&self.request(Operation::CloseShell).sandbox(id).exec(exec)).map(drop)
    }

    /// Names and tags a box (`PATCH …/meta`).
    pub fn set_meta(&self, id: &str, name: &str, tags: &BTreeMap<String, String>) -> Result<()> {
        let mut request = self.request(Operation::BoxAction).sandbox(id).action("meta");
        request.name = Some(name.to_owned());
        request.tags = Some(tags.clone());
        self.send(&request).map(drop)
    }

    /// Stops a running box.
    pub fn stop(&self, id: &str) -> Result<()> {
        self.send(&self.request(Operation::BoxAction).sandbox(id).action("stop")).map(drop)
    }

    /// Asks the server to take the repository a box was made with (`delivery: cache`).
    pub fn deliver_source(&self, id: &str) -> Result<()> {
        self.send(&self.request(Operation::DeliverSource).sandbox(id)).map(drop)
    }

    /// Starts a stopped box.
    pub fn start(&self, id: &str) -> Result<()> {
        self.send(&self.request(Operation::BoxAction).sandbox(id).action("start")).map(drop)
    }
}

/// What a computer is asked before there is a project to ask about.
pub struct Server {
    client: SharedClient,
}

#[derive(serde::Deserialize)]
struct Project {
    id: String,
}

impl Server {
    pub fn new(client: SharedClient) -> Server {
        Server { client }
    }

    /// The computer's default project.
    pub fn project_id(&self) -> Result<String> {
        let request = Request::new(Operation::DefaultProject);
        let body = self.client.perform(&request).map_err(ApiError::of)?;
        crate::client::decode::<Project>(request.operation, &body).map(|p| p.id).map_err(ApiError::unreadable_error)
    }

    /// Whether the computer answers when asked for its default project; the answer is not read.
    /// This is "Test Connection": one read, nothing changed.
    pub fn reachable(&self) -> Result<()> {
        self.client.perform(&Request::new(Operation::DefaultProject)).map(drop).map_err(ApiError::of)
    }

    /// The default project's id, or `default` when the answer carries none.
    pub fn project_id_or_default(&self) -> Result<String> {
        let body = self.client.perform(&Request::new(Operation::DefaultProject)).map_err(ApiError::of)?;
        Ok(serde_json::from_slice::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("id").and_then(|i| i.as_str()).map(str::to_string))
            .unwrap_or_else(|| "default".into()))
    }

    /// The server's own id on the network, if it gives one.
    pub fn peer_id(&self) -> Option<String> {
        let body = self.client.perform(&Request::new(Operation::ServerPeer)).ok()?;
        let value = serde_json::from_slice::<serde_json::Value>(&body).ok()?;
        value["peerId"].as_str().map(str::to_owned)
    }
}
