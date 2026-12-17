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

/// A `harness-hooks` page as it is asked for: what the route puts on the wire, and what the replay
/// answers, so the two can't read a payload differently.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HooksQuery<'a> {
    /// 1 to [`HOOKS_LIMIT`]; [`HOOKS_LIMIT`] when not given.
    pub limit: u32,
    /// `asc` or `desc`; anything else is as if not given: oldest first after `since`, else newest first.
    pub order: &'static str,
    pub since: Option<&'a str>,
    pub until: Option<&'a str>,
}

/// A `HarnessHooks` payload (`{limit, since, until, order}`), normalised.
pub(crate) fn hooks_query(payload: &serde_json::Value) -> HooksQuery<'_> {
    let since = payload["since"].as_str();
    let limit = payload["limit"].as_u64().map_or(HOOKS_LIMIT, |l| l.clamp(1, u64::from(HOOKS_LIMIT)) as u32);
    let order = match payload["order"].as_str() {
        Some("asc") => "asc",
        Some("desc") => "desc",
        _ if since.is_some() => "asc",
        _ => "desc",
    };
    HooksQuery { limit, order, since, until: payload["until"].as_str() }
}

/// A wait's `timeoutSeconds`: whole seconds, a fraction rounded up, 15 when not given, at most
/// [`WAIT_LIMIT`].
pub(crate) fn wait_seconds(payload: &serde_json::Value) -> u64 {
    payload["timeoutSeconds"].as_f64().map_or(15, |s| s.ceil() as u64).min(WAIT_LIMIT)
}

/// The call for a conversation operation on the box at `base` (`/projects/…/sandboxes/…`).
pub(super) fn route(req: &Request, base: &str) -> Result<Call> {
    let empty = serde_json::json!({});
    let payload = req.payload.as_ref().unwrap_or(&empty);
    match req.operation {
        // `payload`: `{limit, since, until, order}`; `exec_id`: the terminal, when one.
        Operation::HarnessHooks => {
            let page = hooks_query(payload);
            let terminal = req.exec_id.as_deref().map(|id| valid_id(Some(id), "terminal")).transpose()?;
            let filters: Vec<(&str, &str)> = terminal.as_deref().map(|t| ("terminalId", t)).into_iter().collect();
            let query = page_query(page.limit, Some(page.order), page.since, page.until, &filters).finish();
            Ok(agent(base, &format!("/harness-hooks?{query}"), "GET", None))
        }
        // `payload`: `{until: {after, hookEvents, programStates}, timeoutSeconds}`, as the server takes it.
        Operation::HookWait => {
            let exec = valid_id(req.exec_id.as_deref(), "terminal")?;
            let seconds = wait_seconds(payload);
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
