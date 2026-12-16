//! The offline demo's the pool, usage, audit and what only a connected computer does.

use super::{DemoClient, Inner, box_usage, ok};
use crate::client::{ClientError, Operation, Request, Result};
use crate::resources::GIB;
use serde_json::{Value, json};

impl DemoClient {
    pub(super) fn pool(inner: &mut Inner, request: &Request) -> Result<Vec<u8>> {
        match request.operation {
            Operation::ServerPeer => ok(json!({})),
            Operation::PoolConfiguration | Operation::UpdatePoolProxy => {
                let pool = request.pool_id.as_deref().unwrap_or_default();
                let current = inner.pool_proxies.entry(pool.into()).or_insert(Value::Null);
                if request.operation == Operation::UpdatePoolProxy {
                    let body = request.payload.as_ref().ok_or_else(|| ClientError::new("Missing pool settings"))?;
                    if current != &body["expectedProxy"] {
                        return Err(ClientError::new("The pool changed. Reload before saving."));
                    }
                    let mut proxy = body["proxy"].clone();
                    if let Some(fields) = proxy.as_object_mut() {
                        fields.remove("clearHttpCredentials");
                        fields.remove("clearHttpsCredentials");
                        for key in ["http", "https"] {
                            if let Some(mut url) =
                                fields.get(key).and_then(Value::as_str).and_then(|v| url::Url::parse(v).ok())
                            {
                                let _ = url.set_password(None);
                                let _ = url.set_username("");
                                fields.insert(key.into(), json!(url.as_str()));
                            }
                        }
                    }
                    *current = proxy;
                }
                let changed = !current.is_null();
                ok(json!({"id":pool,"proxy":current,"outbound":{
                    "mode":"direct","source":if changed {"override"} else {"defaults"},
                    "desiredRevision":if changed {"demo-2"} else {"demo-1"},
                    "appliedRevision":"demo-1","restartRequired":changed
                }}))
            }
            Operation::PoolResources => {
                let gib = GIB;
                let reported = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()).to_rfc3339();
                let cache = if inner.cleared_pools.contains("local") { 0.0 } else { 4.0 * gib };
                let build = if inner.cleared_pools.contains("local") { 0.0 } else { 12.0 * gib };
                let (mut cpu, mut memory) = (0.2, gib);
                for b in Self::all_boxes(inner)
                    .iter()
                    .filter(|b| b["poolId"] == "local" && b["runtime"]["runtimeState"] == "running")
                {
                    let (box_cpu, box_memory, _) = box_usage(b);
                    cpu += box_cpu;
                    memory += box_memory;
                }
                ok(json!({"defaultPoolId":"local","pools":[
                    {"id":"local","name":"Development","platform":"linux/arm64","ready":true,"schedulable":true,"resources":{"reportedAt":reported,
                        "cpu":{"vcpus":0.2,"capacityVcpus":8},
                        "memory":{"currentBytes":gib,"capacityBytes":16.0*gib,"availableBytes":10.0*gib},
                        "total":{"cpuVcpus":cpu,"capacityVcpus":8,"memoryBytes":memory,"capacityBytes":16.0*gib},
                        "storage":{"filesystem":{"totalBytes":100.0*gib,"usedBytes":40.0*gib,"freeBytes":55.0*gib},"walk":{"cacheBytes":cache,"dataBytes":24.0*gib,"buildBytes":build,"observedAt":reported}}}},
                    {"id":"remote","name":"Experiments","platform":"linux/arm64","ready":false,"schedulable":false}]}))
            }
            Operation::ClearPoolCache => {
                if let Some(pool) = &request.pool_id {
                    inner.cleared_pools.insert(pool.clone());
                }
                let mut stopped = Vec::new();
                for mut b in Self::all_boxes(inner) {
                    if b["poolId"].as_str() != request.pool_id.as_deref() || b["runtime"]["runtimeState"] != "running" {
                        continue;
                    }
                    let id = b["id"].as_str().unwrap_or_default().to_string();
                    b["runtime"] = json!({"state":"ready","runtimeState":"stopped"});
                    inner.overrides.insert(id.clone(), b);
                    stopped.push(id);
                }
                ok(json!({"stoppedSandboxIds":stopped}))
            }
            Operation::UsageHeaders => ok(json!({"headers":{}})),
            Operation::Usage => {
                let query = request.payload.as_ref().unwrap_or(&Value::Null);
                let local = query["after"] == "" && request.pool_id.as_deref() == Some("local");
                // Two harnesses report: a ChatGPT sign-in (Demo agent) and a Claude one (Review
                // agent, close to its 5-hour limit), a few minutes old.
                let recent = |minutes: i64| {
                    (chrono::Utc::now() - chrono::Duration::minutes(minutes))
                        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
                };
                let rows = if local && query["host"] == "chatgpt.com" {
                    vec![
                        json!({"id":"http_1","poolId":"local","sandboxId":"demo-ui","createdAt":recent(3),"provider":"codex"}),
                    ]
                } else if local && query["host"] == "api.anthropic.com" {
                    vec![
                        json!({"id":"http_3","poolId":"local","sandboxId":"demo-worker-reviews","createdAt":recent(5),"provider":"claude"}),
                    ]
                } else {
                    Vec::new()
                };
                ok(json!({"records":rows,"through":"http_3","full":false}))
            }
            Operation::Audit => ok(json!({"records":[
                {"id":"demo-hook","source":"Hooks","order":1,"time":"2026-10-26T14:00:00Z","summary":"Agent started a task","detail":"{\"event\": \"task.started\"}"},
                {"id":"demo-http","source":"HTTP","poolId":"local","recordId":"http_2","order":2,"time":"2026-10-26T14:00:01Z","summary":"GET 200 api.example.test","detail":"{\"method\": \"GET\", \"statusCode\": 200}"}],"missing":[],"limited":[],"before":{"HTTP":"2026-10-26T14:00:01Z"},"since":{"HTTP":"2026-10-26T14:00:01Z"},"after":{"local":"http_2"}})),
            Operation::AuditBody if request.kind.as_deref() == Some("quota") => {
                let at = |seconds: i64| chrono::Utc::now().timestamp() + seconds;
                let quota = if request.name.as_deref() == Some("claude") {
                    let when = |seconds: i64| {
                        chrono::DateTime::from_timestamp(at(seconds), 0)
                            .expect("time")
                            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
                    };
                    json!({"five_hour":{"utilization":82,"resets_at":when(5400)},"seven_day":{"utilization":47,"resets_at":when(3 * 86400)}})
                } else {
                    json!({"rate_limit":{"primary_window":{"used_percent":38,"limit_window_seconds":18000,"reset_at":at(2 * 3600)},"secondary_window":{"used_percent":62,"limit_window_seconds":604800,"reset_at":at(4 * 86400)}}})
                };
                ok(json!({"text":quota.to_string(),"truncated":false}))
            }
            Operation::AuditBody | Operation::SaveAuditBody => Ok(br#"{"message":"Offline recording"}"#.to_vec()),
            Operation::BoxLink => Err(ClientError::new("No task link parser in the demo fixture")),
            _ => unreachable!("routed by `perform`"),
        }
    }
}
