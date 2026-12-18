//! An attach only dials a concrete TTY whose box and exec were both observed running.

mod session;
mod wire;

pub use session::{Event, Input, Session, Status};

use super::{ClientError, ErrorKind};
use crate::model::{Exec, Sandbox};
use crate::net::transport::{Response, Transport, WebSocket};
use std::time::Duration;

const DIAL_TIMEOUT: Duration = Duration::from_secs(15);

pub struct Target {
    sandbox: String,
    agent: String,
    legacy: String,
}

impl Target {
    /// `sandbox/agent` for the diagnostics log.
    pub fn label(&self) -> String {
        format!("{}/{}", self.sandbox, self.agent)
    }
}

pub enum ConnectError {
    Ended(&'static str),
    Failed(ClientError),
}

impl From<ClientError> for ConnectError {
    fn from(error: ClientError) -> Self {
        Self::Failed(error)
    }
}

impl Target {
    pub fn new(project: &str, sandbox: &str, exec: &str) -> super::Result<Self> {
        if [project, sandbox, exec].into_iter().any(|id| matches!(id, "." | "..")) || exec == "primary" {
            return Err(ClientError::new("A concrete terminal ID is required"));
        }
        let project = super::api::valid_id(Some(project), "project")?;
        let sandbox = super::api::valid_id(Some(sandbox), "box")?;
        let exec = super::api::valid_id(Some(exec), "terminal")?;
        let sandbox = format!("/projects/{project}/sandboxes/{sandbox}");
        Ok(Self {
            agent: format!("{sandbox}/agent/execs/{exec}"),
            legacy: format!("/api{sandbox}/execs/{exec}"),
            sandbox,
        })
    }

    pub async fn connect(&self, transport: &Transport) -> Result<WebSocket, ConnectError> {
        tokio::time::timeout(DIAL_TIMEOUT, self.connect_inner(transport))
            .await
            .map_err(|_| ClientError::new("The terminal connection timed out").kind(ErrorKind::Transport))?
    }

    async fn connect_inner(&self, transport: &Transport) -> Result<WebSocket, ConnectError> {
        self.require_running(transport).await?;
        let attach = |route| format!("{route}/attach?replay=true");
        match transport.websocket(&attach(&self.agent)).await {
            // 404: a server older than the canonical route. 426: a server whose canonical
            // route can't take an upgrade (it answers "Connection header \"\" does not contain
            // Upgrade") while its `/api/` alias can; the CLI attaches through the alias.
            Err(error) if matches!(error.http_status, Some(404 | 426)) => {
                self.require_running(transport).await?;
                Ok(transport.websocket(&attach(&self.legacy)).await?)
            }
            result => Ok(result?),
        }
    }

    async fn require_running(&self, transport: &Transport) -> Result<(), ConnectError> {
        let sandbox = transport.request("GET", &self.sandbox, None, DIAL_TIMEOUT).await?;
        if sandbox.status == 404 {
            return Err(ConnectError::Ended("The task is no longer available"));
        }
        let sandbox: Sandbox = decode(sandbox)?;
        if !sandbox.runtime_confirmed_running() {
            return Err(ConnectError::Ended("The task is no longer running"));
        }
        let mut response = transport.request("GET", &self.agent, None, DIAL_TIMEOUT).await?;
        if response.status == 404 {
            response = transport.request("GET", &self.legacy, None, DIAL_TIMEOUT).await?;
        }
        if response.status == 404 {
            return Err(ConnectError::Ended("The terminal is no longer available"));
        }
        let exec: Exec = decode(response)?;
        if !exec.is_running() || !exec.tty {
            return Err(ConnectError::Ended("The terminal is no longer running"));
        }
        Ok(())
    }
}

fn decode<T: serde::de::DeserializeOwned>(response: Response) -> super::Result<T> {
    if response.status == 200 {
        return serde_json::from_slice(&response.body)
            .map_err(|e| ClientError::new(format!("Couldn’t check terminal availability: {e}")));
    }
    let fallback = || format!("The terminal check answered {}", response.status);
    Err(ClientError::answered(response.status, &response.body, fallback).retry_server_errors())
}

#[cfg(test)]
mod tests;
