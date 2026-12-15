//! Read provider quota information only from recorded audit responses.

use super::{ApiClient, ClientError, Operation, Request, Result, valid_id};
use crate::features::usage::{Page, Record};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use url::Url;

const DEADLINE: Duration = Duration::from_secs(6);
const HOSTS: [&str; 2] = ["chatgpt.com", "api.anthropic.com"];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Exchange {
    id: String,
    pool_id: String,
    sandbox_id: Option<String>,
    created_at: String,
    url: String,
    status: u16,
    response_body_recorded: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuditPage {
    exchanges: Vec<Exchange>,
    #[serde(default)]
    unavailable_pools: Vec<Value>,
}

fn exchange_id(id: &str) -> Option<u64> {
    id.strip_prefix("http_")?.parse::<u64>().ok().filter(|id| *id > 0 && *id <= i64::MAX as u64)
}

fn provider(address: &str) -> Option<&'static str> {
    let url = Url::parse(address).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    match (url.host_str()?, url.path()) {
        ("chatgpt.com", "/backend-api/wham/usage") => Some("codex"),
        ("api.anthropic.com", "/api/oauth/usage") => Some("claude"),
        ("api.anthropic.com", "/v1/messages") => Some("claude-headers"),
        _ => None,
    }
}

impl ApiClient {
    pub(super) async fn quota(&self, req: &Request) -> Result<Vec<u8>> {
        let project = valid_id(req.project_id.as_deref(), "project")?;
        let pool = valid_id(req.pool_id.as_deref(), "pool")?;
        let base = format!("/projects/{project}");
        if req.operation == Operation::Usage {
            let input = req.payload.as_ref().ok_or_else(|| ClientError::new("Missing usage page"))?;
            let host = input["host"]
                .as_str()
                .filter(|h| HOSTS.contains(h))
                .ok_or_else(|| ClientError::new("Invalid usage host"))?;
            let limit = input["limit"]
                .as_u64()
                .filter(|n| (1..=100).contains(n))
                .ok_or_else(|| ClientError::new("Invalid usage page size"))?;
            let after = input["after"].as_str().filter(|s| !s.is_empty());
            let query = {
                let mut query = url::form_urlencoded::Serializer::new(String::new());
                query
                    .append_pair("poolId", &pool)
                    .append_pair("host", host)
                    .append_pair("order", if after.is_some() { "asc" } else { "desc" })
                    .append_pair("limit", &limit.to_string());
                if let Some(after) = after {
                    if exchange_id(after).is_none() {
                        return Err(ClientError::new("Invalid usage cursor"));
                    }
                    query.append_pair("after", &format!("{pool}:{after}"));
                }
                query.finish()
            };
            let result = self.transport.request("GET", &format!("{base}/audit/http?{query}"), None, DEADLINE).await?;
            if result.status != 200 {
                return Err(ClientError::new(format!("Pool audit answered HTTP {}", result.status)));
            }
            let page: AuditPage = serde_json::from_slice(&result.body).map_err(|e| ClientError::new(e.to_string()))?;
            if !page.unavailable_pools.is_empty() || page.exchanges.len() > limit as usize {
                return Err(ClientError::new("Pool audit unavailable."));
            }
            let full = page.exchanges.len() == limit as usize;
            let mut through = after.and_then(exchange_id).unwrap_or(0);
            let mut records = Vec::new();
            for row in page.exchanges {
                let id = exchange_id(&row.id).ok_or_else(|| ClientError::new("Unusable audit cursor"))?;
                if row.pool_id != pool || after.is_some() && id <= through {
                    return Err(ClientError::new("Unusable audit cursor or pool"));
                }
                through = through.max(id);
                let Some(provider) = provider(&row.url).filter(|provider| {
                    row.status == 200
                        && (host == "chatgpt.com") == (*provider == "codex")
                        && (*provider == "claude-headers" || row.response_body_recorded != Some(false))
                }) else {
                    continue;
                };
                let Some(sandbox_id) = row.sandbox_id else { continue };
                records.push(Record {
                    pool_id: pool.clone(),
                    sandbox_id,
                    id: row.id,
                    created_at: row.created_at,
                    provider: provider.into(),
                });
            }
            let through = if through == 0 { String::new() } else { format!("http_{through}") };
            return serialize(&Page { records, through, full });
        }
        let sandbox = valid_id(req.sandbox_id.as_deref(), "box")?;
        let record = req
            .record_id
            .as_deref()
            .filter(|id| exchange_id(id).is_some())
            .ok_or_else(|| ClientError::new("Invalid audit exchange"))?;
        let canonical = format!("{base}/pools/{pool}/audit/http/{record}");
        let query = format!("?sandboxId={sandbox}");
        let detail = self.transport.request("GET", &format!("{canonical}{query}"), None, DEADLINE).await?;
        let detail: Value = if detail.status == 200 {
            serde_json::from_slice(&detail.body).map_err(|e| ClientError::new(e.to_string()))?
        } else {
            return Err(ClientError::new("The quota recording is no longer available."));
        };
        let kind =
            detail["url"].as_str().and_then(provider).ok_or_else(|| ClientError::new("Not a quota recording"))?;
        if req.operation == Operation::UsageHeaders {
            if kind != "claude-headers" {
                return Err(ClientError::new("Not an Anthropic message recording"));
            }
            let headers: serde_json::Map<_, _> = detail["responseHeaders"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(key, value)| {
                    let key = key.to_ascii_lowercase();
                    matches!(
                        key.as_str(),
                        "anthropic-ratelimit-unified-5h-utilization"
                            | "anthropic-ratelimit-unified-7d-utilization"
                            | "anthropic-ratelimit-unified-5h-reset"
                            | "anthropic-ratelimit-unified-7d-reset"
                    )
                    .then(|| (key, value.clone()))
                })
                .collect();
            return serialize(&json!({"headers":headers}));
        }
        if kind == "claude-headers" || req.name.as_deref() != Some(kind) {
            return Err(ClientError::new("Not a recorded quota response"));
        }
        let endpoint = format!("{canonical}/response-body{query}");
        let body = self.transport.quota_recording(&endpoint).await?;
        serialize(&json!({"text":body.map(|body| String::from_utf8_lossy(&body).into_owned()),"truncated":false}))
    }
}

fn serialize(value: &impl serde::Serialize) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|e| ClientError::new(e.to_string()))
}
