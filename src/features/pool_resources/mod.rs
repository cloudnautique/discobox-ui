use crate::api::Api;
use crate::app::{Host, Msg};
use crate::client::{ClientError, SharedClient};
use crate::cx::Cx;
use crate::model::Sandbox;
use crate::resources::{ProxyDraft, Snapshot, Sort, epoch};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Clone, PartialEq, Eq)]
pub struct Target {
    host: String,
    generation: u64,
    project: String,
}

impl Target {
    /// The connection it was asked of.
    pub fn asked_of(&self) -> (&str, u64) {
        (&self.host, self.generation)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Confirm {
    Stop(Vec<String>),
    Clear(Vec<String>),
}

pub struct Resources {
    target: Target,
    pub(crate) name: String,
    pub(crate) demo: bool,
    pub(crate) snapshot: Snapshot,
    boxes: Vec<Sandbox>,
    pub(crate) pool: Option<String>,
    pub(crate) selected: HashSet<String>,
    pub(crate) sort: Sort,
    pub(crate) confirm: Option<Confirm>,
    pub(crate) network: Option<Network>,
    pub(crate) busy: bool,
    clearing: bool,
    pub(crate) error: Option<String>,
    pub(crate) notice: Option<String>,
    pub(crate) invalidated: HashMap<String, f64>,
}

pub struct Network {
    pub(crate) original: Value,
    pub(crate) draft: ProxyDraft,
    pub(crate) reviewed: bool,
}

impl Resources {
    pub fn lead_title<'a>(&'a self, box_: &'a Sandbox) -> Option<std::borrow::Cow<'a, str>> {
        let id = box_.parent_sandbox_id.as_deref()?;
        Some(self.boxes.iter().find(|lead| lead.id == id).map_or(std::borrow::Cow::Borrowed(id), Sandbox::title))
    }
}

/// What a pool job asks of the computer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Resources,
    Network,
    Proxy,
    ClearCache,
}

impl Job {
    /// Whether it changes the computer; only the demo may.
    fn writes(self) -> bool {
        matches!(self, Job::Proxy | Job::ClearCache)
    }
}

pub enum Reply {
    Inventory(Result<(Snapshot, Vec<Sandbox>), ClientError>),
    Stopped { count: usize, error: Option<ClientError> },
    Network(Result<Value, ClientError>),
    Cache(Result<Vec<String>, ClientError>),
    Saved(Result<Value, ClientError>),
}

/// What the window should do once a reply has been applied to the sheet.
#[derive(Default)]
pub struct Followup {
    /// The pools the computer reports, for the New box sheet's catalog.
    pub(crate) catalog: Option<(Vec<crate::resources::Pool>, Option<String>)>,
    /// Boxes were stopped: the computer's inventory should be read again.
    pub(crate) refresh: bool,
}

fn client_of(hosts: &[Host], target: &Target) -> Option<SharedClient> {
    let h = hosts.iter().find(|h| h.id() == target.host)?;
    (h.connection().is_connected()
        && h.generation() == target.generation
        && h.project_id() == Some(target.project.as_str()))
    .then(|| h.transport().clone())
}

impl Resources {
    /// A sheet for `host`'s pool (the project's default when `pool` is `None`), once the computer
    /// is connected and its project known.
    pub fn open(cx: &mut Cx, host: &str, pool: Option<String>) -> Option<Resources> {
        let h = cx.host(host).filter(|h| h.connection().is_connected())?;
        let project = h.project_id().map(str::to_owned)?;
        // Only a person's choice opens this (a menu item, the sidebar, Home): say which pool, so a
        // sheet nobody remembers asking for can be traced.
        crate::diag::log("ui", format!("Pool resources opened for {host} (pool {pool:?})"));
        let mut sheet = Resources {
            target: Target { host: host.into(), generation: h.generation(), project },
            name: h.name().to_owned(),
            demo: h.is_demo(),
            snapshot: Snapshot::default(),
            boxes: Vec::new(),
            pool,
            selected: HashSet::new(),
            sort: Sort::default(),
            confirm: None,
            network: None,
            busy: false,
            clearing: false,
            error: None,
            notice: None,
            invalidated: HashMap::new(),
        };
        sheet.read(cx);
        Some(sheet)
    }

    /// One step back: a busy sheet stays, then a confirmation or the network editor closes. True
    /// when nothing is left to step back from and the sheet itself should close.
    pub fn step_back(&mut self) -> bool {
        if self.busy {
            return false;
        }
        if self.confirm.take().is_some() {
            return false;
        }
        if self.network.take().is_some() {
            self.error = None;
            self.notice = None;
            return false;
        }
        true
    }

    /// The connection the sheet was opened on.
    pub fn asked_of(&self) -> (&str, u64) {
        self.target.asked_of()
    }

    /// A cache cleanup on `host` is under way.
    pub fn change_pending(&self, host: &str) -> bool {
        self.target.host == host && self.clearing
    }

    pub fn is_current(&self, hosts: &[Host]) -> bool {
        client_of(hosts, &self.target).is_some()
    }

