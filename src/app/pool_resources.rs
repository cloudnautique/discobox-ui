use super::{Msg, State};
use crate::api::Api;
use crate::client::{ClientError, SharedClient};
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
    pub name: String,
    pub demo: bool,
    pub snapshot: Snapshot,
    boxes: Vec<Sandbox>,
    pub pool: Option<String>,
    pub selected: HashSet<String>,
    pub sort: Sort,
    pub confirm: Option<Confirm>,
    pub network: Option<Network>,
    pub busy: bool,
    clearing: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub invalidated: HashMap<String, f64>,
}

pub struct Network {
    pub original: Value,
    pub draft: ProxyDraft,
    pub reviewed: bool,
}

impl Resources {
    pub fn lead_title<'a>(&'a self, box_: &'a Sandbox) -> Option<&'a str> {
        let id = box_.parent_sandbox_id.as_deref()?;
        Some(self.boxes.iter().find(|lead| lead.id == id).map_or(id, Sandbox::title))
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

impl State {
    fn pool_client(&self, target: &Target) -> Option<SharedClient> {
        let h = self.host(&target.host)?;
        (h.connection().is_connected()
            && h.generation() == target.generation
            && h.project_id() == Some(target.project.as_str()))
        .then(|| h.transport().clone())
    }

    pub fn open_pool_resources(&mut self, host: &str) {
        self.open_pool_resources_at(host, None);
    }

    pub fn open_new_box_resources(&mut self) {
        if let Some(draft) = &self.new_box {
            let (host, pool) = (draft.host.clone(), draft.destination().map(str::to_owned));
            self.open_pool_resources_at(&host, pool);
        }
    }

    pub(super) fn pool_change_pending(&self, host: &str) -> bool {
        self.pool_resources.as_ref().is_some_and(|r| r.target.host == host && r.clearing)
    }

    fn open_pool_resources_at(&mut self, host: &str, pool: Option<String>) {
        let Some(h) = self.host(host).filter(|h| h.connection().is_connected()) else { return };
        let Some(project) = h.project_id().map(str::to_owned) else { return };
        if self.pool_resources.as_ref().is_some_and(|r| r.busy) {
            return;
        }
        // Only a person's choice opens this (a menu item, the sidebar, Home): say which pool, so a
        // sheet nobody remembers asking for can be traced.
        crate::diag::log("ui", format!("Pool resources opened for {host} (pool {pool:?})"));
        self.pool_resources = Some(Resources {
            target: Target { host: host.into(), generation: h.generation(), project: project.clone() },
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
        });
        self.read_pool_resources();
    }

    pub fn close_pool_resources(&mut self) {
        if let Some(r) = &mut self.pool_resources {
            if r.busy {
                return;
            }
            if r.confirm.take().is_some() {
                return;
            }
            if r.network.take().is_some() {
                r.error = None;
                r.notice = None;
                return;
            }
        }
        self.pool_resources = None;
    }

    pub fn pool_resources_current(&self) -> bool {
        self.pool_resources.as_ref().is_some_and(|r| self.pool_client(&r.target).is_some())
    }

    /// Every non-archived box on the chosen pool, stopped ones included: they still hold disk.
    ///
    /// The flat project listing supplies placement and readings. Boxes the event inventory knows
    /// but that listing left out are added from the inventory, so a box never drops off because
    /// one read missed it. A box with no reported pool belongs to the project's only pool; with
    /// several pools it can't be placed, and [`State::unplaced_resource_boxes`] counts it.
    pub fn resource_boxes(&self) -> Vec<&Sandbox> {
        let Some(r) = &self.pool_resources else { return Vec::new() };
        let Some(pool) = &r.pool else { return Vec::new() };
        let only_pool = r.snapshot.pools.len() == 1;
        let mut boxes: Vec<_> =
            self.resource_candidates().filter(|b| b.reported_pool().map_or(only_pool, |id| id == pool)).collect();
        boxes.sort_by(|a, b| {
            r.sort
                .reading(b)
                .unwrap_or(-1.0)
                .total_cmp(&r.sort.reading(a).unwrap_or(-1.0))
                .then_with(|| a.title().cmp(b.title()))
                .then_with(|| a.id.cmp(&b.id))
        });
        boxes
    }

    /// Non-archived boxes with no reported pool, when the project has several pools.
    pub fn unplaced_resource_boxes(&self) -> usize {
        let Some(r) = &self.pool_resources else { return 0 };
        if r.snapshot.pools.len() <= 1 {
            return 0;
        }
        self.resource_candidates().filter(|b| b.reported_pool().is_none()).count()
    }

    fn resource_candidates(&self) -> impl Iterator<Item = &Sandbox> {
        let r = self.pool_resources.as_ref();
        let listed: &[Sandbox] = r.map_or(&[], |r| &r.boxes);
        let inventory: &[Sandbox] = r.and_then(|r| self.host(&r.target.host)).map_or(&[], |h| h.boxes());
        let ids: HashSet<&str> = listed.iter().map(|b| b.id.as_str()).collect();
        listed.iter().chain(inventory.iter().filter(move |b| !ids.contains(b.id.as_str()))).filter(|b| !b.is_archived())
    }

    /// Feeds the open sheet a stored inventory and project listing, as the worker's read would.
    /// Scenes and tests use it to put a crowded pool on screen without a server.
    pub fn answer_pool_read(&mut self, pools: Value, boxes: Value) {
        let Some(target) = self.pool_resources.as_ref().map(|r| r.target.clone()) else { return };
        let snapshot = serde_json::from_value(json!({ "pools": pools, "defaultPoolId": "local" })).unwrap();
        let boxes = serde_json::from_value(boxes).unwrap();
        self.apply_pool_reply(target, Reply::Inventory(Ok((snapshot, boxes))));
    }

    pub fn choose_resource_pool(&mut self, id: String) {
        if let Some(r) = self.pool_resources.as_mut().filter(|r| !r.busy && r.network.is_none()) {
            r.pool = Some(id);
            r.selected.clear();
            r.notice = None;
        }
    }

    /// Selects or deselects a running box. Only running boxes can be stopped, so stopped ones
    /// aren't selectable.
    pub fn toggle_resource_box(&mut self, id: String) {
        let running = self.resource_boxes().iter().any(|b| b.id == id && b.is_running());
        if let Some(r) = &mut self.pool_resources
            && !r.selected.remove(&id)
            && running
        {
            r.selected.insert(id);
        }
    }

    pub fn read_pool_resources(&mut self) {
        self.run_pool_job(Job::Resources, None);
    }

    pub fn read_pool_network(&mut self) {
        self.run_pool_job(Job::Network, None);
    }

    pub fn change_pool_network(&mut self) {
        let Some(r) = &self.pool_resources else { return };
        let Some(n) = &r.network else { return };
        if !r.demo || !n.reviewed || n.original["outbound"].is_null() {
            return;
        }
        let Ok(proxy) = n.draft.payload() else { return };
        self.run_pool_job(Job::Proxy, Some(json!({"proxy": proxy, "expectedProxy": n.original["proxy"]})));
    }

    pub fn review_pool_action(&mut self, clear: bool) {
        let Some(r) = self.pool_resources.as_ref().filter(|r| r.demo && !r.busy) else { return };
        if !self.pool_resources_current() || r.pool.is_none() {
            return;
        }
        let running: Vec<_> = self
            .resource_boxes()
            .iter()
            .filter(|b| b.is_running() && (clear || r.selected.contains(&b.id)))
            .map(|b| b.id.clone())
            .collect();
        if clear || !running.is_empty() {
            self.pool_resources.as_mut().unwrap().confirm =
                Some(if clear { Confirm::Clear(running) } else { Confirm::Stop(running) });
        }
    }

    pub fn commit_pool_action(&mut self) {
        let Some(r) = self.pool_resources.as_ref().filter(|r| r.demo && !r.busy) else { return };
        let Some(confirmation) = r.confirm.clone() else { return };
        if !self.pool_resources_current() {
            return;
        }
        let (clear, reviewed) = match confirmation {
            Confirm::Clear(ids) => (true, ids),
            Confirm::Stop(ids) => (false, ids),
        };
        let current: HashSet<_> =
            self.resource_boxes().into_iter().filter(|b| b.is_running()).map(|b| b.id.clone()).collect();
        let targets: Vec<_> = reviewed.into_iter().filter(|id| current.contains(id)).collect();
        if clear && targets.len() != current.len() {
            let r = self.pool_resources.as_mut().unwrap();
            r.confirm = None;
            r.error = Some("Running boxes changed. Review cache cleanup again.".into());
            return;
        }
        self.pool_resources.as_mut().unwrap().confirm = None;
        if clear {
            self.run_pool_job(Job::ClearCache, None);
        } else if !targets.is_empty() {
            self.stop_resource_boxes(targets);
        }
    }

    fn stop_resource_boxes(&mut self, ids: Vec<String>) {
        let target = self.pool_resources.as_ref().unwrap().target.clone();
        let Some(client) = self.pool_client(&target).filter(|c| c.is_demo()) else { return };
        let r = self.pool_resources.as_mut().unwrap();
        r.busy = true;
        r.error = None;
        r.notice = None;
        self.jobs.spawn(move || {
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

    fn run_pool_job(&mut self, job: Job, payload: Option<Value>) {
        let Some(r) = self.pool_resources.as_ref().filter(|r| !r.busy) else { return };
        let target = r.target.clone();
        let Some(client) = self.pool_client(&target) else { return };
        if job.writes() && !client.is_demo() {
            return;
        }
        let pool = r.pool.clone();
        if job != Job::Resources && pool.is_none() {
            return;
        }
        let r = self.pool_resources.as_mut().unwrap();
        r.busy = true;
        r.clearing = job == Job::ClearCache;
        r.error = None;
        r.notice = None;
        self.jobs.spawn(move || {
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

    pub fn apply_pool_reply(&mut self, target: Target, reply: Reply) {
        let current = self.pool_client(&target).is_some();
        let Some(r) = self.pool_resources.as_mut().filter(|r| r.target == target) else { return };
        r.busy = false;
        r.clearing = false;
        if !current {
            r.error = Some("The computer reconnected. Reopen Pool resources to continue.".into());
            return;
        }
        let saved = matches!(reply, Reply::Saved(_));
        match reply {
            Reply::Inventory(Ok((snapshot, boxes))) => {
                if r.pool.as_ref().is_none_or(|id| !snapshot.pools.iter().any(|p| &p.id == id)) {
                    r.pool = snapshot
                        .pools
                        .iter()
                        .find(|p| Some(&p.id) == snapshot.default_pool_id.as_ref())
                        .or(snapshot.pools.first())
                        .map(|p| p.id.clone());
                    r.selected.clear();
                }
                if let Some(draft) = self.new_box.as_mut().filter(|d| d.host == target.host) {
                    draft.catalog.pools = snapshot.pools.clone();
                    draft.catalog.default_pool_id = snapshot.default_pool_id.clone();
                    draft.catalog.pool_error = None;
                }
                r.selected.retain(|id| boxes.iter().any(|b| &b.id == id && b.is_running()));
                r.boxes = boxes;
                r.snapshot = snapshot;
            }
            Reply::Stopped { count, error } => {
                self.refresh_host(&target.host);
                self.read_pool_resources();
                let r = self.pool_resources.as_mut().unwrap();
                r.notice = Some(format!("{count} boxes stopped."));
                r.error = error.map(|e| e.message);
            }
            Reply::Network(Ok(original)) | Reply::Saved(Ok(original)) => {
                r.network = Some(Network { draft: ProxyDraft::new(&original["proxy"]), original, reviewed: false });
                if saved {
                    r.notice = Some("Saved. Check the applied revision above. Restart the pool yourself if required; saving does not restart it.".into());
                }
            }
            Reply::Cache(Ok(stopped)) => {
                if let Some(pool) = &r.pool {
                    r.invalidated.insert(pool.clone(), epoch());
                }
                r.selected.clear();
                self.refresh_host(&target.host);
                self.read_pool_resources();
                self.pool_resources.as_mut().unwrap().notice =
                    Some(format!("Caches cleared. {} boxes stopped.", stopped.len()));
            }
            Reply::Saved(Err(_)) => {
                if let Some(n) = &mut r.network {
                    n.draft.http_auth = Default::default();
                    n.draft.https_auth = Default::default();
                    n.reviewed = false;
                }
                r.error = Some("The network update could not be confirmed. Reload before trying again.".into());
            }
            Reply::Inventory(Err(e)) | Reply::Network(Err(e)) | Reply::Cache(Err(e)) => {
                r.error = Some(e.message);
            }
        }
    }
}

/// A busy pool for scenes and tests: the pool and ten non-archived boxes on it, in the shape of
/// a real project. Running and stopped boxes, leads and children, three harness families, and
/// boxes whose resources were never reported.
pub fn crowded_pool() -> (Value, Value) {
    let gib = crate::resources::GIB;
    let usage = |disk: f64| json!({"cpu": {"vcpus": 0.4}, "memory": {"currentBytes": gib}, "storage": {"totalBytes": disk * gib}});
    let boxed = |id: &str, name: &str, family: &str, parent: Option<&str>, state: &str, disk: Option<f64>| {
        let mut runtime = json!({"state": "ready", "runtimeState": state});
        if let Some(disk) = disk {
            runtime["resources"] = usage(disk);
        }
        json!({"id": id, "displayName": name, "poolId": "pool_bzrtb3x2b6f5fz10", "platform": "linux/arm64",
            "parentSandboxId": parent, "config": {"name": family}, "runtime": runtime})
    };
    let pools = json!([{"id": "pool_bzrtb3x2b6f5fz10", "name": "Default", "platform": "linux/arm64"}]);
    let boxes = json!([
        boxed("onboarding", "Discobox onboarding wireframes", "claude", Some("lead"), "running", Some(11.9)),
        boxed("foundation", "PsychoScript UI foundation", "codex", Some("lead"), "stopped", Some(10.6)),
        boxed("lead", "Discobox-ui Rune framework migration", "claude", None, "running", Some(10.4)),
        boxed("new-box", "TSX port: New box sheet", "claude", Some("lead"), "running", Some(6.2)),
        boxed("manager", "obot-platform manager", "discobox", None, "running", Some(4.1)),
        boxed("keycloak", "Set up Obot with Keycloak", "codex", None, "stopped", Some(3.3)),
        boxed("mcp", "Check optional component MCP servers", "discobox", None, "stopped", Some(2.0)),
        boxed("roadmap", "Obot roadmap ideas", "codex", None, "stopped", None),
        boxed("llms", "Obot llms.txt draft", "discobox", Some("discoverability"), "stopped", None),
        boxed("discoverability", "Improve obot.ai AI discoverability", "claude", None, "stopped", Some(0.5)),
    ]);
    (pools, boxes)
}

/// [`crowded_pool`] on a pool that reports three warnings and a storage walk, in a project with
/// a second pool and one box that reported no pool: the tallest the sheet's header gets short of
/// an error.
pub fn crowded_pool_with_warnings() -> (Value, Value) {
    let gib = crate::resources::GIB;
    let reported = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()).to_rfc3339();
    let (mut pools, mut boxes) = crowded_pool();
    pools[0]["resources"] = json!({"reportedAt": reported,
        "total": {"cpuVcpus": 8, "capacityVcpus": 8, "memoryBytes": 15.0 * gib, "capacityBytes": 16.0 * gib},
        "memory": {"availableBytes": 0.1 * gib, "capacityBytes": 16.0 * gib},
        "storage": {"filesystem": {"totalBytes": 100.0 * gib, "freeBytes": gib},
            "walk": {"cacheBytes": 9.0 * gib, "dataBytes": 57.4 * gib, "buildBytes": 3.0 * gib, "observedAt": reported}}});
    pools.as_array_mut().unwrap().push(json!({"id": "other", "name": "Experiments"}));
    boxes.as_array_mut().unwrap().push(json!({"id": "stray", "displayName": "No pool reported",
        "runtime": {"state": "ready", "runtimeState": "stopped"}}));
    (pools, boxes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;
    use crate::resources::GIB;

    fn sheet() -> State {
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        s.jobs.set_inline(true);
        s.connect_all();
        for _ in 0..4 {
            s.tick(0.0);
        }
        s.open_pool_resources("demo");
        s.tick(0.0);
        s
    }

    fn ids(s: &State) -> Vec<&str> {
        s.resource_boxes().into_iter().map(|b| b.id.as_str()).collect()
    }

    /// Answers the open sheet's inventory read with `pools` and the flat listing `boxes`.
    fn read(s: &mut State, pools: Value, boxes: Value) {
        s.answer_pool_read(pools, boxes);
    }

    fn stopped(id: &str, pool: Value, disk: f64) -> Value {
        json!({
            "id": id, "displayName": id, "poolId": pool,
            "runtime": {"state": "ready", "runtimeState": "stopped",
                "resources": {"cpu": {"vcpus": 0.4}, "memory": {"currentBytes": GIB}, "storage": {"totalBytes": disk}}},
        })
    }

    #[test]
    fn a_stopped_box_with_disk_usage_is_listed_with_idle_cpu_and_memory() {
        let s = sheet();
        let boxes = s.resource_boxes();
        let b = boxes.iter().find(|b| b.id == "demo-api").expect("the stopped box is listed");
        assert!(!b.is_running());
        assert_eq!(Sort::Disk.shown(b), "5.0 GiB");
        assert_eq!(Sort::Cpu.shown(b), "Idle");
        assert_eq!(Sort::Memory.shown(b), "Idle");
        // Sorting by disk ranks it by its disk like any running box.
        assert_eq!(ids(&s), ["demo-api", "demo-ui"]);
    }

    #[test]
    fn every_stopped_box_on_the_pool_is_listed() {
        let mut s = sheet();
        let local = json!([{"id": "local", "name": "Development"}]);
        let running = json!({"id": "run", "displayName": "run", "poolId": "local",
            "runtime": {"state": "ready", "runtimeState": "running"}});
        let archived = json!({"id": "gone", "poolId": "local", "runtime": {"state": "archived"}});
        read(
            &mut s,
            local,
            json!([
                running,
                stopped("a", json!("local"), 3.0 * GIB),
                stopped("b", json!(""), 2.0 * GIB),
                stopped("c", Value::Null, GIB),
                archived
            ]),
        );
        // One pool: a box whose listing row carries no pool can only be on it. The demo's
        // inventory rows, which this listing left out, are listed as well.
        let mut listed = ids(&s);
        listed.sort_unstable();
        assert_eq!(listed, ["a", "b", "c", "demo-api", "demo-ui", "run"]);
        assert_eq!(s.unplaced_resource_boxes(), 0);
    }

    #[test]
    fn with_several_pools_an_unplaced_box_is_counted_not_guessed() {
        let mut s = sheet();
        let pools = json!([{"id": "local", "name": "Development"}, {"id": "remote", "name": "Experiments"}]);
        read(
            &mut s,
            pools,
            json!([
                stopped("a", json!("local"), GIB),
                stopped("b", json!("remote"), GIB),
                stopped("c", json!(""), GIB)
            ]),
        );
        let local = ids(&s);
        assert!(local.contains(&"a") && local.contains(&"demo-api") && !local.contains(&"b") && !local.contains(&"c"));
        assert_eq!(s.unplaced_resource_boxes(), 1);
    }

    #[test]
    fn only_running_boxes_can_be_selected_and_stopped() {
        let mut s = sheet();
        s.toggle_resource_box("demo-api".into());
        assert!(s.pool_resources.as_ref().unwrap().selected.is_empty());
        s.review_pool_action(false);
        assert!(s.pool_resources.as_ref().unwrap().confirm.is_none());
        s.toggle_resource_box("demo-ui".into());
        s.review_pool_action(false);
        assert!(matches!(&s.pool_resources.as_ref().unwrap().confirm, Some(Confirm::Stop(ids)) if ids == &["demo-ui"]));
        s.pool_resources.as_mut().unwrap().confirm = None;
        // Clearing caches stops only the running boxes.
        s.review_pool_action(true);
        assert!(
            matches!(&s.pool_resources.as_ref().unwrap().confirm, Some(Confirm::Clear(ids)) if ids == &["demo-ui"])
        );
    }

    #[test]
    fn every_box_of_a_crowded_pool_is_listed_with_its_lead() {
        let mut s = sheet();
        let (pools, boxes) = crowded_pool();
        read(&mut s, pools, boxes);
        let mut listed = ids(&s);
        // The demo's own inventory rows are on another pool; only the ten are listed.
        listed.retain(|id| !id.starts_with("demo"));
        assert_eq!(listed.len(), 10, "{listed:?}");
        // Sorted by disk: the unreported boxes come last, by title.
        assert_eq!(&listed[..3], ["onboarding", "foundation", "lead"]);
        let r = s.pool_resources.as_ref().unwrap();
        let child = s.resource_boxes().into_iter().find(|b| b.id == "llms").unwrap();
        assert_eq!(r.lead_title(child), Some("Improve obot.ai AI discoverability"));
    }
}
