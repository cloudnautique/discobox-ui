//! New Box destination, launch drafts, and worker jobs.

use crate::activity::now;
use crate::client::Result;
use crate::cx::View;
use crate::model::Sandbox;
use crate::resources::Pool;
use rune::TextEdit;
use serde::Deserialize;

mod delivery;
mod health;
mod launch;
mod secrets;

pub use delivery::{Delivery, Receipt, SourceDelivery, deliver_source, delivered, forget_settled, preparation_status};
pub use health::{Health, recent_repositories, repository_choice};
pub use secrets::SecretDraft;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    #[serde(default)]
    pub pools: Vec<Pool>,
    #[serde(default)]
    pub harness_configs: Vec<Harness>,
    pub default_pool_id: Option<String>,
    pub default_harness_id: Option<String>,
    #[serde(skip)]
    pub pool_error: Option<String>,
}

#[derive(Deserialize)]
pub struct Harness {
    pub id: String,
    pub name: String,
    configured: Option<bool>,
}

impl Harness {
    pub fn configured(&self) -> bool {
        self.configured.unwrap_or(true)
    }

    pub fn legacy(&self) -> bool {
        self.configured.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ManagerAccess {
    #[default]
    Default,
    Off,
    On,
}

pub struct NewBox {
    pub(crate) host: String,
    pub(super) generation: Option<u64>,
    pub(super) ticket: u64,
    pub(crate) catalog: Catalog,
    pub(crate) pool: String,
    pub(crate) harness: String,
    pub(crate) repository: TextEdit,
    pub(crate) prompt: TextEdit,
    pub(crate) manager: ManagerAccess,
    pub(crate) secrets: Vec<SecretDraft>,
    pub(super) next_secret: u64,
    pub(crate) show_secrets: bool,
    pub(crate) show_resources: bool,
    pub(crate) loading: bool,
    pub(crate) creating: bool,
    pub(crate) error: Option<String>,
}

impl NewBox {
    /// Names this draft among the ones that came before it.
    pub fn ticket(&self) -> u64 {
        self.ticket
    }

    pub fn harness(&self) -> Option<&Harness> {
        self.catalog.harness_configs.iter().find(|h| h.id == self.harness)
    }

    pub fn pool(&self) -> Option<&Pool> {
        let id = self.destination()?;
        self.catalog.pools.iter().find(|p| p.id == id)
    }

    pub fn destination(&self) -> Option<&str> {
        if self.pool.is_empty() { self.catalog.default_pool_id.as_deref() } else { Some(&self.pool) }
    }

    pub fn default_manager(&self, view: &View) -> bool {
        let Some(harness) = self.harness().filter(|h| !h.legacy()) else { return false };
        let Some(host) = view.host(&self.host) else { return false };
        let Some(project) = host.project_id() else { return false };
        let key = crate::prefs::HarnessLaunchDefaults::key(host.address(), project, &harness.id);
        view.prefs.harness_launch_defaults.enabled(&key)
    }

    pub fn manager(&self, view: &View) -> bool {
        self.harness().is_some_and(|h| !h.legacy())
            && match self.manager {
                ManagerAccess::Default => self.default_manager(view),
                ManagerAccess::Off => false,
                ManagerAccess::On => true,
            }
    }
    pub fn health(&self) -> Health {
        health::health(self.pool(), self.catalog.pool_error.is_some(), now())
    }

    pub fn create_blocker(&self, view: &View, pool_change_pending: bool) -> Option<String> {
        if self.creating {
            return Some("Creating your task…".into());
        }
        if self.loading {
            return Some("Loading harnesses…".into());
        }
        let Some(host) = view.host(&self.host).filter(|h| h.connection().is_connected()) else {
            return Some("Connect to a server first.".into());
        };
        if host.project_id().is_none() || Some(host.generation()) != self.generation {
            return Some("Reconnect to load the server’s launch settings.".into());
        }
        if !self.harness().is_some_and(Harness::configured) {
            return Some(
                if self.catalog.harness_configs.iter().any(Harness::configured) {
                    "Choose a configured harness."
                } else {
                    "No configured harnesses are available. Configure a harness in Settings → Harnesses."
                }
                .into(),
            );
        }
        if pool_change_pending {
            return Some("Wait for the pool change to finish.".into());
        }
        let health = self.health();
        if health.blocked {
            return Some(health.title);
        }
        let repository = self.repository.text.trim();
        if !repository.is_empty()
            && let Err(message) = crate::client::source::parse(repository)
        {
            return Some(message);
        }
        self.secret_payload().err().map(|e| e.message)
    }
}

pub enum Update {
    Catalog {
        ticket: u64,
        host: String,
        generation: u64,
        result: Result<Catalog>,
    },
    /// `server` is who the computer was when the box was asked for, and `manager` whether it was
    /// asked for with the manager API.
    Created {
        ticket: u64,
        host: String,
        generation: u64,
        server: String,
        manager: bool,
        result: Result<Box<Sandbox>>,
    },
}

impl Update {
    /// The connection it was asked of, for what is only wanted while that connection stands. A
    /// create is not: the server made the box, so it is recorded whichever connection answers.
    pub fn asked_of(&self) -> Option<(&str, u64)> {
        match self {
            Update::Catalog { host, generation, .. } => Some((host, *generation)),
            Update::Created { .. } => None,
        }
    }
}
