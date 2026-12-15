//! The usage shelf reads previously recorded quota data by computer and harness.

use crate::app::{Msg, Presence, State};
use crate::client::{Operation, Request, Result, SharedClient, decode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub pool_id: String,
    pub sandbox_id: String,
    pub created_at: String,
    pub provider: String,
}

#[derive(Deserialize, Serialize)]
pub struct Page {
    pub records: Vec<Record>,
    pub through: String,
    pub full: bool,
}

#[derive(Clone, Deserialize)]
struct Harness {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    #[serde(default)]
    harness_configs: Vec<Harness>,
}

#[derive(Clone)]
pub struct Window {
    pub title: String,
    pub used: f64,
    pub reset: Option<i64>,
}

#[derive(Clone)]
pub struct Reading {
    pub name: String,
    pub timestamp: i64,
    pub windows: Vec<Window>,
    sequence: (String, u64),
}

#[derive(Clone, Default)]
struct Cursor {
    after: String,
    retry_at: f64,
}

/// How long a refused usage read waits before asking again.
const REFUSED_SECONDS: f64 = 300.0;

#[derive(Clone, Default)]
pub struct Snapshot {
    pub readings: BTreeMap<String, Reading>,
    pub notices: Vec<String>,
    pub names: Vec<String>,
    scopes: BTreeMap<(String, String), Cursor>,
    next_scope: usize,
    pending: Vec<(Record, f64)>,
}

pub struct Reply {
    host: String,
    generation: u64,
    result: Result<Snapshot>,
}

pub struct Computer {
    pub name: String,
    pub reading: bool,
    pub snapshot: Snapshot,
    pub error: Option<String>,
    generation: u64,
    next: f64,
}

#[derive(Default)]
pub struct Usage {
    pub computers: BTreeMap<String, Computer>,
    pub show_details: bool,
    pub show_about: bool,
    pub resize_origin: Option<f64>,
}

impl Usage {
    pub fn next_wake(&self) -> Option<f64> {
        self.computers.values().filter(|h| !h.reading && h.next.is_finite()).map(|h| h.next).reduce(f64::min)
    }
}

impl State {
    pub fn toggle_usage(&mut self) {
        self.prefs.harness_usage_expanded = !self.prefs.harness_usage_expanded;
        self.prefs_changed();
        if self.prefs.harness_usage_expanded {
            self.refresh_usage();
        }
    }

    pub fn refresh_usage(&mut self) {
        for computer in self.usage.computers.values_mut() {
            computer.next = self.now;
        }
        self.tick_usage(self.now, true);
    }

    fn usage_interval(&self) -> Option<f64> {
        let policy = self.prefs.discobox_refresh_policy;
        // The new shell's pill bar and panel show the reading on every box, so it is read always.
        if !self.managers_shell()
            && !self.usage.show_details
            && (!self.prefs.harness_usage_expanded || !self.prefs.sidebar_visible)
            || policy.manual
            || policy.pause_usage
        {
            return None;
        }
        match self.window.presence() {
            Presence::Focused => Some(20.0),
            Presence::Visible => Some(60.0),
            Presence::Hidden => None,
        }
    }

    pub fn usage_wake(&self) -> Option<f64> {
        self.usage_interval()?;
        self.usage.next_wake()
    }

    pub fn tick_usage(&mut self, now: f64, manual: bool) -> bool {
        let prior = self.usage.computers.len();
        self.usage.computers.retain(|id, state| {
            self.hosts
                .iter()
                .any(|host| host.id == *id && host.connection.is_connected() && state.generation == host.generation)
        });
        let mut changed = prior != self.usage.computers.len();
        if self.usage_interval().is_none() && !manual {
            return changed;
        }
        for host in self.hosts.iter().filter(|h| h.connection.is_connected() && h.loaded) {
            let Some(project) = host.project_id.clone() else { continue };
            let state = self.usage.computers.entry(host.id.clone()).or_insert_with(|| Computer {
                name: host.name.clone(),
                reading: false,
                snapshot: Snapshot::default(),
                generation: host.generation,
                next: now,
                error: None,
            });
            state.name.clone_from(&host.name);
            if state.reading || state.next > now {
                continue;
            }
            let boxes: BTreeMap<_, _> = host
                .boxes
                .iter()
                .filter_map(|b| Some((b.id.clone(), (b.config.harness_config_id.clone()?, b.pool_id.clone()))))
                .collect();
            state.reading = true;
            changed = true;
            let (client, host_id, generation) = (host.client.clone(), host.id.clone(), host.generation);
            let snapshot = state.snapshot.clone();
            self.jobs.spawn(move || {
                let result = collect(&client, &project, &boxes, snapshot, now);
                Msg::Usage(Reply { host: host_id, generation, result })
            });
        }
        changed
    }