    /// Every non-archived box on the chosen pool, stopped ones included: they still hold disk.
    ///
    /// The flat project listing supplies placement and readings. Boxes the event inventory knows
    /// but that listing left out are added from the inventory, so a box never drops off because
    /// one read missed it. A box with no reported pool belongs to the project's only pool; with
    /// several pools it can't be placed, and [`Resources::unplaced`] counts it.
    pub fn boxes_on_pool<'a>(&'a self, hosts: &'a [Host]) -> Vec<&'a Sandbox> {
        let Some(pool) = &self.pool else { return Vec::new() };
        let only_pool = self.snapshot.pools.len() == 1;
        let mut boxes: Vec<_> =
            self.candidates(hosts).filter(|b| b.reported_pool().map_or(only_pool, |id| id == pool)).collect();
        boxes.sort_by(|a, b| {
            self.sort
                .reading(b)
                .unwrap_or(-1.0)
                .total_cmp(&self.sort.reading(a).unwrap_or(-1.0))
                .then_with(|| a.title().cmp(&b.title()))
                .then_with(|| a.id.cmp(&b.id))
        });
        boxes
    }

    /// Non-archived boxes with no reported pool, when the project has several pools.
    pub fn unplaced(&self, hosts: &[Host]) -> usize {
        if self.snapshot.pools.len() <= 1 {
            return 0;
        }
        self.candidates(hosts).filter(|b| b.reported_pool().is_none()).count()
    }

    fn candidates<'a>(&'a self, hosts: &'a [Host]) -> impl Iterator<Item = &'a Sandbox> {
        let inventory: &[Sandbox] = hosts.iter().find(|h| h.id() == self.target.host).map_or(&[], |h| h.boxes());
        let ids: HashSet<&str> = self.boxes.iter().map(|b| b.id.as_str()).collect();
        self.boxes
            .iter()
            .chain(inventory.iter().filter(move |b| !ids.contains(b.id.as_str())))
            .filter(|b| !b.is_archived())
    }

    /// Feeds the sheet a stored inventory and project listing, as the worker's read would.
    /// Scenes and tests use it to put a crowded pool on screen without a server.
    pub fn answer_read(&mut self, cx: &mut Cx, pools: Value, boxes: Value) -> Followup {
        let snapshot = serde_json::from_value(json!({ "pools": pools, "defaultPoolId": "local" })).unwrap();
        let boxes = serde_json::from_value(boxes).unwrap();
        self.apply(cx, Reply::Inventory(Ok((snapshot, boxes))))
    }

    pub fn choose(&mut self, id: String) {
        if !self.busy && self.network.is_none() {
            self.pool = Some(id);
            self.selected.clear();
            self.notice = None;
        }
    }

    /// Selects or deselects a running box. Only running boxes can be stopped, so stopped ones
    /// aren't selectable.
    pub fn toggle(&mut self, hosts: &[Host], id: String) {
        let running = self.boxes_on_pool(hosts).iter().any(|b| b.id == id && b.is_running());
        if !self.selected.remove(&id) && running {
            self.selected.insert(id);
        }
    }

    pub fn read(&mut self, cx: &mut Cx) {
        self.run(cx, Job::Resources, None);
    }

    pub fn read_network(&mut self, cx: &mut Cx) {
        self.run(cx, Job::Network, None);
    }

    pub fn change_network(&mut self, cx: &mut Cx) {
        let Some(n) = &self.network else { return };
        if !self.demo || !n.reviewed || n.original["outbound"].is_null() {
            return;
        }
        let Ok(proxy) = n.draft.payload() else { return };
        let payload = json!({"proxy": proxy, "expectedProxy": n.original["proxy"]});
        self.run(cx, Job::Proxy, Some(payload));
    }

    pub fn review(&mut self, cx: &Cx, clear: bool) {
        if !self.demo || self.busy || !self.is_current(cx.hosts()) || self.pool.is_none() {
            return;
        }
        let running: Vec<_> = self
            .boxes_on_pool(cx.hosts())
            .iter()
            .filter(|b| b.is_running() && (clear || self.selected.contains(&b.id)))
            .map(|b| b.id.clone())
            .collect();
        if clear || !running.is_empty() {
            self.confirm = Some(if clear { Confirm::Clear(running) } else { Confirm::Stop(running) });
        }
    }

    pub fn commit(&mut self, cx: &mut Cx) {
        if !self.demo || self.busy {
            return;
        }
        let Some(confirmation) = self.confirm.clone() else { return };
        if !self.is_current(cx.hosts()) {
            return;
        }
        let (clear, reviewed) = match confirmation {
            Confirm::Clear(ids) => (true, ids),
            Confirm::Stop(ids) => (false, ids),
        };
        let current: HashSet<_> =
            self.boxes_on_pool(cx.hosts()).into_iter().filter(|b| b.is_running()).map(|b| b.id.clone()).collect();
        let targets: Vec<_> = reviewed.into_iter().filter(|id| current.contains(id)).collect();
        if clear && targets.len() != current.len() {
            self.confirm = None;
            self.error = Some("Running tasks changed. Review cache cleanup again.".into());
            return;
        }
        self.confirm = None;
        if clear {
            self.run(cx, Job::ClearCache, None);
        } else if !targets.is_empty() {
            self.stop_boxes(cx, targets);
        }
    }

