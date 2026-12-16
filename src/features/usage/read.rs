//! The usage shelf reads previously recorded quota data by computer and harness.

use crate::api::Api;
use crate::client::{ClientError, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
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

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub(crate) title: String,
    pub(crate) used: f64,
    pub(crate) reset: Option<i64>,
}

#[derive(Clone)]
pub struct Reading {
    pub(crate) timestamp: i64,
    pub(crate) windows: Vec<Window>,
    sequence: (String, u64),
}

impl Reading {
    /// A reading taken at `timestamp`, outside any read's sequence (tests and snap scenes).
    pub(super) fn of(timestamp: i64, windows: Vec<Window>) -> Self {
        Reading { timestamp, windows, sequence: (String::new(), 0) }
    }
}

#[derive(Clone, Default)]
pub(super) struct Cursor {
    after: String,
    retry_at: f64,
}

/// How long a refused usage read waits before asking again.
pub(super) const REFUSED_SECONDS: f64 = 300.0;

#[derive(Clone, Default)]
pub struct Snapshot {
    pub(crate) readings: BTreeMap<String, Reading>,
    pub(crate) notices: Vec<String>,
    names: Vec<String>,
    scopes: BTreeMap<(String, String), Cursor>,
    next_scope: usize,
    pending: Vec<(Record, f64)>,
}

pub(super) fn collect(
    api: &Api,
    boxes: &BTreeMap<String, (String, Option<String>)>,
    mut state: Snapshot,
    now: f64,
) -> Result<Snapshot> {
    let harnesses = api.harnesses::<Harness>().map_err(ClientError::from)?;
    let names: BTreeMap<_, _> = harnesses.into_iter().map(|h| (h.id, h.name)).collect();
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
        notices.insert("Some tasks have no reported pool for usage.".to_string());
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
        pages += 1;
        match api.usage_page::<Page>(pool, host, &cursor.after, limit) {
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
        let Some(at) = timestamp(&record.created_at).filter(|_| names.contains_key(harness)) else { continue };
        let order = sequence(&record);
        if state.readings.get(harness).is_some_and(|last| (last.timestamp, &last.sequence) >= (at, &order)) {
            continue;
        }
        if reads >= 4 || retry > now {
            remaining.push((record, retry));
            continue;
        }
        reads += 1;
        match recording(api, &record) {
            Ok(windows) if !windows.is_empty() => {
                state.readings.insert(harness.clone(), Reading { timestamp: at, sequence: order, windows });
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

fn recording(api: &Api, record: &Record) -> Result<Vec<Window>> {
    let headers = record.provider == "claude-headers";
    let data = api
        .quota_recording(&record.sandbox_id, &record.provider, &record.pool_id, &record.id, headers)
        .map_err(ClientError::from)?;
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
    use serde_json::json;

    #[test]
    fn usage_decoders_reject_booleans_and_out_of_range_values() {
        assert!(parse_windows(&json!({"five_hour":{"utilization":true}}), "claude").is_empty());
        assert!(parse_windows(&json!({"five_hour":{"utilization":101}}), "claude").is_empty());
        assert_eq!(parse_headers(&json!({"Anthropic-Ratelimit-Unified-5h-Utilization":["0.7"]}))[0].used, 70.0);
        assert!(parse_headers(&json!({"anthropic-ratelimit-unified-5h-utilization":["1.1"]})).is_empty());
    }
}