    pub fn apply_usage(&mut self, reply: Reply, now: f64) {
        let interval = self.usage_interval().unwrap_or(20.0);
        let Some(computer) = self.usage.computers.get_mut(&reply.host).filter(|c| c.generation == reply.generation)
        else {
            return;
        };
        computer.reading = false;
        computer.next = now + interval;
        match reply.result {
            Ok(snapshot) => {
                computer.snapshot = snapshot;
                computer.error = None;
            }
            Err(error) => {
                // A sign-in that is refused isn't let in a few seconds later: ask again in five minutes.
                if matches!(error.http_status, Some(401 | 403)) {
                    computer.next = now + REFUSED_SECONDS;
                }
                computer.error = Some(format!("Usage unavailable: {}", error.message));
            }
        }
    }
}

fn collect(
    client: &SharedClient,
    project: &str,
    boxes: &BTreeMap<String, (String, Option<String>)>,
    mut state: Snapshot,
    now: f64,
) -> Result<Snapshot> {
    let catalog: Catalog = read(client, Request::new(Operation::Harnesses).project(project))?;
    let names: BTreeMap<_, _> = catalog.harness_configs.into_iter().map(|h| (h.id, h.name)).collect();
    state.readings.retain(|id, _| names.contains_key(id));
    state.names = names.values().cloned().collect();
    state.names.sort();
    let pools: BTreeSet<_> = boxes.values().filter_map(|(_, pool)| pool.as_ref()).collect();
    let scopes: Vec<_> = pools
        .into_iter()
        .flat_map(|pool| ["chatgpt.com", "api.anthropic.com"].map(|host| (pool.clone(), host.to_string())))
        .collect();
    state.scopes.retain(|scope, _| scopes.contains(scope));
    let mut notices = BTreeSet::new();
    if boxes.values().any(|(_, pool)| pool.is_none()) {
        notices.insert("Some boxes have no reported pool for usage.".to_string());
    }
    let mut pages = 0;
    for _ in &scopes {
        if pages == 4 || state.pending.len() >= 64 {
            break;
        }
        let scope = &scopes[state.next_scope % scopes.len()];
        state.next_scope = (state.next_scope + 1) % scopes.len();
        let cursor = state.scopes.entry(scope.clone()).or_default();
        if cursor.retry_at > now {
            continue;
        }
        let (pool, host) = scope;
        let limit = 64 - state.pending.len();
        let mut request = Request::new(Operation::Usage).project(project);
        request.pool_id = Some(pool.clone());
        request.payload = Some(json!({"host":host,"after":cursor.after,"limit":limit}));
        pages += 1;
        match read::<Page>(client, request) {
            Ok(page) if page.records.len() <= limit && page.records.iter().all(|record| &record.pool_id == pool) => {
                cursor.after = page.through;
                cursor.retry_at = 0.0;
                state
                    .pending
                    .extend(page.records.into_iter().filter(|r| boxes.contains_key(&r.sandbox_id)).map(|r| (r, now)));
                if page.full {
                    notices.insert(format!("Catching up on usage for {pool}."));
                }
            }
            _ => {
                cursor.retry_at = now + 60.0;
                notices.insert(format!("Usage unavailable for {host} on {pool}."));
            }
        }
    }
    state
        .pending
        .sort_by_cached_key(|(r, _)| std::cmp::Reverse((timestamp(&r.created_at).unwrap_or_default(), sequence(r))));
    let mut reads = 0;
    let mut remaining = Vec::new();
    for (record, retry) in state.pending.drain(..) {
        let Some((harness, _)) = boxes.get(&record.sandbox_id) else { continue };
        let (Some(at), Some(name)) = (timestamp(&record.created_at), names.get(harness)) else { continue };
        let order = sequence(&record);
        if state.readings.get(harness).is_some_and(|last| (last.timestamp, &last.sequence) >= (at, &order)) {
            continue;
        }
        if reads >= 4 || retry > now {
            remaining.push((record, retry));
            continue;
        }
        reads += 1;
        match recording(client, project, &record) {
            Ok(windows) if !windows.is_empty() => {
                state
                    .readings
                    .insert(harness.clone(), Reading { name: name.clone(), timestamp: at, sequence: order, windows });
            }
            Ok(_) => {
                notices.insert("An observed quota recording had no usable windows.".into());
            }
            Err(error) if matches!(error.http_status, Some(404 | 410)) => {
                notices.insert("A quota recording is no longer available.".into());
            }
            Err(_) => {
                remaining.push((record, now + 60.0));
                notices.insert("A quota recording could not be read.".into());
            }
        }
    }
    if !remaining.is_empty() {
        notices.insert("Catching up on usage recordings.".into());
    }
    state.pending = remaining;
    state.notices = notices.into_iter().collect();
    Ok(state)
}

