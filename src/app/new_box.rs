//! New Box destination, launch drafts, and worker jobs.

use super::{BoxRef, Host, Msg, State};
use crate::activity::now;
use crate::client::{ClientError, Operation, Request, Result, decode};
use crate::model::Sandbox;
use crate::resources::{self, Pool};
use rune::TextEdit;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Placement {
    id: String,
    default_pool_id: Option<String>,
    default_harness_config_id: Option<String>,
}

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

pub struct SecretDraft {
    pub id: u64,
    pub environment: TextEdit,
    pub host: TextEdit,
    pub token: TextEdit,
}

pub struct NewBox {
    pub host: String,
    generation: Option<u64>,
    ticket: u64,
    pub catalog: Catalog,
    pub pool: String,
    pub harness: String,
    pub repository: TextEdit,
    pub prompt: TextEdit,
    pub manager: ManagerAccess,
    pub secrets: Vec<SecretDraft>,
    next_secret: u64,
    pub show_secrets: bool,
    pub show_resources: bool,
    pub loading: bool,
    pub creating: bool,
    pub error: Option<String>,
}

impl NewBox {
    pub fn harness(&self) -> Option<&Harness> {
        self.catalog.harness_configs.iter().find(|h| h.id == self.harness)
    }

    pub fn pool(&self) -> Option<&Pool> {
        let id = self.destination()?;
        self.catalog.pools.iter().find(|p| p.id == id)
    }

    pub(super) fn destination(&self) -> Option<&str> {
        if self.pool.is_empty() { self.catalog.default_pool_id.as_deref() } else { Some(&self.pool) }
    }

    pub fn default_manager(&self, s: &State) -> bool {
        let Some(harness) = self.harness().filter(|h| !h.legacy()) else { return false };
        let Some(host) = s.host(&self.host) else { return false };
        let Some(project) = host.project_id.as_deref() else { return false };
        let key = crate::prefs::HarnessLaunchDefaults::key(&host.address, project, &harness.id);
        s.prefs.harness_launch_defaults.enabled(&key)
    }

    pub fn manager(&self, s: &State) -> bool {
        self.harness().is_some_and(|h| !h.legacy())
            && match self.manager {
                ManagerAccess::Default => self.default_manager(s),
                ManagerAccess::Off => false,
                ManagerAccess::On => true,
            }
    }

    pub fn add_secret(&mut self) {
        if self.secrets.len() < 16 && !self.creating {
            self.next_secret += 1;
            self.secrets.push(SecretDraft {
                id: self.next_secret,
                environment: TextEdit::new(""),
                host: TextEdit::new(""),
                token: TextEdit::new(""),
            });
        }
    }