    fn stop_boxes(&mut self, cx: &mut Cx, ids: Vec<String>) {
        let target = self.target.clone();
        let Some(client) = client_of(cx.hosts(), &target).filter(|c| c.is_demo()) else { return };
        self.busy = true;
        self.error = None;
        self.notice = None;
        cx.spawn(move || {
            let mut count = 0;
            let mut error = None;
            for id in ids {
                match Api::new(client.clone(), target.project.clone()).stop(&id) {
                    Ok(_) => count += 1,
                    Err(e) => error = Some(ClientError::from(e)),
                }
            }
            Msg::PoolResources(target, Reply::Stopped { count, error })
        });
    }

    fn run(&mut self, cx: &mut Cx, job: Job, payload: Option<Value>) {
        if self.busy {
            return;
        }
        let target = self.target.clone();
        let Some(client) = client_of(cx.hosts(), &target) else { return };
        if job.writes() && !client.is_demo() {
            return;
        }
        let pool = self.pool.clone();
        if job != Job::Resources && pool.is_none() {
            return;
        }
        self.busy = true;
        self.clearing = job == Job::ClearCache;
        self.error = None;
        self.notice = None;
        cx.spawn(move || {
            let api = Api::new(client, target.project.clone());
            let pool = pool.as_deref();
            let reply = match job {
                Job::Resources => Reply::Inventory(
                    (|| {
                        let snapshot = api.pool_resources(pool)?;
                        // Read membership and reports from the full project listing. Event-only
                        // rows lack pool placement and resource readings.
                        Ok::<_, crate::api::ApiError>((snapshot, api.sandboxes()?.sandboxes))
                    })()
                    .map_err(ClientError::from),
                ),
                Job::Network => Reply::Network(api.pool_network(pool.unwrap_or_default()).map_err(ClientError::from)),
                Job::Proxy => {
                    let payload = payload.unwrap_or_default();
                    Reply::Saved(
                        api.set_pool_proxy(
                            pool.unwrap_or_default(),
                            payload["proxy"].clone(),
                            payload["expectedProxy"].clone(),
                        )
                        .map_err(ClientError::from),
                    )
                }
                Job::ClearCache => {
                    Reply::Cache(api.clear_pool_cache(pool.unwrap_or_default()).map_err(ClientError::from))
                }
            };
            Msg::PoolResources(target, reply)
        });
    }

    pub fn apply(&mut self, cx: &mut Cx, reply: Reply) -> Followup {
        let mut followup = Followup::default();
        let current = self.is_current(cx.hosts());
        self.busy = false;
        self.clearing = false;
        if !current {
            self.error = Some("The computer reconnected. Reopen Pool resources to continue.".into());
            return followup;
        }
        let saved = matches!(reply, Reply::Saved(_));
        match reply {
            Reply::Inventory(Ok((snapshot, boxes))) => {
                if self.pool.as_ref().is_none_or(|id| !snapshot.pools.iter().any(|p| &p.id == id)) {
                    self.pool = snapshot
                        .pools
                        .iter()
                        .find(|p| Some(&p.id) == snapshot.default_pool_id.as_ref())
                        .or(snapshot.pools.first())
                        .map(|p| p.id.clone());
                    self.selected.clear();
                }
                followup.catalog = Some((snapshot.pools.clone(), snapshot.default_pool_id.clone()));
                self.selected.retain(|id| boxes.iter().any(|b| &b.id == id && b.is_running()));
                self.boxes = boxes;
                self.snapshot = snapshot;
            }
            Reply::Stopped { count, error } => {
                followup.refresh = true;
                self.read(cx);
                self.notice = Some(format!("{count} tasks stopped."));
                self.error = error.map(|e| e.message);
            }
            Reply::Network(Ok(original)) | Reply::Saved(Ok(original)) => {
                self.network = Some(Network { draft: ProxyDraft::new(&original["proxy"]), original, reviewed: false });
                if saved {
                    self.notice = Some("Saved. Check the applied revision above. Restart the pool yourself if required; saving does not restart it.".into());
                }
            }
            Reply::Cache(Ok(stopped)) => {
                if let Some(pool) = &self.pool {
                    self.invalidated.insert(pool.clone(), epoch());
                }
                self.selected.clear();
                followup.refresh = true;
                self.read(cx);
                self.notice = Some(format!("Caches cleared. {} tasks stopped.", stopped.len()));
            }
            Reply::Saved(Err(_)) => {
                if let Some(n) = &mut self.network {
                    n.draft.http_auth = Default::default();
                    n.draft.https_auth = Default::default();
                    n.reviewed = false;
                }
                self.error = Some("The network update could not be confirmed. Reload before trying again.".into());
            }
            Reply::Inventory(Err(e)) | Reply::Network(Err(e)) | Reply::Cache(Err(e)) => {
                self.error = Some(e.message);
            }
        }
        followup
    }
}

mod fixtures;
#[cfg(test)]
mod tests;

pub use fixtures::{crowded_pool, crowded_pool_with_warnings};
