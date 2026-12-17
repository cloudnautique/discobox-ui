//! A manager's conversation on the wire (Act 6): its hook records (`harness-hooks`), waiting for
//! the next one (`execs/{id}/wait`), typing into its terminal (`execs/{id}/input`) and the live
//! stream (`watch`). Each is one call; what they mean is the chat's, not this file's.

use super::route::{Call, agent, valid_id};
use super::workspace::page_query;
use super::{ClientError, DEFAULT_DEADLINE, Operation, Request, Result};
use std::time::Duration;

/// The most hook records one page asks for.
pub const HOOKS_LIMIT: u32 = 200;
/// The longest a wait may ask the server to hold (`timeoutSeconds`).
pub const WAIT_LIMIT: u64 = 60;

/// The call for a conversation operation on the box at `base` (`/projects/…/sandboxes/…`).
pub(super) fn route(req: &Request, base: &str) -> Result<Call> {
    let empty = serde_json::json!({});
    let payload = req.payload.as_ref().unwrap_or(&empty);
    match req.operation {
        // `payload`: `{limit, since, until, order}`; `exec_id`: the terminal, when one.
        Operation::HarnessHooks => {
            let limit = payload["limit"].as_u64().map_or(HOOKS_LIMIT, |l| (l as u32).clamp(1, HOOKS_LIMIT));
            let order = payload["order"].as_str().filter(|o| matches!(*o, "asc" | "desc"));
            let terminal = req.exec_id.as_deref().map(|id| valid_id(Some(id), "terminal")).transpose()?;
            let filters: Vec<(&str, &str)> = terminal.as_deref().map(|t| ("terminalId", t)).into_iter().collect();
            let query =
                page_query(limit, order, payload["since"].as_str(), payload["until"].as_str(), &filters).finish();
            Ok(agent(base, &format!("/harness-hooks?{query}"), "GET", None))
        }
        // `payload`: `{until: {after, hookEvents, programStates}, timeoutSeconds}`, as the server takes it.
        Operation::HookWait => {
            let exec = valid_id(req.exec_id.as_deref(), "terminal")?;
            let seconds = payload["timeoutSeconds"].as_u64().unwrap_or(15).min(WAIT_LIMIT);
            let mut body = payload.clone();
            body["timeoutSeconds"] = seconds.into();
            let body = serde_json::to_vec(&body).expect("JSON");
            let call = agent(base, &format!("/execs/{exec}/wait"), "POST", Some(&body));
            Ok(Call { deadline: Duration::from_secs(seconds) + DEFAULT_DEADLINE, ..call })
        }
        // `payload`: `{input: [{text} | {key}]}`. Typing is a change: never retried by the transport.
        Operation::ExecInput => {
            let exec = valid_id(req.exec_id.as_deref(), "terminal")?;
            if !payload["input"].as_array().is_some_and(|items| {
                !items.is_empty() && items.iter().all(|i| i["text"].is_string() != i["key"].is_string())
            }) {
                return Err(ClientError::new("Nothing to type."));
            }
            let body = serde_json::to_vec(&serde_json::json!({"input": payload["input"]})).expect("JSON");
            Ok(agent(base, &format!("/execs/{exec}/input"), "POST", Some(&body)))
        }
        // A text/event-stream. A 404 means the box's agent predates it: no legacy alias.
        Operation::Watch => Ok(Call { legacy: None, ..agent(base, "/watch", "GET", None) }),
        other => Err(ClientError::new(format!("{other:?} is not a conversation operation"))),
    }
}