fn sequence(record: &Record) -> (String, u64) {
    (record.pool_id.clone(), record.id.strip_prefix("http_").and_then(|id| id.parse().ok()).unwrap_or_default())
}

fn read<T: serde::de::DeserializeOwned>(client: &SharedClient, request: Request) -> Result<T> {
    client.perform(&request).and_then(|data| decode(request.operation, &data))
}

fn recording(client: &SharedClient, project: &str, record: &Record) -> Result<Vec<Window>> {
    let headers = record.provider == "claude-headers";
    let op = if headers { Operation::UsageHeaders } else { Operation::AuditBody };
    let mut request = Request::new(op).project(project).sandbox(&record.sandbox_id).named(&record.provider);
    request.kind = Some("quota".into());
    request.pool_id = Some(record.pool_id.clone());
    request.record_id = Some(record.id.clone());
    let data: Value = read(client, request)?;
    if headers {
        return Ok(parse_headers(&data["headers"]));
    }
    if data["truncated"] == true || data["recordingTruncatedFrom"].as_str().is_some_and(|s| !s.is_empty()) {
        return Ok(Vec::new());
    }
    Ok(data["text"]
        .as_str()
        .and_then(|text| serde_json::from_str(text).ok())
        .map_or_else(Vec::new, |parsed| parse_windows(&parsed, &record.provider)))
}

fn timestamp(value: &str) -> Option<i64> {
    time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339)
        .ok()
        .map(time::OffsetDateTime::unix_timestamp)
}

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn parse_windows(root: &Value, provider: &str) -> Vec<Window> {
    let keys = match provider {
        "codex" => vec![("primary_window", "Primary window"), ("secondary_window", "Secondary window")],
        "claude" => vec![
            ("five_hour", "5-hour window"),
            ("seven_day", "Weekly"),
            ("seven_day_sonnet", "Weekly · Sonnet"),
            ("seven_day_opus", "Weekly · Opus"),
        ],
        _ => return Vec::new(),
    };
    keys.into_iter()
        .filter_map(|(key, label)| {
            let window = if provider == "codex" { &root["rate_limit"][key] } else { &root[key] };
            let used = window[if provider == "codex" { "used_percent" } else { "utilization" }]
                .as_f64()
                .filter(|p| (0.0..=100.0).contains(p))?;
            let title = match window["limit_window_seconds"].as_u64() {
                Some(604800) => "Weekly".into(),
                Some(18000) => "5-hour window".into(),
                Some(n @ 1..=31_536_000) => format!("{}-hour window", n / 3600),
                _ => label.into(),
            };
            let reset = window["reset_at"].as_i64().or_else(|| window["resets_at"].as_str().and_then(timestamp));
            Some(Window { title, used, reset })
        })
        .collect()
}

fn parse_headers(headers: &Value) -> Vec<Window> {
    let headers: BTreeMap<_, _> =
        headers.as_object().into_iter().flatten().map(|(key, value)| (key.to_ascii_lowercase(), value)).collect();
    [("5h", "5-hour window"), ("7d", "Weekly")]
        .into_iter()
        .filter_map(|(key, title)| {
            let get = |field| headers.get(&format!("anthropic-ratelimit-unified-{key}-{field}"))?.get(0)?.as_str();
            let used = get("utilization")?.parse::<f64>().ok().filter(|p| (0.0..=1.0).contains(p))? * 100.0;
            let reset = get("reset").and_then(|v| v.parse::<i64>().ok());
            Some(Window { title: title.into(), used, reset })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_decoders_reject_booleans_and_out_of_range_values() {
        assert!(parse_windows(&json!({"five_hour":{"utilization":true}}), "claude").is_empty());
        assert!(parse_windows(&json!({"five_hour":{"utilization":101}}), "claude").is_empty());
        assert_eq!(parse_headers(&json!({"Anthropic-Ratelimit-Unified-5h-Utilization":["0.7"]}))[0].used, 70.0);
        assert!(parse_headers(&json!({"anthropic-ratelimit-unified-5h-utilization":["1.1"]})).is_empty());
    }

    #[test]
    fn demo_usage_stays_attached_to_the_recording_harness() {
        let mut state = State::new(vec![crate::hosts::demo()], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..6 {
            state.tick(0.0);
        }
        let c = &state.usage.computers["demo"];
        let reading = &c.snapshot.readings["demo-harness"];
        assert_eq!(reading.windows.iter().map(|w| w.used).collect::<Vec<_>>(), vec![38.0, 62.0]);
    }
}