    pub fn secret_payload(&self) -> Result<Option<Value>> {
        if self.secrets.is_empty() {
            return Ok(None);
        }
        let mut names = HashSet::new();
        let mut secrets = Vec::new();
        for (index, draft) in self.secrets.iter().enumerate() {
            let name = draft.environment.text.trim();
            let host = draft.host.text.trim().to_ascii_lowercase();
            let token = &draft.token.text;
            let label = format!("Credential {}", index + 1);
            if name.len() > 128
                || !name.as_bytes().first().is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
                || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                return Err(ClientError::new(format!(
                    "{label}: enter an environment variable such as OBOT_MCP_TOKEN."
                )));
            }
            if !names.insert(name) {
                return Err(ClientError::new("Each credential needs a different environment variable."));
            }
            if host.len() > 253
                || !host.split('.').all(|part| {
                    part.len() <= 63
                        && part.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                        && part.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
                        && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                })
            {
                return Err(ClientError::new(format!(
                    "{label}: enter a destination hostname, without https://, a port, or a path."
                )));
            }
            if token.trim().is_empty() || token.contains('\0') || token.len() > 16_384 {
                return Err(ClientError::new(format!("{label}: enter a token of at most 16 KB.")));
            }
            secrets.push(json!({"env": name, "host": host, "value": token}));
        }
        let payload = json!({"secrets": secrets});
        if payload.to_string().len() > 65_536 {
            return Err(ClientError::new("The launch credentials are too large. Keep the total below 64 KB."));
        }
        Ok(Some(payload))
    }

    pub fn health(&self) -> Health {
        health(self.pool(), self.catalog.pool_error.is_some(), now())
    }

    pub fn create_blocker(&self, s: &State) -> Option<String> {
        if self.creating {
            return Some("Creating your box…".into());
        }
        if self.loading {
            return Some("Loading harnesses…".into());
        }
        let Some(host) = s.host(&self.host).filter(|h| h.connection.is_connected()) else {
            return Some("Connect to a server first.".into());
        };
        if host.project_id.is_none() || Some(host.generation) != self.generation {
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
        if s.pool_change_pending(&self.host) {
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

pub struct Health {
    pub title: String,
    pub messages: Vec<String>,
    pub blocked: bool,
}

fn health(pool: Option<&Pool>, failed: bool, at: f64) -> Health {
    let Some(pool) = pool else {
        return Health { title: "Resource availability is unverified".into(), messages: Vec::new(), blocked: false };
    };
    let (level, mut messages) = pool.health(at, failed, None);
    let title = match level {
        resources::Health::Unknown => "Resource availability is unverified".into(),
        resources::Health::Healthy => format!("{} data disk available", resources::bytes(pool.disk_free())),
        resources::Health::Stale => "Resource measurements are out of date".into(),
        resources::Health::Warning => "Pool resources need attention".into(),
        resources::Health::Blocked => "Pool cannot accept a new box".into(),
    };
    if matches!(level, resources::Health::Healthy | resources::Health::Unknown | resources::Health::Stale) {
        messages.clear();
    }
    Health { title, messages, blocked: level == resources::Health::Blocked }
}

pub fn repository_choice(box_: &Sandbox) -> Option<(&str, String)> {
    let source = box_.config.source.as_ref()?["url"].as_str()?.trim();
    if source.is_empty() || source.starts_with(['/', '~']) {
        return None;
    }
    if let Some((scheme, _)) = source.split_once("://") {
        let url = url::Url::parse(source).ok()?;
        if !matches!(scheme, "http" | "https" | "ssh" | "git")
            || url.host().is_none()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || (!url.username().is_empty() && scheme != "ssh")
        {
            return None;
        }
    } else if source.contains(':') && !source.starts_with("git@") {
        return None;
    }
    Some((source, box_.repository()?))
}

pub fn recent_repositories(host: &Host) -> Vec<(&str, String)> {
    let mut boxes: Vec<_> = host.boxes.iter().collect();
    boxes.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let mut seen = HashSet::new();
    boxes.into_iter().filter_map(repository_choice).filter(|(source, _)| seen.insert(*source)).take(12).collect()
}

/// A new box's repository on its way to the server: `awaiting_source` until the pool has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceDelivery {
    Delivering,
    Failed(String),
}

/// What the workspace says while a box waits for its source (`ProvisionStatus`, awaiting_source).
pub const WAITING_FOR_SOURCE: &str = "waiting for source delivery";

pub enum Update {
    Catalog { ticket: u64, host: String, generation: u64, result: Result<Catalog> },
    Created { ticket: u64, host: String, generation: u64, result: Result<Box<Sandbox>> },
}

impl State {
    pub fn open_new_box(&mut self) {
        if self.new_box.is_some() {
            return;
        }
        let host = self
            .active_host()
            .filter(|h| h.connection.is_connected())
            .or_else(|| self.hosts.iter().find(|h| h.connection.is_connected()));
        let host = host.map(|h| h.id.clone()).unwrap_or_default();
        self.chooser = None;
        self.commands_open = false;
        self.leader.keys = None;
        self.choose_new_box_host(&host);
    }

    pub fn close_new_box(&mut self) {
        if self.new_box.as_ref().is_some_and(|d| !d.creating) {
            self.new_box = None;
        }
    }

    pub fn choose_new_box_host(&mut self, host: &str) {
        if self.new_box.as_ref().is_some_and(|d| d.creating) {
            return;
        }
        let old = self.new_box.take();
        let generation = self.host(host).filter(|h| h.connection.is_connected()).map(|h| h.generation);
        self.new_box_ticket += 1;
        let ticket = self.new_box_ticket;
        self.new_box = Some(NewBox {
            host: host.into(),
            generation,
            ticket,
            repository: old.as_ref().map_or_else(|| TextEdit::new(""), |d| TextEdit::new(&d.repository.text)),
            prompt: old.as_ref().map_or_else(|| TextEdit::new(""), |d| TextEdit::new(&d.prompt.text)),
            catalog: Catalog::default(),
            pool: String::new(),
            harness: String::new(),
            manager: ManagerAccess::Default,
            secrets: Vec::new(),
            next_secret: 0,
            show_secrets: false,
            show_resources: false,
            loading: false,
            creating: false,
            error: None,
        });
        let Some(generation) = generation else { return };
        let Some(h) = self.host(host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (host, client) = (h.id.clone(), h.client.clone());
        self.new_box.as_mut().unwrap().loading = true;
        self.jobs.spawn(move || {
            let result = (|| {
                let read = |op| client.perform(&Request::new(op).project(&project));
                let mut catalog: Catalog = decode(Operation::Harnesses, &read(Operation::Harnesses)?)?;
                let placement: Placement = decode(Operation::DefaultProject, &read(Operation::DefaultProject)?)?;
                if placement.id != project {
                    return Err(ClientError::new("The default project changed. Reconnect before creating a box."));
                }
                catalog.default_harness_id = placement.default_harness_config_id;
                catalog.default_pool_id = placement.default_pool_id;
                match read(Operation::PoolResources).and_then(|body| decode::<Catalog>(Operation::PoolResources, &body))
                {
                    Ok(pools) => {
                        catalog.pools = pools.pools;
                        catalog.default_pool_id = catalog.default_pool_id.or(pools.default_pool_id);
                    }
                    Err(e) => catalog.pool_error = Some(e.message),
                }
                Ok(catalog)
            })();
            Msg::NewBox(Update::Catalog { ticket, host, generation, result })
        });
    }

    pub(super) fn sync_new_box_host(&mut self) -> bool {
        let Some(d) = &self.new_box else { return false };
        let generation = self.host(&d.host).filter(|h| h.connection.is_connected()).map(|h| h.generation);
        if d.generation == generation {
            return false;
        }
        let host = d.host.clone();
        if let Some(d) = &mut self.new_box {
            d.creating = false;
        }
        self.choose_new_box_host(&host);
        true
    }

    pub fn create_new_box(&mut self) {
        let Some(d) = self.new_box.as_ref().filter(|d| d.create_blocker(self).is_none()) else { return };
        let Some(h) = self.host(&d.host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (ticket, host, generation, client) = (d.ticket, h.id.clone(), h.generation, h.client.clone());
        let mut request = Request::new(Operation::CreateBox).project(project);
        request.harness_id = Some(d.harness.clone());
        request.pool_id = d.destination().map(str::to_string);
        request.repository = Some(d.repository.text.trim().into());
        request.prompt = Some(d.prompt.text.clone());
        request.discobox_api = d.manager(self).then_some(true);
        let Ok(payload) = d.secret_payload() else { return };
        request.payload = payload;
        if let Some(d) = &mut self.new_box {
            d.creating = true;
            d.error = None;
        }
        self.jobs.spawn(move || {
            let result = client.perform(&request).and_then(|body| decode(Operation::CreateBox, &body)).map(Box::new);
            Msg::NewBox(Update::Created { ticket, host, generation, result })
        });
    }

    /// A box created with a repository waits in `awaiting_source`; see it through to the server taking it.
    fn deliver_source(&mut self, target: &BoxRef) {
        let Some(h) = self.host(&target.host) else { return };
        let Some(b) = h.boxes.iter().find(|b| b.id == target.id) else { return };
        let source = b.config.source.as_ref();
        if source.and_then(|s| s["delivery"].as_str()) != Some("cache") {
            return;
        }
        let (generation, client) = (h.generation, h.client.clone());
        let request = Request::new(Operation::DeliverSource).project(b.project_id.clone()).sandbox(b.id.clone());
        self.source_deliveries.insert(target.clone(), SourceDelivery::Delivering);
        let target = target.clone();
        self.jobs.spawn(move || {
            let result = client.perform(&request).map(drop).map_err(|mut e| {
                e.message = format!(
                    "box {} was created but source delivery failed; do not create again: {}",
                    target.id, e.message
                );
                e
            });
            Msg::SourceDelivered { target, generation, result }
        });
    }

    pub(super) fn apply_source_delivery(&mut self, target: BoxRef, generation: u64, result: Result<()>) {
        if !self.host(&target.host).is_some_and(|h| h.generation == generation && h.connection.is_connected()) {
            return;
        }
        match result {
            Ok(()) => {
                self.source_deliveries.remove(&target);
                self.refresh_host(&target.host);
            }
            Err(e) => {
                self.source_deliveries.insert(target.clone(), SourceDelivery::Failed(e.message));
            }
        }
    }

    /// Why a box that is not running yet is not: delivery trouble first, else what it waits on.
    pub fn preparation_status(&self, target: &BoxRef, b: &Sandbox) -> Option<String> {
        if let Some(SourceDelivery::Failed(message)) = self.source_deliveries.get(target) {
            return Some(message.clone());
        }
        b.preparation_status
            .clone()
            .filter(|p| !p.is_empty())
            .or_else(|| b.is_awaiting_source().then(|| WAITING_FOR_SOURCE.to_string()))
    }

    pub(super) fn apply_new_box(&mut self, update: Update) {
        let (ticket, host, generation) = match &update {
            Update::Catalog { ticket, host, generation, .. } | Update::Created { ticket, host, generation, .. } => {
                (*ticket, host, *generation)
            }
        };
        if !self.host(host).is_some_and(|h| h.generation == generation && h.connection.is_connected()) {
            return;
        }
        let Some(d) = self.new_box.as_mut().filter(|d| d.ticket == ticket) else { return };
        match update {
            Update::Catalog { result, .. } => {
                d.loading = false;
                match result {
                    Ok(catalog) => {
                        d.pool = catalog.default_pool_id.clone().unwrap_or_default();
                        d.harness = catalog
                            .harness_configs
                            .iter()
                            .find(|h| h.id == d.harness && h.configured())
                            .or_else(|| {
                                catalog
                                    .harness_configs
                                    .iter()
                                    .find(|h| Some(&h.id) == catalog.default_harness_id.as_ref() && h.configured())
                            })
                            .or_else(|| catalog.harness_configs.iter().find(|h| h.configured()))
                            .map(|h| h.id.clone())
                            .unwrap_or_default();
                        d.catalog = catalog;
                    }
                    Err(e) => d.error = Some(e.message),
                }
            }
            Update::Created { host, result, .. } => {
                d.creating = false;
                match result {
                    Ok(box_) => {
                        self.new_box = None;
                        let target = BoxRef::new(&host, &box_.id);
                        if let Some(h) = self.edit_host_inventory(&host) {
                            h.boxes.retain(|b| b.id != box_.id);
                            if h.refreshing {
                                h.created_during_refresh.push((*box_).clone());
                            }
                            h.boxes.push(*box_);
                        }
                        if self.prefs.scope.as_ref().is_some_and(|scope| scope != &host) {
                            self.set_scope(Some(host.clone()));
                        }
                        self.select_preview(target.clone());
                        self.deliver_source(&target);
                        self.refresh_host(&host);
                    }
                    Err(e) => d.error = Some(e.message),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::parse_server_date;
    use crate::resources::GIB;

    #[test]
    fn fresh_pool_reports_distinguish_healthy_and_low_resources() {
        let report = "2026-12-02T22:00:00Z";
        let at = parse_server_date(report).unwrap();
        let mut pool: Pool = serde_json::from_value(json!({
            "id": "local",
            "name": "Development",
            "resources": {
                "reportedAt": report,
                "storage": { "filesystem": { "totalBytes": 100.0 * GIB, "freeBytes": 55.0 * GIB } },
                "memory": { "availableBytes": 4.0 * GIB, "capacityBytes": 8.0 * GIB },
                "total": { "cpuVcpus": 2.0, "capacityVcpus": 8.0 },
            }
        }))
        .unwrap();
        let healthy = health(Some(&pool), false, at);
        assert_eq!(healthy.title, "55.0 GiB data disk available");
        assert!(!healthy.blocked);
        assert!(healthy.messages.is_empty());

        pool.resources["storage"]["filesystem"]["freeBytes"] = json!(GIB);
        pool.resources["memory"]["availableBytes"] = json!(GIB / 4.0);
        pool.resources["total"]["cpuVcpus"] = json!(7.5);
        let low = health(Some(&pool), false, at);
        assert_eq!(low.title, "Pool resources need attention");
        assert!(!low.blocked);
        assert_eq!(low.messages.len(), 3);
    }
}
